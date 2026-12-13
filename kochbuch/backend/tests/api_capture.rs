//! Capturing recipes: link (schema.org / page text), free text, photos -> drafts -> recipe.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use kochbuch::homeassistant::HomeAssistant;
use serde_json::{Value, json};

/// Start a capture job and wait for it (jobs run in the background).
async fn run(app: &App, path: &str, body: Option<Value>, files: &[(&str, &str, Vec<u8>)]) -> Value {
    let res = match body {
        Some(b) => app.json("POST", path, b).await,
        None => app.upload(path, files).await,
    };
    assert_eq!(res.status, 202, "{}", res.text());
    let job_id = res.json()["job"].as_str().unwrap().to_string();
    for _ in 0..6000 {
        // up to 60 s: photo work is slow on small CI runners
        let mut job = app.get(&format!("/api/capture/jobs/{job_id}")).await.json();
        if job["state"] != "running" {
            job["id"] = job_id.into();
            return job;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("job did not finish");
}

async fn setup() -> (App, FakeHa, String) {
    let ha = FakeHa::start(&["ai_task.google_ai_task"], vec![]).await;
    let web = fake_web().await;
    (app_with_ha(&ha.url), ha, web)
}

#[tokio::test(flavor = "multi_thread")]
async fn status_lists_entities() {
    let (app, _, _) = setup().await;
    let st = app.get("/api/capture/status").await.json();
    assert_eq!(
        st,
        json!({"available": true, "detail": "Verbunden", "entities": ["ai_task.google_ai_task"], "entity": null})
    );
    assert_eq!(app.json("PUT", "/api/settings/ai", json!({"entity_id": "light.x"})).await.status, 422);
    app.json("PUT", "/api/settings/ai", json!({"entity_id": "ai_task.google_ai_task"})).await;
    assert_eq!(app.get("/api/capture/status").await.json()["entity"], "ai_task.google_ai_task");
    // other settings survive
    let settings: Value =
        serde_json::from_str(&std::fs::read_to_string(app.data().join("settings.json")).unwrap()).unwrap();
    assert_eq!(settings, json!({"ai_task_entity": "ai_task.google_ai_task"}));
    app.json("PUT", "/api/settings/ai", json!({"entity_id": " "})).await;
    assert_eq!(app.get("/api/capture/status").await.json()["entity"], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn text_to_draft_to_recipe() {
    let (app, ha, _) = setup().await;
    app.json("PUT", "/api/settings/ai", json!({"entity_id": "ai_task.google_ai_task"})).await;
    assert_eq!(app.json("POST", "/api/capture/text", json!({"text": "kurz"})).await.status, 422);
    let job = run(
        &app,
        "/api/capture/text",
        Some(json!({"text": "Linsensuppe: Zwiebel anschwitzen, Linsen rein, 40 Minuten."})),
        &[],
    )
    .await;
    assert_eq!(job["state"], "done", "{job}");
    let call = &ha.calls()[0];
    assert_eq!(call["entity_id"], "ai_task.google_ai_task");
    assert!(call["instructions"].as_str().unwrap().contains("dictated"));
    let keys: Vec<_> = call["structure"].as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["title", "servings", "prep_time", "cook_time", "total_time", "tags", "body"]);
    let draft = app.get(&format!("/api/drafts/{}", job["draft"].as_str().unwrap())).await.json();
    assert_eq!((draft["origin"].as_str(), draft["metadata"]["title"].as_str()), (Some("text"), Some("Linsensuppe")));
    assert_eq!(draft["hints"], json!([]));
    assert!(draft["blocks"].as_array().unwrap().iter().any(|b| b["type"] == "note"));
    let saved = app
        .json(
            "POST",
            "/api/recipes",
            json!({"metadata": draft["metadata"], "blocks": draft["blocks"], "draft": draft["id"]}),
        )
        .await;
    assert_eq!(saved.status, 201);
    assert_eq!(app.get(&format!("/api/drafts/{}", draft["id"].as_str().unwrap())).await.status, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn link_with_schema_org() {
    let (app, ha, web) = setup().await;
    let url = format!("{web}/rezept");
    let job = run(&app, "/api/capture/link", Some(json!({"url": url})), &[]).await;
    assert_eq!(job["state"], "done", "{job}");
    let instructions = ha.calls()[0]["instructions"].as_str().unwrap().to_string();
    assert!(instructions.contains("Zutaten:\n- 250 g Tellerlinsen") && !instructions.contains("Werbung"));
    let draft = app.get(&format!("/api/drafts/{}", job["draft"].as_str().unwrap())).await.json();
    assert_eq!((draft["has_photo"].as_bool(), draft["originals"].as_i64()), (Some(true), Some(0)));
    assert_eq!(
        (draft["metadata"]["source"].as_str(), draft["metadata"]["author"].as_str()),
        (Some(url.as_str()), Some("Erika"))
    );
    let id = draft["id"].as_str().unwrap();
    let img = app.get(&format!("/api/drafts/{id}/photo.jpg")).await;
    assert_eq!((img.status.as_u16(), image_size(&img.body)), (200, (1600, 1067)));
    let saved = app.json("POST", "/api/recipes", json!({"source": draft["source"], "draft": id})).await.json();
    let slug = saved["slug"].as_str().unwrap();
    assert!(app.get(&format!("/api/recipes/{slug}")).await.json()["photo_version"].as_i64().is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn link_without_schema_uses_page_text() {
    let (app, ha, web) = setup().await;
    assert_eq!(run(&app, "/api/capture/link", Some(json!({"url": format!("{web}/blog")})), &[]).await["state"], "done");
    let instructions = ha.calls()[0]["instructions"].as_str().unwrap().to_string();
    assert!(instructions.contains("Seitentitel: Omas Suppe") && !instructions.contains("Menü"));
}

#[tokio::test(flavor = "multi_thread")]
async fn link_errors() {
    let (app, _, web) = setup().await;
    let job = run(&app, "/api/capture/link", Some(json!({"url": format!("{web}/weg")})), &[]).await;
    assert_eq!(job["state"], "error");
    assert!(job["message"].as_str().unwrap().contains("HTTP 404") && job["can_fallback"] == false);
    assert_eq!(app.json("POST", "/api/capture/link", json!({"url": "kein link"})).await.status, 422);
    assert_eq!(app.get("/api/capture/jobs/unbekannt").await.status, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn ai_failure_is_reported_and_fallback_only_on_request() {
    let (app, ha, web) = setup().await;
    ha.set_answers(vec![(500, json!("Kaputt: invalid api key"))]);
    let job = run(&app, "/api/capture/link", Some(json!({"url": format!("{web}/rezept")})), &[]).await;
    assert_eq!(job["state"], "error");
    assert!(job["message"].as_str().unwrap().contains("invalid api key") && job["draft"].is_null());
    assert_eq!(job["can_fallback"], true);
    let fallback =
        app.send("POST", &format!("/api/capture/jobs/{}/fallback", job["id"].as_str().unwrap())).await.json();
    let draft = app.get(&format!("/api/drafts/{}", fallback["draft"].as_str().unwrap())).await.json();
    let source = draft["source"].as_str().unwrap();
    assert!(source.contains("@Tellerlinsen{250%g}") && source.contains("@Gemüsebrühe{1.5%l}"), "{source}");
    assert_eq!(draft["has_photo"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_answer_gets_one_repair_round() {
    let (app, ha, web) = setup().await;
    let mut bad = ai_answer();
    bad["body"] = json!("@EL{2%EL} @Öl{} erhitzen und @Tellerlinsen{250%g} kochen.");
    ha.set_answers(vec![(200, bad), (200, ai_answer())]);
    let job = run(&app, "/api/capture/link", Some(json!({"url": format!("{web}/rezept")})), &[]).await;
    assert_eq!(job["state"], "done");
    let calls = ha.calls();
    assert_eq!(calls.len(), 2);
    let repair = calls[1]["instructions"].as_str().unwrap();
    assert!(repair.contains("YOUR PREVIOUS ANSWER") && repair.contains("units, not ingredients: EL"));
    assert!(repair.contains("Only 2 ingredients are marked, but the source lists 4"));
    let draft = app.get(&format!("/api/drafts/{}", job["draft"].as_str().unwrap())).await.json();
    assert_eq!(draft["hints"], json!([]));
    assert!(draft["source"].as_str().unwrap().contains("@Zwiebel{1}"));
}

#[tokio::test(flavor = "multi_thread")]
async fn unrepairable_answer_keeps_hints() {
    let (app, ha, _) = setup().await;
    let mut bad = ai_answer();
    bad["body"] = json!("Alles kochen.");
    ha.set_answers(vec![(200, bad.clone()), (200, bad)]);
    let job =
        run(&app, "/api/capture/text", Some(json!({"text": "Linsensuppe mit Zwiebeln und Brühe kochen."})), &[]).await;
    let draft = app.get(&format!("/api/drafts/{}", job["draft"].as_str().unwrap())).await.json();
    assert_eq!(draft["hints"], json!(["Die KI hat keine Zutaten erkannt – bitte prüfen."]));
}

#[tokio::test(flavor = "multi_thread")]
async fn photo_capture_keeps_originals() {
    let (app, ha, _) = setup().await;
    let files = [("files", "karte.jpg", jpeg(3000, 2000)), ("files", "rueckseite.png", png(40, 30))];
    let job = run(&app, "/api/capture/photo", None, &files).await;
    assert_eq!(job["state"], "done", "{job}");
    let att = ha.calls()[0]["attachments"].clone();
    let types: Vec<_> = att.as_array().unwrap().iter().map(|a| a["media_content_type"].clone()).collect();
    assert_eq!(types, ["image/jpeg", "image/jpeg"]);
    assert!(
        att[0]["media_content_id"]
            .as_str()
            .unwrap()
            .starts_with("media-source://media_source/local/kochbuch/erfassen/")
    );
    let tmp = app.tmp.0.join("media").join("kochbuch").join("erfassen");
    assert_eq!(std::fs::read_dir(tmp).unwrap().count(), 0); // temp files removed
    let draft = app.get(&format!("/api/drafts/{}", job["draft"].as_str().unwrap())).await.json();
    assert_eq!((draft["originals"].as_i64(), draft["has_photo"].as_bool()), (Some(2), Some(false)));
    let saved = app.json("POST", "/api/recipes", json!({"source": draft["source"], "draft": draft["id"]})).await.json();
    let slug = saved["slug"].as_str().unwrap();
    let recipe = app.get(&format!("/api/recipes/{slug}")).await.json();
    assert_eq!((recipe["originals"].as_i64(), recipe["photo_version"].is_null()), (Some(2), true)); // a recipe card is no dish photo
    let orig = app.get(&format!("/api/recipes/{slug}/original/1")).await;
    assert_eq!((orig.status.as_u16(), image_size(&orig.body)), (200, (2000, 1333)));
}

#[tokio::test(flavor = "multi_thread")]
async fn photo_errors() {
    let (app, _, _) = setup().await;
    let r = app.upload("/api/capture/photo", &[("files", "x.jpg", b"kein bild".to_vec())]).await;
    assert_eq!(
        (r.status.as_u16(), r.json()["detail"].as_str()),
        (422, Some("x.jpg: Die Datei ist kein lesbares Bild."))
    );
    let many: Vec<_> = (0..5).map(|_| ("files", "x.jpg", jpeg(10, 10))).collect();
    assert_eq!(app.upload("/api/capture/photo", &many).await.status, 422);
}

#[tokio::test(flavor = "multi_thread")]
async fn discard_draft() {
    let (app, _, _) = setup().await;
    let job =
        run(&app, "/api/capture/text", Some(json!({"text": "Linsensuppe mit Zwiebeln und Brühe kochen."})), &[]).await;
    let draft = job["draft"].as_str().unwrap();
    assert_eq!(app.send("DELETE", &format!("/api/drafts/{draft}")).await.status, 200);
    assert_eq!(app.get(&format!("/api/drafts/{draft}")).await.status, 404);
    assert_eq!(app.get("/api/drafts/..%2F..%2Fetc").await.status, 404);
}

// ------------------------------------------------------------------ AI client

async fn ha_client(answers: Vec<(u16, Value)>, delays: Vec<f64>) -> (HomeAssistant, FakeHa) {
    let fake = FakeHa::start(&[], answers).await;
    let mut ha = HomeAssistant::new(&fake.url, Some("t".into()));
    ha.retry_delays = delays;
    (ha, fake)
}

#[tokio::test]
async fn ai_retries_when_overloaded() {
    let overloaded = json!(r#"{"code": 503, "status": "UNAVAILABLE", "message": "high demand"}"#);
    let (ha, fake) = ha_client(vec![(500, overloaded), (200, json!({"ok": 1}))], vec![0.0]).await;
    let waits = Arc::new(Mutex::new(vec![]));
    let w = waits.clone();
    let data = ha.generate_data("t", "i", None, None, &[], move |n, r, d| w.lock().unwrap().push((n, r, d))).await;
    assert_eq!(data, Ok(json!({"ok": 1})));
    assert_eq!(fake.calls().len(), 2);
    assert!(waits.lock().unwrap().is_empty()); // delay 0 -> no wait message
}

#[tokio::test]
async fn ai_tries_second_entity_before_waiting() {
    let (ha, fake) = ha_client(vec![(500, json!("503 UNAVAILABLE")), (200, json!({"ok": 2}))], vec![0.0]).await;
    let targets = [Some("ai_task.a".to_string()), Some("ai_task.b".to_string())];
    assert_eq!(ha.generate_data("t", "i", None, None, &targets, |_, _, _| {}).await, Ok(json!({"ok": 2})));
    let ids: Vec<_> = fake.calls().iter().map(|c| c["entity_id"].clone()).collect();
    assert_eq!(ids, ["ai_task.a", "ai_task.b"]);
}

#[tokio::test]
async fn ai_gives_up_with_german_message() {
    let unavailable = (500, json!("503 UNAVAILABLE"));
    let (ha, _) = ha_client(vec![unavailable.clone(), unavailable.clone(), unavailable], vec![0.0, 0.0]).await;
    let err = ha.generate_data("t", "i", None, None, &[], |_, _, _| {}).await.unwrap_err();
    assert!(err.0.contains("überlastet"), "{err:?}");
    let (ha, fake) = ha_client(vec![(400, json!("Entity not found"))], vec![0.0, 0.0]).await;
    let err = ha.generate_data("t", "i", None, None, &[], |_, _, _| {}).await.unwrap_err();
    assert!(err.0.contains("Entity not found"), "{err:?}");
    assert_eq!(fake.calls().len(), 1);
}

#[tokio::test]
async fn ai_reports_waiting() {
    let (ha, _) = ha_client(vec![(500, json!("high demand")), (200, json!({"ok": 1}))], vec![0.01]).await;
    let waits = Arc::new(Mutex::new(vec![]));
    let w = waits.clone();
    ha.generate_data("t", "i", None, None, &[], move |n, r, d| w.lock().unwrap().push((n, r, d))).await.unwrap();
    assert_eq!(*waits.lock().unwrap(), [(2, 2, 0.01)]);
}

#[tokio::test]
async fn ai_needs_supervisor() {
    let err = HomeAssistant::new("http://h/api", None).generate_data("t", "i", None, None, &[], |_, _, _| {}).await;
    assert!(err.unwrap_err().0.contains("Add-on"));
}

#[tokio::test]
async fn links_into_the_home_network_are_refused() {
    let (app, _, web) = setup().await;
    for url in ["http://192.168.1.1/", "http://127.0.0.1:8123/x", "[::ffff:10.0.0.1]"] {
        let res = app.json("POST", "/api/capture/link", json!({"url": url})).await;
        assert_eq!(res.status, 422, "{url}: {}", res.text());
    }
    let job = run(&app, "/api/capture/link", Some(json!({"url": format!("{web}/intern")})), &[]).await;
    assert_eq!(job["state"], "error", "{job}");
}

#[tokio::test]
async fn huge_web_photo_is_left_out() {
    let (app, _, web) = setup().await;
    let job = run(&app, "/api/capture/link", Some(json!({"url": format!("{web}/riesig")})), &[]).await;
    assert_eq!(job["state"], "done", "{job}");
}
