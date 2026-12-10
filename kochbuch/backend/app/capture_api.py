"""REST API for capturing recipes (link, free text, photos) as drafts."""

from __future__ import annotations

import asyncio
import json
import logging
import re
import secrets
import time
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
log = logging.getLogger(__name__)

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

class CaptureError(Exception):
    """Ends a capture job with a German message for the user."""


def build_capture_router(data_dir: Path, media_dir: Path, ha: HomeAssistant,
                         web: httpx.AsyncBaseTransport | None = None) -> APIRouter:
    r = APIRouter(prefix="/api")
    drafts = Drafts(data_dir)
    # Capturing runs as a background job: the AI may need minutes when it is overloaded, and an
    # iPhone pauses the page meanwhile. The page polls the job; the result is a saved draft.
    jobs: dict[str, dict[str, Any]] = {}
    tasks: set[asyncio.Task] = set()

    def allowed_tags() -> list[str]:
        return [t for g in load_tag_groups(data_dir) for t in g["tags"]]

    def entity() -> str | None:
        return read_settings(data_dir).get("ai_task_entity") or None

    def start(work) -> dict:
        now = time.time()
        for old in [k for k, j in jobs.items() if now - j["created"] > 3600]:
            jobs.pop(old, None)
        job_id = secrets.token_hex(8)
        job: dict[str, Any] = {"state": "running", "step": "Die KI liest das Rezept …", "draft": None,
                               "message": "", "fallback": None, "created": now}
        jobs[job_id] = job

        async def runner():
            try:
                job["draft"] = await work(job)
                job["state"] = "done"
            except CaptureError as exc:
                job.update(state="error", message=str(exc))
            except Exception as exc:  # noqa: BLE001 - report anything to the page instead of hanging
                log.exception("capture job failed")
                job.update(state="error", message=f"Unerwarteter Fehler: {exc}")

        task = asyncio.create_task(runner())
        tasks.add(task)
        task.add_done_callback(tasks.discard)
        return {"job": job_id}

    async def targets() -> list[str | None]:
        """Chosen AI first, every other ai_task entity as stand-in when it is overloaded."""
        chosen = entity()
        others = (await ha.status()).ai_task_entities
        if chosen:
            return [chosen, *[e for e in others if e != chosen]]
        return others or [None]

    async def ask_ai(job: dict, kind: str, instructions: str, attachments=None) -> dict[str, Any]:
        def waiting(n: int, rounds: int, delay: float) -> None:
            job["step"] = (f"Die KI ist gerade überlastet – neuer Versuch in {int(delay)} Sekunden "
                           f"({n}. von {rounds} Versuchen).")
        try:
            data = await ha.generate_data(
                task_name=f"Kochbuch: Rezept erfassen ({kind})", instructions=instructions,
                structure=capture.STRUCTURE, attachments=attachments,
                entity_ids=await targets(), on_wait=waiting)
        except AIError as exc:
            raise CaptureError(str(exc))
        job["step"] = "Die KI liest das Rezept …"
        return data

    async def ai_draft(job: dict, kind: str, text: str, attachments=None, extra=None,
                       expected: list[str] | None = None) -> tuple[str, list[str]]:
        """AI answer -> draft source; one repair round when the check finds problems."""
        instructions = capture.build_instructions(kind, text, allowed_tags())
        data = await ask_ai(job, kind, instructions, attachments)
        source = capture.draft_from_ai(data, allowed_tags(), extra)
        problems = capture.quality_problems(source, expected)
        if problems:
            job["step"] = "Die KI überprüft ihr Ergebnis …"
            try:
                data2 = await ask_ai(job, kind, capture.repair_instructions(instructions, str(data.get("body")), problems),
                                     attachments)
                source2 = capture.draft_from_ai(data2, allowed_tags(), extra)
                problems2 = capture.quality_problems(source2, expected)
                if len(problems2) <= len(problems):
                    source, problems = source2, problems2
            except CaptureError:
                pass  # keep the first answer, the hints tell the user what to check
        hints = [p["user"] for p in problems]
        if "[?]" in source:
            hints.append("Einige Stellen waren unleserlich und sind mit [?] markiert.")
        return source, hints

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

    # -------------------------------------------------------------- jobs

    @r.get("/capture/jobs/{job_id}")
    def job_state(job_id: str) -> dict:
        job = jobs.get(job_id)
        if not job:
            raise HTTPException(404, "Dieser Auftrag ist nicht mehr bekannt – bitte noch einmal starten.")
        return {k: job[k] for k in ("state", "step", "draft", "message")} | {"can_fallback": bool(job["fallback"])}

    @r.post("/capture/jobs/{job_id}/fallback")
    def use_fallback(job_id: str) -> dict:
        """Draft without AI from the page's structured data (only offered for links with schema.org data)."""
        job = jobs.get(job_id)
        if not job or not job["fallback"]:
            raise HTTPException(404, "Für diesen Auftrag gibt es keinen Entwurf ohne KI.")
        source, photo = job["fallback"]
        draft_id = drafts.create(source, "link", [
            "Ohne KI erstellt: Die Zutaten stehen gesammelt im ersten Schritt – bitte in die passenden Schritte "
            "verschieben.", *capture.validate_draft(source)], photo=photo)
        return {"draft": draft_id}

    # -------------------------------------------------------------- capture

    @r.post("/capture/text", status_code=202)
    async def from_text(body: TextIn) -> dict:
        text = body.text.strip()
        if len(text) < 20:
            raise HTTPException(422, "Bitte etwas mehr Text eingeben – mindestens Zutaten und Zubereitung.")

        async def work(job):
            source, hints = await ai_draft(job, "text", text)
            return drafts.create(source, "text", hints)

        return start(work)

    @r.post("/capture/link", status_code=202)
    async def from_link(body: LinkIn) -> dict:
        try:
            url = capture.check_url(body.url)
        except ValueError as exc:
            raise HTTPException(422, str(exc))

        async def work(job):
            job["step"] = "Die Seite wird geladen …"
            async with httpx.AsyncClient(follow_redirects=True, timeout=20.0, transport=web,
                                         headers={"User-Agent": USER_AGENT, "Accept-Language": "de-DE,de;q=0.9"}) as client:
                try:
                    resp = await client.get(url)
                except httpx.HTTPError as exc:
                    raise CaptureError(f"Die Seite konnte nicht geladen werden: {exc}")
                if not resp.is_success:
                    raise CaptureError(f"Die Seite konnte nicht geladen werden (HTTP {resp.status_code}).")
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
                meta = {"title": capture.recipe_title(recipe) or "Neues Rezept", "status": "gesammelt", **extra}
                job["fallback"] = (capture.compose_source({k: v for k, v in meta.items() if v}, fallback_body(recipe)),
                                   photo)
            else:
                text = f"Seitentitel: {capture.page_title(page)}\n\n{capture.page_text(page)}"
                if len(text) < 200:
                    raise CaptureError("Auf der Seite wurde kein Rezept gefunden.")
            job["step"] = "Die KI liest das Rezept …"
            source, hints = await ai_draft(job, "link", text, extra=extra,
                                           expected=capture.expected_ingredients(recipe))
            return drafts.create(source, "link", hints, photo=photo)

        return start(work)

    @r.post("/capture/photo", status_code=202)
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

        async def work(job):
            try:
                source, hints = await ai_draft(job, "photo", "", attachments)
            finally:
                for p in paths:
                    p.unlink(missing_ok=True)
            return drafts.create(source, "photo", hints, originals=images)

        return start(work)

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
