mod common;

use common::*;
use serde_json::json;

const SUPPE: &str = "---\ntitle: Zwiebelsuppe\nservings: 4\n---\n\nSchneide @Zwiebeln{4} und brate sie in @Butter{30%g} an.\nGieße @Brühe{1%l} an, würze mit @Salz{} und @Pfeffer{etwas}.\n";
const KUCHEN: &str = "---\ntitle: Zwiebelkuchen\nservings: 2\n---\n\nVerknete @Mehl{250%g}, @Butter{2%EL} und @Butter{100%g}.\nBelege mit @Zwiebel{1} und @?Speck{100%g}.\nWürze mit @Salz{1%Prise}.\n";

#[tokio::test]
async fn preview_combines_and_scales() {
    let app = app();
    for src in [SUPPE, KUCHEN] {
        assert_eq!(app.json("POST", "/api/recipes", json!({"source": src})).await.status, 201);
    }
    let res = app
        .json(
            "POST",
            "/api/shopping/preview",
            json!({"recipes": [
            {"slug": "zwiebelsuppe", "servings": 2}, {"slug": "zwiebelkuchen"}, {"slug": "gibt-es-nicht"}]}),
        )
        .await;
    assert_eq!(res.status, 200);
    let data = res.json();
    let titles: Vec<_> = data["recipes"].as_array().unwrap().iter().map(|r| r["title"].clone()).collect();
    assert_eq!(titles, ["Zwiebelsuppe", "Zwiebelkuchen"]);
    assert_eq!(
        (data["recipes"][0]["servings"].as_f64(), data["recipes"][0]["base_servings"].as_f64()),
        (Some(2.0), Some(4.0))
    );
    assert_eq!(data["recipes"][0]["servings_label"], "2");
    let texts: Vec<_> =
        data["items"].as_array().unwrap().iter().map(|i| i["text"].as_str().unwrap().to_string()).collect();
    assert!(texts.contains(&"3 Zwiebeln".to_string()), "{texts:?}"); // 2 (half the soup) + 1
    assert!(texts.contains(&"115 g + 2 EL Butter".to_string()));
    assert!(texts.contains(&"500 ml Brühe".to_string()));

    let bad =
        app.json("POST", "/api/shopping/preview", json!({"recipes": [{"slug": "zwiebelsuppe", "servings": 0}]})).await;
    assert_eq!(bad.status, 422);
}
