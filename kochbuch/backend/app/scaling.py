"""Scaling, unit conversion and German number formatting for parsed recipes."""

from __future__ import annotations

import copy
import math
import re
from typing import Any

from .cooklang import ingredients_of

# ---------------------------------------------------------------- units

# alias (lower case) -> canonical unit
_ALIASES = {
    "g": "g", "gr": "g", "gramm": "g", "gram": "g", "grams": "g", "grammes": "g",
    "kg": "kg", "kilo": "kg", "kilogramm": "kg", "kilogram": "kg",
    "mg": "mg",
    "ml": "ml", "milliliter": "ml", "millilitre": "ml",
    "cl": "cl", "dl": "dl",
    "l": "l", "liter": "l", "litre": "l", "ltr": "l", "ltr.": "l",
    "el": "EL", "el.": "EL", "essl.": "EL", "esslöffel": "EL", "eßlöffel": "EL",
    "tl": "TL", "tl.": "TL", "teel.": "TL", "teelöffel": "TL",
    "tbsp": "tbsp", "tbsp.": "tbsp", "tbs": "tbsp", "tablespoon": "tbsp", "tablespoons": "tbsp",
    "tsp": "tsp", "tsp.": "tsp", "teaspoon": "tsp", "teaspoons": "tsp",
    "cup": "cup", "cups": "cup", "c.": "cup",
    "oz": "oz", "ounce": "oz", "ounces": "oz",
    "fl oz": "fl oz", "fl. oz": "fl oz", "fl.oz": "fl oz", "fluid ounce": "fl oz", "fluid ounces": "fl oz",
    "lb": "lb", "lbs": "lb", "pound": "lb", "pounds": "lb",
    "pint": "pint", "pints": "pint", "quart": "quart", "quarts": "quart",
    "stick": "stick", "sticks": "stick",
}

# imperial/US unit -> (metric unit, factor)
_TO_METRIC = {
    "cup": ("ml", 236.6),
    "fl oz": ("ml", 29.57),
    "pint": ("ml", 473.2),
    "quart": ("ml", 946.4),
    "oz": ("g", 28.35),
    "lb": ("g", 453.6),
    "stick": ("g", 113.0),  # stick of butter
    "tbsp": ("EL", 1.0),
    "tsp": ("TL", 1.0),
}

# units where amounts are best shown as fractions (½, ¼, ...)
_COUNT_LIKE = {"", "EL", "TL", "tbsp", "tsp", "cup", "stück", "stk", "stk.", "prise", "prisen",
               "bund", "dose", "dosen", "pck", "pck.", "päckchen", "packung", "zehe", "zehen",
               "scheibe", "scheiben", "msp", "msp.", "becher", "glas", "handvoll", "stick", "zweig", "zweige",
               "stange", "stangen", "tasse", "tassen", "kugel", "kugeln", "stücke", "spritzer", "große",
               "kleine", "mittelgroße", "cm", "blatt", "blätter", "knolle", "knollen", "kopf", "köpfe",
               "würfel", "beutel", "flasche", "flaschen", "tropfen", "stiel", "stiele", "portion", "portionen"}


def canonical_unit(unit: str) -> str | None:
    return _ALIASES.get(unit.strip().lower())


def convert_to_metric(amount: float, unit: str) -> tuple[float, str] | None:
    canon = canonical_unit(unit)
    if canon in _TO_METRIC:
        target, factor = _TO_METRIC[canon]
        return amount * factor, target
    return None


def normalize(amount: float, unit: str) -> tuple[float, str]:
    """Pick a sensible metric unit size (1500 g -> 1,5 kg, 0,25 l -> 250 ml)."""
    canon = canonical_unit(unit)
    if canon == "g" and amount >= 1000:
        return amount / 1000, "kg"
    if canon == "kg" and amount < 1:
        return amount * 1000, "g"
    if canon == "cl":
        amount, canon = amount * 10, "ml"
    if canon == "dl":
        amount, canon = amount * 100, "ml"
    if canon == "ml" and amount >= 1000:
        return amount / 1000, "l"
    if canon == "l" and amount < 1:
        return amount * 1000, "ml"
    if canon == "ml":
        return amount, "ml"
    return amount, unit


# ---------------------------------------------------------------- formatting

_FRACTIONS = [(0.25, "¼"), (1 / 3, "⅓"), (0.5, "½"), (2 / 3, "⅔"), (0.75, "¾")]


def _decimal(x: float, places: int) -> str:
    s = f"{x:.{places}f}"
    if "." in s:
        s = s.rstrip("0").rstrip(".")
    return s.replace(".", ",")


def format_number(x: float, unit: str = "") -> str:
    """German formatting with unit-aware rounding."""
    if x <= 0:
        return _decimal(x, 2)
    canon = canonical_unit(unit) or unit.strip().lower()
    if canon in _COUNT_LIKE or unit.strip().lower() in _COUNT_LIKE:
        whole = math.floor(x)
        frac = x - whole
        best = min(_FRACTIONS + [(0.0, ""), (1.0, "")], key=lambda f: abs(f[0] - frac))
        if abs(best[0] - frac) <= 0.04:
            if best[0] == 1.0:
                whole, sym = whole + 1, ""
            else:
                sym = best[1]
            if whole == 0 and sym:
                return sym
            return f"{whole} {sym}".strip() if sym else str(whole)
        return _decimal(x, 1)
    if canon in ("g", "ml", "mg"):
        if x < 10:
            return _decimal(round(x * 2) / 2, 1)
        if x < 100:
            return str(round(x))
        return str(int(round(x / 5) * 5))
    if canon in ("kg", "l"):
        return _decimal(x, 2)
    if x < 10:
        return _decimal(x, 1 if x >= 1 else 2)
    return str(round(x))


def format_quantity(item: dict[str, Any]) -> str:
    """Amount + unit as display string, e.g. '1 ½ EL', '250 g', '2–3', 'etwas'."""
    unit = item.get("unit", "")
    if item.get("amount") is None:
        amount = item.get("amount_text", "")
    elif item.get("amount_max") is not None:
        amount = f"{format_number(item['amount'], unit)}–{format_number(item['amount_max'], unit)}"
    else:
        amount = format_number(item["amount"], unit)
    return f"{amount} {unit}".strip()


# ---------------------------------------------------------------- servings & forms

def parse_servings(value: Any) -> float | None:
    if isinstance(value, (int, float)):
        return float(value) if value > 0 else None
    if isinstance(value, str):
        m = re.search(r"\d+(?:[.,]\d+)?", value)
        if m:
            v = float(m.group(0).replace(",", "."))
            return v if v > 0 else None
    return None


def parse_form(text: Any) -> dict[str, Any] | None:
    """Parse a baking form: 'rund 26', 'Springform Ø 26 cm', 'eckig 20x30', '20 x 30 cm'."""
    if not text:
        return None
    s = str(text).lower().replace(",", ".")
    m = re.search(r"(\d+(?:\.\d+)?)\s*(?:cm)?\s*[x×*]\s*(\d+(?:\.\d+)?)", s)
    if m:
        a, b = float(m.group(1)), float(m.group(2))
        return {"shape": "eckig", "a": a, "b": b, "area": a * b, "label": f"eckig {_decimal(a, 1)} × {_decimal(b, 1)} cm"}
    m = re.search(r"(\d+(?:\.\d+)?)", s)
    if m:
        d = float(m.group(1))
        return {"shape": "rund", "d": d, "area": math.pi * (d / 2) ** 2, "label": f"rund Ø {_decimal(d, 1)} cm"}
    return None


# ---------------------------------------------------------------- time

def parse_duration(value: Any) -> int | None:
    """Minutes from '1h 30min', '90 min', '1:30', '1 Std. 15 Min.', '45' or a number."""
    if value is None or value == "":
        return None
    if isinstance(value, (int, float)):
        return int(round(value))
    s = str(value).strip().lower().replace(",", ".")
    m = re.fullmatch(r"(\d+):(\d{1,2})", s)
    if m:
        return int(m.group(1)) * 60 + int(m.group(2))
    if re.fullmatch(r"\d+(?:\.\d+)?", s):
        return int(round(float(s)))
    total = 0.0
    found = False
    for num, unit in re.findall(r"(\d+(?:\.\d+)?)\s*([a-zäöü]+)", s):
        n = float(num)
        if unit.startswith(("h", "std", "stu")):
            total += n * 60
        elif unit.startswith(("m",)):
            total += n
        elif unit.startswith(("d", "tag")):
            total += n * 1440
        elif unit.startswith(("s",)):
            total += n / 60
        else:
            continue
        found = True
    return int(round(total)) if found else None


def recipe_times(meta: dict[str, Any]) -> dict[str, int | None]:
    """Working, cooking and total time in minutes.

    Uses the Cooklang canonical keys ``prep time`` (Arbeitszeit), ``cook time``
    (Koch-/Backzeit) and ``time required`` (Gesamtzeit); older keys
    ``active time``/``total time``/``duration`` are read as aliases. Without an
    explicit total, total = prep + cook.
    """
    def first(*keys):
        for k in keys:
            if meta.get(k) not in (None, ""):
                return parse_duration(meta.get(k))
        return None

    prep = first("prep time", "active time")
    cook = first("cook time")
    total = first("time required", "total time", "duration")
    if total is None and (prep is not None or cook is not None):
        total = (prep or 0) + (cook or 0)
    return {"active": prep, "cook": cook, "total": total}


def format_duration(minutes: int | None) -> str:
    if minutes is None:
        return ""
    if minutes < 60:
        return f"{minutes} Min."
    h, m = divmod(minutes, 60)
    return f"{h} Std. {m} Min." if m else f"{h} Std."


def _time_unit_label(unit: str, amount: float | None, amount_max: float | None) -> str:
    """German short label for timer units ('minutes' -> 'Min.', 'hours' -> 'Std.')."""
    u = (unit or "").strip().lower().rstrip(".")
    if not u:
        return "Min."
    if u.startswith(("min", "m")) and not u.startswith("ms"):
        return "Min."
    if u.startswith(("h", "std", "stu")):
        return "Std."
    if u.startswith(("sek", "sec", "s")):
        return "Sek."
    if u.startswith(("d", "tag")):
        n = amount_max if amount_max is not None else amount
        return "Tag" if n == 1 else "Tage"
    return unit


def format_timer(item: dict[str, Any]) -> str:
    """Timer duration in German, e.g. '10 Min.', '60–75 Min.', '1 ½ Std.'."""
    amount, amount_max = item.get("amount"), item.get("amount_max")
    label = _time_unit_label(item.get("unit", ""), amount, amount_max)
    if amount is None:
        return f"{item.get('amount_text', '')} {label}".strip() if item.get("amount_text") else ""
    num = format_number(amount, "Stück")
    if amount_max is not None:
        num = f"{num}–{format_number(amount_max, 'Stück')}"
    return f"{num} {label}"


def timer_minutes(item: dict[str, Any]) -> float | None:
    if item.get("amount") is None:
        return None
    unit = (item.get("unit") or "min").lower()
    if unit.startswith(("h", "std", "stu")):
        return item["amount"] * 60
    if unit.startswith("s"):
        return item["amount"] / 60
    if unit.startswith(("d", "tag")):
        return item["amount"] * 1440
    return item["amount"]


# ---------------------------------------------------------------- temperatures

_FAHRENHEIT = re.compile(r"(\d{2,3})\s*°?\s*F\b")


def fahrenheit_to_celsius_text(text: str) -> str:
    def repl(m):
        c = (int(m.group(1)) - 32) * 5 / 9
        return f"{int(round(c / 5) * 5)} °C"
    return _FAHRENHEIT.sub(repl, text)


def has_imperial(parsed: dict[str, Any]) -> bool:
    """True if any amount uses US/imperial units or the text mentions °F."""
    for block in parsed["blocks"]:
        if block["type"] != "step":
            continue
        for item in block["items"]:
            if item["type"] == "ingredient" and canonical_unit(item.get("unit", "")) in _TO_METRIC:
                return True
            if item["type"] == "text" and _FAHRENHEIT.search(item["value"]):
                return True
    return False


# ---------------------------------------------------------------- scaling

def _scale_item(item: dict[str, Any], factor: float, metric: bool) -> None:
    amount, amount_max, unit = item.get("amount"), item.get("amount_max"), item.get("unit", "")
    changed = False
    if amount is not None and not item.get("fixed") and factor != 1:
        amount *= factor
        amount_max = amount_max * factor if amount_max is not None else None
        changed = True
    if amount is not None and metric:
        conv = convert_to_metric(amount, unit)
        if conv:
            ratio = conv[0] / amount if amount else 0
            amount, unit = conv
            amount_max = amount_max * ratio if amount_max is not None else None
            changed = True
    if amount is not None and changed:
        new_amount, new_unit = normalize(amount, unit)
        if amount_max is not None:
            amount_max = amount_max * (new_amount / amount) if amount else amount_max
        amount, unit = new_amount, new_unit
    item["amount"], item["amount_max"], item["unit"] = amount, amount_max, unit
    item["quantity"] = format_quantity(item)


def scale_recipe(parsed: dict[str, Any], *, servings: float | None = None, form: str | None = None,
                 metric: bool = False) -> dict[str, Any]:
    """Return a scaled deep copy plus scaling info.

    ``form`` (target baking form) wins over ``servings``; both scale all
    non-fixed ingredient amounts by the same factor.
    """
    result = copy.deepcopy(parsed)
    meta = result["metadata"]
    base_servings = parse_servings(meta.get("servings"))
    base_form = parse_form(meta.get("form"))
    target_form = parse_form(form) if form else None

    factor = 1.0
    if target_form and base_form:
        factor = target_form["area"] / base_form["area"]
    elif servings and base_servings:
        factor = servings / base_servings

    for block in result["blocks"]:
        if block["type"] != "step":
            continue
        for item in block["items"]:
            if item["type"] == "ingredient":
                _scale_item(item, factor, metric)
            elif item["type"] == "timer":
                item["quantity"] = format_timer(item)
            elif item["type"] == "text" and metric:
                item["value"] = fahrenheit_to_celsius_text(item["value"])
        if block.get("section") is None:
            block["section"] = ""

    result["scaling"] = {
        "factor": factor,
        "base_servings": base_servings,
        "servings": (base_servings * factor) if base_servings else None,
        "base_form": base_form,
        "form": target_form or base_form,
        "metric": metric,
    }
    result["ingredients"] = aggregate_ingredients(result["blocks"])
    return result


def aggregate_ingredients(blocks: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """Combine equal ingredients (same name and unit) across steps."""
    merged: dict[tuple[str, str], dict[str, Any]] = {}
    order: list[tuple[str, str]] = []
    for item in ingredients_of(blocks):
        item = _to_base_unit(item)
        unit_key = canonical_unit(item.get("unit", "")) or item.get("unit", "").strip().lower()
        key = (item["name"].strip().lower(), unit_key)
        if key in merged:
            entry = merged[key]
            if entry["amount"] is not None and item.get("amount") is not None \
                    and entry["amount_max"] is None and item.get("amount_max") is None:
                entry["amount"] += item["amount"]
            elif item.get("amount_text") and item.get("amount") is None:
                pass  # "etwas" + "etwas" stays "etwas"
            if item.get("note") and item["note"] not in entry["notes"]:
                entry["notes"].append(item["note"])
            entry["optional"] = entry["optional"] and item.get("optional", False)
        else:
            merged[key] = {
                "name": item["name"], "amount": item.get("amount"), "amount_max": item.get("amount_max"),
                "amount_text": item.get("amount_text", ""), "unit": item.get("unit", ""),
                "notes": [item["note"]] if item.get("note") else [],
                "optional": item.get("optional", False),
            }
            order.append(key)
    out = []
    for key in order:
        entry = merged[key]
        if entry["amount"] is not None and canonical_unit(entry["unit"]) in ("g", "ml"):
            new_amount, new_unit = normalize(entry["amount"], entry["unit"])
            if entry["amount_max"] is not None:
                entry["amount_max"] *= new_amount / entry["amount"]
            entry["amount"], entry["unit"] = new_amount, new_unit
        entry["quantity"] = format_quantity(entry)
        out.append(entry)
    return out


def _to_base_unit(item: dict[str, Any]) -> dict[str, Any]:
    """kg -> g and l/cl/dl -> ml so that '500 g' and '1 kg' merge."""
    factors = {"kg": ("g", 1000), "l": ("ml", 1000), "cl": ("ml", 10), "dl": ("ml", 100)}
    canon = canonical_unit(item.get("unit", ""))
    if item.get("amount") is None or canon not in factors:
        return item
    unit, f = factors[canon]
    return {**item, "unit": unit, "amount": item["amount"] * f,
            "amount_max": item["amount_max"] * f if item.get("amount_max") is not None else None}
