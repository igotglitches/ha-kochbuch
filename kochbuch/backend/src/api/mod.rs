//! HTTP API and static frontend.
//!
//! All frontend URLs are relative, so the app works behind the Home Assistant ingress proxy (which
//! strips the /api/hassio_ingress/<token> prefix) as well as when opened directly during development.
//! Errors are answered like FastAPI did, as `{"detail": "<German message>"}`.

mod capture;
mod recipes;
mod shopping;

use std::collections::HashMap;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::connect_info::ConnectInfo;
use axum::extract::multipart::{Field, MultipartRejection};
use axum::extract::{Multipart, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tower_http::services::ServeDir;

use crate::config::Settings;
use crate::drafts::Drafts;
use crate::homeassistant::HomeAssistant;
use crate::netguard;
use crate::pins::Pins;
use crate::store::{RecipeStore, StoreError};

pub use capture::Job;

pub struct AppState {
    pub settings: Settings,
    pub store: RecipeStore,
    pub pins: Pins,
    pub drafts: Drafts,
    pub ha: HomeAssistant,
    pub web: reqwest::Client,
    pub jobs: Mutex<HashMap<String, Arc<Mutex<Job>>>>,
}

pub type Shared = Arc<AppState>;

const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36";

/// The only address Home Assistant's ingress proxy connects from.
const INGRESS_PROXY: IpAddr = IpAddr::V4(Ipv4Addr::new(172, 30, 32, 2));
const MAX_FIELDS: usize = 500;

const CSP: &str = "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; \
                   object-src 'none'; base-uri 'none'; frame-ancestors 'self'";

/// Client for loading recipe pages and their photos.
pub fn web_client() -> reqwest::Client {
    web_client_builder().build().expect("HTTP client")
}

pub fn web_client_builder() -> reqwest::ClientBuilder {
    let mut headers = HeaderMap::new();
    headers.insert(header::USER_AGENT, USER_AGENT.parse().unwrap());
    headers.insert(header::ACCEPT_LANGUAGE, "de-DE,de;q=0.9".parse().unwrap());
    netguard::guard(reqwest::Client::builder().default_headers(headers).timeout(Duration::from_secs(20)))
}

pub fn create_app(settings: Settings, ha: HomeAssistant, web: reqwest::Client) -> Router {
    let store = RecipeStore::new(&settings.data_dir).expect("data directory is writable");
    let state = Arc::new(AppState {
        pins: Pins::new(&settings.data_dir),
        drafts: Drafts::new(&settings.data_dir),
        store,
        ha,
        web,
        jobs: Mutex::new(HashMap::new()),
        settings,
    });
    let assets = state.settings.static_dir.join("assets");
    let mut app = Router::new()
        .route("/api/health", get(health))
        .route("/", get(root))
        .merge(recipes::routes())
        .merge(capture::routes())
        .merge(shopping::routes());
    if assets.is_dir() {
        app = app.nest_service("/assets", ServeDir::new(assets));
    }
    app.fallback(|| async { ApiError::new(StatusCode::NOT_FOUND, "Not Found") })
        .method_not_allowed_fallback(|| async { ApiError::new(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed") })
        .layer(middleware::map_response(security_headers))
        .with_state(state)
}

async fn security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, CSP),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
    ] {
        headers.insert(name, value.parse().unwrap());
    }
    response
}

/// As an add-on, answer nobody but the ingress proxy: it is what checks the login.
pub fn ingress_only(app: Router) -> Router {
    app.layer(middleware::from_fn(check_peer))
}

async fn check_peer(request: Request, next: Next) -> Response {
    match request.extensions().get::<ConnectInfo<SocketAddr>>() {
        Some(ConnectInfo(peer)) if peer.ip().to_canonical() == INGRESS_PROXY => next.run(request).await,
        peer => {
            eprintln!("rejected request from {:?}: only {INGRESS_PROXY} is allowed", peer.map(|p| p.0.ip()));
            ApiError::new(StatusCode::FORBIDDEN, "Zugriff nur über Home Assistant.").into_response()
        }
    }
}

async fn health(State(state): State<Shared>, headers: HeaderMap) -> Response {
    let status = state.ha.status().await;
    let ingress = headers.get("X-Ingress-Path").and_then(|v| v.to_str().ok()).unwrap_or_default();
    json_ok(json!({
        "status": "ok",
        "version": state.settings.version,
        "ingress_path": ingress,
        "data_dir_writable": writable(&state.settings.data_dir),
        "homeassistant": status.to_json(),
    }))
}

fn writable(data_dir: &Path) -> bool {
    let probe = data_dir.join(".write-test");
    fs::create_dir_all(data_dir).is_ok() && fs::write(&probe, "ok").is_ok() && fs::remove_file(probe).is_ok()
}

async fn root(State(state): State<Shared>) -> Response {
    match fs::read(state.settings.static_dir.join("index.html")) {
        Ok(index) => ([(header::CACHE_CONTROL, "no-cache")], Html(index)).into_response(),
        Err(_) => Html("<h1>Kochbuch läuft</h1><p>Frontend nicht gebaut.</p>").into_response(),
    }
}

// ------------------------------------------------------------------ helpers for the handlers

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    detail: String,
}

impl ApiError {
    pub fn new(status: StatusCode, detail: impl Into<String>) -> Self {
        ApiError { status, detail: detail.into() }
    }

    pub fn unprocessable(detail: impl Into<String>) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, detail)
    }

    pub fn not_found(detail: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, detail)
    }

    pub fn internal(e: impl std::fmt::Display) -> Self {
        eprintln!("internal error: {e}");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error")
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, axum::Json(json!({"detail": self.detail}))).into_response()
    }
}

impl From<std::io::Error> for ApiError {
    fn from(e: std::io::Error) -> Self {
        ApiError::internal(e)
    }
}

/// Map store errors; `not_found` is the 404 message for this endpoint.
pub fn store_error(e: StoreError, not_found: impl FnOnce() -> ApiError) -> ApiError {
    match e {
        StoreError::NotFound => not_found(),
        StoreError::Invalid(msg) => ApiError::unprocessable(msg),
        StoreError::Io(e) => ApiError::internal(e),
    }
}

pub type ApiResult = Result<Response, ApiError>;

pub fn json_ok(value: Value) -> Response {
    axum::Json(value).into_response()
}

pub fn json_status(status: StatusCode, value: Value) -> Response {
    (status, axum::Json(value)).into_response()
}

/// Parse a JSON request body; invalid input is a 422 like with FastAPI.
pub fn parse_body<T: DeserializeOwned>(body: &Bytes) -> Result<T, ApiError> {
    serde_json::from_slice(body).map_err(|e| ApiError::unprocessable(format!("Ungültige Anfrage: {e}")))
}

/// An optional float query parameter (invalid values are a 422).
pub fn query_float(query: &HashMap<String, String>, key: &str) -> Result<Option<f64>, ApiError> {
    query
        .get(key)
        .map(|v| v.trim().parse::<f64>().map_err(|_| ApiError::unprocessable(format!("{key}: keine gültige Zahl"))))
        .transpose()
}

/// A boolean query parameter as pydantic reads it ("true", "1", "yes", "on", ...).
pub fn query_bool(query: &HashMap<String, String>, key: &str) -> Result<bool, ApiError> {
    match query.get(key).map(|v| v.trim().to_lowercase()) {
        None => Ok(false),
        Some(v) if ["true", "1", "yes", "on", "t", "y"].contains(&v.as_str()) => Ok(true),
        Some(v) if ["false", "0", "no", "off", "f", "n"].contains(&v.as_str()) => Ok(false),
        Some(_) => Err(ApiError::unprocessable(format!("{key}: kein gültiger Wahrheitswert"))),
    }
}

/// One uploaded file, cut off after `limit + 1` bytes (so callers can tell it was too big).
pub struct Upload {
    pub field: String,
    pub filename: Option<String>,
    pub data: Vec<u8>,
}

async fn read_field(mut field: Field<'_>, limit: usize) -> Result<Upload, ApiError> {
    let name = field.name().unwrap_or_default().to_string();
    let filename = field.file_name().map(String::from);
    let mut data = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(|e| ApiError::new(e.status(), e.body_text()))? {
        if data.len() <= limit {
            data.extend_from_slice(&chunk[..chunk.len().min(limit + 1 - data.len())]);
        }
    }
    Ok(Upload { field: name, filename, data })
}

/// All files of a multipart upload under the form field `field`.
pub async fn uploads(
    multipart: Result<Multipart, MultipartRejection>,
    field: &str,
    limit: usize,
) -> Result<Vec<Upload>, ApiError> {
    let mut multipart = multipart.map_err(|e| ApiError::unprocessable(e.body_text()))?;
    let mut out = Vec::new();
    let mut fields = 0;
    while let Some(f) = multipart.next_field().await.map_err(|e| ApiError::new(e.status(), e.body_text()))? {
        fields += 1;
        if fields > MAX_FIELDS {
            return Err(ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "Zu viele Dateien auf einmal."));
        }
        if f.name() == Some(field) {
            out.push(read_field(f, limit).await?);
        }
    }
    Ok(out)
}

pub fn jpeg_file(path: &Path, cache: bool) -> Option<Response> {
    let data = fs::read(path).ok()?;
    let mut headers = vec![(header::CONTENT_TYPE, "image/jpeg")];
    if cache {
        headers.push((header::CACHE_CONTROL, "max-age=31536000"));
    }
    let headers: HeaderMap = headers.into_iter().map(|(k, v)| (k, v.parse().unwrap())).collect::<HeaderMap>();
    Some((headers, data).into_response())
}
