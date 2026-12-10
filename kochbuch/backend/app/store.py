"""File based recipe storage.

Layout below the data directory::

    recipes/<slug>.cook          the recipe (Cooklang with YAML front matter)
    recipes/<slug>/photo.jpg     recipe photo (max 1600 px)
    recipes/<slug>/thumb.jpg     card thumbnail (max 600 px)
    trash/<timestamp>-<slug>.*   deleted recipes (recoverable)
"""

from __future__ import annotations

import io
import re
import shutil
import time
import unicodedata
from pathlib import Path
from typing import Any

import yaml

from . import cooklang
from .scaling import parse_servings, recipe_times
from .tags import canonical_tags, load_tag_groups

STATUSES = ["gesammelt", "ausprobiert", "bewährt", "standard"]
_SLUG_RE = re.compile(r"^[a-z0-9][a-z0-9-]{0,80}$")


class NotFound(LookupError):
    pass


def slugify(title: str) -> str:
    s = title.strip().lower()
    for a, b in (("ä", "ae"), ("ö", "oe"), ("ü", "ue"), ("ß", "ss")):
        s = s.replace(a, b)
    s = unicodedata.normalize("NFKD", s).encode("ascii", "ignore").decode()
    s = re.sub(r"[^a-z0-9]+", "-", s).strip("-")
    return s[:60].strip("-") or "rezept"


def validate_source(source: str) -> dict[str, Any]:
    """Parse and check a recipe; raises CooklangError with a German message."""
    parsed = cooklang.parse(source)
    meta = parsed["metadata"]
    if not str(meta.get("title") or "").strip():
        raise cooklang.CooklangError("Das Rezept braucht einen Titel.")
    status = meta.get("status")
    if status is not None and status not in STATUSES:
        raise cooklang.CooklangError(f"Unbekannter Status „{status}“. Erlaubt: {', '.join(STATUSES)}.")
    return parsed


def ensure_title(source: str, fallback: str) -> str:
    """Give a recipe without title the file name as title (Cooklang convention)."""
    meta, body = cooklang.split_front_matter(source)
    if str(meta.get("title") or "").strip():
        return source
    title_line = yaml.safe_dump({"title": fallback}, allow_unicode=True).strip()
    if source.lstrip("\ufeff").startswith("---"):
        first, rest = source.lstrip("\ufeff").split("\n", 1)
        return f"{first}\n{title_line}\n{rest}"
    return f"---\n{title_line}\n---\n\n{source}"


def normalize_meta(meta: dict[str, Any]) -> dict[str, Any]:
    meta = dict(meta)
    tags = meta.get("tags")
    if isinstance(tags, str):
        meta["tags"] = [t.strip() for t in tags.split(",") if t.strip()]
    if not meta.get("status"):
        meta["status"] = "gesammelt"
    return meta


class RecipeStore:
    def __init__(self, data_dir: Path):
        self.root = data_dir
        self.recipes = data_dir / "recipes"
        self.trash = data_dir / "trash"
        self.recipes.mkdir(parents=True, exist_ok=True)

    # ------------------------------------------------------------ paths

    def _path(self, slug: str) -> Path:
        if not _SLUG_RE.match(slug):
            raise NotFound(slug)
        return self.recipes / f"{slug}.cook"

    def media_dir(self, slug: str) -> Path:
        self._path(slug)
        return self.recipes / slug

    def exists(self, slug: str) -> bool:
        return self._path(slug).is_file()

    # ------------------------------------------------------------ read

    def read(self, slug: str) -> str:
        path = self._path(slug)
        if not path.is_file():
            raise NotFound(slug)
        return path.read_text(encoding="utf-8")

    def photo_version(self, slug: str) -> int | None:
        photo = self.media_dir(slug) / "photo.jpg"
        return int(photo.stat().st_mtime) if photo.is_file() else None

    def summaries(self) -> list[dict[str, Any]]:
        out = []
        groups = load_tag_groups(self.root)
        for path in sorted(self.recipes.glob("*.cook")):
            slug = path.stem
            try:
                parsed = cooklang.parse(path.read_text(encoding="utf-8"))
            except cooklang.CooklangError as exc:
                out.append({"slug": slug, "title": slug, "error": str(exc), "tags": [], "status": "gesammelt",
                            "ingredients": [], "photo_version": None})
                continue
            meta = parsed["metadata"]
            times = recipe_times(meta)
            tags = canonical_tags(meta.get("tags"), groups)
            out.append({
                "slug": slug,
                "title": str(meta.get("title") or slug),
                "status": meta.get("status") or "gesammelt",
                "tags": tags,
                "servings": parse_servings(meta.get("servings")),
                "active_minutes": times["active"],
                "total_minutes": times["total"],
                "ingredients": sorted({i["name"] for i in cooklang.ingredients_of(parsed["blocks"])}),
                "photo_version": self.photo_version(slug),
                "modified": int(path.stat().st_mtime),
            })
        return out

    # ------------------------------------------------------------ write

    def _unique_slug(self, title: str) -> str:
        base = slugify(title)
        slug, n = base, 2
        while self._path(slug).exists():
            slug, n = f"{base}-{n}", n + 1
        return slug

    def create(self, source: str) -> str:
        parsed = validate_source(source)
        slug = self._unique_slug(str(parsed["metadata"]["title"]))
        self._write(slug, source)
        return slug

    def save(self, slug: str, source: str) -> None:
        if not self.exists(slug):
            raise NotFound(slug)
        validate_source(source)
        self._write(slug, source)

    def _write(self, slug: str, source: str) -> None:
        path = self._path(slug)
        tmp = path.with_suffix(".cook.tmp")
        tmp.write_text(source if source.endswith("\n") else source + "\n", encoding="utf-8", newline="\n")
        tmp.replace(path)

    def delete(self, slug: str) -> None:
        if not self._path(slug).is_file():
            raise NotFound(slug)
        self._to_trash(slug)

    # ------------------------------------------------------------ import

    def import_recipe(self, filename: str, data: bytes, overwrite: bool = False) -> dict[str, Any]:
        """Import one .cook file. Never overwrites unless asked; then the old file goes to the trash."""
        stem = Path(filename).stem
        try:
            source = data.decode("utf-8-sig")
        except UnicodeDecodeError:
            source = data.decode("cp1252")
        source = source.replace("\r\n", "\n")
        source = ensure_title(source, stem)
        parsed = validate_source(source)
        slug = slugify(str(parsed["metadata"]["title"]))
        if self.exists(slug):
            if self.read(slug) == (source if source.endswith("\n") else source + "\n"):
                return {"status": "unverändert", "slug": slug}
            if not overwrite:
                return {"status": "übersprungen", "slug": slug,
                        "message": "Ein Rezept mit diesem Titel gibt es schon (nicht überschrieben)."}
            self._to_trash(slug, keep_media=True)
            self._write(slug, source)
            return {"status": "überschrieben", "slug": slug}
        self._write(slug, source)
        return {"status": "importiert", "slug": slug}

    def _to_trash(self, slug: str, keep_media: bool = False) -> None:
        path = self._path(slug)
        self.trash.mkdir(parents=True, exist_ok=True)
        stamp = time.strftime("%Y%m%d-%H%M%S")
        shutil.copy2(path, self.trash / f"{stamp}-{slug}.cook")
        if not keep_media:
            path.unlink()
            media = self.recipes / slug
            if media.is_dir():
                shutil.move(str(media), self.trash / f"{stamp}-{slug}")

    def add_originals(self, slug: str, files: list[Path]) -> None:
        """Keep the photos a recipe was read from (original-1.jpg, original-2.jpg …)."""
        media = self.media_dir(slug)
        media.mkdir(exist_ok=True)
        start = self.originals_count(slug)
        for n, f in enumerate(files, start + 1):
            shutil.copy2(f, media / f"original-{n}.jpg")

    def originals_count(self, slug: str) -> int:
        media = self.media_dir(slug)
        return len(list(media.glob("original-*.jpg"))) if media.is_dir() else 0

    def set_photo(self, slug: str, data: bytes) -> int:
        from PIL import Image, ImageOps

        if not self.exists(slug):
            raise NotFound(slug)
        try:
            img = Image.open(io.BytesIO(data))
            img = ImageOps.exif_transpose(img).convert("RGB")
        except Exception as exc:  # noqa: BLE001 - any decoder error means "not an image"
            raise ValueError("Die Datei ist kein lesbares Bild.") from exc
        media = self.media_dir(slug)
        media.mkdir(exist_ok=True)
        for name, size in (("photo.jpg", 1600), ("thumb.jpg", 600)):
            copy = img.copy()
            copy.thumbnail((size, size))
            copy.save(media / name, "JPEG", quality=85, optimize=True)
        return self.photo_version(slug) or 0
