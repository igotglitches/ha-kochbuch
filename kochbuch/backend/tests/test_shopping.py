"""Shopping list (#15): combine pinned recipes, send to a Home Assistant to-do list."""

import json

import httpx
import pytest
from fastapi.testclient import TestClient

from app.config import Settings
from app.homeassistant import HomeAssistant
from app.main import create_app
from app.shopping import combine, name_key, recipe_ingredients

SUPPE = """---
title: Zwiebelsuppe
servings: 4
---

Schneide @Zwiebeln{4} und brate sie in @Butter{30%g} an.
Gieße @Brühe{1%l} an, würze mit @Salz{} und @Pfeffer{etwas}.
"""

KUCHEN = """---
title: Zwiebelkuchen
servings: 2
---

Verknete @Mehl{250%g}, @Butter{2%EL} und @Butter{100%g}.
Belege mit @Zwiebel{1} und @?Speck{100%g}.
Würze mit @Salz{1%Prise}.
"""


def test_name_key_merges_singular_and_plural():
    assert name_key("Zwiebeln") == name_key("Zwiebel")
    assert name_key("Eier") == name_key("Ei")
    assert name_key("Möhren") == name_key("möhre")
    assert name_key("rote Zwiebeln") == name_key("Rote Zwiebel")
    assert name_key("Mehl") != name_key("Milch")


def test_combine_adds_up_and_keeps_units_apart():
    lists = [
        {"title": "Zwiebelsuppe", "ingredients": recipe_ingredients(SUPPE, None)[1]},
        {"title": "Zwiebelkuchen", "ingredients": recipe_ingredients(KUCHEN, None)[1]},
    ]
    items = {i["key"]: i for i in combine(lists)}
    zw = items[name_key("Zwiebel")]
    assert zw["quantity"] == "5" and zw["recipes"] == ["Zwiebelsuppe", "Zwiebelkuchen"]
    butter = items[name_key("Butter")]
    assert butter["text"] == "130 g + 2 EL Butter"
    assert items[name_key("Brühe")]["text"] == "1 l Brühe"
    assert items[name_key("Salz")]["text"] == "1 Prise Salz"  # "Salz{}" (no amount) adds nothing
    assert items[name_key("Pfeffer")]["text"] == "etwas Pfeffer"
    assert items[name_key("Speck")]["optional"] is True
    assert items[name_key("Mehl")]["optional"] is False


def test_scaling_per_recipe():
    scaling, ings = recipe_ingredients(SUPPE, 8)
    assert scaling["servings"] == 8
    by = {i["name"]: i["quantity"] for i in ings}
    assert by["Zwiebeln"] == "8" and by["Butter"] == "60 g" and by["Brühe"] == "2 l"


class FakeHA:
    def __init__(self):
        self.added = []
        self.fail_on = None

    def handler(self, request: httpx.Request) -> httpx.Response:
        if request.url.path.endswith("/states"):
            return httpx.Response(200, json=[
                {"entity_id": "todo.einkaufsliste", "attributes": {"friendly_name": "Einkaufsliste"}},
                {"entity_id": "todo.erinnerungen", "attributes": {"friendly_name": "Erinnerungen"}},
                {"entity_id": "light.kueche", "attributes": {}},
            ])
        if request.url.path.endswith("/services/todo/add_item"):
            body = json.loads(request.content)
            if body["item"] == self.fail_on:
                return httpx.Response(400, text="nope")
            self.added.append(body)
            return httpx.Response(200, json=[])
        return httpx.Response(404)


@pytest.fixture
def fake():
    return FakeHA()


@pytest.fixture
def client(tmp_path, fake):
    settings = Settings(version="t", data_dir=tmp_path / "data", static_dir=tmp_path / "static",
                        media_dir=tmp_path / "media", supervisor_token="secret", ha_api_url="http://supervisor/core/api")
    ha = HomeAssistant("http://supervisor/core/api", "secret", transport=httpx.MockTransport(fake.handler))
    c = TestClient(create_app(settings, ha))
    for src in (SUPPE, KUCHEN):
        assert c.post("/api/recipes", json={"source": src}).status_code in (200, 201)
    return c


def test_preview_combines_and_scales(client):
    res = client.post("/api/shopping/preview", json={"recipes": [
        {"slug": "zwiebelsuppe", "servings": 2}, {"slug": "zwiebelkuchen"}, {"slug": "gibt-es-nicht"}]})
    assert res.status_code == 200
    data = res.json()
    assert [r["title"] for r in data["recipes"]] == ["Zwiebelsuppe", "Zwiebelkuchen"]
    assert data["recipes"][0]["servings"] == 2 and data["recipes"][0]["base_servings"] == 4
    texts = [i["text"] for i in data["items"]]
    assert "3 Zwiebeln" in texts  # 2 (half the soup) + 1
    assert "115 g + 2 EL Butter" in texts
    assert "500 ml Brühe" in texts


def test_lists_prefer_einkaufsliste_and_remember_choice(client, fake):
    data = client.get("/api/shopping/lists").json()
    assert data["available"] and data["entity"] == "todo.einkaufsliste"
    assert [x["name"] for x in data["lists"]] == ["Einkaufsliste", "Erinnerungen"]
    res = client.post("/api/shopping/send", json={"entity_id": "todo.erinnerungen", "items": [
        {"item": "3 Zwiebeln", "description": "Zwiebelsuppe, Zwiebelkuchen"}, {"item": "Salz"}]})
    assert res.json() == {"sent": 2, "entity": "todo.erinnerungen"}
    assert fake.added == [
        {"entity_id": "todo.erinnerungen", "item": "3 Zwiebeln", "description": "Zwiebelsuppe, Zwiebelkuchen"},
        {"entity_id": "todo.erinnerungen", "item": "Salz"},
    ]
    assert client.get("/api/shopping/lists").json()["entity"] == "todo.erinnerungen"


def test_send_errors_are_german(client, fake):
    assert client.post("/api/shopping/send", json={"entity_id": "light.kueche", "items": [{"item": "x"}]}).status_code == 422
    fake.fail_on = "Salz"
    res = client.post("/api/shopping/send", json={"entity_id": "todo.einkaufsliste", "items": [
        {"item": "Mehl"}, {"item": "Salz"}]})
    assert res.status_code == 502
    assert "1 von 2 übertragen" in res.json()["detail"]


def test_lists_without_home_assistant(tmp_path):
    settings = Settings(version="t", data_dir=tmp_path, static_dir=tmp_path / "static",
                        supervisor_token=None, ha_api_url="http://x")
    c = TestClient(create_app(settings, HomeAssistant("http://x", None)))
    data = c.get("/api/shopping/lists").json()
    assert data["available"] is False and data["lists"] == []


def test_preparation_words_do_not_split_items():
    assert name_key("weiche Butter") == name_key("Butter")
    assert name_key("zerlassene Butter") == name_key("Butter")
    assert name_key("melted butter") == name_key("Butter")
    lists = [{"title": "A", "ingredients": [{"name": "weiche Butter", "amount": 250, "amount_max": None, "unit": "g", "quantity": "250 g"}]},
             {"title": "B", "ingredients": [{"name": "Butter", "amount": 10, "amount_max": None, "unit": "g", "quantity": "10 g"}]}]
    (item,) = combine(lists)
    assert item["text"] == "260 g Butter"


def test_packets_and_pieces_are_rounded_up():
    scaling, ings = recipe_ingredients(KUCHEN, 1.5)  # base 2 servings -> factor 0.75
    (item,) = [i for i in combine([{"title": "K", "ingredients": ings}]) if i["key"] == name_key("Zwiebel")]
    assert item["quantity"] == "1"  # 0.75 onions -> 1
    lists = [{"title": "A", "ingredients": [
        {"name": "Backpulver", "amount": 0.9, "amount_max": None, "unit": "Pck.", "quantity": "0,9 Pck."},
        {"name": "Eier", "amount": 11 / 3, "amount_max": None, "unit": "", "quantity": "3 ⅔"},
        {"name": "Öl", "amount": 1.5, "amount_max": None, "unit": "EL", "quantity": "1 ½ EL"}]}]
    texts = [i["text"] for i in combine(lists)]
    assert texts == ["1 Pck. Backpulver", "4 Eier", "1 ½ EL Öl"]
