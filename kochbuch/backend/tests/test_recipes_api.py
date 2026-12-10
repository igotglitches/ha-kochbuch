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
    assert [g["name"] for g in listing["tag_groups"]] == ["Art", "Hauptzutat", "Küche", "Zubereitung"]
    card = listing["recipes"][0]
    assert card["title"] == "Grießbrei" and card["active_minutes"] == 10 and card["total_minutes"] == 15  # legacy keys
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


# ------------------------------------------------------------------ import

def _png(color="red"):
    buf = io.BytesIO()
    Image.new("RGB", (40, 30), color).save(buf, "PNG")
    return buf.getvalue()


def _import(client, files, **params):
    r = client.post("/api/import", params=params, files=[("files", f) for f in files])
    assert r.status_code == 200, r.text
    return {x["file"]: x for x in r.json()["results"]}


CHEF = ('---\ntitle: "Erdäpfelgulasch"\nservings: 4\nprep time: "35 min"\ncook time: "20 min"\n'
        'author: "jemand"\ntags: ["Chefkoch"]\n---\n\n@Zwiebeln{3} in @Schmalz{4%EL} rösten. ~{20%minutes} kochen.\n')


def test_import_cook_files_with_canonical_times(client):
    res = _import(client, [("Erdäpfelgulasch.cook", CHEF.encode(), "application/octet-stream")])
    assert res["Erdäpfelgulasch.cook"] == {"file": "Erdäpfelgulasch.cook", "status": "importiert", "slug": "erdaepfelgulasch"}
    card = client.get("/api/recipes").json()["recipes"][0]
    assert (card["active_minutes"], card["total_minutes"], card["status"]) == (35, 55, "gesammelt")
    r = client.get("/api/recipes/erdaepfelgulasch").json()
    assert r["times"]["cook_label"] == "20 Min." and r["author"] == "jemand"


def test_reimport_is_idempotent_and_never_overwrites_silently(client, tmp_path):
    _import(client, [("a.cook", CHEF.encode(), "text/plain")])
    assert _import(client, [("a.cook", CHEF.encode(), "text/plain")])["a.cook"]["status"] == "unverändert"
    changed = CHEF.replace("4%EL", "5%EL").encode()
    res = _import(client, [("a.cook", changed, "text/plain")])["a.cook"]
    assert res["status"] == "übersprungen"
    assert "4%EL" in client.get("/api/recipes/erdaepfelgulasch/edit").json()["source"]
    res = _import(client, [("a.cook", changed, "text/plain")], overwrite="true")["a.cook"]
    assert res["status"] == "überschrieben"
    assert "5%EL" in client.get("/api/recipes/erdaepfelgulasch/edit").json()["source"]
    assert len(list((tmp_path / "trash").glob("*-erdaepfelgulasch.cook"))) == 1  # old version kept


def test_import_title_from_filename_crlf_and_cp1252(client):
    no_meta = "Gib @Salz{} dazu.\r\n".encode("cp1252")
    meta_no_title = "---\r\nservings: 2\r\n---\r\n\r\nRühren.\r\n".encode("utf-8-sig")
    res = _import(client, [("Omas Brühe.cook", no_meta, "text/plain"), ("Ohne Titel.cook", meta_no_title, "text/plain")])
    assert res["Omas Brühe.cook"]["slug"] == "omas-bruehe"
    assert res["Ohne Titel.cook"]["slug"] == "ohne-titel"
    src = client.get("/api/recipes/ohne-titel/edit").json()["source"]
    assert src.startswith("---\ntitle: Ohne Titel\nservings: 2\n---")
    assert client.get("/api/recipes/omas-bruehe").json()["title"] == "Omas Brühe"


def test_import_pairs_photos_by_file_name(client):
    res = _import(client, [
        ("Erdäpfelgulasch.jpg", _png(), "image/jpeg"),  # image before recipe in the upload
        ("Erdäpfelgulasch.cook", CHEF.encode(), "text/plain"),
        ("Fremd.png", _png("blue"), "image/png"),
    ])
    assert res["Erdäpfelgulasch.jpg"]["status"] == "foto"
    assert res["Fremd.png"]["status"] == "fehler"
    assert client.get("/api/recipes/erdaepfelgulasch").json()["photo_version"]


def test_import_reports_broken_files_and_continues(client):
    res = _import(client, [
        ("kaputt.cook", b"---\ntitle: [x\n---\n", "text/plain"),
        ("gut.cook", CHEF.encode(), "text/plain"),
        ("tabelle.xlsx", b"PK", "application/octet-stream"),
    ])
    assert res["kaputt.cook"]["status"] == "fehler" and "YAML" in res["kaputt.cook"]["message"]
    assert res["gut.cook"]["status"] == "importiert"
    assert res["tabelle.xlsx"]["status"] == "fehler"


def test_legacy_time_keys_still_work(client):
    src = "---\ntitle: Alt\nactive time: 10 min\ntotal time: 1 h\n---\n\nA\n"
    client.post("/api/recipes", json={"source": src})
    card = client.get("/api/recipes").json()["recipes"][0]
    assert (card["active_minutes"], card["total_minutes"]) == (10, 60)


def test_tags_endpoint_lists_groups_and_used_tags(client):
    client.post("/api/recipes", json={"source": SRC})
    body = client.get("/api/tags").json()
    assert body["tags"] == ["süß"]
    assert body["tag_groups"][1]["name"] == "Hauptzutat"


def test_tag_groups_from_settings_file(client, tmp_path):
    from app.tags import DEFAULT_TAG_GROUPS
    (tmp_path / "settings.json").write_text('{"tag_groups": [{"name": "Saison", "tags": ["Sommer"]}]}', encoding="utf-8")
    assert client.get("/api/recipes").json()["tag_groups"] == [{"name": "Saison", "tags": ["Sommer"]}]
    (tmp_path / "settings.json").write_text('{"tag_groups": "kaputt"}', encoding="utf-8")
    assert client.get("/api/recipes").json()["tag_groups"] == DEFAULT_TAG_GROUPS
    (tmp_path / "settings.json").write_text("kein json", encoding="utf-8")
    assert client.get("/api/recipes").json()["tag_groups"] == DEFAULT_TAG_GROUPS


def test_pins_are_shared_ordered_and_clearable(client, tmp_path):
    a = client.post("/api/recipes", json={"source": SRC}).json()["slug"]
    b = client.post("/api/recipes", json={"source": SRC.replace("Grießbrei", "Milchreis")}).json()["slug"]
    assert client.get("/api/recipes").json()["pinned"] == []
    client.put(f"/api/pins/{b}")
    client.put(f"/api/pins/{a}")
    assert client.put(f"/api/pins/{b}").json()["pinned"] == [b, a]  # no duplicates, order kept
    assert client.get("/api/recipes").json()["pinned"] == [b, a]
    assert client.put("/api/pins/gibt-es-nicht").status_code == 404
    assert client.put("/api/pins/..%2Fx").status_code == 404
    assert client.delete(f"/api/pins/{b}").json()["pinned"] == [a]
    client.delete(f"/api/recipes/{a}")  # deleted recipes drop out of the list
    assert client.get("/api/pins").json()["pinned"] == []
    client.put(f"/api/pins/{b}")
    assert client.delete("/api/pins").json()["pinned"] == []
    assert client.get("/api/pins").json()["pinned"] == []


def test_broken_pins_file_is_ignored(client, tmp_path):
    (tmp_path / "pins.json").write_text("{kaputt", encoding="utf-8")
    assert client.get("/api/pins").json()["pinned"] == []
    (tmp_path / "pins.json").write_text('{"pinned": ["../x", 3]}', encoding="utf-8")
    assert client.get("/api/pins").json()["pinned"] == []


def test_tags_get_the_vocabulary_spelling(client):
    """Samples from 0.2.0 were saved with "suppe", "kuchen" … – show and save them as "Suppe"."""
    src = SRC.replace("tags: [süß]", "tags: [suppe, KUCHEN & dessert, Suppe, eigener Tag, kuchen, usa]")
    slug = client.post("/api/recipes", json={"source": src}).json()["slug"]
    expected = ["Suppe", "Kuchen & Dessert", "eigener Tag", "Amerikanisch"]
    assert client.get("/api/recipes").json()["recipes"][0]["tags"] == expected
    assert client.get(f"/api/recipes/{slug}").json()["tags"] == expected
    edit = client.get(f"/api/recipes/{slug}/edit").json()
    assert edit["metadata"]["tags"] == expected
    client.put(f"/api/recipes/{slug}", json={"metadata": {**edit["metadata"], "tags": ["fisch"]}, "blocks": edit["blocks"]})
    assert "tags:\n- Fisch\n" in client.get(f"/api/recipes/{slug}/edit").json()["source"]
