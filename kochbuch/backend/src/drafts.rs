//! Drafts from capturing: kept until the user saves (or discards) them.
//!
//! Layout:
//!
//! ```text
//! drafts/<id>/draft.json      {"source": cooklang text, "origin": "link"|"text"|"photo", "hints": [...], "created": ts}
//! drafts/<id>/original-N.jpg  photos the recipe was read from (kept with the recipe)
//! drafts/<id>/photo.jpg       dish photo found on the web page
//! ```

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::py;

pub const MAX_AGE_DAYS: u64 = 14;
static ID_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-f0-9]{16}$").unwrap());
static IMAGE_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:original-[0-9]+\.jpg|photo\.jpg)$").unwrap());

#[derive(Debug)]
pub struct DraftNotFound;

pub struct Drafts {
    root: PathBuf,
}

fn original_number(path: &Path) -> Option<u64> {
    let name = path.file_name()?.to_str()?;
    name.strip_prefix("original-")?.strip_suffix(".jpg")?.parse().ok()
}

impl Drafts {
    pub fn new(data_dir: &Path) -> Self {
        Drafts { root: data_dir.join("drafts") }
    }

    fn dir(&self, draft_id: &str) -> Result<PathBuf, DraftNotFound> {
        if !ID_RE.is_match(draft_id) {
            return Err(DraftNotFound);
        }
        let d = self.root.join(draft_id);
        if !d.join("draft.json").is_file() {
            return Err(DraftNotFound);
        }
        Ok(d)
    }

    pub fn create(
        &self,
        source: &str,
        origin: &str,
        hints: &[String],
        originals: &[Vec<u8>],
        photo: Option<&[u8]>,
    ) -> io::Result<String> {
        self.cleanup(MAX_AGE_DAYS);
        let draft_id = py::token_hex(8);
        let d = self.root.join(&draft_id);
        fs::create_dir_all(&d)?;
        for (n, data) in originals.iter().enumerate() {
            fs::write(d.join(format!("original-{}.jpg", n + 1)), data)?;
        }
        if let Some(photo) = photo.filter(|p| !p.is_empty()) {
            fs::write(d.join("photo.jpg"), photo)?;
        }
        let created = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let info = json!({"source": source, "origin": origin, "hints": hints, "created": created});
        fs::write(d.join("draft.json"), info.to_string())?;
        Ok(draft_id)
    }

    pub fn get(&self, draft_id: &str) -> Result<Map<String, Value>, DraftNotFound> {
        let d = self.dir(draft_id)?;
        let text = fs::read_to_string(d.join("draft.json")).map_err(|_| DraftNotFound)?;
        let Ok(Value::Object(mut info)) = serde_json::from_str(&text) else { return Err(DraftNotFound) };
        let (originals, photo) = self.files(draft_id)?;
        info.insert("id".into(), draft_id.into());
        info.insert("originals".into(), originals.len().into());
        info.insert("has_photo".into(), photo.is_some().into());
        Ok(info)
    }

    pub fn image(&self, draft_id: &str, name: &str) -> Result<PathBuf, DraftNotFound> {
        if !IMAGE_NAME.is_match(name) {
            return Err(DraftNotFound);
        }
        let path = self.dir(draft_id)?.join(name);
        if path.is_file() { Ok(path) } else { Err(DraftNotFound) }
    }

    /// The original photos in order, and the dish photo if there is one.
    pub fn files(&self, draft_id: &str) -> Result<(Vec<PathBuf>, Option<PathBuf>), DraftNotFound> {
        let d = self.dir(draft_id)?;
        let mut originals: Vec<(u64, PathBuf)> = fs::read_dir(&d)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| original_number(&e.path()).map(|n| (n, e.path())))
            .collect();
        originals.sort();
        let photo = d.join("photo.jpg");
        Ok((originals.into_iter().map(|(_, p)| p).collect(), photo.is_file().then_some(photo)))
    }

    pub fn delete(&self, draft_id: &str) {
        if let Ok(d) = self.dir(draft_id) {
            let _ = fs::remove_dir_all(d);
        }
    }

    pub fn cleanup(&self, max_age_days: u64) {
        let Some(limit) = SystemTime::now().checked_sub(Duration::from_secs(max_age_days * 86400)) else { return };
        for entry in fs::read_dir(&self.root).into_iter().flatten().flatten() {
            let old = entry.metadata().ok().and_then(|m| m.is_dir().then(|| m.modified().ok()).flatten());
            if old.is_some_and(|t| t < limit) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}
