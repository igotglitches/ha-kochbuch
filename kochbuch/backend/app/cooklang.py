"""Cooklang parser and writer.

Supports the Cooklang core spec plus a few widely used extensions:

* YAML front matter (``---`` ... ``---``) and legacy ``>> key: value`` metadata
* ingredients ``@name``, ``@multi word{qty%unit}``, preparation note ``@onion{1}(diced)``
* modifiers ``@?optional``, ``@-hidden``, ``@&reference``, ``@+new`` (kept, mostly ignored)
* fixed (non-scaling) quantities ``@salt{=1%TL}``
* cookware ``#pan`` / ``#large pot{}``, timers ``~{10%min}`` / ``~rest{1%h}``
* sections ``= Teig`` and notes ``> Tipp ...``
* line comments ``-- ...`` and block comments ``[- ... -]``
* German decimal comma, fractions (``1/2``, ``1 1/2``, ``½``) and ranges (``2-3``)
* ``{200 g}`` (space instead of ``%``) is accepted on input for imported text

Every parsed inline item carries ``start``/``end`` offsets into the raw block
text, so the editor can replace a single ingredient token in place.
"""

from __future__ import annotations

import re
from typing import Any

import yaml

# ---------------------------------------------------------------- amounts

_UNICODE_FRACTIONS = {
    "½": 0.5, "⅓": 1 / 3, "⅔": 2 / 3, "¼": 0.25, "¾": 0.75,
    "⅕": 0.2, "⅛": 0.125, "⅜": 0.375, "⅝": 0.625, "⅞": 0.875,
}

_NUM = r"(?:\d+(?:[.,]\d+)?)"


def _parse_single(s: str) -> float | None:
    s = s.strip()
    if not s:
        return None
    total = 0.0
    # trailing unicode fraction, e.g. "1½" or "½"
    if s[-1] in _UNICODE_FRACTIONS:
        total += _UNICODE_FRACTIONS[s[-1]]
        s = s[:-1].strip()
        if not s:
            return total
    m = re.fullmatch(rf"(?:(\d+)\s+)?(\d+)\s*/\s*(\d+)", s)  # "1 1/2" or "3/4"
    if m:
        whole = int(m.group(1)) if m.group(1) else 0
        den = int(m.group(3))
        if den == 0:
            return None
        return total + whole + int(m.group(2)) / den
    if re.fullmatch(_NUM, s):
        return total + float(s.replace(",", "."))
    return None


def parse_amount(text: str) -> tuple[float | None, float | None]:
    """Parse an amount into ``(min, max)``. Non-numeric text gives ``(None, None)``.

    A single value has ``max = None``; a range "2-3" gives ``(2, 3)``.
    """
    text = (text or "").strip()
    if not text:
        return None, None
    m = re.fullmatch(r"(.+?)\s*[-–]\s*(.+)", text)
    if m:
        lo, hi = _parse_single(m.group(1)), _parse_single(m.group(2))
        if lo is not None and hi is not None:
            return lo, hi
    return _parse_single(text), None


def parse_quantity(raw: str) -> dict[str, Any]:
    """Parse the content of ``{...}`` into amount, unit and flags."""
    raw = raw.strip()
    fixed = raw.startswith("=")
    if fixed:
        raw = raw[1:].strip()
    if "%" in raw:
        amount_text, unit = raw.split("%", 1)
    else:
        m = re.fullmatch(rf"((?:\d+\s+)?\d+\s*/\s*\d+|{_NUM}[½⅓⅔¼¾]?|[½⅓⅔¼¾]|{_NUM}\s*[-–]\s*{_NUM})\s+(\S.*)", raw)
        amount_text, unit = (m.group(1), m.group(2)) if m else (raw, "")
    amount_text, unit = amount_text.strip(), unit.strip()
    lo, hi = parse_amount(amount_text)
    return {"amount": lo, "amount_max": hi, "amount_text": amount_text, "unit": unit, "fixed": fixed}


# ---------------------------------------------------------------- inline tokens

_TOKEN = re.compile(
    r"""
    (?<![\w@#~])
    (?:
        (?P<kind>[@\#])(?P<mods>[&?+\-]*)
        (?:
            (?P<mname>[^\s@\#~{}][^@\#~{}\n]*?)\{(?P<mq>[^}]*)\}
          | (?P<sname>[\w]+(?:-[\w]+)*)
        )
      |
        ~(?P<tname>[^\s@\#~{}][^@\#~{}\n]*?)?\{(?P<tq>[^}]*)\}
    )
    (?:\((?P<note>[^)\n]*)\))?
    """,
    re.VERBOSE,
)

_LINE_COMMENT = re.compile(r"(^|\s)--.*$", re.MULTILINE)
_BLOCK_COMMENT = re.compile(r"\[-.*?-\]", re.DOTALL)


def _blank_out(match: re.Match) -> str:
    """Replace a comment with spaces (newlines kept) so offsets stay valid."""
    return re.sub(r"[^\n]", " ", match.group(0))


def strip_comments(text: str) -> str:
    text = _BLOCK_COMMENT.sub(_blank_out, text)
    return _LINE_COMMENT.sub(lambda m: m.group(1) + _blank_out(m)[len(m.group(1)):], text)


def _text_item(value: str) -> dict[str, Any] | None:
    value = re.sub(r"\s+", " ", value)
    return {"type": "text", "value": value} if value else None


def parse_step(text: str) -> list[dict[str, Any]]:
    """Parse one step's raw text into text/ingredient/cookware/timer items."""
    clean = strip_comments(text)
    items: list[dict[str, Any]] = []
    pos = 0
    for m in _TOKEN.finditer(clean):
        if m.start() > pos and (t := _text_item(clean[pos:m.start()])):
            items.append(t)
        note = (m.group("note") or "").strip()
        span = {"start": m.start(), "end": m.end()}
        if m.group("kind") == "@":
            mods = m.group("mods") or ""
            name = (m.group("mname") or m.group("sname")).strip()
            q = parse_quantity(m.group("mq") or "")
            items.append({
                "type": "ingredient", "name": name, **q, "note": note,
                "optional": "?" in mods, "hidden": "-" in mods, "reference": "&" in mods,
                **span,
            })
        elif m.group("kind") == "#":
            name = (m.group("mname") or m.group("sname")).strip()
            items.append({"type": "cookware", "name": name, "note": note, **span})
        else:
            q = parse_quantity(m.group("tq") or "")
            items.append({"type": "timer", "name": (m.group("tname") or "").strip(),
                          "amount": q["amount"], "amount_max": q["amount_max"],
                          "amount_text": q["amount_text"], "unit": q["unit"], **span})
        pos = m.end()
    if pos < len(clean) and (t := _text_item(clean[pos:])):
        items.append(t)
    # trim whitespace at both ends of the step
    if items and items[0]["type"] == "text":
        items[0]["value"] = items[0]["value"].lstrip()
    if items and items[-1]["type"] == "text":
        items[-1]["value"] = items[-1]["value"].rstrip()
    return [i for i in items if i["type"] != "text" or i["value"]]


# ---------------------------------------------------------------- document level

_FRONT_MATTER = re.compile(r"\A﻿?---[ \t]*\r?\n(.*?)\r?\n---[ \t]*(?:\r?\n|\Z)", re.DOTALL)
_LEGACY_META = re.compile(r"^>>\s*([^:]+?)\s*:\s*(.*?)\s*$")
_SECTION = re.compile(r"^=+\s*(.*?)\s*=*\s*$")


def split_front_matter(source: str) -> tuple[dict[str, Any], str]:
    source = source.replace("\r\n", "\n")
    m = _FRONT_MATTER.match(source)
    if not m:
        return {}, source.lstrip("﻿")
    try:
        meta = yaml.safe_load(m.group(1)) or {}
    except yaml.YAMLError as exc:
        raise CooklangError(f"Metadaten (Front Matter) sind kein gültiges YAML: {exc}") from exc
    if not isinstance(meta, dict):
        raise CooklangError("Metadaten (Front Matter) müssen aus 'schlüssel: wert'-Zeilen bestehen.")
    return meta, source[m.end():]


class CooklangError(ValueError):
    pass


def split_blocks(source: str) -> tuple[dict[str, Any], list[dict[str, str]]]:
    """Split a recipe into metadata and raw blocks for the structured editor.

    Blocks are ``{"type": "step"|"section"|"note", "text": raw}``. Legacy
    ``>>`` metadata lines are merged into the metadata and removed.
    """
    meta, body = split_front_matter(source)
    blocks: list[dict[str, str]] = []
    para: list[str] = []

    def flush():
        if para:
            blocks.append({"type": "step", "text": "\n".join(para)})
            para.clear()

    in_block_comment = False
    for line in body.split("\n"):
        stripped = line.strip()
        if in_block_comment:
            para.append(line)
            if "-]" in line:
                in_block_comment = False
            continue
        if not stripped:
            flush()
            continue
        if (lm := _LEGACY_META.match(stripped)) and not para:
            meta.setdefault(lm.group(1), _coerce(lm.group(2)))
            continue
        if stripped.startswith("=") and _SECTION.match(stripped):
            flush()
            blocks.append({"type": "section", "text": _SECTION.match(stripped).group(1)})
            continue
        if stripped.startswith(">") and not stripped.startswith(">>"):
            flush()
            text = stripped[1:].strip()
            if blocks and blocks[-1]["type"] == "note" and blocks[-1].get("_open"):
                blocks[-1]["text"] += "\n" + text
            else:
                blocks.append({"type": "note", "text": text, "_open": True})
            continue
        if blocks and blocks[-1].get("_open"):
            blocks[-1].pop("_open")
        if "[-" in line and "-]" not in line.split("[-", 1)[1]:
            in_block_comment = True
        para.append(line)
    flush()
    for b in blocks:
        b.pop("_open", None)
    return meta, blocks


def _coerce(value: str) -> Any:
    try:
        return yaml.safe_load(value) if value else ""
    except yaml.YAMLError:
        return value


META_ORDER = [
    "title", "status", "tags", "servings", "form", "prep time", "cook time", "time required",
    "source", "author", "variant of", "variant base",
]


def compose(meta: dict[str, Any], blocks: list[dict[str, str]]) -> str:
    """Write metadata and blocks back to Cooklang source."""
    ordered = {k: meta[k] for k in META_ORDER if k in meta and meta[k] not in (None, "", [])}
    ordered.update({k: v for k, v in meta.items() if k not in ordered and v not in (None, "", [])})
    parts = []
    if ordered:
        fm = yaml.safe_dump(ordered, allow_unicode=True, sort_keys=False, width=1000).strip()
        parts.append(f"---\n{fm}\n---")
    for b in blocks:
        text = (b.get("text") or "").strip()
        if not text:
            continue
        if b["type"] == "section":
            parts.append(f"= {text}")
        elif b["type"] == "note":
            parts.append("\n".join(f"> {line}".rstrip() for line in text.split("\n")))
        else:
            parts.append(text)
    return "\n\n".join(parts) + "\n"


def parse(source: str) -> dict[str, Any]:
    """Parse a full recipe into metadata, blocks with items, and ingredient list."""
    meta, raw_blocks = split_blocks(source)
    blocks: list[dict[str, Any]] = []
    number = 0
    section = ""
    for raw in raw_blocks:
        if raw["type"] == "section":
            section = raw["text"]
            blocks.append({"type": "section", "name": section})
        elif raw["type"] == "note":
            blocks.append({"type": "note", "text": raw["text"]})
        else:
            items = parse_step(raw["text"])
            if not items:
                continue
            number += 1
            blocks.append({"type": "step", "number": number, "section": section, "items": items})
    return {"metadata": meta, "blocks": blocks}


def ingredients_of(blocks: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """All non-hidden ingredient items in recipe order."""
    return [
        item
        for b in blocks if b["type"] == "step"
        for item in b["items"]
        if item["type"] == "ingredient" and not item.get("hidden")
    ]


def cookware_of(blocks: list[dict[str, Any]]) -> list[str]:
    seen: dict[str, None] = {}
    for b in blocks:
        if b["type"] == "step":
            for item in b["items"]:
                if item["type"] == "cookware":
                    seen.setdefault(item["name"], None)
    return list(seen)


def make_ingredient_token(name: str, amount: str = "", unit: str = "", note: str = "",
                          fixed: bool = False, optional: bool = False) -> str:
    """Build an ingredient token, always with braces so multi-word names work."""
    name = re.sub(r"[@#~{}\n]", "", name).strip()
    qty = amount.strip()
    if unit.strip():
        qty = f"{qty}%{unit.strip()}"
    if fixed and qty:
        qty = "=" + qty
    token = f"@{'?' if optional else ''}{name}{{{qty}}}"
    if note.strip():
        token += f"({note.strip()})"
    return token
