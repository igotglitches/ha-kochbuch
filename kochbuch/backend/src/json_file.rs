//! Small JSON files in /data (pins, settings): read leniently, write atomically.

use std::fs;
use std::io;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use serde_json::ser::{PrettyFormatter, Serializer};

/// The parsed file, or None when it is missing or broken.
pub fn read(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// Write like Python's `json.dumps(value, ensure_ascii=False, indent=1)` via a temp file.
pub fn write(path: &Path, value: &Value) -> io::Result<()> {
    let mut buf = Vec::new();
    value.serialize(&mut Serializer::with_formatter(&mut buf, PrettyFormatter::with_indent(b" ")))?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, buf)?;
    fs::rename(tmp, path)
}
