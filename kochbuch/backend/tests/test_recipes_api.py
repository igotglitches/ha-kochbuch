import io

import httpx
import pytest
from fastapi.testclient import TestClient
from PIL import Image

from app.config import Settings
from app.homeassistant import HomeAssistant
from app.main import create_app
from app.store import RecipeStore, slugify


@pytest.fixture
def client(tmp_path):
    settings = Settings(version="t", data_dir=tmp_path, static_dir=tmp_path / "static",
                        supervisor_token=None, ha_api_url="http://x")
    return TestClient(create_app(settings, HomeAssistant("http://x", None)))


SRC = "---\ntitle: Grießbrei\nstatus: gesammelt\nservings: 2\ntags: [süß]\nactive time: 10 min\ntotal time: 15 min\n---\n\nKoche @Milch{500%ml} mit @Grieß{60%g}.\n"


def test_slugify():
    assert slugify("Grießbrei à la Öma!") == "griessbrei-a-la-oema"
    assert slugify("???") == "rezept"


def test_create_list_get(client):
    slug = client.post("/api/recipes", json={"source": SRC}).json()["slug"]
    assert slug == "griessbrei"
    listing = client.get("/api/recipes").json()
    assert listing["statuses"] == ["gesammelt", "ausprobiert", "bewährt", "standard"]
    card = listing["recipes"][0]
    assert card["title"] == "Grießbrei" and card["active_minutes"] == 10 and card["total_minutes"] == 15
    assert card["ingredients"] == ["Grieß", "Milch"]
    r = client.get(f"/api/recipes/{slug}", params={"servings": 4}).json()
    assert r["scaling"]["factor"] == 2
    assert [i["quantity"] for i in r["ingredients"]] == ["1 l", "120 g"]
    assert r["times"]["active_label"] == "10 Min."


def test_duplicate_titles_get_unique_slugs(client):
    a = client.post("/api/recipes", json={"source": SRC}).json()["slug"]
    b = client.post("/api/recipes", json={"source": SRC}).json()["slug"]
    assert (a, b) == ("griessbrei", "griessbrei-2")


def test_structured_save_and_edit_roundtrip(client):
    slug = client.post("/api/recipes", json={"source": SRC}).json()["slug"]
    edit = client.get(f"/api/recipes/{slug}/edit").json()
    edit["metadata"]["tags"] = "süß, schnell"
    edit["blocks"].append({"type": "note", "text": "Mit Zimt."})
    assert client.put(f"/api/recipes/{slug}", json={"metadata": edit["metadata"], "blocks": edit["blocks"]}).status_code == 200
    again = client.get(f"/api/recipes/{slug}/edit").json()
    assert again["metadata"]["tags"] == ["süß", "schnell"]
    assert again["blocks"][-1] == {"type": "note", "text": "Mit Zimt."}


def test_validation_errors_are_german(client):
    r = client.post("/api/recipes", json={"source": "Nur Text ohne Titel"})
    assert r.status_code == 422 and "Titel" in r.json()["detail"]
    r = client.post("/api/recipes", json={"source": "---\ntitle: X\nstatus: lecker\n---\n"})
    assert r.status_code == 422 and "Status" in r.json()["detail"]
    r = client.post("/api/recipes", json={"metadata": {"title": "X"}, "blocks": [{"type": "bild", "text": ""}]})
    assert r.status_code == 422


def test_new_recipe_defaults_to_status_gesammelt(client):
    slug = client.post("/api/recipes", json={"metadata": {"title": "Neu"}, "blocks": [{"type": "step", "text": "A"}]}).json()["slug"]
    assert client.get(f"/api/recipes/{slug}").json()["status"] == "gesammelt"


def test_path_traversal_rejected(client):
    assert client.get("/api/recipes/..%2F..%2Fetc").status_code == 404
    assert client.get("/api/recipes/UPPER").status_code == 404


def test_delete_moves_to_trash(client, tmp_path):
    slug = client.post("/api/recipes", json={"source": SRC}).json()["slug"]
    assert client.delete(f"/api/recipes/{slug}").status_code == 200
    assert client.get(f"/api/recipes/{slug}").status_code == 404
    assert len(list((tmp_path / "trash").glob("*griessbrei.cook"))) == 1


def test_photo_upload_resizes_and_serves(client):
    slug = client.post("/api/recipes", json={"source": SRC}).json()["slug"]
    buf = io.BytesIO()
    Image.new("RGB", (3000, 2000), "orange").save(buf, "PNG")
    r = client.post(f"/api/recipes/{slug}/photo", files={"file": ("x.png", buf.getvalue(), "image/png")})
    assert r.status_code == 200 and r.json()["photo_version"]
    full = Image.open(io.BytesIO(client.get(f"/api/recipes/{slug}/photo").content))
    thumb = Image.open(io.BytesIO(client.get(f"/api/recipes/{slug}/photo?size=thumb").content))
    assert max(full.size) == 1600 and max(thumb.size) == 600
    assert client.get("/api/recipes").json()["recipes"][0]["photo_version"]


def test_photo_rejects_non_images(client):
    slug = client.post("/api/recipes", json={"source": SRC}).json()["slug"]
    r = client.post(f"/api/recipes/{slug}/photo", files={"file": ("x.jpg", b"nope", "image/jpeg")})
    assert r.status_code == 422


def test_samples_are_valid_and_idempotent(client):
    created = client.post("/api/samples").json()["created"]
    assert len(created) == 4
    assert client.post("/api/samples").json()["created"] == []
    for slug in created:
        r = client.get(f"/api/recipes/{slug}")
        assert r.status_code == 200, slug
        assert r.json()["ingredients"], slug
    cake = client.get("/api/recipes/ruehrkuchen", params={"form": "rund 20"}).json()
    assert cake["scaling"]["base_form"]["d"] == 26
    us = client.get("/api/recipes/american-pancakes", params={"units": "metric"}).json()
    assert any(i["unit"] == "ml" for i in us["ingredients"])
    assert us["has_imperial"] is True
    assert cake["has_imperial"] is False


def test_editor_helpers(client):
    items = client.post("/api/cooklang/preview", json={"text": "Mit @Salz{1%Prise}"}).json()["items"]
    assert items[1]["name"] == "Salz" and items[1]["start"] == 4
    tok = client.post("/api/cooklang/ingredient", json={"name": "Mehl", "amount": "200", "unit": "g"}).json()
    assert tok["token"] == "@Mehl{200%g}"
    split = client.post("/api/cooklang/split", json={"text": SRC}).json()
    src = client.post("/api/cooklang/compose", json=split).json()["source"]
    assert "@Milch{500%ml}" in src and src.startswith("---\ntitle: Grießbrei")


def test_broken_file_is_listed_and_editable_raw(client, tmp_path):
    (tmp_path / "recipes" / "kaputt.cook").write_text("---\ntitle: [x\n---\n", encoding="utf-8")
    card = client.get("/api/recipes").json()["recipes"][0]
    assert card["error"]
    edit = client.get("/api/recipes/kaputt/edit").json()
    assert edit["metadata"] is None and "title" in edit["source"]
    fixed = "---\ntitle: Repariert\n---\n\nText\n"
    assert client.put("/api/recipes/kaputt", json={"source": fixed}).status_code == 200
