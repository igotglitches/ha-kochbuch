"""Shopping list: the ingredients of several recipes, scaled and combined (#15)."""

from __future__ import annotations

import math
import re
from typing import Any

from . import cooklang
from .scaling import aggregate_ingredients, format_quantity, scale_recipe


def _fold(s: str) -> str:
    s = s.strip().lower()
    for a, b in (("ä", "ae"), ("ö", "oe"), ("ü", "ue"), ("ß", "ss")):
        s = s.replace(a, b)
    return re.sub(r"\s+", " ", s)


# preparation words that do not change what you buy ("weiche Butter" = Butter)
_PREP = re.compile(
    r"^(?:(?:weich|kalt|warm|zimmerwarm|zerlassen|geschmolzen|flüssig|frisch|gehackt|gewürfelt|"
    r"gerieben|geschält|gekocht|klein|groß|mittelgroß|fein|grob|melted|softened|fresh|chopped)\w*\s+)+",
    re.IGNORECASE,
)


def shop_name(name: str) -> str:
    """Name as bought: without preparation words."""
    return _PREP.sub("", name.strip()) or name.strip()


def name_key(name: str) -> str:
    """'Zwiebeln' and 'Zwiebel', 'Eier' and 'Ei', 'weiche Butter' and 'Butter' share a key."""
    words = _fold(shop_name(name)).split(" ")
    last = re.sub(r"(en|er|n|e|s)$", "", words[-1])
    words[-1] = last if len(last) >= 2 else words[-1]
    return " ".join(words)


# you cannot buy 0.9 packets or 3 2/3 eggs: these are rounded up on the shopping list
_WHOLE_UNITS = {"", "stück", "stk", "stk.", "pck", "pck.", "päckchen", "packung", "packungen", "dose", "dosen",
                "bund", "becher", "glas", "gläser", "flasche", "flaschen", "beutel", "kopf", "köpfe", "knolle",
                "knollen", "stange", "stangen", "zehe", "zehen", "tüte", "tüten", "würfel", "egg", "eggs", "can", "cans"}


def _round_up(item: dict[str, Any]) -> None:
    if item.get("amount") is None or (item.get("unit") or "").strip().lower() not in _WHOLE_UNITS:
        return
    up = lambda x: max(1, math.ceil(x - 0.05))  # 3.02 stays 3
    item["amount"] = up(item["amount"])
    if item.get("amount_max") is not None:
        item["amount_max"] = up(item["amount_max"])
    item["quantity"] = format_quantity(item)


def recipe_ingredients(source: str, servings: float | None) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    """Scaled, combined ingredient list of one recipe plus its servings info."""
    # units as written in the recipe: "2 cups flour" is easier to buy than "475 ml flour"
    scaled = scale_recipe(cooklang.parse(source), servings=servings)
    return scaled["scaling"], scaled["ingredients"]


def combine(recipes: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """Merge the ingredient lists of several recipes.

    ``recipes``: ``[{title, ingredients}]``. Same ingredient (by ``name_key``) and same unit is added up;
    different units stay side by side in one line ("200 g + 2 EL Butter"). Each line lists its recipes.
    """
    groups: dict[str, dict[str, Any]] = {}
    for rec in recipes:
        for ing in rec["ingredients"]:
            key = name_key(ing["name"])
            g = groups.setdefault(key, {"name": shop_name(ing["name"]), "parts": [], "recipes": [], "optional": True})
            name = shop_name(ing["name"])
            if g["name"][:1].islower() and name[:1].isupper():
                g["name"] = name  # German spelling ("Butter") wins over "butter"
            g["parts"].append(ing)
            if rec["title"] not in g["recipes"]:
                g["recipes"].append(rec["title"])
            g["optional"] = g["optional"] and ing.get("optional", False)
    out = []
    for key, g in groups.items():
        merged = aggregate_ingredients([{"type": "step", "items": [
            {"type": "ingredient", **p, "name": key, "note": ""} for p in g["parts"]]}])
        for m in merged:
            _round_up(m)
        quantity = " + ".join(dict.fromkeys(m["quantity"] for m in merged if m["quantity"]))
        out.append({
            "key": key,
            "name": g["name"],
            "quantity": quantity,
            "text": f"{quantity} {g['name']}".strip(),
            "recipes": g["recipes"],
            "optional": g["optional"],
        })
    return sorted(out, key=lambda x: x["name"].lower())

