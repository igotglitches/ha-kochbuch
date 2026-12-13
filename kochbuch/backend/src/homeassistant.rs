//! Thin client for the Home Assistant Core API via the Supervisor proxy.

use std::time::Duration;

use serde_json::{Map, Value, json};

/// The AI task failed; the message is shown to the user (German).
#[derive(Debug, Clone, PartialEq)]
pub struct AIError(pub String);

// Gemini & co. answer "503 high demand" now and then; that is worth a retry.
const TRANSIENT: [&str; 7] =
    ["503", "UNAVAILABLE", "high demand", "overloaded", "429", "RESOURCE_EXHAUSTED", "timeout"];
// about 3 minutes in total: Gemini's "high demand" spells often last longer than a few seconds
pub const AI_RETRY_DELAYS: [f64; 6] = [5.0, 10.0, 20.0, 30.0, 45.0, 60.0];

#[derive(Debug, Clone, PartialEq)]
pub struct HAStatus {
    pub connected: bool,
    pub detail: String,
    pub ai_task_entities: Vec<String>,
}

#[derive(Clone)]
pub struct HomeAssistant {
    base_url: String,
    token: Option<String>,
    client: reqwest::Client,
    pub retry_delays: Vec<f64>,
}

fn transient(text: &str) -> bool {
    let text = text.to_lowercase();
    TRANSIENT.iter().any(|t| text.contains(&t.to_lowercase()))
}

impl HomeAssistant {
    pub fn new(base_url: &str, token: Option<String>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .no_proxy() // the Supervisor is always reached directly
            .build()
            .expect("HTTP client");
        HomeAssistant {
            base_url: base_url.trim_end_matches('/').into(),
            token: token.filter(|t| !t.is_empty()),
            client,
            retry_delays: AI_RETRY_DELAYS.to_vec(),
        }
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let req = self.client.request(method, format!("{}{path}", self.base_url));
        match &self.token {
            Some(t) => req.bearer_auth(t),
            None => req,
        }
    }

    pub async fn status(&self) -> HAStatus {
        if self.token.is_none() {
            return HAStatus {
                connected: false,
                detail: "Kein SUPERVISOR_TOKEN (läuft nicht als Add-on)".into(),
                ai_task_entities: vec![],
            };
        }
        let states = async {
            let resp = self.request(reqwest::Method::GET, "/states").send().await?.error_for_status()?;
            resp.json::<Vec<Value>>().await
        };
        match states.await {
            Ok(states) => {
                let mut ai: Vec<String> = states
                    .iter()
                    .filter_map(|s| s.get("entity_id")?.as_str())
                    .filter(|e| e.starts_with("ai_task."))
                    .map(String::from)
                    .collect();
                ai.sort();
                HAStatus { connected: true, detail: "Verbunden".into(), ai_task_entities: ai }
            }
            Err(e) => HAStatus {
                connected: false,
                detail: format!("Home Assistant nicht erreichbar: {e}"),
                ai_task_entities: vec![],
            },
        }
    }

    /// Run ai_task.generate_data and return its `data` (an object when a structure is given).
    ///
    /// `entity_ids`: tried in order in every round (None = Home Assistant's preferred entity), so
    /// a second AI task with another model can step in when the first one is overloaded.
    /// Transient errors ("503 high demand") are retried after `retry_delays`; `on_wait(round,
    /// rounds, delay)` is called before each pause so the UI can show what is happening.
    pub async fn generate_data(
        &self,
        task_name: &str,
        instructions: &str,
        structure: Option<&Value>,
        attachments: Option<&[Value]>,
        entity_ids: &[Option<String>],
        on_wait: impl Fn(usize, usize, f64),
    ) -> Result<Value, AIError> {
        if self.token.is_none() {
            return Err(AIError(
                "Die KI ist nur verfügbar, wenn das Kochbuch als Add-on in Home Assistant läuft.".into(),
            ));
        }
        let none = [None];
        let targets = if entity_ids.is_empty() { &none[..] } else { entity_ids };
        let mut base = Map::new();
        base.insert("task_name".into(), task_name.into());
        base.insert("instructions".into(), instructions.into());
        if let Some(s) = structure {
            base.insert("structure".into(), s.clone());
        }
        if let Some(a) = attachments.filter(|a| !a.is_empty()) {
            base.insert("attachments".into(), a.into());
        }
        let rounds = self.retry_delays.len() + 1;
        let delays = std::iter::once(0.0).chain(self.retry_delays.iter().copied());
        for (n, delay) in delays.enumerate() {
            if delay > 0.0 {
                on_wait(n + 1, rounds, delay);
                tokio::time::sleep(Duration::from_secs_f64(delay)).await;
            }
            for eid in targets {
                let mut payload = base.clone();
                if let Some(eid) = eid {
                    payload.insert("entity_id".into(), eid.as_str().into());
                }
                let sent = self
                    .request(reqwest::Method::POST, "/services/ai_task/generate_data?return_response=")
                    .json(&payload)
                    .timeout(Duration::from_secs(180))
                    .send()
                    .await;
                let resp = match sent {
                    Ok(r) => r,
                    Err(e) if e.is_timeout() => continue,
                    Err(e) => return Err(AIError(format!("Home Assistant nicht erreichbar: {e}"))),
                };
                if resp.status().is_success() {
                    let body: Value = resp.json().await.unwrap_or(Value::Null);
                    return match body.get("service_response").and_then(|r| r.get("data")) {
                        Some(data) if !data.is_null() => Ok(data.clone()),
                        _ => Err(AIError("Die KI hat keine Antwort geliefert.".into())),
                    };
                }
                let text = resp.text().await.unwrap_or_default();
                let last = crate::py::truncate_chars(&text, 500);
                if !transient(last) {
                    let detail = if last.is_empty() { "unbekannter Fehler" } else { last };
                    return Err(AIError(format!("Die KI-Anfrage ist fehlgeschlagen: {detail}")));
                }
            }
        }
        Err(AIError(
            "Die KI ist gerade überlastet und hat auch nach mehreren Versuchen nicht geantwortet. \
             Bitte später noch einmal versuchen."
                .into(),
        ))
    }
}

impl HAStatus {
    pub fn to_json(&self) -> Value {
        json!({"connected": self.connected, "detail": self.detail, "ai_task_entities": self.ai_task_entities})
    }
}
