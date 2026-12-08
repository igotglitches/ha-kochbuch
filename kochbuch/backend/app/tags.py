"""Tag groups (facets) for filtering and the editor's tag picker.

Defaults are the built-in vocabulary. They can be
overridden in /data/settings.json under "tag_groups" (UI for that: later).
Tags not listed in any group are shown under "Weitere".
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

DEFAULT_TAG_GROUPS: list[dict[str, Any]] = [
    {"name": "Art", "tags": ["Frühstück", "Suppe", "Eintopf", "Auflauf", "Nudeln", "Reis",
                             "Kuchen & Dessert", "Brot & Teig", "Beilage", "Grundrezept"]},
    {"name": "Hauptzutat", "tags": ["Geflügel", "Schwein", "Rind", "Hackfleisch", "Fisch", "vegetarisch"]},
    {"name": "Küche", "tags": ["Amerikanisch", "Italienisch"]},
    {"name": "Zubereitung", "tags": ["Ofen", "One Pot"]},
]


def load_tag_groups(data_dir: Path) -> list[dict[str, Any]]:
    path = data_dir / "settings.json"
    try:
        groups = json.loads(path.read_text(encoding="utf-8")).get("tag_groups")
    except (OSError, ValueError, AttributeError):
        groups = None
    if not isinstance(groups, list) or not all(
        isinstance(g, dict) and isinstance(g.get("name"), str) and isinstance(g.get("tags"), list) for g in groups
    ):
        return DEFAULT_TAG_GROUPS
    return [{"name": g["name"], "tags": [str(t) for t in g["tags"]]} for g in groups]
