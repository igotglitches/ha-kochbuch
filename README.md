# Kochbuch für Home Assistant

Ein persönliches digitales Kochbuch als Home-Assistant-Add-on: Rezepte im offenen
[Cooklang](https://cooklang.org)-Format, Mengen umrechnen (Portionen und Backformgrößen),
Kochmodus Schritt für Schritt, Filter nach Tags, Zeit und vorhandenen Zutaten.

Das Kochbuch erscheint als eigener Eintrag mit Kochmütze in der Seitenleiste von Home Assistant
und funktioniert auch in der Home-Assistant-App auf dem Handy.

## Installation

**Voraussetzung:** Home Assistant OS oder Supervised (also mit dem Menüpunkt *Add-ons* bzw. *Apps*),
auf einem PC/Mini-PC (amd64) oder einem Raspberry Pi 4/5, Home Assistant Green oder Yellow (aarch64).

1. Diesen Knopf antippen – er öffnet dein Home Assistant und fragt, ob die Quelle hinzugefügt werden soll:

   [![Repository zu Home Assistant hinzufügen](https://my.home-assistant.io/badges/supervisor_add_addon_repository.svg)](https://my.home-assistant.io/redirect/supervisor_add_addon_repository/?repository_url=https%3A%2F%2Fgithub.com%2Figotglitches%2Fha-kochbuch)

   Beim ersten Mal fragt die Seite nach der Adresse deines Home Assistant (z. B. `http://homeassistant.local:8123`).
   Mit **Hinzufügen** bestätigen.
2. Im Add-on-Store erscheint jetzt **Kochbuch**. Antippen → **Installieren**.
3. Nach der Installation **Starten** und **In der Seitenleiste anzeigen** einschalten.
4. In der Seitenleiste auf **Kochbuch** tippen. Bei leerem Kochbuch kannst du Beispielrezepte anlegen
   oder eigene `.cook`-Dateien importieren.

<details>
<summary>Ohne Knopf (von Hand)</summary>

*Einstellungen → Add-ons → Add-on-Store → ⋮ (oben rechts) → Repositories*, dort
`https://github.com/igotglitches/ha-kochbuch` eintragen, **Hinzufügen**, Fenster schließen,
Seite neu laden und weiter mit Schritt 2.
</details>

Updates erscheinen wie bei anderen Add-ons unter *Einstellungen → Add-ons → Kochbuch*.
Die Rezepte liegen im Add-on-Speicher und sind in den normalen Home-Assistant-Backups enthalten.
Mehr zur Bedienung: [kochbuch/DOCS.md](kochbuch/DOCS.md).

---

## For developers

This repository contains code only — never recipes or personal data.

- `repository.yaml` – add-on repository manifest
- `kochbuch/` – the add-on (`config.yaml`, `Dockerfile`, `DOCS.md`, `CHANGELOG.md`)
  - `backend/` – FastAPI app (Python)
  - `frontend/` – Svelte app, built to static files served by the backend
- `scripts/check.sh` – runs all tests and the frontend build (pre-commit hook)
- `scripts/ui_check.py` – Playwright click-through behind an ingress-like prefix
- Images: `ghcr.io/igotglitches/ha-kochbuch-{amd64,aarch64}`, built by GitHub Actions on every push to `main`.
