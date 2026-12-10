"""Capturing recipes: link (schema.org / page text), free text, photos -> drafts -> recipe."""

import asyncio
import io
import json

import httpx
import pytest
from fastapi.testclient import TestClient
from PIL import Image

from app import capture
from app.capture_api import ingredient_token
from app.config import Settings
from app.homeassistant import AIError, HomeAssistant
from app.main import create_app

AI_ANSWER = {
    "title": "Linsensuppe",
    "servings": "4 Portionen",
    "prep_time": "15",
    "cook_time": "40 Minuten",
    "tags": "Suppe, vegetarisch, Lecker",
    "body": "@Zwiebel{1}(klein geschnitten) in @Öl{2%EL} anschwitzen.\n\n\n"
            "@Tellerlinsen{250%g} und @Gemüsebrühe{1,5%l} dazu, ~{40%min} köcheln.\n\n"
            "Mit @Salz{} abschmecken, @Tellerlinsen{250%g} sollen weich sein.\n\n> Schmeckt aufgewärmt besser.",
}

JSONLD_PAGE = """<html><head><title>Linsensuppe | Beispiel</title>
<script type="application/ld+json">{"@context":"https://schema.org","@graph":[{"@type":"WebPage"},
{"@type":["Recipe"],"name":"Linsensuppe","recipeYield":["4","4 Portionen"],"prepTime":"PT15M","cookTime":"PT40M",
"author":{"@type":"Person","name":"Erika"},"image":["/bild.jpg"],
"recipeIngredient":["250 g Tellerlinsen","1 Zwiebel","1,5 l Gemüsebrühe","Salz"],
"recipeInstructions":[{"@type":"HowToStep","text":"Zwiebel anschwitzen."},
{"@type":"HowToSection","name":"Kochen","itemListElement":[{"@type":"HowToStep","text":"Linsen &amp; Brühe 40 Min. kochen."}]}]}]}
</script></head><body>Werbung</body></html>"""


def jpeg(color="red", size=(40, 30)) -> bytes:
    out = io.BytesIO()
    Image.new("RGB", size, color).save(out, "JPEG")
    return out.getvalue()


class FakeHA:
    """Records ai_task calls; answers like Home Assistant's REST API."""

    def __init__(self, answers=None):
        self.calls = []
        self.answers = list(answers or [])

    def handler(self, request: httpx.Request) -> httpx.Response:
        if request.url.path.endswith("/states"):
            return httpx.Response(200, json=[{"entity_id": "ai_task.google_ai_task"}])
        assert request.url.path.endswith("/services/ai_task/generate_data")
        assert "return_response" in request.url.query.decode()
        self.calls.append(json.loads(request.content))
        status, body = self.answers.pop(0) if self.answers else (200, AI_ANSWER)
        if status != 200:
            return httpx.Response(status, text=body)
        return httpx.Response(200, json={"changed_states": [], "service_response": {"conversation_id": "x", "data": body}})


def web_handler(request: httpx.Request) -> httpx.Response:
    if request.url.path == "/rezept":
        return httpx.Response(200, html=JSONLD_PAGE)
    if request.url.path == "/bild.jpg":
        return httpx.Response(200, content=jpeg("blue", (2400, 1600)))
    if request.url.path == "/blog":
        return httpx.Response(200, html="<html><title>Omas Suppe</title><body><nav>Menü</nav>" + "<p>Zutaten und so.</p>" * 30 + "</body></html>")
    return httpx.Response(404, text="nope")


@pytest.fixture
def fake():
    return FakeHA()


@pytest.fixture
def client(tmp_path, fake):
    settings = Settings(version="t", data_dir=tmp_path / "data", static_dir=tmp_path / "static",
                        media_dir=tmp_path / "media", supervisor_token="secret", ha_api_url="http://supervisor/core/api")
    ha = HomeAssistant("http://supervisor/core/api", "secret", transport=httpx.MockTransport(fake.handler))
    return TestClient(create_app(settings, ha, web_transport=httpx.MockTransport(web_handler)))


# ------------------------------------------------------------------ pure helpers

def test_jsonld_is_found_in_graph_and_summarised():
    r = capture.extract_jsonld_recipe(JSONLD_PAGE)
    assert r["name"] == "Linsensuppe"
    text = capture.jsonld_to_text(r)
    assert "Portionen: 4" in text and "Arbeitszeit: 15 Minuten" in text
    assert "- 1,5 l Gemüsebrühe" in text
    assert "== Kochen ==" in text and "Linsen & Brühe 40 Min. kochen." in text
    assert capture.jsonld_author(r) == "Erika"
    assert capture.jsonld_image(r, "https://x.de/rezept") == "https://x.de/bild.jpg"


def test_jsonld_references_are_resolved():
    page = """<script type="application/ld+json">{"@graph":[
    {"@type":"Recipe","name":"Arrabiata von iffy","author":{"@id":"#a"},"image":{"@id":"#img"}},
    {"@type":"Person","@id":"#a","name":"iffy"},{"@type":"ImageObject","@id":"#img","url":"https://x.de/p.jpg"}]}</script>"""
    r = capture.extract_jsonld_recipe(page)
    assert capture.jsonld_author(r) == "iffy"
    assert capture.jsonld_image(r, "https://x.de/") == "https://x.de/p.jpg"
    assert capture.recipe_title(r) == "Arrabiata"
    assert capture.jsonld_to_text(r).splitlines()[0] == "Titel: Arrabiata"


def test_iso_durations():
    assert capture.iso_minutes("PT1H30M") == 90
    assert capture.iso_minutes("P0DT0H20M") == 20
    assert capture.iso_minutes("PT0S") is None
    assert capture.iso_minutes("bald") is None


def test_ai_answer_becomes_clean_cooklang():
    src = capture.draft_from_ai(AI_ANSWER, ["Suppe", "vegetarisch"], {"source": "https://x.de", "author": ""})
    assert "@Gemüsebrühe{1.5%l}" in src  # decimal comma fixed
    assert src.count("@Tellerlinsen") == 1  # second mark removed -> counted once
    assert "Tellerlinsen sollen weich sein" in src
    assert "\n\n\n" not in src
    assert "tags:\n- Suppe\n- vegetarisch\n" in src  # unknown tag "Lecker" dropped
    assert "servings: 4\n" in src and "prep time: 15 min" in src and "cook time: 40 min" in src
    assert "source: https://x.de" in src and "author" not in src
    assert capture.validate_draft(src) == []


def test_instructions_name_kind_and_tags():
    text = capture.build_instructions("photo", "", ["Suppe", "Fisch"])
    assert "Suppe, Fisch" in text and "attached photo" in text and "(see attachments)" in text
    assert "@Öl{2%EL}" in text  # format braces survived str.format


def test_ingredient_lines_without_ai():
    assert ingredient_token("500 g Mehl (Type 550)") == "@Mehl{500%g}(Type 550)"
    assert ingredient_token("1,5 l Gemüsebrühe") == "@Gemüsebrühe{1.5%l}"
    assert ingredient_token("½ TL Salz") == "@Salz{1/2%TL}"
    assert ingredient_token("2 Eier") == "@Eier{2}"
    assert ingredient_token("Pfeffer") == "@Pfeffer{}"
    assert ingredient_token("1 Zwiebel, gewürfelt") == "@Zwiebel{1}(gewürfelt)"


def test_urls():
    assert capture.check_url("chefkoch.de/rezepte/1") == "https://chefkoch.de/rezepte/1"
    with pytest.raises(ValueError):
        capture.check_url("hallo")


# ------------------------------------------------------------------ API

def test_status_lists_entities(client):
    st = client.get("/api/capture/status").json()
    assert st["available"] is True and st["entities"] == ["ai_task.google_ai_task"] and st["entity"] is None
    assert client.put("/api/settings/ai", json={"entity_id": "light.x"}).status_code == 422
    client.put("/api/settings/ai", json={"entity_id": "ai_task.google_ai_task"})
    assert client.get("/api/capture/status").json()["entity"] == "ai_task.google_ai_task"


def test_text_to_draft_to_recipe(client, fake):
    client.put("/api/settings/ai", json={"entity_id": "ai_task.google_ai_task"})
    assert client.post("/api/capture/text", json={"text": "kurz"}).status_code == 422
    res = client.post("/api/capture/text", json={"text": "Linsensuppe: Zwiebel anschwitzen, Linsen rein, 40 Minuten."})
    assert res.status_code == 200, res.text
    call = fake.calls[0]
    assert call["entity_id"] == "ai_task.google_ai_task" and "dictated" in call["instructions"]
    assert set(call["structure"]) == {"title", "servings", "prep_time", "cook_time", "tags", "body"}
    draft = client.get(f"/api/drafts/{res.json()['draft']}").json()
    assert draft["origin"] == "text" and draft["metadata"]["title"] == "Linsensuppe"
    assert any(b["type"] == "note" for b in draft["blocks"])
    # saving with the draft id removes the draft
    saved = client.post("/api/recipes", json={"metadata": draft["metadata"], "blocks": draft["blocks"],
                                               "draft": draft["id"]})
    assert saved.status_code == 201
    assert client.get(f"/api/drafts/{draft['id']}").status_code == 404


def test_link_with_schema_org(client, fake):
    res = client.post("/api/capture/link", json={"url": "https://koch.example/rezept"})
    assert res.status_code == 200, res.text
    instructions = fake.calls[0]["instructions"]
    assert "Zutaten:\n- 250 g Tellerlinsen" in instructions and "Werbung" not in instructions
    draft = client.get(f"/api/drafts/{res.json()['draft']}").json()
    assert draft["has_photo"] and draft["originals"] == 0
    assert draft["metadata"]["source"] == "https://koch.example/rezept" and draft["metadata"]["author"] == "Erika"
    img = client.get(f"/api/drafts/{draft['id']}/photo.jpg")
    assert img.status_code == 200 and max(Image.open(io.BytesIO(img.content)).size) == 1600
    slug = client.post("/api/recipes", json={"source": draft["source"], "draft": draft["id"]}).json()["slug"]
    assert client.get(f"/api/recipes/{slug}").json()["photo_version"]


def test_link_without_schema_uses_page_text(client, fake):
    res = client.post("/api/capture/link", json={"url": "https://koch.example/blog"})
    assert res.status_code == 200
    assert "Seitentitel: Omas Suppe" in fake.calls[0]["instructions"]
    assert "Menü" not in fake.calls[0]["instructions"]


def test_link_errors(client):
    assert client.post("/api/capture/link", json={"url": "https://koch.example/weg"}).status_code == 502
    assert client.post("/api/capture/link", json={"url": "kein link"}).status_code == 422


def test_link_falls_back_without_ai(client, fake):
    fake.answers = [(500, "Kaputt: invalid api key")]
    res = client.post("/api/capture/link", json={"url": "https://koch.example/rezept"})
    assert res.status_code == 200, res.text
    draft = client.get(f"/api/drafts/{res.json()['draft']}").json()
    assert "@Tellerlinsen{250%g}" in draft["source"] and "@Gemüsebrühe{1.5%l}" in draft["source"]
    assert any("KI war nicht erreichbar" in h for h in draft["hints"])


def test_photo_capture_keeps_originals(client, fake, tmp_path):
    files = [("files", ("karte.jpg", jpeg("white", (3000, 2000)), "image/jpeg")),
             ("files", ("rueckseite.png", jpeg("gray"), "image/png"))]
    res = client.post("/api/capture/photo", files=files)
    assert res.status_code == 200, res.text
    att = fake.calls[0]["attachments"]
    assert [a["media_content_type"] for a in att] == ["image/jpeg", "image/jpeg"]
    assert att[0]["media_content_id"].startswith("media-source://media_source/local/kochbuch/erfassen/")
    assert list((tmp_path / "media" / "kochbuch" / "erfassen").iterdir()) == []  # temp files removed
    draft = client.get(f"/api/drafts/{res.json()['draft']}").json()
    assert draft["originals"] == 2 and not draft["has_photo"]
    slug = client.post("/api/recipes", json={"source": draft["source"], "draft": draft["id"]}).json()["slug"]
    recipe = client.get(f"/api/recipes/{slug}").json()
    assert recipe["originals"] == 2 and recipe["photo_version"] is None  # a recipe card is no dish photo
    orig = client.get(f"/api/recipes/{slug}/original/1")
    assert orig.status_code == 200 and max(Image.open(io.BytesIO(orig.content)).size) == 2000


def test_photo_errors(client):
    assert client.post("/api/capture/photo", files=[("files", ("x.jpg", b"kein bild", "image/jpeg"))]).status_code == 422
    many = [("files", (f"{i}.jpg", jpeg(), "image/jpeg")) for i in range(5)]
    assert client.post("/api/capture/photo", files=many).status_code == 422


def test_discard_draft(client):
    draft = client.post("/api/capture/text", json={"text": "Linsensuppe mit Zwiebeln und Brühe kochen."}).json()["draft"]
    assert client.delete(f"/api/drafts/{draft}").status_code == 200
    assert client.get(f"/api/drafts/{draft}").status_code == 404
    assert client.get("/api/drafts/../../etc").status_code == 404


# ------------------------------------------------------------------ AI retries

def test_ai_retries_when_overloaded():
    fake = FakeHA([(500, '{"code": 503, "status": "UNAVAILABLE", "message": "high demand"}'), (200, {"ok": 1})])
    ha = HomeAssistant("http://h/api", "t", transport=httpx.MockTransport(fake.handler))
    assert asyncio.run(ha.generate_data("t", "i", retry_delays=(0,))) == {"ok": 1}
    assert len(fake.calls) == 2


def test_ai_gives_up_with_german_message():
    fake = FakeHA([(500, "503 UNAVAILABLE")] * 3)
    ha = HomeAssistant("http://h/api", "t", transport=httpx.MockTransport(fake.handler))
    with pytest.raises(AIError, match="überlastet"):
        asyncio.run(ha.generate_data("t", "i", retry_delays=(0, 0)))
    fake = FakeHA([(400, "Entity not found")])
    ha = HomeAssistant("http://h/api", "t", transport=httpx.MockTransport(fake.handler))
    with pytest.raises(AIError, match="Entity not found"):
        asyncio.run(ha.generate_data("t", "i", retry_delays=(0, 0)))
    assert len(fake.calls) == 1


def test_ai_needs_supervisor():
    with pytest.raises(AIError, match="Add-on"):
        asyncio.run(HomeAssistant("http://h/api", None).generate_data("t", "i"))
