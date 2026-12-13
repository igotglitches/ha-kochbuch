//! Tag groups (facets) for filtering and the editor's tag picker.
//!
//! Defaults are the built-in vocabulary. They can be overridden in /data/settings.json under
//! "tag_groups" (UI for that: later). Tags not listed in any group are shown under "Weitere".

use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::py;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagGroup {
    pub name: String,
    pub tags: Vec<String>,
}

const DEFAULT_TAG_GROUPS: [(&str, &[&str]); 4] = [
    (
        "Art",
        &[
            "Frühstück",
            "Suppe",
            "Eintopf",
            "Auflauf",
            "Nudeln",
            "Reis",
            "Kuchen & Dessert",
            "Brot & Teig",
            "Beilage",
            "Grundrezept",
        ],
    ),
    ("Hauptzutat", &["Geflügel", "Schwein", "Rind", "Hackfleisch", "Fisch", "vegetarisch"]),
    ("Küche", &["Amerikanisch", "Italienisch"]),
    ("Zubereitung", &["Ofen", "One Pot"]),
];

pub fn default_tag_groups() -> Vec<TagGroup> {
    DEFAULT_TAG_GROUPS
        .iter()
        .map(|(name, tags)| TagGroup { name: name.to_string(), tags: tags.iter().map(|t| t.to_string()).collect() })
        .collect()
}

pub fn load_tag_groups(data_dir: &Path) -> Vec<TagGroup> {
    let groups = std::fs::read_to_string(data_dir.join("settings.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|v| v.get("tag_groups").cloned());
    let Some(Value::Array(groups)) = groups else { return default_tag_groups() };
    let mut out = Vec::new();
    for g in &groups {
        match (g.get("name"), g.get("tags")) {
            (Some(Value::String(name)), Some(Value::Array(tags))) => {
                out.push(TagGroup { name: name.clone(), tags: tags.iter().map(py::py_str).collect() });
            }
            _ => return default_tag_groups(),
        }
    }
    out
}

/// Tags of the sample recipes shipped with 0.2.0–0.2.3 (still in older /data folders)
const LEGACY_ALIASES: [(&str, &str); 3] = [("kuchen", "Kuchen & Dessert"), ("usa", "Amerikanisch"), ("backen", "Ofen")];

/// Spell tags like the configured vocabulary ("suppe" -> "Suppe"), drop duplicates.
///
/// Recipes saved by older versions (or imported) may use other casing; unknown tags stay as they are.
pub fn canonical_tags(tags: Option<&Value>, groups: &[TagGroup]) -> Vec<String> {
    let raw: Vec<String> = match tags {
        Some(Value::String(s)) => s.split(',').map(|t| t.trim().to_string()).collect(),
        Some(Value::Array(items)) => items.iter().map(py::py_str).collect(),
        _ => vec![],
    };
    let lookup = |t: &str| {
        let key = py::casefold(t);
        groups
            .iter()
            .flat_map(|g| &g.tags)
            .rev() // later groups win, like a dict built in order
            .find(|known| py::casefold(known) == key)
            .cloned()
            .or_else(|| LEGACY_ALIASES.iter().find(|(alias, _)| *alias == key).map(|(_, t)| t.to_string()))
            .unwrap_or_else(|| t.to_string())
    };
    let mut out: Vec<String> = Vec::new();
    for t in raw {
        let t = lookup(t.trim());
        if !t.is_empty() && !out.iter().any(|o| py::casefold(o) == py::casefold(&t)) {
            out.push(t);
        }
    }
    out
}
