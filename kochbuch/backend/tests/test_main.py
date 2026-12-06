import httpx
from fastapi.testclient import TestClient

from app.config import Settings
from app.homeassistant import HomeAssistant
from app.main import create_app


def _settings(tmp_path, static=None):
    return Settings(
        version="9.9.9",
        data_dir=tmp_path / "data",
        static_dir=static or tmp_path / "static",
        supervisor_token="secret",
        ha_api_url="http://supervisor/core/api",
    )


def _ha(handler):
    return HomeAssistant("http://supervisor/core/api", "secret", transport=httpx.MockTransport(handler))


def test_health_reports_ha_connection_and_ai_entities(tmp_path):
    seen = {}

    def handler(request: httpx.Request):
        seen["auth"] = request.headers["Authorization"]
        seen["path"] = request.url.path
        return httpx.Response(200, json=[
            {"entity_id": "ai_task.google_ai_task"},
            {"entity_id": "light.kueche"},
        ])

    client = TestClient(create_app(_settings(tmp_path), _ha(handler)))
    body = client.get("/api/health", headers={"X-Ingress-Path": "/api/hassio_ingress/abc"}).json()

    assert body["version"] == "9.9.9"
    assert body["ingress_path"] == "/api/hassio_ingress/abc"
    assert body["data_dir_writable"] is True
    assert body["homeassistant"] == {
        "connected": True, "detail": "Verbunden", "ai_task_entities": ["ai_task.google_ai_task"],
    }
    assert seen == {"auth": "Bearer secret", "path": "/core/api/states"}


def test_health_survives_ha_error(tmp_path):
    client = TestClient(create_app(_settings(tmp_path), _ha(lambda r: httpx.Response(401))))
    ha = client.get("/api/health").json()["homeassistant"]
    assert ha["connected"] is False
    assert "nicht erreichbar" in ha["detail"]


def test_health_without_token(tmp_path):
    settings = _settings(tmp_path)
    object.__setattr__(settings, "supervisor_token", None)
    client = TestClient(create_app(settings))
    assert client.get("/api/health").json()["homeassistant"]["connected"] is False


def test_serves_built_frontend_with_relative_assets(tmp_path):
    static = tmp_path / "static"
    (static / "assets").mkdir(parents=True)
    (static / "index.html").write_text('<script src="./assets/app.js"></script>')
    (static / "assets" / "app.js").write_text("console.log(1)")
    client = TestClient(create_app(_settings(tmp_path, static), _ha(lambda r: httpx.Response(200, json=[]))))

    root = client.get("/")
    assert root.status_code == 200
    assert "./assets/app.js" in root.text  # relative => works under the ingress prefix
    assert client.get("/assets/app.js").text == "console.log(1)"


def test_fallback_page_without_frontend(tmp_path):
    client = TestClient(create_app(_settings(tmp_path), _ha(lambda r: httpx.Response(200, json=[]))))
    assert "Kochbuch läuft" in client.get("/").text
