//! Runtime configuration, read from the environment set by the Supervisor.

use std::env;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Settings {
    pub version: String,
    pub data_dir: PathBuf,
    pub static_dir: PathBuf,
    pub supervisor_token: Option<String>,
    pub media_dir: PathBuf,
    pub ha_api_url: String,
}

impl Settings {
    pub fn from_env() -> Self {
        let var = |k: &str, default: &str| env::var(k).unwrap_or_else(|_| default.to_string());
        Settings {
            version: var("KOCHBUCH_VERSION", "dev"),
            data_dir: var("KOCHBUCH_DATA", "/data").into(),
            static_dir: var("KOCHBUCH_STATIC", concat!(env!("CARGO_MANIFEST_DIR"), "/static")).into(),
            supervisor_token: env::var("SUPERVISOR_TOKEN").ok().filter(|t| !t.is_empty()),
            media_dir: var("KOCHBUCH_MEDIA", "/media").into(),
            ha_api_url: var("KOCHBUCH_HA_API", "http://supervisor/core/api"),
        }
    }
}
