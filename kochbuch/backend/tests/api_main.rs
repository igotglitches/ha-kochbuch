mod common;

use axum::body::Body;
use axum::http::Request;
use common::*;
use kochbuch::homeassistant::HomeAssistant;
use serde_json::json;

#[tokio::test]
async fn health_reports_ha_connection_and_ai_entities() {
    let ha = FakeHa::start(&["ai_task.google_ai_task", "light.kueche"], vec![]).await;
    let app = app_with_ha(&ha.url);
    let req =
        Request::get("/api/health").header("X-Ingress-Path", "/api/hassio_ingress/abc").body(Body::empty()).unwrap();
    let body = app.request(req).await.json();
    assert_eq!(body["status"], "ok");
    assert_eq!(body["version"], "9.9.9");
    assert_eq!(body["ingress_path"], "/api/hassio_ingress/abc");
    assert_eq!(body["data_dir_writable"], true);
    assert_eq!(
        body["homeassistant"],
        json!({"connected": true, "detail": "Verbunden", "ai_task_entities": ["ai_task.google_ai_task"]})
    );
    let seen = ha.state.lock().unwrap().seen.clone();
    assert_eq!(seen, [("Bearer secret".to_string(), "/core/api/states".to_string())]);
}

#[tokio::test]
async fn health_survives_ha_error() {
    let router = axum::Router::new().fallback(|| async { axum::http::StatusCode::UNAUTHORIZED });
    let url = serve(router).await;
    let app = app_with_ha(&url);
    let ha = &app.get("/api/health").await.json()["homeassistant"];
    assert_eq!(ha["connected"], false);
    assert!(ha["detail"].as_str().unwrap().contains("nicht erreichbar"), "{ha}");
}

#[tokio::test]
async fn health_without_token() {
    let app = app();
    assert_eq!(app.get("/api/health").await.json()["homeassistant"]["connected"], false);
}

#[tokio::test]
async fn serves_built_frontend_with_relative_assets() {
    let tmp = TempDir::new();
    let static_dir = tmp.0.join("static");
    std::fs::create_dir_all(static_dir.join("assets")).unwrap();
    std::fs::write(static_dir.join("index.html"), r#"<script src="./assets/app.js"></script>"#).unwrap();
    std::fs::write(static_dir.join("assets").join("app.js"), "console.log(1)").unwrap();
    let router = kochbuch::create_app(
        settings(&tmp, None, "http://x"),
        HomeAssistant::new("http://x", None),
        kochbuch::web_client(),
    );
    let app = App { router, tmp };

    let root = app.get("/").await;
    assert_eq!(root.status, 200);
    assert!(root.text().contains("./assets/app.js")); // relative => works under the ingress prefix
    assert_eq!(root.headers["cache-control"], "no-cache");
    assert_eq!(app.get("/assets/app.js").await.text(), "console.log(1)");
}

#[tokio::test]
async fn fallback_page_without_frontend() {
    assert!(app().get("/").await.text().contains("Kochbuch läuft"));
}

#[tokio::test]
async fn unknown_paths_answer_like_fastapi() {
    let app = app();
    let r = app.get("/api/gibt-es-nicht").await;
    assert_eq!((r.status.as_u16(), r.json()), (404, json!({"detail": "Not Found"})));
    let r = app.send("PATCH", "/api/recipes").await;
    assert_eq!(r.status, 405);
}

#[tokio::test]
async fn every_answer_has_security_headers() {
    let app = common::app();
    for uri in ["/", "/api/health", "/nothing"] {
        let res = app.get(uri).await;
        for name in ["content-security-policy", "x-content-type-options", "referrer-policy"] {
            assert!(res.headers.contains_key(name), "{uri}: {name}");
        }
    }
}

#[tokio::test]
async fn add_on_answers_only_the_ingress_proxy() {
    use axum::extract::connect_info::ConnectInfo;
    use std::net::SocketAddr;
    use tower::ServiceExt;
    let app = common::app();
    for (peer, status) in [(Some("172.30.32.2:5000"), 200), (Some("172.30.33.4:5000"), 403), (None, 403)] {
        let mut req = axum::http::Request::get("/api/health").body(axum::body::Body::empty()).unwrap();
        if let Some(peer) = peer {
            req.extensions_mut().insert(ConnectInfo(peer.parse::<SocketAddr>().unwrap()));
        }
        let res = kochbuch::ingress_only(app.router.clone()).oneshot(req).await.unwrap();
        assert_eq!(res.status(), status, "{peer:?}");
    }
}

#[tokio::test]
async fn oversized_json_is_refused() {
    let app = common::app();
    let res = app.json("POST", "/api/recipes", serde_json::json!({"source": "x".repeat(3 * 1024 * 1024)})).await;
    assert_eq!(res.status, 413);
}
