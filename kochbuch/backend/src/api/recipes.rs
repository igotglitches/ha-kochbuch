//! REST API for recipes.

use axum::extract::DefaultBodyLimit;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use axum::Router;
use axum::body::Bytes;
use axum::extract::multipart::MultipartRejection;
use axum::extract::{Multipart, Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::capture::attach_draft;
use super::{
    ApiError, ApiResult, Shared, jpeg_file, json_ok, json_status, parse_body, query_bool, query_float, store_error,
    uploads,
};
use crate::cooklang::{self, BlockKind, RawBlock};
use crate::py;
use crate::samples::SAMPLES;
use crate::scaling::{format_duration, has_imperial, recipe_times, scale_recipe, timer_minutes};
use crate::store::{STATUSES, StoreError, normalize_meta, slugify};
use crate::tags::{TagGroup, canonical_tags, load_tag_groups};

pub const MAX_PHOTO_BYTES: usize = 25 * 1024 * 1024;
const IMAGE_EXTS: [&str; 6] = [".jpg", ".jpeg", ".png", ".webp", ".gif", ".heic"];

const MAX_IMPORT_BYTES: usize = 256 * 1024 * 1024; // a whole collection with photos

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/recipes", get(list_recipes).post(create_recipe))
        .route("/api/pins", get(get_pins).delete(clear_pins))
        .route("/api/pins/{slug}", put(pin).delete(unpin))
        .route("/api/tags", get(tags))
        .route("/api/recipes/{slug}", get(get_recipe).put(save_recipe).delete(delete_recipe))
        .route("/api/recipes/{slug}/edit", get(get_for_edit))
        .route(
            "/api/recipes/{slug}/photo",
            get(get_photo).post(upload_photo).layer(DefaultBodyLimit::max(MAX_PHOTO_BYTES + 1_000_000)),
        )
        .route("/api/recipes/{slug}/original/{n}", get(get_original))
        .route("/api/import", post(import_files).layer(DefaultBodyLimit::max(MAX_IMPORT_BYTES)))
        .route("/api/samples", post(create_samples))
        .route("/api/cooklang/preview", post(preview))
        .route("/api/cooklang/compose", post(compose))
        .route("/api/cooklang/split", post(split))
        .route("/api/cooklang/ingredient", post(ingredient_token))
}

fn not_found(slug: &str) -> ApiError {
    ApiError::not_found(format!("Rezept „{slug}“ nicht gefunden."))
}

#[derive(Deserialize)]
struct BlockIn {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    text: String,
}

/// Either raw `source` or structured `metadata` + `blocks`.
#[derive(Deserialize)]
struct RecipeIn {
    source: Option<String>,
    metadata: Option<Map<String, Value>>,
    blocks: Option<Vec<BlockIn>>,
    draft: Option<String>, // created from a capture draft: take over its photos
}

impl RecipeIn {
    fn to_source(&self, groups: &[TagGroup]) -> Result<String, ApiError> {
        if let Some(source) = &self.source {
            return Ok(source.clone());
        }
        let Some(metadata) = &self.metadata else {
            return Err(ApiError::unprocessable("Rezept fehlt (source oder metadata/blocks)."));
        };
        let mut blocks = Vec::new();
        for b in self.blocks.iter().flatten() {
            let kind = match b.kind.as_str() {
                "step" => BlockKind::Step,
                "section" => BlockKind::Section,
                "note" => BlockKind::Note,
                other => return Err(ApiError::unprocessable(format!("Unbekannter Blocktyp '{other}'."))),
            };
            blocks.push(RawBlock { kind, text: b.text.clone() });
        }
        let mut meta = normalize_meta(metadata.clone());
        if meta.contains_key("tags") {
            let tags = canonical_tags(meta.get("tags"), groups);
            meta.insert("tags".into(), tags.into());
        }
        Ok(cooklang::compose(&meta, &blocks))
    }
}

#[derive(Deserialize)]
struct StepText {
    text: String,
}

#[derive(Deserialize)]
struct IngredientToken {
    name: String,
    #[serde(default)]
    amount: String,
    #[serde(default)]
    unit: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    fixed: bool,
    #[serde(default)]
    optional: bool,
}

fn existing_pins(state: &Shared) -> Vec<String> {
    state.pins.load().into_iter().filter(|s| state.store.exists(s)).collect()
}

async fn list_recipes(State(state): State<Shared>) -> ApiResult {
    Ok(json_ok(json!({
        "recipes": state.store.summaries(),
        "statuses": STATUSES,
        "tag_groups": load_tag_groups(&state.store.root),
        "pinned": existing_pins(&state),
    })))
}

async fn get_pins(State(state): State<Shared>) -> ApiResult {
    Ok(json_ok(json!({"pinned": existing_pins(&state)})))
}

async fn pin(State(state): State<Shared>, UrlPath(slug): UrlPath<String>) -> ApiResult {
    if !state.store.exists(&slug) {
        return Err(not_found(&slug));
    }
    state.pins.add(&slug)?;
    Ok(json_ok(json!({"pinned": existing_pins(&state)})))
}

async fn unpin(State(state): State<Shared>, UrlPath(slug): UrlPath<String>) -> ApiResult {
    state.pins.remove(&slug)?;
    Ok(json_ok(json!({"pinned": existing_pins(&state)})))
}

async fn clear_pins(State(state): State<Shared>) -> ApiResult {
    state.pins.clear()?;
    Ok(json_ok(json!({"pinned": []})))
}

async fn tags(State(state): State<Shared>) -> ApiResult {
    let used: BTreeSet<String> = state
        .store
        .summaries()
        .iter()
        .flat_map(|s| s["tags"].as_array().cloned().unwrap_or_default())
        .filter_map(|t| t.as_str().map(String::from))
        .collect();
    Ok(json_ok(json!({"tag_groups": load_tag_groups(&state.store.root), "tags": used})))
}

async fn get_recipe(
    State(state): State<Shared>,
    UrlPath(slug): UrlPath<String>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let servings = query_float(&query, "servings")?;
    let form = query.get("form").map(String::as_str);
    let metric = query.get("units").is_some_and(|u| u == "metric");
    let source = state.store.read(&slug).map_err(|_| not_found(&slug))?;
    let parsed = cooklang::parse(&source).map_err(|e| ApiError::unprocessable(e.0))?;
    let scaled = scale_recipe(&parsed, servings, form, metric);
    let meta = &scaled.metadata;
    let timer_total: f64 = cooklang::step_items(&scaled.blocks)
        .filter_map(|i| match i {
            cooklang::Item::Timer(t) => timer_minutes(t.amount, &t.unit),
            _ => None,
        })
        .sum();
    let times = recipe_times(meta);
    Ok(json_ok(json!({
        "slug": slug,
        "title": py::or(meta.get("title")).map_or(slug.clone(), py::py_str),
        "status": py::or(meta.get("status")).cloned().unwrap_or("gesammelt".into()),
        "tags": canonical_tags(meta.get("tags"), &load_tag_groups(&state.store.root)),
        "source": py::or(meta.get("source")).cloned().unwrap_or("".into()),
        "author": py::str_or_empty(meta.get("author")),
        "metadata": meta,
        "times": {
            "active": times.active,
            "cook": times.cook,
            "total": times.total,
            "active_label": format_duration(times.active),
            "cook_label": format_duration(times.cook),
            "total_label": format_duration(times.total),
            "timers_minutes": py::round(timer_total) as i64,
        },
        "scaling": scaled.scaling,
        "ingredients": scaled.ingredients,
        "cookware": cooklang::cookware_of(&scaled.blocks),
        "blocks": scaled.blocks,
        "photo_version": state.store.photo_version(&slug),
        "originals": state.store.originals_count(&slug),
        "has_imperial": has_imperial(&parsed),
    })))
}

async fn get_for_edit(State(state): State<Shared>, UrlPath(slug): UrlPath<String>) -> ApiResult {
    let source = state.store.read(&slug).map_err(|_| not_found(&slug))?;
    match cooklang::split_blocks(&source) {
        Ok((mut meta, blocks)) => {
            if meta.contains_key("tags") {
                let tags = canonical_tags(meta.get("tags"), &load_tag_groups(&state.store.root));
                meta.insert("tags".into(), tags.into());
            }
            Ok(json_ok(json!({"slug": slug, "source": source, "metadata": meta, "blocks": blocks})))
        }
        // still allow fixing the raw text
        Err(e) => Ok(json_ok(json!({"slug": slug, "source": source, "metadata": null, "blocks": null, "error": e.0}))),
    }
}

async fn create_recipe(State(state): State<Shared>, body: Bytes) -> ApiResult {
    let body: RecipeIn = parse_body(&body)?;
    let source = body.to_source(&load_tag_groups(&state.store.root))?;
    let slug = state.store.create(&source).map_err(|e| store_error(e, || ApiError::internal("create")))?;
    if let Some(draft) = &body.draft {
        attach_draft(&state, draft, &slug);
    }
    Ok(json_status(StatusCode::CREATED, json!({"slug": slug})))
}

async fn save_recipe(State(state): State<Shared>, UrlPath(slug): UrlPath<String>, body: Bytes) -> ApiResult {
    let body: RecipeIn = parse_body(&body)?;
    let source = body.to_source(&load_tag_groups(&state.store.root))?;
    state.store.save(&slug, &source).map_err(|e| store_error(e, || not_found(&slug)))?;
    Ok(json_ok(json!({"slug": slug})))
}

async fn delete_recipe(State(state): State<Shared>, UrlPath(slug): UrlPath<String>) -> ApiResult {
    state.store.delete(&slug).map_err(|e| store_error(e, || not_found(&slug)))?;
    Ok(json_ok(json!({"deleted": slug})))
}

async fn get_photo(
    State(state): State<Shared>,
    UrlPath(slug): UrlPath<String>,
    Query(query): Query<HashMap<String, String>>,
) -> ApiResult {
    let media = state.store.media_dir(&slug).map_err(|_| not_found(&slug))?;
    let name = if query.get("size").is_some_and(|s| s == "thumb") { "thumb.jpg" } else { "photo.jpg" };
    jpeg_file(&media.join(name), true).ok_or_else(|| ApiError::not_found("Kein Foto."))
}

async fn get_original(State(state): State<Shared>, UrlPath((slug, n)): UrlPath<(String, String)>) -> ApiResult {
    let n: i64 = n.parse().map_err(|_| ApiError::unprocessable("n: keine gültige Zahl"))?;
    let media = state.store.media_dir(&slug).map_err(|_| not_found(&slug))?;
    jpeg_file(&media.join(format!("original-{n}.jpg")), true).ok_or_else(|| ApiError::not_found("Keine Vorlage."))
}

async fn upload_photo(
    State(state): State<Shared>,
    UrlPath(slug): UrlPath<String>,
    multipart: Result<Multipart, MultipartRejection>,
) -> ApiResult {
    let files = uploads(multipart, "file", MAX_PHOTO_BYTES).await?;
    let Some(file) = files.first() else { return Err(ApiError::unprocessable("Bitte ein Foto wählen.")) };
    if file.data.len() > MAX_PHOTO_BYTES {
        return Err(ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "Das Foto ist zu groß (max. 25 MB)."));
    }
    let version = state.store.set_photo(&slug, &file.data).map_err(|e| store_error(e, || not_found(&slug)))?;
    Ok(json_ok(json!({"photo_version": version})))
}

fn result(file: &str, status: &str, extra: Value) -> Value {
    let mut r = json!({"file": file, "status": status});
    if let (Some(r), Value::Object(extra)) = (r.as_object_mut(), extra) {
        r.extend(extra);
    }
    r
}

fn stem(name: &str) -> String {
    Path::new(name).file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned())
}

/// Import .cook files; images named like a recipe file become its photo.
async fn import_files(
    State(state): State<Shared>,
    Query(query): Query<HashMap<String, String>>,
    multipart: Result<Multipart, MultipartRejection>,
) -> ApiResult {
    let overwrite = query_bool(&query, "overwrite")?;
    let files = uploads(multipart, "files", MAX_PHOTO_BYTES).await?;
    let mut results = Vec::new();
    let mut by_stem: HashMap<String, String> = HashMap::new();
    let mut images = Vec::new();
    for f in &files {
        let name = f.filename.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "datei".into());
        let ext =
            Path::new(&name).extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy().to_lowercase()));
        if f.data.len() > MAX_PHOTO_BYTES {
            results.push(result(&name, "fehler", json!({"message": "Datei zu groß (max. 25 MB)."})));
        } else if IMAGE_EXTS.contains(&ext.as_str()) {
            images.push((name, &f.data));
        } else if [".cook", ".txt", ".md", ""].contains(&ext.as_str()) {
            match state.store.import_recipe(&name, &f.data, overwrite) {
                Ok(res) => {
                    by_stem.insert(stem(&name).to_lowercase(), res["slug"].as_str().unwrap_or_default().into());
                    let mut r = Map::new();
                    r.insert("file".into(), name.clone().into());
                    r.extend(res);
                    results.push(Value::Object(r));
                }
                Err(StoreError::Invalid(msg)) => results.push(result(&name, "fehler", json!({"message": msg}))),
                Err(e) => return Err(store_error(e, || ApiError::internal("import"))),
            }
        } else {
            results.push(result(&name, "fehler", json!({"message": "Unbekannter Dateityp."})));
        }
    }
    for (name, data) in images {
        let stem = stem(&name);
        let slug = by_stem.get(&stem.to_lowercase()).cloned().unwrap_or_else(|| slugify(&stem));
        if !state.store.exists(&slug) {
            results.push(result(&name, "fehler", json!({"message": "Kein Rezept mit gleichem Dateinamen gefunden."})));
            continue;
        }
        match state.store.set_photo(&slug, data) {
            Ok(_) => results.push(result(&name, "foto", json!({"slug": slug}))),
            Err(StoreError::Invalid(msg)) => results.push(result(&name, "fehler", json!({"message": msg}))),
            Err(e) => return Err(store_error(e, || ApiError::internal("import"))),
        }
    }
    Ok(json_ok(json!({"results": results})))
}

async fn create_samples(State(state): State<Shared>) -> ApiResult {
    let mut created = Vec::new();
    for (slug, source) in SAMPLES {
        if !state.store.exists(slug) {
            state.store.write(slug, source)?;
            created.push(slug);
        }
    }
    Ok(json_ok(json!({"created": created})))
}

// ---------------------------------------------------- editor helpers

async fn preview(body: Bytes) -> ApiResult {
    let body: StepText = parse_body(&body)?;
    Ok(json_ok(json!({"items": cooklang::parse_step(&body.text)})))
}

async fn compose(State(state): State<Shared>, body: Bytes) -> ApiResult {
    let body: RecipeIn = parse_body(&body)?;
    Ok(json_ok(json!({"source": body.to_source(&load_tag_groups(&state.store.root))?})))
}

async fn split(body: Bytes) -> ApiResult {
    let body: StepText = parse_body(&body)?;
    let (meta, blocks) = cooklang::split_blocks(&body.text).map_err(|e| ApiError::unprocessable(e.0))?;
    Ok(json_ok(json!({"metadata": meta, "blocks": blocks})))
}

async fn ingredient_token(body: Bytes) -> ApiResult {
    let b: IngredientToken = parse_body(&body)?;
    let token = cooklang::make_ingredient_token(&b.name, &b.amount, &b.unit, &b.note, b.fixed, b.optional);
    Ok(json_ok(json!({"token": token})))
}
