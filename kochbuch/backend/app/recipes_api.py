"""REST API for recipes."""

from __future__ import annotations

from pathlib import Path
from typing import Any

from fastapi import APIRouter, HTTPException, UploadFile
from fastapi.responses import FileResponse
from pydantic import BaseModel

from . import cooklang
from .capture_api import attach_draft
from .drafts import Drafts
from .pins import Pins
from .samples import SAMPLES
from .scaling import format_duration, has_imperial, recipe_times, scale_recipe, timer_minutes
from .store import STATUSES, NotFound, RecipeStore, normalize_meta, slugify
from .tags import canonical_tags, load_tag_groups

MAX_PHOTO_BYTES = 25 * 1024 * 1024
IMAGE_EXTS = {".jpg", ".jpeg", ".png", ".webp", ".gif", ".heic"}


class Block(BaseModel):
    type: str
    text: str = ""


class RecipeIn(BaseModel):
    """Either raw ``source`` or structured ``metadata`` + ``blocks``."""

    source: str | None = None
    metadata: dict[str, Any] | None = None
    blocks: list[Block] | None = None
    draft: str | None = None  # created from a capture draft: take over its photos

    def to_source(self, groups: list[dict[str, Any]]) -> str:
        if self.source is not None:
            return self.source
        if self.metadata is None:
            raise HTTPException(422, "Rezept fehlt (source oder metadata/blocks).")
        blocks = [b.model_dump() for b in self.blocks or []]
        for b in blocks:
            if b["type"] not in ("step", "section", "note"):
                raise HTTPException(422, f"Unbekannter Blocktyp {b['type']!r}.")
        meta = normalize_meta(self.metadata)
        if "tags" in meta:
            meta["tags"] = canonical_tags(meta["tags"], groups)
        return cooklang.compose(meta, blocks)


class StepText(BaseModel):
    text: str


class IngredientToken(BaseModel):
    name: str
    amount: str = ""
    unit: str = ""
    note: str = ""
    fixed: bool = False
    optional: bool = False


def build_router(store: RecipeStore) -> APIRouter:
    r = APIRouter(prefix="/api")

    pins = Pins(store.root)
    drafts = Drafts(store.root)

    def not_found(slug: str) -> HTTPException:
        return HTTPException(404, f"Rezept „{slug}“ nicht gefunden.")

    def exists(slug: str) -> bool:
        try:
            return store.exists(slug)
        except NotFound:  # invalid slug
            return False

    def existing_pins() -> list[str]:
        return [s for s in pins.load() if exists(s)]

    @r.get("/recipes")
    def list_recipes() -> dict:
        return {"recipes": store.summaries(), "statuses": STATUSES, "tag_groups": load_tag_groups(store.root),
                "pinned": existing_pins()}

    @r.get("/pins")
    def get_pins() -> dict:
        return {"pinned": existing_pins()}

    @r.put("/pins/{slug}")
    def pin(slug: str) -> dict:
        if not exists(slug):
            raise not_found(slug)
        pins.add(slug)
        return {"pinned": existing_pins()}

    @r.delete("/pins/{slug}")
    def unpin(slug: str) -> dict:
        pins.remove(slug)
        return {"pinned": existing_pins()}

    @r.delete("/pins")
    def clear_pins() -> dict:
        pins.clear()
        return {"pinned": []}

    @r.get("/tags")
    def tags() -> dict:
        used = sorted({t for s in store.summaries() for t in s["tags"]})
        return {"tag_groups": load_tag_groups(store.root), "tags": used}

    @r.get("/recipes/{slug}")
    def get_recipe(slug: str, servings: float | None = None, form: str | None = None,
                   units: str = "original") -> dict:
        try:
            source = store.read(slug)
        except NotFound:
            raise not_found(slug)
        try:
            parsed = cooklang.parse(source)
        except cooklang.CooklangError as exc:
            raise HTTPException(422, str(exc))
        scaled = scale_recipe(parsed, servings=servings, form=form, metric=units == "metric")
        imperial = has_imperial(parsed)
        meta = scaled["metadata"]
        timer_total = sum(
            timer_minutes(i) or 0 for b in scaled["blocks"] if b["type"] == "step"
            for i in b["items"] if i["type"] == "timer"
        )
        times = recipe_times(meta)
        return {
            "slug": slug,
            "title": str(meta.get("title") or slug),
            "status": meta.get("status") or "gesammelt",
            "tags": canonical_tags(meta.get("tags"), load_tag_groups(store.root)),
            "source": meta.get("source") or "",
            "author": str(meta.get("author") or ""),
            "metadata": meta,
            "times": {
                **times,
                "active_label": format_duration(times["active"]),
                "cook_label": format_duration(times["cook"]),
                "total_label": format_duration(times["total"]),
                "timers_minutes": round(timer_total),
            },
            "scaling": scaled["scaling"],
            "ingredients": scaled["ingredients"],
            "cookware": cooklang.cookware_of(scaled["blocks"]),
            "blocks": scaled["blocks"],
            "photo_version": store.photo_version(slug),
            "originals": store.originals_count(slug),
            "has_imperial": imperial,
        }

    @r.get("/recipes/{slug}/edit")
    def get_for_edit(slug: str) -> dict:
        try:
            source = store.read(slug)
        except NotFound:
            raise not_found(slug)
        try:
            meta, blocks = cooklang.split_blocks(source)
            if "tags" in meta:
                meta["tags"] = canonical_tags(meta["tags"], load_tag_groups(store.root))
        except cooklang.CooklangError as exc:
            # still allow fixing the raw text
            return {"slug": slug, "source": source, "metadata": None, "blocks": None, "error": str(exc)}
        return {"slug": slug, "source": source, "metadata": meta, "blocks": blocks}

    @r.post("/recipes", status_code=201)
    def create_recipe(body: RecipeIn) -> dict:
        try:
            slug = store.create(body.to_source(load_tag_groups(store.root)))
        except cooklang.CooklangError as exc:
            raise HTTPException(422, str(exc))
        if body.draft:
            attach_draft(drafts, body.draft, slug, store)
        return {"slug": slug}

    @r.put("/recipes/{slug}")
    def save_recipe(slug: str, body: RecipeIn) -> dict:
        try:
            store.save(slug, body.to_source(load_tag_groups(store.root)))
        except NotFound:
            raise not_found(slug)
        except cooklang.CooklangError as exc:
            raise HTTPException(422, str(exc))
        return {"slug": slug}

    @r.delete("/recipes/{slug}")
    def delete_recipe(slug: str) -> dict:
        try:
            store.delete(slug)
        except NotFound:
            raise not_found(slug)
        return {"deleted": slug}

    @r.get("/recipes/{slug}/photo")
    def get_photo(slug: str, size: str = "full"):
        try:
            media = store.media_dir(slug)
        except NotFound:
            raise not_found(slug)
        path = media / ("thumb.jpg" if size == "thumb" else "photo.jpg")
        if not path.is_file():
            raise HTTPException(404, "Kein Foto.")
        return FileResponse(path, media_type="image/jpeg", headers={"Cache-Control": "max-age=31536000"})

    @r.get("/recipes/{slug}/original/{n}")
    def get_original(slug: str, n: int):
        try:
            path = store.media_dir(slug) / f"original-{n}.jpg"
        except NotFound:
            raise not_found(slug)
        if not path.is_file():
            raise HTTPException(404, "Keine Vorlage.")
        return FileResponse(path, media_type="image/jpeg", headers={"Cache-Control": "max-age=31536000"})

    @r.post("/recipes/{slug}/photo")
    async def upload_photo(slug: str, file: UploadFile) -> dict:
        data = await file.read(MAX_PHOTO_BYTES + 1)
        if len(data) > MAX_PHOTO_BYTES:
            raise HTTPException(413, "Das Foto ist zu groß (max. 25 MB).")
        try:
            version = store.set_photo(slug, data)
        except NotFound:
            raise not_found(slug)
        except ValueError as exc:
            raise HTTPException(422, str(exc))
        return {"photo_version": version}

    @r.post("/import")
    async def import_files(files: list[UploadFile], overwrite: bool = False) -> dict:
        """Import .cook files; images named like a recipe file become its photo."""
        results = []
        by_stem: dict[str, str] = {}
        images = []
        for f in files:
            name = f.filename or "datei"
            data = await f.read(MAX_PHOTO_BYTES + 1)
            ext = Path(name).suffix.lower()
            if len(data) > MAX_PHOTO_BYTES:
                results.append({"file": name, "status": "fehler", "message": "Datei zu groß (max. 25 MB)."})
            elif ext in IMAGE_EXTS:
                images.append((name, data))
            elif ext in (".cook", ".txt", ".md", ""):
                try:
                    res = store.import_recipe(name, data, overwrite=overwrite)
                    by_stem[Path(name).stem.lower()] = res["slug"]
                    results.append({"file": name, **res})
                except (cooklang.CooklangError, UnicodeDecodeError) as exc:
                    results.append({"file": name, "status": "fehler", "message": str(exc)})
            else:
                results.append({"file": name, "status": "fehler", "message": "Unbekannter Dateityp."})
        for name, data in images:
            stem = Path(name).stem.lower()
            slug = by_stem.get(stem) or slugify(Path(name).stem)
            if not store.exists(slug):
                results.append({"file": name, "status": "fehler",
                                "message": "Kein Rezept mit gleichem Dateinamen gefunden."})
                continue
            try:
                store.set_photo(slug, data)
                results.append({"file": name, "status": "foto", "slug": slug})
            except ValueError as exc:
                results.append({"file": name, "status": "fehler", "message": str(exc)})
        return {"results": results}

    @r.post("/samples")
    def create_samples() -> dict:
        created = []
        for slug, source in SAMPLES.items():
            if not store.exists(slug):
                store._write(slug, source)
                created.append(slug)
        return {"created": created}

    # ---------------------------------------------------- editor helpers

    @r.post("/cooklang/preview")
    def preview(body: StepText) -> dict:
        return {"items": cooklang.parse_step(body.text)}

    @r.post("/cooklang/compose")
    def compose(body: RecipeIn) -> dict:
        return {"source": body.to_source(load_tag_groups(store.root))}

    @r.post("/cooklang/split")
    def split(body: StepText) -> dict:
        try:
            meta, blocks = cooklang.split_blocks(body.text)
        except cooklang.CooklangError as exc:
            raise HTTPException(422, str(exc))
        return {"metadata": meta, "blocks": blocks}

    @r.post("/cooklang/ingredient")
    def ingredient_token(body: IngredientToken) -> dict:
        return {"token": cooklang.make_ingredient_token(**body.model_dump())}

    return r

