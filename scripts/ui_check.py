"""Local UI smoke test behind a simulated ingress prefix (dev tool, not run in CI).

Usage:  .venv/Scripts/python scripts/ui_check.py <screenshot-dir>
        KB_BROWSER=webkit ... runs the same flow in WebKit (Safari engine, like the iPhone).
Needs:  pip install playwright pillow && python -m playwright install chromium webkit, and cargo
Builds and starts the Rust backend with a temporary data dir behind /api/hassio_ingress/test/,
clicks through the main flows in an iPhone-sized viewport (light + dark)
and writes screenshots. Fails on JS console errors or failed requests.
"""

import http.client
import io
import json
import os
import socket
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]
BACKEND = ROOT / "kochbuch" / "backend"

from PIL import Image  # noqa: E402
from playwright.sync_api import expect, sync_playwright  # noqa: E402

PREFIX = "/api/hassio_ingress/test"


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


def jpeg(color, size=(800, 600)) -> bytes:
    out = io.BytesIO()
    Image.new("RGB", size, color).save(out, "JPEG")
    return out.getvalue()


AI_TITLES = {"web page": "Linsensuppe", "dictated": "Diktierte Gemüsesuppe", "attached photo": "Omas Rezeptkarte"}


def fake_ha(method, path, body, headers):
    """Stands in for Home Assistant: one ai_task entity, answers generate_data like Gemini would."""
    if path.endswith("/states"):
        return 200, "application/json", json.dumps([{"entity_id": "ai_task.google_ai_task"}]).encode()
    call = json.loads(body)
    if "Kaputtsuppe" in call["instructions"]:
        return 500, "text/plain", b"API key not valid"
    title = next(t for k, t in AI_TITLES.items() if k in call["instructions"])
    data = {"title": title, "servings": "4", "prep_time": "15", "cook_time": "40", "tags": "Suppe, vegetarisch",
            "body": "@Zwiebel{1}(gewürfelt) in @Öl{2%EL} anschwitzen.\n\n"
                    "@Tellerlinsen{250%g} und @Gemüsebrühe{1,5%l} dazu, ~{40%min} köcheln."}
    return 200, "application/json", json.dumps({"service_response": {"data": data}}).encode()


RECIPE_PAGE = """<html><script type="application/ld+json">{"@type":"Recipe","name":"Linsensuppe","image":"/bild.jpg",
"recipeIngredient":["250 g Linsen"],"recipeInstructions":"Kochen."}</script></html>"""


def fake_web(method, path, body, headers):
    """The web, reached through HTTP_PROXY (requests arrive as http://koch.example/...)."""
    path = urlsplit(path).path
    if path == "/bild.jpg":
        return 200, "image/jpeg", jpeg("darkorange")
    page = RECIPE_PAGE.replace("Linsensuppe", "Kaputtsuppe") if path == "/kaputt" else RECIPE_PAGE
    return 200, "text/html; charset=utf-8", page.encode()


def ingress(backend_port: int):
    """Like the HA ingress proxy: strips the prefix and passes everything else on."""
    def handle(method, path, body, headers):
        if not path.startswith(PREFIX):
            return 404, "text/plain", b"outside ingress"
        conn = http.client.HTTPConnection("127.0.0.1", backend_port, timeout=60)
        fwd = {k: v for k, v in headers.items() if k.lower() not in ("host", "connection", "content-length")}
        conn.request(method, path[len(PREFIX):] or "/", body=body or None, headers=fwd)
        r = conn.getresponse()
        data = r.read()
        conn.close()
        return r.status, [h for h in r.getheaders() if h[0].lower() not in ("content-length", "transfer-encoding", "connection")], data
    return handle


def start_http(port: int, handle):
    class Handler(BaseHTTPRequestHandler):
        def _any(self):
            body = self.rfile.read(int(self.headers.get("content-length") or 0))
            status, headers, data = handle(self.command, self.path, body, self.headers)
            self.send_response(status)
            for k, v in [("content-type", headers)] if isinstance(headers, str) else headers:
                self.send_header(k, v)
            self.send_header("content-length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        do_GET = do_POST = do_PUT = do_PATCH = do_DELETE = _any

        def log_message(self, *args):
            pass

    server = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()


def serve(data_dir: Path, port: int):
    """Builds and starts the Rust backend behind a simulated ingress prefix on `port`."""
    subprocess.run(["cargo", "build", "-q"], cwd=BACKEND, check=True)
    exe = BACKEND / "target" / "debug" / ("kochbuch.exe" if os.name == "nt" else "kochbuch")
    ha_port, web_port, app_port = free_port(), free_port(), free_port()
    start_http(ha_port, fake_ha)
    start_http(web_port, fake_web)
    env = dict(os.environ, KOCHBUCH_VERSION="ui-check", KOCHBUCH_DATA=str(data_dir),
               KOCHBUCH_STATIC=str(BACKEND / "static"), KOCHBUCH_MEDIA=str(data_dir / "media"),
               KOCHBUCH_HA_API=f"http://127.0.0.1:{ha_port}/api", SUPERVISOR_TOKEN="fake",
               KOCHBUCH_HOST="127.0.0.1", KOCHBUCH_PORT=str(app_port),
               HTTP_PROXY=f"http://127.0.0.1:{web_port}", NO_PROXY="127.0.0.1,localhost")
    proc = subprocess.Popen([str(exe)], env=env)
    for _ in range(100):
        try:
            socket.create_connection(("127.0.0.1", app_port), 0.2).close()
            break
        except OSError:
            time.sleep(0.1)
    else:
        proc.kill()
        raise RuntimeError("server did not start")
    start_http(port, ingress(app_port))
    return proc


def main(out: Path):
    out.mkdir(parents=True, exist_ok=True)
    port = free_port()
    with tempfile.TemporaryDirectory() as tmp:
        backend = serve(Path(tmp), port)
        base = f"http://127.0.0.1:{port}{PREFIX}/"
        problems = []
        with sync_playwright() as p:
            engine = os.environ.get("KB_BROWSER", "chromium")  # chromium = PC, webkit = iPhone/Safari
            browser = getattr(p, engine).launch()
            for scheme in ("light", "dark"):
                ctx = browser.new_context(viewport={"width": 390, "height": 844}, device_scale_factor=2,
                                          is_mobile=True, has_touch=True, color_scheme=scheme, locale="de-DE")
                page = ctx.new_page()
                page.on("console", lambda m: m.type == "error" and "status of 401" not in m.text
                        and problems.append(f"console: {m.text}"))
                page.on("requestfailed", lambda r: problems.append(f"failed: {r.url}"))
                page.on("response", lambda r: r.status >= 400 and r.status != 401 and "/photo" not in r.url
                        and problems.append(f"{r.status}: {r.url}"))
                page.on("dialog", lambda d: d.accept())
                shot = lambda name: page.screenshot(path=str(out / f"{scheme}-{name}.png"), full_page=True)  # noqa: E731

                page.goto(base)
                if scheme == "light":
                    expect(page.get_by_text("Noch keine Rezepte")).to_be_visible()
                    shot("01-empty")
                    page.get_by_role("button", name="Beispielrezepte anlegen").click()
                expect(page.get_by_text("Einfacher Rührkuchen")).to_be_visible()
                shot("02-browse")

                page.get_by_placeholder("Suchen").fill("moehren")
                expect(page.get_by_text("1 Rezept")).to_be_visible()
                page.get_by_placeholder("Suchen").fill("")

                # filter panel: statuses = any of, tags grouped (one of per group, groups combined)
                page.get_by_role("button", name="Filter").click()
                # time slider: 45 min (step 2) -> Pfannkuchen (45) and Pancakes (20); Suppe 55, Kuchen 100
                slider = page.get_by_label("Maximale Gesamtzeit")
                slider.focus()
                slider.press("Home")
                slider.press("ArrowRight")
                slider.press("ArrowRight")
                expect(page.locator(".time-value")).to_have_text("45 Min.")
                quick = 2 if scheme == "light" else 3  # + "Testsuppe" (30 min) from the light run
                expect(page.get_by_text(f"{quick} Rezepte")).to_be_visible()
                slider.press("End")
                expect(page.locator(".time-value")).to_have_text("beliebig")
                page.get_by_label("vegetarisch", exact=True).click()
                expect(page.get_by_text("4 Rezepte")).to_be_visible()
                page.get_by_label("Suppe", exact=True).click()  # across groups: all of
                expect(page.get_by_text("1 Rezept", exact=True)).to_be_visible()
                page.get_by_label("Frühstück", exact=True).click()  # within group "Art": one of
                expect(page.get_by_text("2 Rezepte")).to_be_visible()
                expect(page.locator("legend", has_text="Hauptzutat")).to_be_visible()
                # second click excludes (#11): "ohne Frühstück" -> vegetarisch + Suppe, no breakfast = 1
                page.get_by_label("Frühstück", exact=True).click()
                expect(page.get_by_label("Frühstück", exact=True)).to_have_attribute("aria-checked", "mixed")
                expect(page.get_by_text("1 Rezept", exact=True)).to_be_visible()
                page.get_by_label("Suppe", exact=True).click()  # Suppe now excluded too
                page.get_by_label("Suppe", exact=True).click()  # third click: off
                expect(page.get_by_label("Suppe", exact=True)).to_have_attribute("aria-checked", "false")
                # vegetarisch (4) without the breakfast recipe
                expect(page.get_by_text("3 Rezepte")).to_be_visible()
                shot("02e-exclude")
                page.get_by_label("Frühstück", exact=True).click()  # off again
                page.get_by_label("Standard").check()  # statuses: any of
                expect(page.get_by_text("1 Rezept", exact=True)).to_be_visible()
                page.get_by_label("Bewährt").check()
                expect(page.get_by_text("2 Rezepte")).to_be_visible()
                slider.press("Home")
                slider.press("ArrowRight")
                slider.press("ArrowRight")
                expect(page.get_by_text("1 Rezept", exact=True)).to_be_visible()
                shot("02b-filter-open")
                page.get_by_role("button", name="Fertig").click()
                expect(page.get_by_text("Filter: bis 45 Min., Standard, Bewährt, vegetarisch")).to_be_visible()
                shot("02c-filter-closed")
                page.get_by_role("button", name="Zurücksetzen").click()
                total = 4 if scheme == "light" else 5  # the light run imports "Testsuppe"
                expect(page.get_by_text(f"{total} Rezepte")).to_be_visible()

                # ingredient search (#4): "mindestens eine" vs. "alle"
                page.get_by_role("button", name="Filter").click()
                have = page.get_by_label("Vorhandene Zutaten, mit Komma getrennt")
                have.fill("Zucker, Zwiebeln")
                expect(page.get_by_text("2 Rezepte")).to_be_visible()  # Rührkuchen, Kartoffelsuppe
                page.get_by_role("button", name="alle", exact=True).click()
                # nobody has both: nearest recipes, clearly labelled (#13)
                expect(page.get_by_text("Kein Rezept erfüllt alle Filter.")).to_be_visible()
                expect(page.get_by_text("nicht: mit Zwiebeln")).to_be_visible()  # Rührkuchen
                expect(page.get_by_text("nicht: mit Zucker")).to_be_visible()  # Kartoffelsuppe
                shot("02f-closest")
                have.fill("Ei, Mehl")
                expect(page.get_by_text("2 Rezepte")).to_be_visible()  # Pfannkuchen, Rührkuchen
                expect(page.get_by_text("2 von 2 Zutaten")).to_have_count(2)
                shot("02d-have")
                page.get_by_role("button", name="Fertig").click()
                expect(page.get_by_text("Filter: mit Ei + Mehl")).to_be_visible()
                page.get_by_role("button", name="Zurücksetzen").click()
                page.get_by_role("button", name="Filter").click()
                page.get_by_role("button", name="mindestens eine").click()
                page.get_by_role("button", name="Fertig").click()
                expect(page.get_by_text(f"{total} Rezepte")).to_be_visible()

                page.get_by_text("Pfannkuchen").first.click()
                expect(page.get_by_role("heading", name="Pfannkuchen", level=1)).to_be_visible()
                page.get_by_role("button", name="Mehr").click()
                page.get_by_role("button", name="Mehr").click()
                expect(page.get_by_text("375 g").first).to_be_visible()
                shot("03-recipe-scaled")

                page.get_by_role("link", name="Kochen starten").click()
                expect(page.get_by_text("Schritt 1 von 4")).to_be_visible()
                expect(page.get_by_text("375 g").first).to_be_visible()  # scaling carried into cook mode
                shot("04-cook")
                page.get_by_role("button", name="Weiter").click()
                expect(page.get_by_text("Schritt 2 von 4")).to_be_visible()
                page.get_by_role("button", name="Kochmodus beenden").click()

                page.goto(base + "#/r/ruehrkuchen")
                expect(page.get_by_text("Original: rund Ø 26 cm")).to_be_visible()
                page.get_by_label("Durchmesser in cm").fill("20")
                page.get_by_label("Durchmesser in cm").press("Enter")
                page.get_by_label("Durchmesser in cm").blur()
                expect(page.get_by_text("Mengen ×")).to_be_visible()
                shot("05-form-scaled")

                page.goto(base + "#/r/american-pancakes")
                page.get_by_role("button", name="Metrisch").click()
                expect(page.get_by_text("355 ml").first).to_be_visible()

                if scheme == "light":
                    # pins: pin two recipes, they show on top of the start page; clear the list
                    page.get_by_role("button", name="Anpinnen").click()
                    expect(page.get_by_role("button", name="Nicht mehr anpinnen")).to_be_visible()
                    page.goto(base + "#/r/ruehrkuchen")
                    page.get_by_role("button", name="Anpinnen").click()
                    expect(page.get_by_role("button", name="Nicht mehr anpinnen")).to_be_visible()
                    page.goto(base)
                    pinned = page.get_by_role("region", name="Angepinnt")
                    expect(pinned.locator("a.card-link")).to_have_count(2)
                    expect(page.get_by_title("Angepinnt")).to_have_count(4)  # 2 in pin list + 2 marks in list
                    shot("05b-pinned")
                    # pin list sits above the search field and stays while searching
                    assert pinned.bounding_box()["y"] < page.get_by_placeholder("Suchen").bounding_box()["y"]
                    page.get_by_placeholder("Suchen").fill("suppe")
                    expect(pinned.locator("a.card-link")).to_have_count(2)
                    expect(page.get_by_text("1 Rezept", exact=True)).to_be_visible()
                    page.get_by_placeholder("Suchen").fill("")

                    # shopping list (#15): ingredients of both pinned recipes, combined and scaled
                    pinned.get_by_role("link", name="Einkaufsliste").click()
                    expect(page.get_by_role("heading", name="Zutaten")).to_be_visible()
                    items = page.get_by_role("list", name="Einkaufsliste").get_by_role("listitem")
                    butter = items.filter(has_text="Butter")
                    expect(butter).to_have_count(1)  # "melted butter" + "weiche Butter" + "Butter"
                    expect(butter).to_contain_text("3 tbsp + 260 g Butter")
                    expect(butter).to_contain_text("American Pancakes, Einfacher Rührkuchen")
                    expect(page.get_by_role("checkbox")).to_have_count(0)  # just a list to copy
                    page.get_by_role("button", name="Weniger Portionen: Einfacher Rührkuchen").click()
                    expect(items.filter(has_text="Mehl")).to_contain_text("275 g Mehl")  # 300 g x 11/12
                    expect(items.filter(has_text="Backpulver")).to_contain_text("1 Pck. Backpulver")  # not 0,9
                    shot("05c-shopping")
                    if engine == "chromium":
                        ctx.grant_permissions(["clipboard-read", "clipboard-write"])
                    page.get_by_role("button", name="Liste kopieren").click()
                    expect(page.get_by_role("button", name="Kopiert")).to_be_visible()
                    if engine == "chromium":
                        clip = page.evaluate("navigator.clipboard.readText()")
                        assert "275 g Mehl" in clip.splitlines() and "1 Pck. Backpulver" in clip.splitlines(), clip
                    page.go_back()
                    page.get_by_role("button", name="Liste leeren").click()
                    expect(page.get_by_role("region", name="Angepinnt")).to_have_count(0)

                    # expired HA ingress session: 401 twice, then fine -> no error shown
                    hits = {"n": 0}

                    def flaky(route):
                        hits["n"] += 1
                        if hits["n"] <= 2:
                            route.fulfill(status=401, body="401: Unauthorized")
                        else:
                            route.continue_()

                    page.route("**/api/recipes", flaky)
                    page.reload()
                    expect(page.get_by_text("Einfacher Rührkuchen")).to_be_visible()
                    expect(page.get_by_text("HTTP 401")).to_have_count(0)
                    page.unroute("**/api/recipes")

                if scheme == "light":
                    page.goto(base + "#/new")
                    page.get_by_placeholder("z. B. Omas Apfelkuchen").fill("Testbrot")
                    page.get_by_placeholder("Was ist zu tun?").fill("Verrühre alles.")
                    page.get_by_role("button", name="+ Zutat").click()
                    page.get_by_placeholder("z. B. Mehl").fill("Weizenmehl")
                    page.get_by_placeholder("z. B. 200 oder 1/2").fill("500")
                    page.get_by_placeholder("g", exact=True).fill("g")
                    page.get_by_role("button", name="Einfügen").click()
                    expect(page.locator(".preview").get_by_text("Weizenmehl")).to_be_visible()
                    shot("06-editor")
                    page.get_by_role("button", name="Rohtext").click()
                    expect(page.locator("textarea.raw")).to_have_value(
                        "---\ntitle: Testbrot\nstatus: gesammelt\n---\n\nVerrühre alles. @Weizenmehl{500%g}\n")
                    page.get_by_role("button", name="Formular").click()
                    # tag picker: grouped checkboxes (also unused tags) plus free input
                    page.get_by_label("Brot & Teig", exact=True).check()
                    page.get_by_label("Weitere Tags").fill("Sommer, Grillen")
                    page.get_by_label("Weitere Tags").press("Enter")
                    expect(page.get_by_label("Grillen", exact=True)).to_be_checked()
                    shot("06b-editor-tags")
                    page.get_by_role("button", name="Speichern").click()
                    expect(page.get_by_role("heading", name="Testbrot", level=1)).to_be_visible()
                    for t in ("Brot & Teig", "Sommer", "Grillen"):
                        expect(page.get_by_text(t, exact=True)).to_be_visible()
                    expect(page.get_by_text("500 g").first).to_be_visible()
                    shot("07-saved")

                    page.get_by_role("link", name="Bearbeiten").click()
                    page.locator(".preview").get_by_text("Weizenmehl").click()
                    page.get_by_placeholder("z. B. 200 oder 1/2").fill("750")
                    page.get_by_role("button", name="Übernehmen").click()
                    page.get_by_role("button", name="Speichern").click()
                    expect(page.get_by_text("750 g").first).to_be_visible()

                    page.get_by_role("link", name="Bearbeiten").click()
                    page.get_by_role("button", name="Löschen", exact=True).click()
                    expect(page.get_by_text("Einfacher Rührkuchen")).to_be_visible()
                    expect(page.get_by_text("Testbrot")).to_have_count(0)

                if scheme == "light":
                    page.goto(base + "#/import")
                    page.locator("input[type=file]").set_input_files([
                        {"name": "Testsuppe.cook", "mimeType": "application/octet-stream",
                         "buffer": b"---\ntitle: Testsuppe\nprep time: 10 min\ncook time: 20 min\n---\n\n"
                                   b"@Wasser{1%l} kochen.\n"},
                        {"name": "Pfannkuchen.cook", "mimeType": "application/octet-stream",
                         "buffer": b"---\ntitle: Pfannkuchen\n---\n\nAnders.\n"},
                    ])
                    expect(page.get_by_text("2 Dateien ausgewählt")).to_be_visible()
                    page.get_by_role("button", name="Importieren", exact=True).click()
                    expect(page.get_by_text("importiert", exact=True)).to_be_visible()
                    expect(page.get_by_text("nicht überschrieben", exact=True)).to_be_visible()
                    shot("08-import")
                    page.get_by_role("link", name="Testsuppe.cook").click()
                    expect(page.get_by_text("Koch-/Backzeit")).to_be_visible()
                    expect(page.get_by_text("30 Min.")).to_be_visible()

                if scheme == "light":
                    # phase 3: capture from link, text and photo -> draft -> recipe
                    page.goto(base)
                    page.get_by_role("link", name="Rezept hinzufügen").click()
                    expect(page.get_by_role("tab", name="Link")).to_be_visible()
                    shot("09-capture")
                    page.get_by_label("Link zum Rezept").fill("http://koch.example/linsensuppe")  # the fake web is plain HTTP
                    page.get_by_role("button", name="Rezept übernehmen").click()
                    expect(page.get_by_text("Entwurf aus einem Link.")).to_be_visible()
                    expect(page.get_by_placeholder("z. B. Omas Apfelkuchen")).to_have_value("Linsensuppe")
                    expect(page.get_by_label("Suppe", exact=True)).to_be_checked()
                    shot("10-draft-link")
                    page.get_by_role("button", name="Speichern").click()
                    expect(page.get_by_role("heading", name="Linsensuppe", level=1)).to_be_visible()
                    expect(page.locator("img.hero")).to_be_visible()  # dish photo from the page
                    expect(page.get_by_text("1,5 l").first).to_be_visible()  # "1,5" from the AI fixed
                    expect(page.get_by_text("koch.example")).to_be_visible()

                    # AI fails: clear message, retry offered, draft without AI only on request
                    page.goto(base + "#/capture")
                    page.get_by_role("tab", name="Link").click()
                    page.get_by_label("Link zum Rezept").fill("http://koch.example/kaputt")
                    page.get_by_role("button", name="Rezept übernehmen").click()
                    expect(page.get_by_text("API key not valid")).to_be_visible()
                    expect(page.get_by_role("button", name="Erneut versuchen")).to_be_visible()
                    shot("09b-capture-error")
                    page.get_by_role("button", name="Ohne KI übernehmen").click()
                    expect(page.get_by_text("Ohne KI erstellt")).to_be_visible()
                    page.get_by_role("button", name="Abbrechen").click()

                    page.goto(base + "#/capture")
                    page.get_by_role("tab", name="Text").click()
                    page.get_by_label("Rezept als Text").fill("Gemüsesuppe: Zwiebel anschwitzen, Linsen und Brühe dazu.")
                    page.get_by_role("button", name="Entwurf erstellen").click()
                    expect(page.get_by_text("Entwurf aus deinem Text.")).to_be_visible()
                    page.get_by_role("button", name="Abbrechen").click()  # discard (dialog accepted)
                    expect(page.get_by_role("tab", name="Text")).to_be_visible()

                    page.get_by_role("tab", name="Foto").click()
                    page.locator("input[type=file]").set_input_files([
                        {"name": "karte.jpg", "mimeType": "image/jpeg", "buffer": jpeg("beige", (600, 800))},
                        {"name": "rueckseite.jpg", "mimeType": "image/jpeg", "buffer": jpeg("wheat", (600, 800))},
                    ])
                    expect(page.get_by_alt_text("Seite 2")).to_be_visible()
                    shot("11-capture-photo")
                    page.get_by_role("button", name="Rezept erkennen").click()
                    expect(page.get_by_text("Entwurf aus deinen Fotos.")).to_be_visible()
                    expect(page.get_by_alt_text("Vorlage Seite 2")).to_be_visible()
                    shot("12-draft-photo")
                    page.get_by_role("button", name="Speichern").click()
                    expect(page.get_by_role("heading", name="Omas Rezeptkarte", level=1)).to_be_visible()
                    expect(page.get_by_role("heading", name="Vorlage")).to_be_visible()
                    expect(page.get_by_alt_text("Vorlage Seite 2")).to_be_visible()
                    shot("13-recipe-original")
                    for slug in ("linsensuppe", "omas-rezeptkarte"):  # keep counts stable for the dark run
                        assert page.request.delete(f"{base}api/recipes/{slug}").ok

                page.goto(base)
                page.get_by_role("link", name="Systeminfo").click()  # moved to the page footer
                expect(page.get_by_text("Backend antwortet")).to_be_visible()
                expect(page.get_by_label("Welche KI liest Links, Texte und Fotos?")).to_be_visible()
                ctx.close()

            # desktop: the filter panel must be fully usable with a mouse (no horizontal bands)
            ctx = browser.new_context(viewport={"width": 1280, "height": 800}, color_scheme="dark", locale="de-DE")
            page = ctx.new_page()
            page.on("console", lambda m: m.type == "error" and problems.append(f"console: {m.text}"))
            page.goto(base)
            page.get_by_role("button", name="Filter").click()
            for label in ("Amerikanisch", "Frühstück", "Kuchen & Dessert", "Ofen", "Suppe", "vegetarisch"):
                box = page.get_by_label(label, exact=True)
                box.scroll_into_view_if_needed()  # vertical scrolling is fine, no horizontal bands
                expect(box).to_be_in_viewport()
            page.get_by_label("Amerikanisch", exact=True).click()
            expect(page.get_by_text("1 Rezept", exact=True)).to_be_visible()
            page.screenshot(path=str(out / "desktop-filter.png"))
            ctx.close()

            # inside Home Assistant (iframe): no second "Kochbuch" bar on the start page (#12);
            # long German titles hyphenate instead of being cut off (#14)
            ctx = browser.new_context(viewport={"width": 390, "height": 844}, device_scale_factor=2, locale="de-DE")
            page = ctx.new_page()
            page.on("console", lambda m: m.type == "error" and problems.append(f"console: {m.text}"))
            page.goto(base + "api/health")  # same origin, like HA ingress
            page.set_content(f'<body style="margin:0"><iframe src="{base}" style="border:0;width:390px;height:844px"></iframe></body>')
            frame = page.frame_locator("iframe")
            expect(frame.get_by_role("link", name="Pfannkuchen")).to_be_visible()
            expect(frame.locator("header")).to_be_hidden()
            page.screenshot(path=str(out / "in-ha-browse.png"))
            frame.get_by_role("link", name="Systeminfo").click()
            expect(frame.locator("header")).to_be_visible()  # sub-pages keep their bar (back link)
            ctx.close()
            browser.close()
        backend.terminate()
        backend.wait()
        if problems:
            print("PROBLEMS:\n" + "\n".join(problems))
            sys.exit(1)
        print(f"UI check passed, screenshots in {out}")


if __name__ == "__main__":
    main(Path(sys.argv[1] if len(sys.argv) > 1 else "ui-shots"))
