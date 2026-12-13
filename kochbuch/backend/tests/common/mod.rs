//! Test helpers: a temporary data folder, requests against the router, and fake servers that
//! stand in for Home Assistant and recipe web pages.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Request, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use http_body_util::BodyExt;
use kochbuch::config::Settings;
use kochbuch::homeassistant::HomeAssistant;
use serde_json::{Value, json};
use tower::ServiceExt;

/// A temporary folder, removed when dropped.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("kochbuch-test-{}", kochbuch::py::token_hex(8)));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct Resp {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
}

impl Resp {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|_| panic!("not JSON: {}", self.text()))
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

pub struct App {
    pub router: Router,
    pub tmp: TempDir,
}

impl App {
    pub fn data(&self) -> PathBuf {
        self.tmp.0.join("data")
    }

    pub async fn request(&self, req: Request<Body>) -> Resp {
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let body = res.into_body().collect().await.unwrap().to_bytes();
        Resp { status, headers, body }
    }

    pub async fn get(&self, uri: &str) -> Resp {
        self.request(Request::get(uri).body(Body::empty()).unwrap()).await
    }

    pub async fn send(&self, method: &str, uri: &str) -> Resp {
        self.request(Request::builder().method(method).uri(uri).body(Body::empty()).unwrap()).await
    }

    pub async fn json(&self, method: &str, uri: &str, body: Value) -> Resp {
        let req = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        self.request(req).await
    }

    /// multipart upload: (field, file name, data)
    pub async fn upload(&self, uri: &str, files: &[(&str, &str, Vec<u8>)]) -> Resp {
        let boundary = "kochbuch-test-boundary";
        let mut body = Vec::new();
        for (field, name, data) in files {
            body.extend(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\n\
                 Content-Type: application/octet-stream\r\n\r\n"
                )
                .as_bytes(),
            );
            body.extend(data);
            body.extend(b"\r\n");
        }
        body.extend(format!("--{boundary}--\r\n").as_bytes());
        let req = Request::post(uri)
            .header("content-type", format!("multipart/form-data; boundary={boundary}"))
            .body(Body::from(body))
            .unwrap();
        self.request(req).await
    }
}

pub fn settings(tmp: &TempDir, token: Option<&str>, ha_url: &str) -> Settings {
    Settings {
        version: "9.9.9".into(),
        data_dir: tmp.0.join("data"),
        static_dir: tmp.0.join("static"),
        supervisor_token: token.map(String::from),
        media_dir: tmp.0.join("media"),
        ha_api_url: ha_url.into(),
    }
}

/// App without Home Assistant (like running outside the Supervisor).
pub fn app() -> App {
    let tmp = TempDir::new();
    let settings = settings(&tmp, None, "http://x");
    let router = kochbuch::create_app(settings, HomeAssistant::new("http://x", None), kochbuch::web_client());
    App { router, tmp }
}

/// Stands for a recipe site on the internet; only the test client resolves it.
pub const FAKE_WEB_HOST: &str = "web.test";

/// App talking to a fake Home Assistant.
pub fn app_with_ha(ha_url: &str) -> App {
    let tmp = TempDir::new();
    let mut ha = HomeAssistant::new(ha_url, Some("secret".into()));
    ha.retry_delays = vec![0.0, 0.0];
    let web = kochbuch::web_client_builder().resolve(FAKE_WEB_HOST, ([127, 0, 0, 1], 0).into()).build().unwrap();
    let router = kochbuch::create_app(settings(&tmp, Some("secret"), ha_url), ha, web);
    App { router, tmp }
}

// ------------------------------------------------------------------ images

pub fn image(format: image::ImageFormat, w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb(rgb));
    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), format).unwrap();
    buf
}

pub fn png(w: u32, h: u32) -> Vec<u8> {
    image(image::ImageFormat::Png, w, h, [255, 0, 0])
}

pub fn jpeg(w: u32, h: u32) -> Vec<u8> {
    image(image::ImageFormat::Jpeg, w, h, [0, 0, 255])
}

pub fn image_size(data: &[u8]) -> (u32, u32) {
    let img = image::load_from_memory(data).unwrap();
    (img.width(), img.height())
}

// ------------------------------------------------------------------ fake servers

/// Serve `router` on a free local port; returns its base URL.
pub async fn serve(router: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    format!("http://{addr}")
}

pub const AI_ANSWER: &str = r#"{
    "title": "Linsensuppe",
    "servings": "4 Portionen",
    "prep_time": "15",
    "cook_time": "40 Minuten",
    "tags": "Suppe, vegetarisch, Lecker",
    "body": "@Zwiebel{1}(klein geschnitten) in @Öl{2%EL} anschwitzen.\n\n\n@Tellerlinsen{250%g} und @Gemüsebrühe{1,5%l} dazu, ~{40%min} köcheln.\n\nMit @Salz{} abschmecken, @Tellerlinsen{250%g} sollen weich sein.\n\n> Schmeckt aufgewärmt besser."
}"#;

pub fn ai_answer() -> Value {
    serde_json::from_str(AI_ANSWER).unwrap()
}

/// What the fake Home Assistant saw and will answer.
#[derive(Default)]
pub struct FakeHaState {
    pub calls: Vec<Value>,
    pub answers: VecDeque<(u16, Value)>,
    pub entities: Vec<String>,
    pub seen: Vec<(String, String)>, // (authorization, path)
}

#[derive(Clone)]
pub struct FakeHa {
    pub state: Arc<Mutex<FakeHaState>>,
    pub url: String,
}

impl FakeHa {
    /// Records ai_task calls; answers like Home Assistant's REST API.
    /// An answer is (status, body): status 200 sends `body` as the AI data, others send it as text.
    pub async fn start(entities: &[&str], answers: Vec<(u16, Value)>) -> FakeHa {
        let state = Arc::new(Mutex::new(FakeHaState {
            answers: answers.into(),
            entities: entities.iter().map(|e| e.to_string()).collect(),
            ..Default::default()
        }));
        let shared = state.clone();
        let router = Router::new().fallback(move |uri: Uri, headers: HeaderMap, body: Bytes| {
            let state = shared.clone();
            async move { fake_ha(state, uri, headers, body) }
        });
        let url = format!("{}/core/api", serve(router).await);
        FakeHa { state, url }
    }

    pub fn calls(&self) -> Vec<Value> {
        self.state.lock().unwrap().calls.clone()
    }

    pub fn set_answers(&self, answers: Vec<(u16, Value)>) {
        self.state.lock().unwrap().answers = answers.into();
    }
}

fn fake_ha(state: Arc<Mutex<FakeHaState>>, uri: Uri, headers: HeaderMap, body: Bytes) -> Response {
    let mut s = state.lock().unwrap();
    let auth = headers.get("authorization").map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
    s.seen.push((auth, uri.path().to_string()));
    if uri.path().ends_with("/states") {
        let states: Vec<Value> = s.entities.iter().map(|e| json!({"entity_id": e})).collect();
        return axum::Json(states).into_response();
    }
    assert!(uri.path().ends_with("/services/ai_task/generate_data"), "{uri}");
    assert!(uri.query().unwrap_or_default().contains("return_response"));
    s.calls.push(serde_json::from_slice(&body).unwrap());
    let (status, answer) = s.answers.pop_front().unwrap_or((200, ai_answer()));
    if status != 200 {
        let text = answer.as_str().map_or(answer.to_string(), String::from);
        return (StatusCode::from_u16(status).unwrap(), text).into_response();
    }
    axum::Json(json!({"changed_states": [], "service_response": {"conversation_id": "x", "data": answer}}))
        .into_response()
}

pub const JSONLD_PAGE: &str = r#"<html><head><title>Linsensuppe | Beispiel</title>
<script type="application/ld+json">{"@context":"https://schema.org","@graph":[{"@type":"WebPage"},
{"@type":["Recipe"],"name":"Linsensuppe","recipeYield":["4","4 Portionen"],"prepTime":"PT15M","cookTime":"PT40M",
"author":{"@type":"Person","name":"Erika"},"image":["/bild.jpg"],
"recipeIngredient":["250 g Tellerlinsen","1 Zwiebel","1,5 l Gemüsebrühe","Salz"],
"recipeInstructions":[{"@type":"HowToStep","text":"Zwiebel anschwitzen."},
{"@type":"HowToSection","name":"Kochen","itemListElement":[{"@type":"HowToStep","text":"Linsen &amp; Brühe 40 Min. kochen."}]}]}]}
</script></head><body>Werbung</body></html>"#;

/// Recipe pages: /rezept (schema.org), /bild.jpg, /blog (plain page), everything else 404.
pub async fn fake_web() -> String {
    let router = Router::new().fallback(|uri: Uri| async move {
        let html = |s: String| ([("content-type", "text/html; charset=utf-8")], s).into_response();
        match uri.path() {
            "/rezept" => html(JSONLD_PAGE.into()),
            "/bild.jpg" => ([("content-type", "image/jpeg")], jpeg(2400, 1600)).into_response(),
            "/riesig" => html(JSONLD_PAGE.replace("bild.jpg", "riesig.jpg")),
            "/riesig.jpg" => ([("content-type", "image/jpeg")], vec![0u8; 26 * 1024 * 1024]).into_response(),
            "/intern" => (StatusCode::FOUND, [("location", "http://127.0.0.1:1/rezept")]).into_response(),
            "/blog" => html(format!(
                "<html><title>Omas Suppe</title><body><nav>Menü</nav>{}</body></html>",
                "<p>Zutaten und so.</p>".repeat(30)
            )),
            _ => (StatusCode::NOT_FOUND, "nope").into_response(),
        }
    });
    serve(router).await.replace("127.0.0.1", FAKE_WEB_HOST)
}
