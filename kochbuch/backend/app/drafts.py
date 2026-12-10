"""Drafts from capturing: kept until the user saves (or discards) them.

Layout::

    drafts/<id>/draft.json      {"source": cooklang text, "origin": "link"|"text"|"photo", "hints": [...], "created": ts}
    drafts/<id>/original-N.jpg  photos the recipe was read from (kept with the recipe)
    drafts/<id>/photo.jpg       dish photo found on the web page
"""

from __future__ import annotations

import io
import json
import re
import secrets
import shutil
import time
from pathlib import Path
from typing import Any

MAX_AGE_DAYS = 14
_ID_RE = re.compile(r"^[a-f0-9]{16}$")


class DraftNotFound(LookupError):
    pass


def normalize_jpeg(data: bytes, max_size: int = 2000, quality: int = 85) -> bytes:
    """Any image -> upright RGB JPEG, longest side at most ``max_size``."""
    from PIL import Image, ImageOps

    try:
        img = Image.open(io.BytesIO(data))
        img = ImageOps.exif_transpose(img).convert("RGB")
    except Exception as exc:  # noqa: BLE001 - any decoder error means "not an image"
        raise ValueError("Die Datei ist kein lesbares Bild.") from exc
    img.thumbnail((max_size, max_size))
    out = io.BytesIO()
    img.save(out, "JPEG", quality=quality, optimize=True)
    return out.getvalue()


class Drafts:
    def __init__(self, data_dir: Path):
        self.root = data_dir / "drafts"

    def _dir(self, draft_id: str) -> Path:
        if not _ID_RE.match(draft_id or ""):
            raise DraftNotFound(draft_id)
        d = self.root / draft_id
        if not (d / "draft.json").is_file():
            raise DraftNotFound(draft_id)
        return d

    def create(self, source: str, origin: str, hints: list[str], originals: list[bytes] = (),
               photo: bytes | None = None) -> str:
        self.cleanup()
        draft_id = secrets.token_hex(8)
        d = self.root / draft_id
        d.mkdir(parents=True)
        for n, data in enumerate(originals, 1):
            (d / f"original-{n}.jpg").write_bytes(data)
        if photo:
            (d / "photo.jpg").write_bytes(photo)
        (d / "draft.json").write_text(json.dumps(
            {"source": source, "origin": origin, "hints": hints, "created": int(time.time())},
            ensure_ascii=False), encoding="utf-8")
        return draft_id

    def get(self, draft_id: str) -> dict[str, Any]:
        d = self._dir(draft_id)
        info = json.loads((d / "draft.json").read_text(encoding="utf-8"))
        info["id"] = draft_id
        info["originals"] = len(list(d.glob("original-*.jpg")))
        info["has_photo"] = (d / "photo.jpg").is_file()
        return info

    def image(self, draft_id: str, name: str) -> Path:
        if not re.fullmatch(r"original-\d+\.jpg|photo\.jpg", name):
            raise DraftNotFound(name)
        path = self._dir(draft_id) / name
        if not path.is_file():
            raise DraftNotFound(name)
        return path

    def files(self, draft_id: str) -> tuple[list[Path], Path | None]:
        d = self._dir(draft_id)
        originals = sorted(d.glob("original-*.jpg"), key=lambda p: int(p.stem.split("-")[1]))
        photo = d / "photo.jpg"
        return originals, photo if photo.is_file() else None

    def delete(self, draft_id: str) -> None:
        shutil.rmtree(self._dir(draft_id), ignore_errors=True)

    def cleanup(self, max_age_days: int = MAX_AGE_DAYS) -> None:
        if not self.root.is_dir():
            return
        limit = time.time() - max_age_days * 86400
        for d in self.root.iterdir():
            if d.is_dir() and d.stat().st_mtime < limit:
                shutil.rmtree(d, ignore_errors=True)
