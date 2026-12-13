//! Pinned recipes: a short, ordered list of slugs in /data/pins.json.
//!
//! Stored on the server so phone and PC share the same list.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::json_file;

pub struct Pins {
    path: PathBuf,
}

impl Pins {
    pub fn new(data_dir: &Path) -> Self {
        Pins { path: data_dir.join("pins.json") }
    }

    pub fn load(&self) -> Vec<String> {
        let Some(Value::Array(raw)) = json_file::read(&self.path).and_then(|v| v.get("pinned").cloned()) else {
            return vec![];
        };
        let mut out: Vec<String> = Vec::new();
        for s in raw.into_iter().filter_map(|v| v.as_str().map(String::from)) {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }

    fn save(&self, slugs: Vec<String>) -> io::Result<Vec<String>> {
        json_file::write(&self.path, &json!({"pinned": slugs}))?;
        Ok(slugs)
    }

    pub fn add(&self, slug: &str) -> io::Result<Vec<String>> {
        let mut pins = self.load();
        if pins.iter().any(|p| p == slug) {
            return Ok(pins);
        }
        pins.push(slug.into());
        self.save(pins)
    }

    pub fn remove(&self, slug: &str) -> io::Result<Vec<String>> {
        let pins = self.load();
        if !pins.iter().any(|p| p == slug) {
            return Ok(pins);
        }
        self.save(pins.into_iter().filter(|p| p != slug).collect())
    }

    pub fn clear(&self) -> io::Result<Vec<String>> {
        self.save(vec![])
    }
}
