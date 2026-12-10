"""Runtime configuration, read from the environment set by the Supervisor."""

from __future__ import annotations

import os
from dataclasses import dataclass, field
from pathlib import Path


def _read_version() -> str:
    return os.environ.get("KOCHBUCH_VERSION", "dev")


@dataclass(frozen=True)
class Settings:
    version: str = field(default_factory=_read_version)
    data_dir: Path = field(default_factory=lambda: Path(os.environ.get("KOCHBUCH_DATA", "/data")))
    static_dir: Path = field(
        default_factory=lambda: Path(
            os.environ.get("KOCHBUCH_STATIC", Path(__file__).resolve().parent.parent / "static")
        )
    )
    supervisor_token: str | None = field(default_factory=lambda: os.environ.get("SUPERVISOR_TOKEN"))
    media_dir: Path = field(default_factory=lambda: Path(os.environ.get("KOCHBUCH_MEDIA", "/media")))
    ha_api_url: str = field(
        default_factory=lambda: os.environ.get("KOCHBUCH_HA_API", "http://supervisor/core/api")
    )
