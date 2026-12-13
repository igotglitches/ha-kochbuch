//! File based recipe storage.
//!
//! Layout below the data directory:
//!
//! ```text
//! recipes/<slug>.cook          the recipe (Cooklang with YAML front matter)
//! recipes/<slug>/photo.jpg     recipe photo (max 1600 px)
//! recipes/<slug>/thumb.jpg     card thumbnail (max 600 px)
//! trash/<timestamp>-<slug>.*   deleted recipes (recoverable)
//! ```

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

use regex::Regex;
use serde_json::{Map, Value, json};
use unicode_normalization::UnicodeNormalization;

use crate::cooklang::{self, CooklangError, Meta, Parsed};
use crate::images;
use crate::py;
use crate::scaling::{parse_servings, recipe_times};
use crate::tags::{canonical_tags, load_tag_groups};

pub const STATUSES: [&str; 4] = ["gesammelt", "ausprobiert", "bewährt", "standard"];
static SLUG_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9-]{0,80}$").unwrap());
static NON_SLUG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-z0-9]+").unwrap());

/// Unknown recipe (or a slug that can never name one).
#[derive(Debug)]
pub struct NotFound;

#[derive(Debug)]
pub enum StoreError {
    NotFound,
    Invalid(String),
    Io(io::Error),
}

impl From<NotFound> for StoreError {
    fn from(_: NotFound) -> Self {
        StoreError::NotFound
    }
}

impl From<CooklangError> for StoreError {
    fn from(e: CooklangError) -> Self {
        StoreError::Invalid(e.0)
    }
}

impl From<io::Error> for StoreError {
    fn from(e: io::Error) -> Self {
        StoreError::Io(e)
    }
}

pub fn slugify(title: &str) -> String {
    let mut s = title.trim().to_lowercase();
    for (a, b) in [("ä", "ae"), ("ö", "oe"), ("ü", "ue"), ("ß", "ss")] {
        s = s.replace(a, b);
    }
    let s: String = s.nfkd().filter(char::is_ascii).collect();
    let s = NON_SLUG.replace_all(&s, "-");
    let s = s.trim_matches('-');
    let s = s[..s.len().min(60)].trim_matches('-');
    if s.is_empty() { "rezept".into() } else { s.into() }
}

/// Parse and check a recipe; fails with a German message.
pub fn validate_source(source: &str) -> Result<Parsed, CooklangError> {
    let parsed = cooklang::parse(source)?;
    let meta = &parsed.metadata;
    if py::str_or_empty(meta.get("title")).trim().is_empty() {
        return Err(CooklangError("Das Rezept braucht einen Titel.".into()));
    }
    if let Some(status) = meta.get("status").filter(|s| !s.is_null())
        && !STATUSES.iter().any(|s| status == s)
    {
        return Err(CooklangError(format!(
            "Unbekannter Status „{}“. Erlaubt: {}.",
            py::py_str(status),
            STATUSES.join(", ")
        )));
    }
    Ok(parsed)
}

/// Give a recipe without title the file name as title (Cooklang convention).
pub fn ensure_title(source: &str, fallback: &str) -> Result<String, CooklangError> {
    let (meta, _) = cooklang::split_front_matter(source)?;
    if !py::str_or_empty(meta.get("title")).trim().is_empty() {
        return Ok(source.into());
    }
    let mut title = Meta::new();
    title.insert("title".into(), fallback.into());
    let title_line = crate::yaml::dump(&title, 80);
    let body = source.trim_start_matches('\u{feff}');
    if body.starts_with("---") {
        let (first, rest) = body.split_once('\n').unwrap_or((body, ""));
        return Ok(format!("{first}\n{title_line}\n{rest}"));
    }
    Ok(format!("---\n{title_line}\n---\n\n{source}"))
}

pub fn normalize_meta(mut meta: Meta) -> Meta {
    if let Some(Value::String(tags)) = meta.get("tags") {
        let list: Vec<Value> =
            tags.split(',').map(str::trim).filter(|t| !t.is_empty()).map(|t| Value::String(t.into())).collect();
        meta.insert("tags".into(), Value::Array(list));
    }
    if !meta.get("status").is_some_and(py::truthy) {
        meta.insert("status".into(), "gesammelt".into());
    }
    meta
}

fn mtime(path: &Path) -> Option<i64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(modified.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64))
}

fn with_newline(source: &str) -> String {
    if source.ends_with('\n') { source.into() } else { format!("{source}\n") }
}

pub struct RecipeStore {
    pub root: PathBuf,
    recipes: PathBuf,
    trash: PathBuf,
}

impl RecipeStore {
    pub fn new(data_dir: &Path) -> io::Result<Self> {
        let store =
            RecipeStore { root: data_dir.into(), recipes: data_dir.join("recipes"), trash: data_dir.join("trash") };
        fs::create_dir_all(&store.recipes)?;
        Ok(store)
    }

    // ------------------------------------------------------------ paths

    fn path(&self, slug: &str) -> Result<PathBuf, NotFound> {
        if !SLUG_RE.is_match(slug) {
            return Err(NotFound);
        }
        Ok(self.recipes.join(format!("{slug}.cook")))
    }

    pub fn media_dir(&self, slug: &str) -> Result<PathBuf, NotFound> {
        self.path(slug)?;
        Ok(self.recipes.join(slug))
    }

    /// False for unknown recipes and for invalid slugs.
    pub fn exists(&self, slug: &str) -> bool {
        self.path(slug).is_ok_and(|p| p.is_file())
    }

    // ------------------------------------------------------------ read

    pub fn read(&self, slug: &str) -> Result<String, NotFound> {
        fs::read_to_string(self.path(slug)?).map_err(|_| NotFound)
    }

    pub fn photo_version(&self, slug: &str) -> Option<i64> {
        let photo = self.media_dir(slug).ok()?.join("photo.jpg");
        if photo.is_file() { mtime(&photo) } else { None }
    }

    pub fn summaries(&self) -> Vec<Value> {
        let groups = load_tag_groups(&self.root);
        let mut files: Vec<(String, PathBuf)> = fs::read_dir(&self.recipes)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let slug = name.strip_suffix(".cook")?.to_string();
                e.path().is_file().then(|| (slug, e.path()))
            })
            .collect();
        files.sort_by(|a, b| a.1.cmp(&b.1)); // by file name like Python: "t-2.cook" before "t.cook"
        let mut out = Vec::new();
        for (slug, path) in files {
            let parsed = fs::read_to_string(&path)
                .map_err(|e| CooklangError(e.to_string()))
                .and_then(|source| cooklang::parse(&source));
            let parsed = match parsed {
                Ok(p) => p,
                Err(e) => {
                    out.push(json!({"slug": slug, "title": slug, "error": e.0, "tags": [], "status": "gesammelt",
                                    "ingredients": [], "photo_version": null}));
                    continue;
                }
            };
            let meta = &parsed.metadata;
            let times = recipe_times(meta);
            let ingredients: BTreeSet<&str> =
                cooklang::ingredients_of(&parsed.blocks).map(|i| i.name.as_str()).collect();
            out.push(json!({
                "slug": slug,
                "title": py::or(meta.get("title")).map_or(slug.clone(), py::py_str),
                "status": py::or(meta.get("status")).cloned().unwrap_or("gesammelt".into()),
                "tags": canonical_tags(meta.get("tags"), &groups),
                "servings": parse_servings(meta.get("servings")),
                "active_minutes": times.active,
                "total_minutes": times.total,
                "ingredients": ingredients,
                "photo_version": self.photo_version(&slug),
                "modified": mtime(&path),
            }));
        }
        out
    }

    // ------------------------------------------------------------ write

    fn unique_slug(&self, title: &str) -> String {
        let base = slugify(title);
        let mut slug = base.clone();
        let mut n = 2;
        while self.path(&slug).is_ok_and(|p| p.exists()) {
            slug = format!("{base}-{n}");
            n += 1;
        }
        slug
    }

    pub fn create(&self, source: &str) -> Result<String, StoreError> {
        let parsed = validate_source(source)?;
        let slug = self.unique_slug(&py::py_str(&parsed.metadata["title"]));
        self.write(&slug, source)?;
        Ok(slug)
    }

    pub fn save(&self, slug: &str, source: &str) -> Result<(), StoreError> {
        if !self.exists(slug) {
            return Err(StoreError::NotFound);
        }
        validate_source(source)?;
        Ok(self.write(slug, source)?)
    }

    /// Atomic write (temp file + rename); always ends with a newline.
    pub fn write(&self, slug: &str, source: &str) -> io::Result<()> {
        let path = self.path(slug).map_err(|_| io::Error::other("invalid slug"))?;
        let tmp = path.with_extension("cook.tmp");
        fs::write(&tmp, with_newline(source))?;
        fs::rename(tmp, path)
    }

    pub fn delete(&self, slug: &str) -> Result<(), StoreError> {
        if !self.exists(slug) {
            return Err(StoreError::NotFound);
        }
        Ok(self.to_trash(slug, false)?)
    }

    // ------------------------------------------------------------ import

    /// Import one .cook file. Never overwrites unless asked; then the old file goes to the trash.
    pub fn import_recipe(
        &self,
        filename: &str,
        data: &[u8],
        overwrite: bool,
    ) -> Result<Map<String, Value>, StoreError> {
        let stem = Path::new(filename).file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let source = match std::str::from_utf8(data) {
            Ok(s) => s.strip_prefix('\u{feff}').unwrap_or(s).to_string(),
            Err(_) => encoding_rs::WINDOWS_1252.decode_without_bom_handling(data).0.into_owned(),
        };
        let source = ensure_title(&source.replace("\r\n", "\n"), &stem)?;
        let parsed = validate_source(&source)?;
        let slug = slugify(&py::py_str(&parsed.metadata["title"]));
        let result = |status: &str| {
            let mut m = Map::new();
            m.insert("status".into(), status.into());
            m.insert("slug".into(), slug.clone().into());
            m
        };
        if self.exists(&slug) {
            if self.read(&slug).ok() == Some(with_newline(&source)) {
                return Ok(result("unverändert"));
            }
            if !overwrite {
                let mut r = result("übersprungen");
                r.insert("message".into(), "Ein Rezept mit diesem Titel gibt es schon (nicht überschrieben).".into());
                return Ok(r);
            }
            self.to_trash(&slug, true)?;
            self.write(&slug, &source)?;
            return Ok(result("überschrieben"));
        }
        self.write(&slug, &source)?;
        Ok(result("importiert"))
    }

    fn to_trash(&self, slug: &str, keep_media: bool) -> io::Result<()> {
        let path = self.path(slug).map_err(|_| io::Error::other("invalid slug"))?;
        fs::create_dir_all(&self.trash)?;
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        fs::copy(&path, self.trash.join(format!("{stamp}-{slug}.cook")))?;
        if !keep_media {
            fs::remove_file(&path)?;
            let media = self.recipes.join(slug);
            if media.is_dir() {
                fs::rename(media, self.trash.join(format!("{stamp}-{slug}")))?;
            }
        }
        Ok(())
    }

    /// Keep the photos a recipe was read from (original-1.jpg, original-2.jpg …).
    pub fn add_originals(&self, slug: &str, files: &[PathBuf]) -> Result<(), StoreError> {
        let media = self.media_dir(slug)?;
        fs::create_dir_all(&media)?;
        let start = self.originals_count(slug);
        for (n, f) in files.iter().enumerate() {
            fs::copy(f, media.join(format!("original-{}.jpg", start + n + 1)))?;
        }
        Ok(())
    }

    pub fn originals_count(&self, slug: &str) -> usize {
        let Ok(media) = self.media_dir(slug) else { return 0 };
        fs::read_dir(media)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.starts_with("original-") && name.ends_with(".jpg")
            })
            .count()
    }

    pub fn set_photo(&self, slug: &str, data: &[u8]) -> Result<i64, StoreError> {
        if !self.exists(slug) {
            return Err(StoreError::NotFound);
        }
        let img = images::decode_upright(data).map_err(|e| StoreError::Invalid(e.into()))?;
        let media = self.media_dir(slug)?;
        fs::create_dir_all(&media)?;
        for (name, size) in [("photo.jpg", 1600), ("thumb.jpg", 600)] {
            fs::write(media.join(name), images::encode_jpeg(&images::thumbnail(&img, size), 85))?;
        }
        Ok(self.photo_version(slug).unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slugify("Grießbrei à la Öma!"), "griessbrei-a-la-oema");
        assert_eq!(slugify("???"), "rezept");
    }

    #[test]
    fn title_from_file_name() {
        assert_eq!(ensure_title("Text", "Omas Brühe").unwrap(), "---\ntitle: Omas Brühe\n---\n\nText");
        assert_eq!(
            ensure_title("---\nservings: 2\n---\n", "Ohne Titel").unwrap(),
            "---\ntitle: Ohne Titel\nservings: 2\n---\n"
        );
        assert_eq!(ensure_title("---\ntitle: Da\n---\n", "x").unwrap(), "---\ntitle: Da\n---\n");
    }
}
