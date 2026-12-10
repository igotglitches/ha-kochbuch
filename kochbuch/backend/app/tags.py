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


# Tags of the sample recipes shipped with 0.2.0–0.2.3 (still in older /data folders)
LEGACY_ALIASES = {"kuchen": "Kuchen & Dessert", "usa": "Amerikanisch", "backen": "Ofen"}


def canonical_tags(tags: Any, groups: list[dict[str, Any]]) -> list[str]:
    """Spell tags like the configured vocabulary ("suppe" -> "Suppe"), drop duplicates.

    Recipes saved by older versions (or imported) may use other casing; unknown tags stay as they are.
    """
    if isinstance(tags, str):
        tags = [t.strip() for t in tags.split(",")]
    known = {**LEGACY_ALIASES, **{t.casefold(): t for g in groups for t in g["tags"]}}
    out: list[str] = []
    for t in tags or []:
        t = str(t).strip()
        t = known.get(t.casefold(), t)
        if t and t.casefold() not in {o.casefold() for o in out}:
            out.append(t)
    return out
