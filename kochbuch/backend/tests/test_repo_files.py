"""Validate the add-on/repository manifests and CI workflow (YAML syntax + required keys)."""

from pathlib import Path
from urllib.parse import quote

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
    assert cfg["arch"] == ["amd64", "aarch64"]
    assert {"type": "media", "read_only": False} in cfg["map"]  # photo capture via ai_task attachments
    assert cfg["image"].startswith("ghcr.io/")
    assert isinstance(cfg["version"], str)


def test_changelog_has_current_version():
    version = _load("kochbuch/config.yaml")["version"]
    assert f"## {version}\n" in (ROOT / "kochbuch" / "CHANGELOG.md").read_text(encoding="utf-8")


def test_every_arch_is_built():
    """An arch listed in config.yaml without an image would fail to install on that hardware."""
    archs = _load("kochbuch/config.yaml")["arch"]
    matrix = _load(".github/workflows/build.yaml")["jobs"]["build"]["strategy"]["matrix"]["include"]
    assert sorted(m["arch"] for m in matrix) == sorted(archs)


def test_readme_has_install_button():
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    url = _load("repository.yaml")["url"]
    assert "my.home-assistant.io/redirect/supervisor_add_addon_repository/?repository_url=" + quote(url, safe="") in readme
