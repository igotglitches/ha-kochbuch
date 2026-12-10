"""REST API for capturing recipes (link, free text, photos) as drafts."""

from __future__ import annotations

import json
import re
import secrets
from pathlib import Path
from typing import Any

import httpx
from fastapi import APIRouter, HTTPException, UploadFile
from fastapi.responses import FileResponse
from pydantic import BaseModel

from . import capture, cooklang
from .drafts import DraftNotFound, Drafts, normalize_jpeg
from .homeassistant import AIError, HomeAssistant
from .tags import load_tag_groups

MAX_PAGE_BYTES = 5 * 1024 * 1024
MAX_IMAGE_BYTES = 25 * 1024 * 1024
MAX_PHOTOS = 4
USER_AGENT = (
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) "
    "Chrome/140.0 Safari/537.36"
)


class LinkIn(BaseModel):
    url: str


class TextIn(BaseModel):
    text: str


class AISettingsIn(BaseModel):
    entity_id: str | None = None


# ------------------------------------------------------------------ settings.json

def read_settings(data_dir: Path) -> dict[str, Any]:
    try:
        data = json.loads((data_dir / "settings.json").read_text(encoding="utf-8"))
        return data if isinstance(data, dict) else {}
    except (OSError, ValueError):
        return {}


def update_settings(data_dir: Path, **values: Any) -> dict[str, Any]:
    data = read_settings(data_dir)
    for k, v in values.items():
        if v is None:
            data.pop(k, None)
        else:
            data[k] = v
    path = data_dir / "settings.json"
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, indent=1), encoding="utf-8")
    tmp.replace(path)
    return data


# ------------------------------------------------------------------ fallback without AI

_AMOUNT = re.compile(r"^\s*([\d.,/½¼¾⅓⅔\s-]*\d[\d.,/½¼¾⅓⅔]*|[½¼¾⅓⅔])\s*(.*)$")
_UNITS = {"g", "kg", "mg", "ml", "l", "cl", "dl", "el", "tl", "prise", "prisen", "zehe", "zehen", "becher",
          "dose", "dosen", "pck.", "pck", "päckchen", "bund", "stück", "stk.", "msp.", "tasse", "tassen",
          "scheibe", "scheiben", "cup", "cups", "tbsp", "tsp", "oz", "lb"}
_FRACTIONS = {"½": "1/2", "¼": "1/4", "¾": "3/4", "⅓": "1/3", "⅔": "2/3"}


def ingredient_token(line: str) -> str:
    """'500 g Mehl (Type 550)' -> '@Mehl{500%g}(Type 550)'; best effort."""
    line = re.sub(r"\s+", " ", line).strip(" -•*")
    note = ""
    m = re.search(r"\s*\(([^()]+)\)$|,\s+(.+)$", line)  # "(Type 550)" or ", gewürfelt" (not "1,5")
    if m and m.start() > 0:
        note, line = (m.group(1) or m.group(2)).strip(), line[: m.start()].strip()
    amount, unit, name = "", "", line
    m = _AMOUNT.match(line)
    if m:
        amount = m.group(1).strip()
        for k, v in _FRACTIONS.items():
            amount = amount.replace(k, v)
        amount = amount.replace(",", ".").replace(" ", "")
        rest = m.group(2).split(" ", 1)
        if rest and rest[0].lower() in _UNITS and len(rest) > 1:
            unit, name = rest[0], rest[1]
        else:
            name = m.group(2)
    name = re.sub(r"[{}@#~%]", "", name).strip() or "Zutat"
    qty = f"{amount}%{unit}" if amount and unit else amount
    token = f"@{name}{{{qty}}}"
    return token + (f"({note})" if note else "")


def fallback_body(r: dict[str, Any]) -> str:
    ingredients = [capture._text(i) for i in r.get("recipeIngredient") or []]
    steps = capture._instructions(r.get("recipeInstructions"))
    first = "Zutaten bereitstellen: " + ", ".join(ingredient_token(i) for i in ingredients if i) + "."
    return "\n\n".join([first, *[re.sub(r"[@#~]", "", s) for s in steps]])


# ------------------------------------------------------------------ router

def build_capture_router(data_dir: Path, media_dir: Path, ha: HomeAssistant,
                         web: httpx.AsyncBaseTransport | None = None) -> APIRouter:
    r = APIRouter(prefix="/api")
    drafts = Drafts(data_dir)

    def allowed_tags() -> list[str]:
        return [t for g in load_tag_groups(data_dir) for t in g["tags"]]

    def entity() -> str | None:
        return read_settings(data_dir).get("ai_task_entity") or None

    async def run_ai(kind: str, text: str, attachments: list[dict[str, str]] | None = None) -> dict[str, Any]:
        try:
            return await ha.generate_data(
                task_name=f"Kochbuch: Rezept erfassen ({kind})",
                instructions=capture.build_instructions(kind, text, allowed_tags()),
                structure=capture.STRUCTURE,
                attachments=attachments,
                entity_id=entity(),
            )
        except AIError as exc:
            raise HTTPException(502, str(exc))

    def finish(source: str, origin: str, originals: list[bytes] = (), photo: bytes | None = None,
               hints: list[str] | None = None) -> dict:
        all_hints = [*(hints or []), *capture.validate_draft(source)]
        draft_id = drafts.create(source, origin, all_hints, originals, photo)
        return {"draft": draft_id}

    # -------------------------------------------------------------- status & settings

    @r.get("/capture/status")
    async def status() -> dict:
        st = await ha.status()
        return {"available": st.connected and bool(st.ai_task_entities), "detail": st.detail,
                "entities": st.ai_task_entities, "entity": entity()}

    @r.put("/settings/ai")
    def set_ai(body: AISettingsIn) -> dict:
        eid = (body.entity_id or "").strip() or None
        if eid and not eid.startswith("ai_task."):
            raise HTTPException(422, "Bitte eine KI-Task-Entität (ai_task.…) wählen.")
        update_settings(data_dir, ai_task_entity=eid)
        return {"entity": eid}

    # -------------------------------------------------------------- capture

    @r.post("/capture/text")
    async def from_text(body: TextIn) -> dict:
        text = body.text.strip()
        if len(text) < 20:
            raise HTTPException(422, "Bitte etwas mehr Text eingeben – mindestens Zutaten und Zubereitung.")
        data = await run_ai("text", text)
        return finish(capture.draft_from_ai(data, allowed_tags()), "text")

    @r.post("/capture/link")
    async def from_link(body: LinkIn) -> dict:
        try:
            url = capture.check_url(body.url)
        except ValueError as exc:
            raise HTTPException(422, str(exc))
        async with httpx.AsyncClient(follow_redirects=True, timeout=20.0, transport=web,
                                     headers={"User-Agent": USER_AGENT, "Accept-Language": "de-DE,de;q=0.9"}) as client:
            try:
                resp = await client.get(url)
            except httpx.HTTPError as exc:
                raise HTTPException(502, f"Die Seite konnte nicht geladen werden: {exc}")
            if not resp.is_success:
                raise HTTPException(502, f"Die Seite konnte nicht geladen werden (HTTP {resp.status_code}).")
            page = resp.content[:MAX_PAGE_BYTES].decode(resp.encoding or "utf-8", errors="replace")
            recipe = capture.extract_jsonld_recipe(page)
            photo = None
            if recipe:
                img_url = capture.jsonld_image(recipe, str(resp.url))
                if img_url:
                    try:
                        img = await client.get(img_url)
                        if img.is_success and len(img.content) < MAX_IMAGE_BYTES:
                            photo = normalize_jpeg(img.content, 1600)
                    except (httpx.HTTPError, ValueError):
                        photo = None
        extra = {"source": url, "author": capture.jsonld_author(recipe) if recipe else ""}
        if recipe:
            text = capture.jsonld_to_text(recipe)
        else:
            text = f"Seitentitel: {capture.page_title(page)}\n\n{capture.page_text(page)}"
            if len(text) < 200:
                raise HTTPException(422, "Auf der Seite wurde kein Rezept gefunden.")
        try:
            data = await run_ai("link", text)
        except HTTPException:
            if not recipe:
                raise
            # structured data but no AI: simple draft, ingredients listed in the first step
            meta = {"title": capture.recipe_title(recipe) or "Neues Rezept", "status": "gesammelt", **extra}
            source = capture.compose_source({k: v for k, v in meta.items() if v}, fallback_body(recipe))
            return finish(source, "link", photo=photo,
                          hints=["Die KI war nicht erreichbar. Die Zutaten stehen gesammelt im ersten Schritt – "
                                 "bitte bei Bedarf in die passenden Schritte verschieben."])
        return finish(capture.draft_from_ai(data, allowed_tags(), extra), "link", photo=photo)

    @r.post("/capture/photo")
    async def from_photo(files: list[UploadFile]) -> dict:
        if not files:
            raise HTTPException(422, "Bitte mindestens ein Foto wählen.")
        if len(files) > MAX_PHOTOS:
            raise HTTPException(422, f"Höchstens {MAX_PHOTOS} Fotos auf einmal.")
        images = []
        for f in files:
            data = await f.read(MAX_IMAGE_BYTES + 1)
            if len(data) > MAX_IMAGE_BYTES:
                raise HTTPException(413, "Ein Foto ist zu groß (max. 25 MB).")
            try:
                images.append(normalize_jpeg(data))
            except ValueError as exc:
                raise HTTPException(422, f"{f.filename}: {exc}")
        # The AI task reads attachments from Home Assistant's media folder ("My media").
        tmp_dir = media_dir / "kochbuch" / "erfassen"
        token = secrets.token_hex(6)
        paths = []
        try:
            tmp_dir.mkdir(parents=True, exist_ok=True)
            for n, img in enumerate(images, 1):
                p = tmp_dir / f"{token}-{n}.jpg"
                p.write_bytes(img)
                paths.append(p)
        except OSError:
            raise HTTPException(500, "Der Medienordner von Home Assistant ist nicht beschreibbar.")
        attachments = [{"media_content_id": f"media-source://media_source/local/kochbuch/erfassen/{p.name}",
                        "media_content_type": "image/jpeg"} for p in paths]
        try:
            data = await run_ai("photo", "", attachments)
        finally:
            for p in paths:
                p.unlink(missing_ok=True)
        return finish(capture.draft_from_ai(data, allowed_tags()), "photo", originals=images)

    # -------------------------------------------------------------- drafts

    def get_draft(draft_id: str) -> dict:
        try:
            return drafts.get(draft_id)
        except DraftNotFound:
            raise HTTPException(404, "Der Entwurf ist nicht mehr vorhanden.")

    @r.get("/drafts/{draft_id}")
    def draft(draft_id: str) -> dict:
        info = get_draft(draft_id)
        try:
            meta, blocks = cooklang.split_blocks(info["source"])
        except cooklang.CooklangError:
            meta, blocks = None, None
        return {**info, "metadata": meta, "blocks": blocks}

    @r.get("/drafts/{draft_id}/{name}")
    def draft_image(draft_id: str, name: str):
        try:
            return FileResponse(drafts.image(draft_id, name), media_type="image/jpeg")
        except DraftNotFound:
            raise HTTPException(404, "Bild nicht gefunden.")

    @r.delete("/drafts/{draft_id}")
    def discard(draft_id: str) -> dict:
        get_draft(draft_id)
        drafts.delete(draft_id)
        return {"deleted": draft_id}

    return r


def attach_draft(drafts: Drafts, draft_id: str, slug: str, store) -> None:
    """After saving a recipe from a draft: keep the original photos, set the dish photo, drop the draft."""
    try:
        originals, photo = drafts.files(draft_id)
    except DraftNotFound:
        return
    if originals:
        store.add_originals(slug, originals)
    if photo and store.photo_version(slug) is None:
        store.set_photo(slug, photo.read_bytes())
    drafts.delete(draft_id)
