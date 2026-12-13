mod common;

use common::*;
use serde_json::{Value, json};

const SRC: &str = "---\ntitle: Grießbrei\nstatus: gesammelt\nservings: 2\ntags: [süß]\nactive time: 10 min\ntotal time: 15 min\n---\n\nKoche @Milch{500%ml} mit @Grieß{60%g}.\n";

async fn create(app: &App, source: &str) -> String {
    let r = app.json("POST", "/api/recipes", json!({"source": source})).await;
    assert_eq!(r.status, 201, "{}", r.text());
    r.json()["slug"].as_str().unwrap().to_string()
}

fn files_in(dir: &std::path::Path, suffix: &str) -> usize {
    std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(suffix)).count()
}

#[tokio::test]
async fn create_list_get() {
    let app = app();
    let slug = create(&app, SRC).await;
    assert_eq!(slug, "griessbrei");
    let listing = app.get("/api/recipes").await.json();
    assert_eq!(listing["statuses"], json!(["gesammelt", "ausprobiert", "bewährt", "standard"]));
    let groups: Vec<_> = listing["tag_groups"].as_array().unwrap().iter().map(|g| g["name"].clone()).collect();
    assert_eq!(groups, ["Art", "Hauptzutat", "Küche", "Zubereitung"]);
    let card = &listing["recipes"][0];
    assert_eq!(
        (card["title"].as_str(), card["active_minutes"].as_i64(), card["total_minutes"].as_i64()),
        (Some("Grießbrei"), Some(10), Some(15))
    );
    assert_eq!(card["ingredients"], json!(["Grieß", "Milch"]));
    let r = app.get(&format!("/api/recipes/{slug}?servings=4")).await.json();
    assert_eq!(r["scaling"]["factor"], 2.0);
    let q: Vec<_> = r["ingredients"].as_array().unwrap().iter().map(|i| i["quantity"].clone()).collect();
    assert_eq!(q, ["1 l", "120 g"]);
    assert_eq!(r["times"]["active_label"], "10 Min.");
}

#[tokio::test]
async fn duplicate_titles_get_unique_slugs() {
    let app = app();
    assert_eq!((create(&app, SRC).await, create(&app, SRC).await), ("griessbrei".into(), "griessbrei-2".into()));
}

#[tokio::test]
async fn structured_save_and_edit_roundtrip() {
    let app = app();
    let slug = create(&app, SRC).await;
    let mut edit = app.get(&format!("/api/recipes/{slug}/edit")).await.json();
    edit["metadata"]["tags"] = json!("süß, schnell");
    edit["blocks"].as_array_mut().unwrap().push(json!({"type": "note", "text": "Mit Zimt."}));
    let r = app
        .json("PUT", &format!("/api/recipes/{slug}"), json!({"metadata": edit["metadata"], "blocks": edit["blocks"]}))
        .await;
    assert_eq!(r.status, 200);
    let again = app.get(&format!("/api/recipes/{slug}/edit")).await.json();
    assert_eq!(again["metadata"]["tags"], json!(["süß", "schnell"]));
    assert_eq!(again["blocks"].as_array().unwrap().last().unwrap(), &json!({"type": "note", "text": "Mit Zimt."}));
}

#[tokio::test]
async fn validation_errors_are_german() {
    let app = app();
    let r = app.json("POST", "/api/recipes", json!({"source": "Nur Text ohne Titel"})).await;
    assert!(r.status == 422 && r.json()["detail"].as_str().unwrap().contains("Titel"));
    let r = app.json("POST", "/api/recipes", json!({"source": "---\ntitle: X\nstatus: lecker\n---\n"})).await;
    assert!(r.status == 422 && r.json()["detail"].as_str().unwrap().contains("Status"));
    let r = app
        .json("POST", "/api/recipes", json!({"metadata": {"title": "X"}, "blocks": [{"type": "bild", "text": ""}]}))
        .await;
    assert_eq!((r.status.as_u16(), r.json()["detail"].as_str()), (422, Some("Unbekannter Blocktyp 'bild'.")));
    let r = app.json("POST", "/api/recipes", json!({"source": 5})).await;
    assert_eq!(r.status, 422);
}

#[tokio::test]
async fn new_recipe_defaults_to_status_gesammelt() {
    let app = app();
    let r = app
        .json("POST", "/api/recipes", json!({"metadata": {"title": "Neu"}, "blocks": [{"type": "step", "text": "A"}]}))
        .await;
    let slug = r.json()["slug"].as_str().unwrap().to_string();
    assert_eq!(app.get(&format!("/api/recipes/{slug}")).await.json()["status"], "gesammelt");
}

#[tokio::test]
async fn path_traversal_rejected() {
    let app = app();
    assert_eq!(app.get("/api/recipes/..%2F..%2Fetc").await.status, 404);
    assert_eq!(app.get("/api/recipes/UPPER").await.status, 404);
}

#[tokio::test]
async fn delete_moves_to_trash() {
    let app = app();
    let slug = create(&app, SRC).await;
    assert_eq!(app.send("DELETE", &format!("/api/recipes/{slug}")).await.status, 200);
    assert_eq!(app.get(&format!("/api/recipes/{slug}")).await.status, 404);
    assert_eq!(files_in(&app.data().join("trash"), "griessbrei.cook"), 1);
}

#[tokio::test]
async fn photo_upload_resizes_and_serves() {
    let app = app();
    let slug = create(&app, SRC).await;
    let r = app.upload(&format!("/api/recipes/{slug}/photo"), &[("file", "x.png", png(3000, 2000))]).await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(r.json()["photo_version"].as_i64().unwrap() > 0);
    let full = app.get(&format!("/api/recipes/{slug}/photo")).await;
    assert_eq!(full.headers["content-type"], "image/jpeg");
    assert_eq!(image_size(&full.body), (1600, 1067));
    let thumb = app.get(&format!("/api/recipes/{slug}/photo?size=thumb")).await;
    assert_eq!(image_size(&thumb.body), (600, 400));
    assert!(app.get("/api/recipes").await.json()["recipes"][0]["photo_version"].as_i64().unwrap() > 0);
}

#[tokio::test]
async fn photo_rejects_non_images() {
    let app = app();
    let slug = create(&app, SRC).await;
    let r = app.upload(&format!("/api/recipes/{slug}/photo"), &[("file", "x.jpg", b"nope".to_vec())]).await;
    assert_eq!((r.status.as_u16(), r.json()["detail"].as_str()), (422, Some("Die Datei ist kein lesbares Bild.")));
    let r = app.upload("/api/recipes/gibt-es-nicht/photo", &[("file", "x.png", png(10, 10))]).await;
    assert_eq!(r.status, 404);
}

#[tokio::test]
async fn samples_are_valid_and_idempotent() {
    let app = app();
    let created = app.send("POST", "/api/samples").await.json()["created"].clone();
    assert_eq!(created.as_array().unwrap().len(), 4);
    assert_eq!(app.send("POST", "/api/samples").await.json()["created"], json!([]));
    for slug in created.as_array().unwrap() {
        let r = app.get(&format!("/api/recipes/{}", slug.as_str().unwrap())).await;
        assert_eq!(r.status, 200, "{slug}");
        assert!(!r.json()["ingredients"].as_array().unwrap().is_empty(), "{slug}");
    }
    let cake = app.get("/api/recipes/ruehrkuchen?form=rund%2020").await.json();
    assert_eq!(cake["scaling"]["base_form"]["d"], 26.0);
    let us = app.get("/api/recipes/american-pancakes?units=metric").await.json();
    assert!(us["ingredients"].as_array().unwrap().iter().any(|i| i["unit"] == "ml"));
    assert_eq!(us["has_imperial"], true);
    assert_eq!(cake["has_imperial"], false);
}

#[tokio::test]
async fn editor_helpers() {
    let app = app();
    let items =
        app.json("POST", "/api/cooklang/preview", json!({"text": "Mit @Salz{1%Prise}"})).await.json()["items"].clone();
    assert_eq!((items[1]["name"].as_str(), items[1]["start"].as_i64()), (Some("Salz"), Some(4)));
    assert!(items[1].get("quantity").is_none());
    let tok = app
        .json("POST", "/api/cooklang/ingredient", json!({"name": "Mehl", "amount": "200", "unit": "g"}))
        .await
        .json();
    assert_eq!(tok["token"], "@Mehl{200%g}");
    let split = app.json("POST", "/api/cooklang/split", json!({"text": SRC})).await.json();
    let src = app.json("POST", "/api/cooklang/compose", split).await.json()["source"].as_str().unwrap().to_string();
    assert!(src.contains("@Milch{500%ml}") && src.starts_with("---\ntitle: Grießbrei"));
}

#[tokio::test]
async fn broken_file_is_listed_and_editable_raw() {
    let app = app();
    app.get("/api/recipes").await;
    std::fs::write(app.data().join("recipes").join("kaputt.cook"), "---\ntitle: [x\n---\n").unwrap();
    let card = app.get("/api/recipes").await.json()["recipes"][0].clone();
    assert!(card["error"].as_str().is_some_and(|e| !e.is_empty()));
    let edit = app.get("/api/recipes/kaputt/edit").await.json();
    assert!(edit["metadata"].is_null() && edit["source"].as_str().unwrap().contains("title"));
    let fixed = "---\ntitle: Repariert\n---\n\nText\n";
    assert_eq!(app.json("PUT", "/api/recipes/kaputt", json!({"source": fixed})).await.status, 200);
}

// ------------------------------------------------------------------ import

const CHEF: &str = "---\ntitle: \"Erdäpfelgulasch\"\nservings: 4\nprep time: \"35 min\"\ncook time: \"20 min\"\nauthor: \"jemand\"\ntags: [\"Chefkoch\"]\n---\n\n@Zwiebeln{3} in @Schmalz{4%EL} rösten. ~{20%minutes} kochen.\n";

async fn import(app: &App, uri: &str, files: &[(&str, Vec<u8>)]) -> serde_json::Map<String, Value> {
    let files: Vec<_> = files.iter().map(|(n, d)| ("files", *n, d.clone())).collect();
    let r = app.upload(uri, &files).await;
    assert_eq!(r.status, 200, "{}", r.text());
    r.json()["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x["file"].as_str().unwrap().to_string(), x.clone()))
        .collect()
}

#[tokio::test]
async fn import_cook_files_with_canonical_times() {
    let app = app();
    let res = import(&app, "/api/import", &[("Erdäpfelgulasch.cook", CHEF.into())]).await;
    assert_eq!(
        res["Erdäpfelgulasch.cook"],
        json!({"file": "Erdäpfelgulasch.cook", "status": "importiert", "slug": "erdaepfelgulasch"})
    );
    let card = app.get("/api/recipes").await.json()["recipes"][0].clone();
    assert_eq!(
        (card["active_minutes"].as_i64(), card["total_minutes"].as_i64(), card["status"].as_str()),
        (Some(35), Some(55), Some("gesammelt"))
    );
    let r = app.get("/api/recipes/erdaepfelgulasch").await.json();
    assert_eq!((r["times"]["cook_label"].as_str(), r["author"].as_str()), (Some("20 Min."), Some("jemand")));
}

#[tokio::test]
async fn reimport_is_idempotent_and_never_overwrites_silently() {
    let app = app();
    import(&app, "/api/import", &[("a.cook", CHEF.into())]).await;
    assert_eq!(import(&app, "/api/import", &[("a.cook", CHEF.into())]).await["a.cook"]["status"], "unverändert");
    let changed = CHEF.replace("4%EL", "5%EL");
    let res = import(&app, "/api/import", &[("a.cook", changed.clone().into())]).await;
    assert_eq!(res["a.cook"]["status"], "übersprungen");
    assert!(app.get("/api/recipes/erdaepfelgulasch/edit").await.json()["source"].as_str().unwrap().contains("4%EL"));
    let res = import(&app, "/api/import?overwrite=true", &[("a.cook", changed.into())]).await;
    assert_eq!(res["a.cook"]["status"], "überschrieben");
    assert!(app.get("/api/recipes/erdaepfelgulasch/edit").await.json()["source"].as_str().unwrap().contains("5%EL"));
    assert_eq!(files_in(&app.data().join("trash"), "-erdaepfelgulasch.cook"), 1); // old version kept
}

#[tokio::test]
async fn import_title_from_filename_crlf_and_cp1252() {
    let app = app();
    let no_meta = encoding_free_cp1252("Gib @Salz{} dazu.\r\n");
    let meta_no_title =
        [b"\xef\xbb\xbf".as_slice(), "---\r\nservings: 2\r\n---\r\n\r\nRühren.\r\n".as_bytes()].concat();
    let res = import(&app, "/api/import", &[("Omas Brühe.cook", no_meta), ("Ohne Titel.cook", meta_no_title)]).await;
    assert_eq!(res["Omas Brühe.cook"]["slug"], "omas-bruehe");
    assert_eq!(res["Ohne Titel.cook"]["slug"], "ohne-titel");
    let src = app.get("/api/recipes/ohne-titel/edit").await.json()["source"].as_str().unwrap().to_string();
    assert!(src.starts_with("---\ntitle: Ohne Titel\nservings: 2\n---"), "{src}");
    assert_eq!(app.get("/api/recipes/omas-bruehe").await.json()["title"], "Omas Brühe");
    // a cp1252 file with umlauts
    let res = import(&app, "/api/import", &[("alt.cook", b"---\ntitle: M\xfcsli\n---\n\nR\xfchren.\n".to_vec())]).await;
    assert_eq!(res["alt.cook"]["slug"], "muesli");
}

/// ASCII text is the same in cp1252.
fn encoding_free_cp1252(s: &str) -> Vec<u8> {
    assert!(s.is_ascii());
    s.as_bytes().to_vec()
}

#[tokio::test]
async fn import_pairs_photos_by_file_name() {
    let app = app();
    let res = import(
        &app,
        "/api/import",
        &[
            ("Erdäpfelgulasch.jpg", png(40, 30)), // image before recipe in the upload
            ("Erdäpfelgulasch.cook", CHEF.into()),
            ("Fremd.png", png(40, 30)),
        ],
    )
    .await;
    assert_eq!(res["Erdäpfelgulasch.jpg"]["status"], "foto");
    assert_eq!(res["Fremd.png"]["status"], "fehler");
    assert!(app.get("/api/recipes/erdaepfelgulasch").await.json()["photo_version"].as_i64().is_some());
}

#[tokio::test]
async fn import_reports_broken_files_and_continues() {
    let app = app();
    let res = import(
        &app,
        "/api/import",
        &[
            ("kaputt.cook", b"---\ntitle: [x\n---\n".to_vec()),
            ("gut.cook", CHEF.into()),
            ("tabelle.xlsx", b"PK".to_vec()),
        ],
    )
    .await;
    assert!(
        res["kaputt.cook"]["status"] == "fehler" && res["kaputt.cook"]["message"].as_str().unwrap().contains("YAML")
    );
    assert_eq!(res["gut.cook"]["status"], "importiert");
    assert_eq!(res["tabelle.xlsx"]["status"], "fehler");
}

#[tokio::test]
async fn legacy_time_keys_still_work() {
    let app = app();
    create(&app, "---\ntitle: Alt\nactive time: 10 min\ntotal time: 1 h\n---\n\nA\n").await;
    let card = app.get("/api/recipes").await.json()["recipes"][0].clone();
    assert_eq!((card["active_minutes"].as_i64(), card["total_minutes"].as_i64()), (Some(10), Some(60)));
}

#[tokio::test]
async fn tags_endpoint_lists_groups_and_used_tags() {
    let app = app();
    create(&app, SRC).await;
    let body = app.get("/api/tags").await.json();
    assert_eq!(body["tags"], json!(["süß"]));
    assert_eq!(body["tag_groups"][1]["name"], "Hauptzutat");
}

#[tokio::test]
async fn tag_groups_from_settings_file() {
    let app = app();
    let defaults = app.get("/api/recipes").await.json()["tag_groups"].clone();
    let settings = app.data().join("settings.json");
    std::fs::write(&settings, r#"{"tag_groups": [{"name": "Saison", "tags": ["Sommer"]}]}"#).unwrap();
    assert_eq!(app.get("/api/recipes").await.json()["tag_groups"], json!([{"name": "Saison", "tags": ["Sommer"]}]));
    std::fs::write(&settings, r#"{"tag_groups": "kaputt"}"#).unwrap();
    assert_eq!(app.get("/api/recipes").await.json()["tag_groups"], defaults);
    std::fs::write(&settings, "kein json").unwrap();
    assert_eq!(app.get("/api/recipes").await.json()["tag_groups"], defaults);
}

#[tokio::test]
async fn pins_are_shared_ordered_and_clearable() {
    let app = app();
    let a = create(&app, SRC).await;
    let b = create(&app, &SRC.replace("Grießbrei", "Milchreis")).await;
    assert_eq!(app.get("/api/recipes").await.json()["pinned"], json!([]));
    app.send("PUT", &format!("/api/pins/{b}")).await;
    app.send("PUT", &format!("/api/pins/{a}")).await;
    assert_eq!(app.send("PUT", &format!("/api/pins/{b}")).await.json()["pinned"], json!([b, a])); // no duplicates, order kept
    assert_eq!(app.get("/api/recipes").await.json()["pinned"], json!([b, a]));
    assert_eq!(app.send("PUT", "/api/pins/gibt-es-nicht").await.status, 404);
    assert_eq!(app.send("PUT", "/api/pins/..%2Fx").await.status, 404);
    assert_eq!(app.send("DELETE", &format!("/api/pins/{b}")).await.json()["pinned"], json!([a]));
    app.send("DELETE", &format!("/api/recipes/{a}")).await; // deleted recipes drop out of the list
    assert_eq!(app.get("/api/pins").await.json()["pinned"], json!([]));
    app.send("PUT", &format!("/api/pins/{b}")).await;
    assert_eq!(app.send("DELETE", "/api/pins").await.json()["pinned"], json!([]));
    assert_eq!(app.get("/api/pins").await.json()["pinned"], json!([]));
}

#[tokio::test]
async fn broken_pins_file_is_ignored() {
    let app = app();
    let pins = app.data().join("pins.json");
    std::fs::write(&pins, "{kaputt").unwrap();
    assert_eq!(app.get("/api/pins").await.json()["pinned"], json!([]));
    std::fs::write(&pins, r#"{"pinned": ["../x", 3]}"#).unwrap();
    assert_eq!(app.get("/api/pins").await.json()["pinned"], json!([]));
}

/// Samples from 0.2.0 were saved with "suppe", "kuchen" … – show and save them as "Suppe".
#[tokio::test]
async fn tags_get_the_vocabulary_spelling() {
    let app = app();
    let src = SRC.replace("tags: [süß]", "tags: [suppe, KUCHEN & dessert, Suppe, eigener Tag, kuchen, usa]");
    let slug = create(&app, &src).await;
    let expected = json!(["Suppe", "Kuchen & Dessert", "eigener Tag", "Amerikanisch"]);
    assert_eq!(app.get("/api/recipes").await.json()["recipes"][0]["tags"], expected);
    assert_eq!(app.get(&format!("/api/recipes/{slug}")).await.json()["tags"], expected);
    let edit = app.get(&format!("/api/recipes/{slug}/edit")).await.json();
    assert_eq!(edit["metadata"]["tags"], expected);
    let mut meta = edit["metadata"].clone();
    meta["tags"] = json!(["fisch"]);
    app.json("PUT", &format!("/api/recipes/{slug}"), json!({"metadata": meta, "blocks": edit["blocks"]})).await;
    let source = app.get(&format!("/api/recipes/{slug}/edit")).await.json()["source"].as_str().unwrap().to_string();
    assert!(source.contains("tags:\n- Fisch\n"), "{source}");
}
