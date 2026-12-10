"""Capture recipes from a link, free text or photos into a draft.

Flow: source -> (schema.org data | page text | free text | photos) -> AI task in
Home Assistant -> Cooklang draft -> user reviews it in the editor -> saved recipe.
"""

from __future__ import annotations

import html as htmllib
import json
import re
from typing import Any
from urllib.parse import urljoin, urlparse

from . import cooklang

# ------------------------------------------------------------------ prompt

ALLOWED_TAGS_HINT = "Tags: choose ONLY from this list, comma separated: {tags}."

INSTRUCTIONS = """You convert a recipe into Cooklang for a German personal cookbook. Output German.
Keep the author's wording, only tidy it. Never invent ingredients, amounts or steps.

RULES for 'body':
1. One step per paragraph, separated by one blank line.
2. EVERY ingredient must be marked exactly where it is first used: @Name{{amount%unit}}. The amount and
   unit go ONLY inside the braces: remove the amount words from the sentence (write '@Öl{{2%EL}}', not
   'zwei EL @Öl{{}}' and never '@EL{{...}}'). Units are never ingredients. Without unit: @Eier{{2}}.
   Without amount: @Salz{{}}. Names with spaces: @rote Zwiebeln{{2}}. Preparation in parentheses directly
   after the braces: @Zwiebel{{1}}(klein geschnitten). Mark each ingredient only ONCE; later mentions are
   plain words.
   NEVER guess an amount: if the source gives none, the braces stay empty (@Zimt{{}}, @Beeren{{}}), even
   for spices or toppings. Alternatives and vague hints go into the parentheses:
   @Mandelmilch{{150%ml}}(oder Kuhmilch), @Zimt{{}}(oder andere Gewürze nach Geschmack).
3. Numbers with a dot: 1.5, or fractions 1/2. Never a comma.
4. Cookware with #: #Topf{{}}, #großer Topf{{}}.
5. Durations with ~: ~{{40%min}}, ~{{1.5%h}}.
6. Section headings alone on a line: == Teig ==
7. Tips from the source as a line starting with '> '.
8. Units: g, kg, ml, l, EL, TL, Prise, Zehe, Becher, Dose, Pck., Bund. Counted pieces have no unit.
   Convert cups/ounces only if the source gives metric values too; otherwise keep them.

EXAMPLE
Source: 'Zwei Eier mit 200 ml Milch und einer Prise Salz verquirlen. Eine Zwiebel fein hacken und in
einem Esslöffel Butter in der Pfanne 3 Minuten dünsten, dann den Teig dazu.'
body:
@Eier{{2}} mit @Milch{{200%ml}} und @Salz{{1%Prise}} verquirlen.

@Zwiebel{{1}}(fein gehackt) in @Butter{{1%EL}} in der #Pfanne{{}} ~{{3%min}} dünsten, dann den Teig dazugeben.

Before answering, check: every ingredient of the source appears once with @ and its amount; no amount
words remain outside braces; no unit is marked with @.

Other fields: title (as in the source, German), servings (number or empty), prep_time = active work in
minutes, cook_time = cooking/baking time in minutes, total_time = everything from start to serving in
minutes INCLUDING waiting, resting, marinating or 'über Nacht' (overnight = 480); fill total_time only
when it is longer than prep_time + cook_time. Numbers only, empty if unknown.
{tags_hint}
{kind_hint}
RECIPE:
{recipe}"""

KIND_HINTS = {
    "text": "The recipe was dictated or typed freely; it may be colloquial. Turn it into clear steps.\n",
    "link": "The recipe comes from a web page. Ignore navigation, ads, comments and other recipes.\n",
    "photo": (
        "The recipe is on the attached photo(s) (handwritten card or book page, possibly several pages "
        "in order). Read it carefully. If a word is illegible, write [?] instead of guessing.\n"
    ),
}

STRUCTURE: dict[str, Any] = {
    "title": {"description": "Recipe title", "required": True, "selector": {"text": {}}},
    "servings": {"description": "Number of servings", "selector": {"text": {}}},
    "prep_time": {"description": "Active working time in minutes", "selector": {"text": {}}},
    "cook_time": {"description": "Cooking/baking time in minutes", "selector": {"text": {}}},
    "total_time": {"description": "Total minutes incl. resting/overnight, only if longer than prep+cook",
                   "selector": {"text": {}}},
    "tags": {"description": "Comma separated tags from the allowed list", "selector": {"text": {}}},
    "body": {"description": "Recipe steps in Cooklang", "required": True, "selector": {"text": {"multiline": True}}},
}

MAX_TEXT = 15000


def build_instructions(kind: str, recipe: str, allowed_tags: list[str]) -> str:
    tags_hint = ALLOWED_TAGS_HINT.format(tags=", ".join(allowed_tags)) if allowed_tags else ""
    return INSTRUCTIONS.format(tags_hint=tags_hint, kind_hint=KIND_HINTS.get(kind, ""),
                               recipe=recipe.strip()[:MAX_TEXT] or "(see attachments)")


# ------------------------------------------------------------------ AI answer -> draft

_BRACES = re.compile(r"\{([^{}]*)\}")
_INGREDIENT = re.compile(r"@([^@#~{}\n]+?)\{([^{}]*)\}(\([^()\n]*\))?")
_COOKWARE = re.compile(r"#([^@#~{}\n]+?)\{([^{}]*)\}")


def _dot_decimals(body: str) -> str:
    """1,5 -> 1.5 inside Cooklang braces (AI sometimes keeps the German comma)."""
    return _BRACES.sub(lambda m: "{" + re.sub(r"(\d),(\d)", r"\1.\2", m.group(1)) + "}", body)


def _unmark_repeats(body: str) -> str:
    """An ingredient/cookware marked twice would be listed twice: later mentions become plain words."""
    def unmark(pattern: re.Pattern, text: str) -> str:
        seen: set[str] = set()

        def repl(m: re.Match) -> str:
            name = m.group(1).strip()
            if name.casefold() in seen:
                return name
            seen.add(name.casefold())
            return m.group(0)

        return pattern.sub(repl, text)

    return unmark(_COOKWARE, unmark(_INGREDIENT, body))


def _minutes(value: Any) -> int | None:
    m = re.search(r"\d+", str(value or ""))
    return int(m.group(0)) if m and int(m.group(0)) > 0 else None


def draft_from_ai(data: dict[str, Any], allowed_tags: list[str], extra: dict[str, Any] | None = None) -> str:
    """Turn the structured AI answer into a Cooklang file with front matter."""
    body = _unmark_repeats(_dot_decimals(str(data.get("body") or "").strip()))
    body = body.replace("\r\n", "\n")
    body = re.sub(r"\n{3,}", "\n\n", body)
    known = {t.casefold(): t for t in allowed_tags}
    tags = []
    for t in str(data.get("tags") or "").split(","):
        t = known.get(t.strip().casefold())
        if t and t not in tags:
            tags.append(t)
    meta: dict[str, Any] = {"title": str(data.get("title") or "").strip() or "Neues Rezept", "status": "gesammelt"}
    if tags:
        meta["tags"] = tags
    servings = _minutes(data.get("servings"))
    if servings:
        meta["servings"] = servings
    prep, cook = _minutes(data.get("prep_time")), _minutes(data.get("cook_time"))
    if prep:
        meta["prep time"] = f"{prep} min"
    if cook:
        meta["cook time"] = f"{cook} min"
    total = _minutes(data.get("total_time"))
    if total and total > (prep or 0) + (cook or 0):
        meta["time required"] = f"{total} min"
    for key, value in (extra or {}).items():
        if value:
            meta[key] = value
    return compose_source(meta, body)


def compose_source(meta: dict[str, Any], body: str) -> str:
    import yaml

    front = yaml.safe_dump(meta, allow_unicode=True, sort_keys=False).strip()
    return f"---\n{front}\n---\n\n{body.strip()}\n"


# ------------------------------------------------------------------ web pages

def _walk(node: Any):
    if isinstance(node, list):
        for n in node:
            yield from _walk(n)
    elif isinstance(node, dict):
        yield node
        for key in ("@graph", "mainEntity", "itemListElement"):
            if key in node:
                yield from _walk(node[key])


def _is_recipe(node: dict) -> bool:
    t = node.get("@type")
    types = t if isinstance(t, list) else [t]
    return "Recipe" in types


def extract_jsonld_recipe(page: str) -> dict[str, Any] | None:
    """Find a schema.org Recipe in the page's JSON-LD blocks."""
    for m in re.finditer(r"<script[^>]+application/ld\+json[^>]*>(.*?)</script>", page, re.S | re.I):
        raw = m.group(1).strip()
        try:
            data = json.loads(raw)
        except ValueError:
            try:
                data = json.loads(htmllib.unescape(raw))
            except ValueError:
                continue
        nodes = list(_walk(data))
        index = {n["@id"]: n for n in nodes if isinstance(n.get("@id"), str) and len(n) > 1}
        for node in nodes:
            if _is_recipe(node):
                return _resolve_refs(node, index)
    return None


def _resolve_refs(recipe: dict[str, Any], index: dict[str, dict]) -> dict[str, Any]:
    """Chefkoch & co. point to image/author elsewhere in the @graph: {"@id": "...#primaryimage"}."""
    def resolve(v: Any) -> Any:
        if isinstance(v, dict) and set(v) == {"@id"}:
            return index.get(v["@id"], v)
        if isinstance(v, list):
            return [resolve(x) for x in v]
        return v

    return {**recipe, "image": resolve(recipe.get("image")), "author": resolve(recipe.get("author"))}


def recipe_title(r: dict[str, Any]) -> str:
    """'Studenten-Arrabiata von iffy' -> 'Studenten-Arrabiata' when iffy is the author."""
    title, author = _text(r.get("name")), jsonld_author(r)
    if author and title.endswith(f" von {author}"):
        title = title[: -len(f" von {author}")]
    return title


def iso_minutes(value: Any) -> int | None:
    """'PT1H30M' -> 90."""
    m = re.fullmatch(r"P(?:(\d+)D)?T?(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?", str(value or "").strip())
    if not m or not any(m.groups()):
        return None
    d, h, mi, _ = (int(g or 0) for g in m.groups())
    total = d * 1440 + h * 60 + mi
    return total or None


def _text(value: Any) -> str:
    if isinstance(value, str):
        return htmllib.unescape(re.sub(r"<[^>]+>", " ", value)).strip()
    if isinstance(value, dict):
        return _text(value.get("text") or value.get("name") or "")
    if isinstance(value, list):
        return " ".join(_text(v) for v in value)
    return ""


def _instructions(value: Any) -> list[str]:
    out: list[str] = []
    if isinstance(value, str):
        out += [p.strip() for p in re.split(r"\n\s*\n|\r?\n", htmllib.unescape(re.sub(r"<[^>]+>", "\n", value)))
                if p.strip()]
    elif isinstance(value, list):
        for v in value:
            out += _instructions(v)
    elif isinstance(value, dict):
        if "HowToSection" in str(value.get("@type")):
            name = _text(value.get("name"))
            if name.casefold() not in ("", "zubereitung", "anleitung", "instructions", "directions"):
                out.append(f"== {name} ==")
            out += _instructions(value.get("itemListElement") or [])
        else:
            t = _text(value.get("text") or value.get("name"))
            if t:
                out.append(t)
    return out


def jsonld_to_text(r: dict[str, Any]) -> str:
    """Readable summary of a schema.org Recipe for the AI."""
    lines = [f"Titel: {recipe_title(r)}"]
    y = r.get("recipeYield")
    if y:
        lines.append(f"Portionen: {_text(y if not isinstance(y, list) else y[0])}")
    for key, label in (("prepTime", "Arbeitszeit"), ("cookTime", "Koch-/Backzeit"), ("totalTime", "Gesamtzeit")):
        m = iso_minutes(r.get(key))
        if m:
            lines.append(f"{label}: {m} Minuten")
    desc = _text(r.get("description"))
    if desc:
        lines.append(f"Beschreibung: {desc}")
    lines.append("Zutaten:")
    lines += [f"- {_text(i)}" for i in r.get("recipeIngredient") or r.get("ingredients") or []]
    lines.append("Zubereitung:")
    lines += _instructions(r.get("recipeInstructions"))
    return "\n".join(lines)


def jsonld_image(r: dict[str, Any], base_url: str) -> str | None:
    img = r.get("image")
    if isinstance(img, list):
        img = img[0] if img else None
    if isinstance(img, dict):
        img = img.get("url") or img.get("contentUrl")
    return urljoin(base_url, img) if isinstance(img, str) and img else None


def jsonld_author(r: dict[str, Any]) -> str:
    a = r.get("author")
    if isinstance(a, list):
        a = a[0] if a else None
    return _text(a) if a else ""


def page_text(page: str) -> str:
    """Visible text of a page (fallback when there is no structured recipe)."""
    page = re.sub(r"<(script|style|noscript|svg|nav|footer|header)[^>]*>.*?</\1>", " ", page, flags=re.S | re.I)
    page = re.sub(r"<(br|p|li|h\d|div|tr)[^>]*>", "\n", page, flags=re.I)
    text = htmllib.unescape(re.sub(r"<[^>]+>", " ", page))
    text = re.sub(r"[ \t\xa0]+", " ", text)
    text = re.sub(r"\n\s*\n+", "\n", text)
    return text.strip()[:MAX_TEXT]


def page_title(page: str) -> str:
    m = re.search(r"<title[^>]*>(.*?)</title>", page, re.S | re.I)
    return htmllib.unescape(m.group(1)).strip() if m else ""


def check_url(url: str) -> str:
    url = (url or "").strip()
    if not re.match(r"^https?://", url, re.I):
        url = "https://" + url
    p = urlparse(url)
    if p.scheme not in ("http", "https") or not p.netloc or "." not in p.netloc:
        raise ValueError("Das sieht nicht nach einem Link aus.")
    return url


def validate_draft(source: str) -> list[str]:
    """Hints for the user, e.g. when the AI produced text the parser rejects."""
    try:
        parsed = cooklang.parse(source)
    except cooklang.CooklangError as exc:
        return [f"Der Entwurf enthält einen Formatfehler: {exc}"]
    hints = []
    if not cooklang.ingredients_of(parsed["blocks"]):
        hints.append("Die KI hat keine Zutaten erkannt – bitte prüfen.")
    if "[?]" in source:
        hints.append("Einige Stellen waren unleserlich und sind mit [?] markiert.")
    return hints


# ------------------------------------------------------------------ quality check & repair

_UNIT_WORDS = {"el", "tl", "g", "gr", "gramm", "kg", "ml", "l", "liter", "prise", "prisen", "esslöffel", "teelöffel",
               "stück", "stk", "dose", "becher", "pck", "pck.", "päckchen", "msp", "tasse", "cup", "tbsp", "tsp"}


def quality_problems(source: str, expected_ingredients: list[str] | None = None) -> list[dict[str, str]]:
    """Check an AI draft. Each problem has a text for the AI (repair round) and one for the user."""
    try:
        parsed = cooklang.parse(source)
    except cooklang.CooklangError as exc:
        return [{"ai": f"The Cooklang body cannot be parsed: {exc}. Fix the syntax.",
                 "user": f"Der Entwurf enthält einen Formatfehler: {exc}"}]
    names = [i["name"] for i in cooklang.ingredients_of(parsed["blocks"])]
    problems = []
    if not names:
        problems.append({"ai": "No ingredient is marked with @. Mark every ingredient with its amount.",
                         "user": "Die KI hat keine Zutaten erkannt – bitte prüfen."})
    units = [n for n in names if n.strip().casefold() in _UNIT_WORDS]
    if units:
        problems.append({
            "ai": f"These are units, not ingredients: {', '.join(units)}. Put units inside the braces of the "
                  "real ingredient, e.g. @Öl{2%EL}.",
            "user": f"Einheiten wurden als Zutat erkannt: {', '.join(units)}."})
    if expected_ingredients:
        real = len(names) - len(units)
        need = max(1, int(len(expected_ingredients) * 0.7 + 0.999))
        if real < need:
            problems.append({
                "ai": f"Only {real} ingredients are marked, but the source lists {len(expected_ingredients)}: "
                      + "; ".join(expected_ingredients) + ". Mark every one of them with @ and its amount.",
                "user": f"Nur {real} von {len(expected_ingredients)} Zutaten erkannt – bitte prüfen."})
    return problems


def repair_instructions(instructions: str, body: str, problems: list[dict[str, str]]) -> str:
    issues = "\n".join(f"- {p['ai']}" for p in problems)
    return (f"{instructions}\n\nYOUR PREVIOUS ANSWER (body):\n{body}\n\n"
            f"It has these problems:\n{issues}\nReturn the complete corrected answer (all fields).")


def expected_ingredients(r: dict[str, Any] | None) -> list[str]:
    return [t for t in (_text(i) for i in (r or {}).get("recipeIngredient") or []) if t]
