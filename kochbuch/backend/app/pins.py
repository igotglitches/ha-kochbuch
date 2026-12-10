"""Pinned recipes: a short, ordered list of slugs in /data/pins.json.

Stored on the server so phone and PC share the same list.
"""

from __future__ import annotations

import json
import os
from pathlib import Path


class Pins:
    def __init__(self, data_dir: Path):
        self.path = data_dir / "pins.json"

    def load(self) -> list[str]:
        try:
            raw = json.loads(self.path.read_text(encoding="utf-8")).get("pinned")
        except (OSError, ValueError, AttributeError):
            return []
        if not isinstance(raw, list):
            return []
        return list(dict.fromkeys(s for s in raw if isinstance(s, str)))

    def _save(self, slugs: list[str]) -> list[str]:
        tmp = self.path.with_suffix(".tmp")
        tmp.write_text(json.dumps({"pinned": slugs}, ensure_ascii=False, indent=1), encoding="utf-8")
        os.replace(tmp, self.path)
        return slugs

    def add(self, slug: str) -> list[str]:
        pins = self.load()
        return pins if slug in pins else self._save(pins + [slug])

    def remove(self, slug: str) -> list[str]:
        pins = self.load()
        return self._save([s for s in pins if s != slug]) if slug in pins else pins

    def clear(self) -> list[str]:
        return self._save([])
