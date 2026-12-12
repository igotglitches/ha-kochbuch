"""FastAPI entry point.

All frontend URLs are relative, so the app works behind the Home Assistant
ingress proxy (which strips the /api/hassio_ingress/<token> prefix) as well as
when opened directly during development.
"""

from __future__ import annotations

from fastapi import FastAPI, Request
from fastapi.responses import FileResponse, HTMLResponse
from fastapi.staticfiles import StaticFiles

from .capture_api import build_capture_router
from .config import Settings
from .homeassistant import HomeAssistant
from .recipes_api import build_router
from .shopping_api import build_shopping_router
from .store import RecipeStore


def create_app(settings: Settings | None = None, ha: HomeAssistant | None = None,
               web_transport=None) -> FastAPI:
    settings = settings or Settings()
    ha = ha or HomeAssistant(settings.ha_api_url, settings.supervisor_token)

    app = FastAPI(title="Kochbuch", version=settings.version, docs_url=None, redoc_url=None)
    app.include_router(build_router(RecipeStore(settings.data_dir)))
    app.include_router(build_capture_router(settings.data_dir, settings.media_dir, ha, web_transport))
    app.include_router(build_shopping_router(RecipeStore(settings.data_dir), settings.data_dir, ha))

    @app.get("/api/health")
    async def health(request: Request) -> dict:
        status = await ha.status()
        return {
            "status": "ok",
            "version": settings.version,
            "ingress_path": request.headers.get("X-Ingress-Path", ""),
            "data_dir_writable": _writable(settings),
            "homeassistant": {
                "connected": status.connected,
                "detail": status.detail,
                "ai_task_entities": status.ai_task_entities,
            },
        }

    index = settings.static_dir / "index.html"
    assets = settings.static_dir / "assets"
    if assets.is_dir():
        app.mount("/assets", StaticFiles(directory=assets), name="assets")

    @app.get("/", response_class=HTMLResponse, include_in_schema=False)
    async def root():
        if index.is_file():
            return FileResponse(index, headers={"Cache-Control": "no-cache"})
        return HTMLResponse("<h1>Kochbuch läuft</h1><p>Frontend nicht gebaut.</p>")

    return app


def _writable(settings: Settings) -> bool:
    try:
        settings.data_dir.mkdir(parents=True, exist_ok=True)
        probe = settings.data_dir / ".write-test"
        probe.write_text("ok")
        probe.unlink()
        return True
    except OSError:
        return False

