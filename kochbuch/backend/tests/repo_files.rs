//! Validate the add-on/repository manifests and CI workflow (YAML syntax + required keys).

use std::path::PathBuf;

use serde_json::{Value, json};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn load(rel: &str) -> Value {
    kochbuch::cooklang::load_yaml(&read(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn workflows_are_valid_yaml() {
    for wf in std::fs::read_dir(root().join(".github").join("workflows")).unwrap().flatten() {
        let data = kochbuch::cooklang::load_yaml(&std::fs::read_to_string(wf.path()).unwrap()).unwrap();
        assert!(data.get("jobs").is_some(), "{:?}", wf.path());
    }
}

#[test]
fn repository_manifest() {
    let repo = load("repository.yaml");
    assert!(repo.get("name").is_some() && repo.get("url").is_some());
}

#[test]
fn addon_config() {
    let cfg = load("kochbuch/config.yaml");
    assert_eq!(cfg["slug"], "kochbuch");
    assert_eq!(cfg["ingress"], true);
    assert_eq!(cfg["ingress_port"], 8099);
    assert_eq!(cfg["panel_icon"], "mdi:chef-hat");
    assert_eq!(cfg["homeassistant_api"], true);
    assert_eq!(cfg["arch"], json!(["amd64", "aarch64"]));
    // photo capture via ai_task attachments
    assert!(cfg["map"].as_array().unwrap().contains(&json!({"type": "media", "read_only": false})));
    assert!(cfg["image"].as_str().unwrap().starts_with("ghcr.io/"));
    assert!(cfg["version"].is_string());
}

#[test]
fn changelog_has_current_version() {
    let version = load("kochbuch/config.yaml")["version"].as_str().unwrap().to_string();
    assert!(read("kochbuch/CHANGELOG.md").replace("\r\n", "\n").contains(&format!("## {version}\n")));
}

/// An arch listed in config.yaml without an image would fail to install on that hardware.
#[test]
fn every_arch_is_built() {
    let mut archs: Vec<String> =
        load("kochbuch/config.yaml")["arch"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().into()).collect();
    let workflow = load(".github/workflows/build.yaml");
    let mut built: Vec<String> = workflow["jobs"]["build"]["strategy"]["matrix"]["include"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["arch"].as_str().unwrap().into())
        .collect();
    archs.sort();
    built.sort();
    assert_eq!(built, archs);
}

#[test]
fn readme_has_install_button() {
    let url = load("repository.yaml")["url"].as_str().unwrap().to_string();
    let encoded: String = url
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"_.-~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    let readme = read("README.md");
    assert!(
        readme.contains(&format!(
            "my.home-assistant.io/redirect/supervisor_add_addon_repository/?repository_url={encoded}"
        ))
    );
}

/// Store icon/logo, licence and the README images must be in the repo.
#[test]
fn presentation_files_exist() {
    for rel in ["LICENSE", "DEVELOPMENT.md", "kochbuch/icon.png", "kochbuch/logo.png", "docs/screenshots.png"] {
        assert!(root().join(rel).is_file(), "{rel}");
    }
    let readme = read("README.md");
    assert!(readme.contains("docs/screenshots.png") && readme.contains("LICENSE"));
}

/// Working notes with personal details live outside the repository.
#[test]
fn no_private_notes_in_repo() {
    assert!(!root().join("CLAUDE.md").exists() || read(".gitignore").contains("CLAUDE.md"));
}
