"""Validate the add-on/repository manifests and CI workflow (YAML syntax + required keys)."""

from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[3]


def _load(rel):
    return yaml.safe_load((ROOT / rel).read_text(encoding="utf-8"))


def test_workflows_are_valid_yaml():
    for wf in (ROOT / ".github" / "workflows").glob("*.y*ml"):
        data = yaml.safe_load(wf.read_text(encoding="utf-8"))
        assert "jobs" in data, wf


def test_repository_manifest():
    assert {"name", "url"} <= _load("repository.yaml").keys()


def test_addon_config():
    cfg = _load("kochbuch/config.yaml")
    assert cfg["slug"] == "kochbuch"
    assert cfg["ingress"] is True
    assert cfg["ingress_port"] == 8099
    assert cfg["panel_icon"] == "mdi:chef-hat"
    assert cfg["homeassistant_api"] is True
    assert cfg["arch"] == ["amd64"]
    assert cfg["image"].startswith("ghcr.io/")
    assert isinstance(cfg["version"], str)


def test_changelog_has_current_version():
    version = _load("kochbuch/config.yaml")["version"]
    assert f"## {version}\n" in (ROOT / "kochbuch" / "CHANGELOG.md").read_text(encoding="utf-8")
