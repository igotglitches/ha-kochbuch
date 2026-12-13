//! REST API for capturing recipes (link, free text, photos) as drafts.
//!
//! Capturing runs as a background job: the AI may need minutes when it is overloaded, and an
//! iPhone pauses the page meanwhile. The page polls the job; the result is a saved draft.

use crate::netguard;
use axum::extract::DefaultBodyLimit;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::Bytes;
use axum::extract::multipart::MultipartRejection;
use axum::extract::{Multipart, Path as UrlPath, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{ApiError, ApiResult, AppState, Shared, jpeg_file, json_ok, json_status, parse_body, uploads};
use crate::capture::{self, Problem};
use crate::cooklang::{self, Meta};
use crate::homeassistant::AIError;
use crate::images::normalize_jpeg;
use crate::json_file;
use crate::py;
use crate::tags::load_tag_groups;

const MAX_PAGE_BYTES: usize = 5 * 1024 * 1024;
const MAX_IMAGE_BYTES: usize = 25 * 1024 * 1024;
const MAX_PHOTOS: usize = 4;
const READING: &str = "Die KI liest das Rezept …";

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/capture/status", get(status))
        .route("/api/settings/ai", put(set_ai))
        .route("/api/capture/jobs/{job_id}", get(job_state))
        .route("/api/capture/jobs/{job_id}/fallback", post(use_fallback))
        .route("/api/capture/text", post(from_text))
        .route("/api/capture/link", post(from_link))
        .route(
            "/api/capture/photo",
            post(from_photo).layer(DefaultBodyLimit::max(MAX_PHOTOS * MAX_IMAGE_BYTES + 1_000_000)),
        )
        .route("/api/drafts/{draft_id}", get(draft).delete(discard))
        .route("/api/drafts/{draft_id}/{name}", get(draft_image))
}

#[derive(Deserialize)]
struct LinkIn {
    url: String,
}

#[derive(Deserialize)]
struct TextIn {
    text: String,
}

#[derive(Deserialize)]
struct AISettingsIn {
    entity_id: Option<String>,
}

// ------------------------------------------------------------------ settings.json

pub fn read_settings(data_dir: &Path) -> Map<String, Value> {
    match json_file::read(&data_dir.join("settings.json")) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// Set (or with None remove) keys in settings.json, keeping all others.
pub fn update_settings(data_dir: &Path, values: &[(&str, Option<Value>)]) -> std::io::Result<Map<String, Value>> {
    let mut data = read_settings(data_dir);
    for (k, v) in values {
        match v {
            Some(v) => data.insert((*k).into(), v.clone()),
            None => data.shift_remove(*k),
        };
    }
    json_file::write(&data_dir.join("settings.json"), &Value::Object(data.clone()))?;
    Ok(data)
}

// ------------------------------------------------------------------ fallback without AI

static AMOUNT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([\d.,/½¼¾⅓⅔\s-]*\d[\d.,/½¼¾⅓⅔]*|[½¼¾⅓⅔])\s*(.*)$").unwrap());
static NOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\(([^()]+)\)$|,\s+(.+)$").unwrap());
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static NAME_UNSAFE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[{}@#~%]").unwrap());
static MARKERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[@#~]").unwrap());
const UNITS: [&str; 33] = [
    "g",
    "kg",
    "mg",
    "ml",
    "l",
    "cl",
    "dl",
    "el",
    "tl",
    "prise",
    "prisen",
    "zehe",
    "zehen",
    "becher",
    "dose",
    "dosen",
    "pck.",
    "pck",
    "päckchen",
    "bund",
    "stück",
    "stk.",
    "msp.",
    "tasse",
    "tassen",
    "scheibe",
    "scheiben",
    "cup",
    "cups",
    "tbsp",
    "tsp",
    "oz",
    "lb",
];

/// '500 g Mehl (Type 550)' -> '@Mehl{500%g}(Type 550)'; best effort.
pub fn ingredient_token(line: &str) -> String {
    let collapsed = SPACES.replace_all(line, " ");
    let mut line = collapsed.trim_matches([' ', '-', '•', '*']).to_string();
    let mut note = String::new();
    // "(Type 550)" or ", gewürfelt" (not "1,5")
    if let Some(m) = NOTE.captures(&line)
        && m.get(0).unwrap().start() > 0
    {
        note = m.get(1).or(m.get(2)).unwrap().as_str().trim().to_string();
        line = line[..m.get(0).unwrap().start()].trim().to_string();
    }
    let (mut amount, mut unit, mut name) = (String::new(), String::new(), line.clone());
    if let Some(m) = AMOUNT.captures(&line) {
        amount = m[1].trim().to_string();
        for (k, v) in [("½", "1/2"), ("¼", "1/4"), ("¾", "3/4"), ("⅓", "1/3"), ("⅔", "2/3")] {
            amount = amount.replace(k, v);
        }
        amount = amount.replace(',', ".").replace(' ', "");
        let rest = &m[2];
        match rest.split_once(' ') {
            Some((u, n)) if UNITS.contains(&u.to_lowercase().as_str()) => (unit, name) = (u.into(), n.into()),
            _ => name = rest.into(),
        }
    }
    let name = NAME_UNSAFE.replace_all(&name, "");
    let name = if name.trim().is_empty() { "Zutat" } else { name.trim() };
    let qty = if !amount.is_empty() && !unit.is_empty() { format!("{amount}%{unit}") } else { amount };
    let token = format!("@{name}{{{qty}}}");
    if note.is_empty() { token } else { format!("{token}({note})") }
}

pub fn fallback_body(r: &Map<String, Value>) -> String {
    let ingredients: Vec<String> = match py::or(r.get("recipeIngredient")) {
        Some(Value::Array(items)) => items.iter().map(|i| capture::text(Some(i))).collect(),
        Some(v) => vec![capture::text(Some(v))],
        None => vec![],
    };
    let tokens: Vec<String> = ingredients.iter().filter(|i| !i.is_empty()).map(|i| ingredient_token(i)).collect();
    let mut parts = vec![format!("Zutaten bereitstellen: {}.", tokens.join(", "))];
    parts.extend(
        capture::instructions(r.get("recipeInstructions")).iter().map(|s| MARKERS.replace_all(s, "").into_owned()),
    );
    parts.join("\n\n")
}

// ------------------------------------------------------------------ jobs

/// A running or finished capture, polled by the page.
pub struct Job {
    state: &'static str,
    step: String,
    draft: Option<String>,
    message: String,
    fallback: Option<(String, Option<Vec<u8>>)>,
    created: f64,
}

type JobRef = Arc<Mutex<Job>>;

/// Ends a capture job with a German message for the user.
struct CaptureError(String);

impl From<AIError> for CaptureError {
    fn from(e: AIError) -> Self {
        CaptureError(e.0)
    }
}

impl From<std::io::Error> for CaptureError {
    fn from(e: std::io::Error) -> Self {
        CaptureError(format!("Unerwarteter Fehler: {e}"))
    }
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

fn set_step(job: &JobRef, step: &str) {
    job.lock().unwrap().step = step.into();
}

fn start<F, Fut>(state: &Shared, work: F) -> serde_json::Value
where
    F: FnOnce(Shared, JobRef) -> Fut,
    Fut: Future<Output = Result<String, CaptureError>> + Send + 'static,
{
    let created = now();
    let job_id = py::token_hex(8);
    let job = Arc::new(Mutex::new(Job {
        state: "running",
        step: READING.into(),
        draft: None,
        message: String::new(),
        fallback: None,
        created,
    }));
    {
        let mut jobs = state.jobs.lock().unwrap();
        jobs.retain(|_, j| created - j.lock().unwrap().created <= 3600.0);
        jobs.insert(job_id.clone(), job.clone());
    }
    let task = tokio::spawn(work(state.clone(), job.clone()));
    tokio::spawn(async move {
        // report anything to the page instead of hanging
        let outcome = task.await.unwrap_or_else(|e| Err(CaptureError(format!("Unerwarteter Fehler: {e}"))));
        let mut j = job.lock().unwrap();
        match outcome {
            Ok(draft) => (j.draft, j.state) = (Some(draft), "done"),
            Err(CaptureError(msg)) => {
                eprintln!("capture job failed: {msg}");
                (j.message, j.state) = (msg, "error");
            }
        }
    });
    json!({"job": job_id})
}

fn allowed_tags(state: &AppState) -> Vec<String> {
    load_tag_groups(&state.settings.data_dir).into_iter().flat_map(|g| g.tags).collect()
}

fn entity(state: &AppState) -> Option<String> {
    read_settings(&state.settings.data_dir).get("ai_task_entity").filter(|v| py::truthy(v)).map(py::py_str)
}

/// Chosen AI first, every other ai_task entity as stand-in when it is overloaded.
async fn targets(state: &AppState) -> Vec<Option<String>> {
    let others = state.ha.status().await.ai_task_entities;
    match entity(state) {
        Some(chosen) => {
            let rest: Vec<Option<String>> = others.into_iter().filter(|e| *e != chosen).map(Some).collect();
            std::iter::once(Some(chosen)).chain(rest).collect()
        }
        None if others.is_empty() => vec![None],
        None => others.into_iter().map(Some).collect(),
    }
}

async fn ask_ai(
    state: &AppState,
    job: &JobRef,
    kind: &str,
    instructions: &str,
    attachments: Option<&[Value]>,
) -> Result<Map<String, Value>, CaptureError> {
    let waiting = |n: usize, rounds: usize, delay: f64| {
        set_step(
            job,
            &format!(
                "Die KI ist gerade überlastet – neuer Versuch in {} Sekunden ({n}. von {rounds} Versuchen).",
                delay as i64
            ),
        );
    };
    let data = state
        .ha
        .generate_data(
            &format!("Kochbuch: Rezept erfassen ({kind})"),
            instructions,
            Some(&capture::structure()),
            attachments,
            &targets(state).await,
            waiting,
        )
        .await?;
    set_step(job, READING);
    match data {
        Value::Object(m) => Ok(m),
        _ => Err(CaptureError("Die KI hat keine Antwort geliefert.".into())),
    }
}

/// AI answer -> draft source; one repair round when the check finds problems.
async fn ai_draft(
    state: &AppState,
    job: &JobRef,
    kind: &str,
    text: &str,
    attachments: Option<&[Value]>,
    extra: &[(&str, String)],
    expected: &[String],
) -> Result<(String, Vec<String>), CaptureError> {
    let tags = allowed_tags(state);
    let instructions = capture::build_instructions(kind, text, &tags);
    let data = ask_ai(state, job, kind, &instructions, attachments).await?;
    let mut source = capture::draft_from_ai(&data, &tags, extra);
    let mut problems: Vec<Problem> = capture::quality_problems(&source, expected);
    if !problems.is_empty() {
        set_step(job, "Die KI überprüft ihr Ergebnis …");
        let body = py::py_str(data.get("body").unwrap_or(&Value::Null));
        let repair = capture::repair_instructions(&instructions, &body, &problems);
        // on failure keep the first answer, the hints tell the user what to check
        if let Ok(data2) = ask_ai(state, job, kind, &repair, attachments).await {
            let source2 = capture::draft_from_ai(&data2, &tags, extra);
            let problems2 = capture::quality_problems(&source2, expected);
            if problems2.len() <= problems.len() {
                (source, problems) = (source2, problems2);
            }
        }
    }
    let mut hints: Vec<String> = problems.into_iter().map(|p| p.user).collect();
    if source.contains("[?]") {
        hints.push("Einige Stellen waren unleserlich und sind mit [?] markiert.".into());
    }
    Ok((source, hints))
}

// -------------------------------------------------------------- status & settings

async fn status(State(state): State<Shared>) -> ApiResult {
    let st = state.ha.status().await;
    Ok(json_ok(json!({
        "available": st.connected && !st.ai_task_entities.is_empty(),
        "detail": st.detail,
        "entities": st.ai_task_entities,
        "entity": entity(&state),
    })))
}

async fn set_ai(State(state): State<Shared>, body: Bytes) -> ApiResult {
    let body: AISettingsIn = parse_body(&body)?;
    let eid = body.entity_id.map(|e| e.trim().to_string()).filter(|e| !e.is_empty());
    if eid.as_ref().is_some_and(|e| !e.starts_with("ai_task.")) {
        return Err(ApiError::unprocessable("Bitte eine KI-Task-Entität (ai_task.…) wählen."));
    }
    update_settings(&state.settings.data_dir, &[("ai_task_entity", eid.clone().map(Value::String))])?;
    Ok(json_ok(json!({"entity": eid})))
}

// -------------------------------------------------------------- jobs

fn find_job(state: &AppState, job_id: &str) -> Option<JobRef> {
    state.jobs.lock().unwrap().get(job_id).cloned()
}

async fn job_state(State(state): State<Shared>, UrlPath(job_id): UrlPath<String>) -> ApiResult {
    let job = find_job(&state, &job_id)
        .ok_or_else(|| ApiError::not_found("Dieser Auftrag ist nicht mehr bekannt – bitte noch einmal starten."))?;
    let j = job.lock().unwrap();
    Ok(json_ok(json!({
        "state": j.state, "step": j.step, "draft": j.draft, "message": j.message,
        "can_fallback": j.fallback.is_some(),
    })))
}

/// Draft without AI from the page's structured data (only offered for links with schema.org data).
async fn use_fallback(State(state): State<Shared>, UrlPath(job_id): UrlPath<String>) -> ApiResult {
    let fallback = find_job(&state, &job_id).and_then(|j| j.lock().unwrap().fallback.clone());
    let Some((source, photo)) = fallback else {
        return Err(ApiError::not_found("Für diesen Auftrag gibt es keinen Entwurf ohne KI."));
    };
    let mut hints = vec![
        "Ohne KI erstellt: Die Zutaten stehen gesammelt im ersten Schritt – bitte in die passenden Schritte verschieben."
            .to_string(),
    ];
    hints.extend(capture::validate_draft(&source));
    let draft_id = state.drafts.create(&source, "link", &hints, &[], photo.as_deref())?;
    Ok(json_ok(json!({"draft": draft_id})))
}

// -------------------------------------------------------------- capture

async fn from_text(State(state): State<Shared>, body: Bytes) -> ApiResult {
    let body: TextIn = parse_body(&body)?;
    let text = body.text.trim().to_string();
    if text.chars().count() < 20 {
        return Err(ApiError::unprocessable("Bitte etwas mehr Text eingeben – mindestens Zutaten und Zubereitung."));
    }
    let job = start(&state, move |state, job| async move {
        let (source, hints) = ai_draft(&state, &job, "text", &text, None, &[], &[]).await?;
        Ok(state.drafts.create(&source, "text", &hints, &[], None)?)
    });
    Ok(json_status(StatusCode::ACCEPTED, job))
}

/// The page, decoded like httpx does (charset from the header, else UTF-8), at most `MAX_PAGE_BYTES`.
async fn load_page(web: &reqwest::Client, url: &str) -> Result<(String, String), CaptureError> {
    let mut resp =
        web.get(url).send().await.map_err(|e| CaptureError(format!("Die Seite konnte nicht geladen werden: {e}")))?;
    if !resp.status().is_success() {
        return Err(CaptureError(format!("Die Seite konnte nicht geladen werden (HTTP {}).", resp.status().as_u16())));
    }
    let final_url = resp.url().to_string();
    let charset = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).and_then(|ct| {
        ct.split(';').find_map(|p| p.trim().strip_prefix("charset=").map(|c| c.trim_matches('"').to_string()))
    });
    let mut bytes = Vec::new();
    while bytes.len() < MAX_PAGE_BYTES {
        match resp.chunk().await {
            Ok(Some(chunk)) => bytes.extend_from_slice(&chunk),
            Ok(None) => break,
            Err(e) => return Err(CaptureError(format!("Die Seite konnte nicht geladen werden: {e}"))),
        }
    }
    bytes.truncate(MAX_PAGE_BYTES);
    let encoding = charset.and_then(|c| encoding_rs::Encoding::for_label(c.as_bytes())).unwrap_or(encoding_rs::UTF_8);
    Ok((encoding.decode_without_bom_handling(&bytes).0.into_owned(), final_url))
}

/// The dish photo of a recipe page, if it can be loaded.
async fn load_photo(web: &reqwest::Client, url: &str) -> Option<Vec<u8>> {
    if reqwest::Url::parse(url).is_ok_and(|u| netguard::blocked_literal(&u)) {
        return None;
    }
    let mut resp = web.get(url).send().await.ok().filter(|r| r.status().is_success())?;
    let mut data = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        data.extend_from_slice(&chunk);
        if data.len() >= MAX_IMAGE_BYTES {
            return None; // the page decides what is behind the address: stop reading early
        }
    }
    normalize_jpeg(&data, 1600).ok()
}

async fn from_link(State(state): State<Shared>, body: Bytes) -> ApiResult {
    let body: LinkIn = parse_body(&body)?;
    let url = capture::check_url(&body.url).map_err(ApiError::unprocessable)?;
    if reqwest::Url::parse(&url).is_ok_and(|u| netguard::blocked_literal(&u)) {
        return Err(ApiError::unprocessable(netguard::BLOCKED));
    }
    let job = start(&state, move |state, job| async move {
        set_step(&job, "Die Seite wird geladen …");
        let (page, final_url) = load_page(&state.web, &url).await?;
        let recipe = capture::extract_jsonld_recipe(&page);
        let mut photo = None;
        if let Some(img_url) = recipe.as_ref().and_then(|r| capture::jsonld_image(r, &final_url)) {
            photo = load_photo(&state.web, &img_url).await;
        }
        let author = recipe.as_ref().map(capture::jsonld_author).unwrap_or_default();
        let extra = [("source", url.clone()), ("author", author.clone())];
        let text = match &recipe {
            Some(r) => {
                let title = capture::recipe_title(r);
                let mut meta = Meta::new();
                meta.insert("title".into(), if title.is_empty() { "Neues Rezept".into() } else { title.into() });
                meta.insert("status".into(), "gesammelt".into());
                for (k, v) in &extra {
                    if !v.is_empty() {
                        meta.insert((*k).into(), v.as_str().into());
                    }
                }
                let fallback = capture::compose_source(&meta, &fallback_body(r));
                job.lock().unwrap().fallback = Some((fallback, photo.clone()));
                capture::jsonld_to_text(r)
            }
            None => {
                let text = format!("Seitentitel: {}\n\n{}", capture::page_title(&page), capture::page_text(&page));
                if text.chars().count() < 200 {
                    return Err(CaptureError("Auf der Seite wurde kein Rezept gefunden.".into()));
                }
                text
            }
        };
        set_step(&job, READING);
        let expected = capture::expected_ingredients(recipe.as_ref());
        let (source, hints) = ai_draft(&state, &job, "link", &text, None, &extra, &expected).await?;
        Ok(state.drafts.create(&source, "link", &hints, &[], photo.as_deref())?)
    });
    Ok(json_status(StatusCode::ACCEPTED, job))
}

async fn from_photo(State(state): State<Shared>, multipart: Result<Multipart, MultipartRejection>) -> ApiResult {
    let files = uploads(multipart, "files", MAX_IMAGE_BYTES).await?;
    if files.is_empty() {
        return Err(ApiError::unprocessable("Bitte mindestens ein Foto wählen."));
    }
    if files.len() > MAX_PHOTOS {
        return Err(ApiError::unprocessable(format!("Höchstens {MAX_PHOTOS} Fotos auf einmal.")));
    }
    let mut images = Vec::new();
    for f in &files {
        if f.data.len() > MAX_IMAGE_BYTES {
            return Err(ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "Ein Foto ist zu groß (max. 25 MB)."));
        }
        let jpeg = normalize_jpeg(&f.data, 2000)
            .map_err(|e| ApiError::unprocessable(format!("{}: {e}", f.filename.as_deref().unwrap_or_default())))?;
        images.push(jpeg);
    }
    // The AI task reads attachments from Home Assistant's media folder ("My media").
    let tmp_dir = state.settings.media_dir.join("kochbuch").join("erfassen");
    let token = py::token_hex(6);
    let mut paths: Vec<PathBuf> = Vec::new();
    let written = (|| -> std::io::Result<()> {
        fs::create_dir_all(&tmp_dir)?;
        for (n, img) in images.iter().enumerate() {
            let p = tmp_dir.join(format!("{token}-{}.jpg", n + 1));
            fs::write(&p, img)?;
            paths.push(p);
        }
        Ok(())
    })();
    if written.is_err() {
        return Err(ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Der Medienordner von Home Assistant ist nicht beschreibbar.",
        ));
    }
    let attachments: Vec<Value> = paths
        .iter()
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy();
            json!({"media_content_id": format!("media-source://media_source/local/kochbuch/erfassen/{name}"),
                   "media_content_type": "image/jpeg"})
        })
        .collect();
    let job = start(&state, move |state, job| async move {
        let result = ai_draft(&state, &job, "photo", "", Some(attachments.as_slice()), &[], &[]).await;
        for p in &paths {
            let _ = fs::remove_file(p);
        }
        let (source, hints) = result?;
        Ok(state.drafts.create(&source, "photo", &hints, &images, None)?)
    });
    Ok(json_status(StatusCode::ACCEPTED, job))
}

// -------------------------------------------------------------- drafts

fn get_draft(state: &AppState, draft_id: &str) -> Result<Map<String, Value>, ApiError> {
    state.drafts.get(draft_id).map_err(|_| ApiError::not_found("Der Entwurf ist nicht mehr vorhanden."))
}

async fn draft(State(state): State<Shared>, UrlPath(draft_id): UrlPath<String>) -> ApiResult {
    let mut info = get_draft(&state, &draft_id)?;
    let source = info.get("source").and_then(Value::as_str).unwrap_or_default();
    let (meta, blocks) = match cooklang::split_blocks(source) {
        Ok((m, b)) => (json!(m), json!(b)),
        Err(_) => (Value::Null, Value::Null),
    };
    info.insert("metadata".into(), meta);
    info.insert("blocks".into(), blocks);
    Ok(json_ok(Value::Object(info)))
}

async fn draft_image(State(state): State<Shared>, UrlPath((draft_id, name)): UrlPath<(String, String)>) -> ApiResult {
    state
        .drafts
        .image(&draft_id, &name)
        .ok()
        .and_then(|p| jpeg_file(&p, false))
        .ok_or_else(|| ApiError::not_found("Bild nicht gefunden."))
}

async fn discard(State(state): State<Shared>, UrlPath(draft_id): UrlPath<String>) -> ApiResult {
    get_draft(&state, &draft_id)?;
    state.drafts.delete(&draft_id);
    Ok(json_ok(json!({"deleted": draft_id})))
}

/// After saving a recipe from a draft: keep the original photos, set the dish photo, drop the draft.
pub fn attach_draft(state: &AppState, draft_id: &str, slug: &str) {
    let Ok((originals, photo)) = state.drafts.files(draft_id) else { return };
    if !originals.is_empty()
        && let Err(e) = state.store.add_originals(slug, &originals)
    {
        eprintln!("keeping the original photos failed: {e:?}");
    }
    if let Some(photo) = photo
        && state.store.photo_version(slug).is_none()
        && let Ok(data) = fs::read(photo)
        && let Err(e) = state.store.set_photo(slug, &data)
    {
        eprintln!("setting the dish photo failed: {e:?}");
    }
    state.drafts.delete(draft_id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ingredient_lines_without_ai() {
        assert_eq!(ingredient_token("500 g Mehl (Type 550)"), "@Mehl{500%g}(Type 550)");
        assert_eq!(ingredient_token("1,5 l Gemüsebrühe"), "@Gemüsebrühe{1.5%l}");
        assert_eq!(ingredient_token("½ TL Salz"), "@Salz{1/2%TL}");
        assert_eq!(ingredient_token("2 Eier"), "@Eier{2}");
        assert_eq!(ingredient_token("Pfeffer"), "@Pfeffer{}");
        assert_eq!(ingredient_token("1 Zwiebel, gewürfelt"), "@Zwiebel{1}(gewürfelt)");
    }
}
