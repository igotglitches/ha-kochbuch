<p align="center"><img src="kochbuch/icon.png" width="96" alt=""></p>

<h1 align="center">Kochbuch für Home Assistant</h1>

<p align="center">Ein persönliches digitales Kochbuch als Home-Assistant-Add-on –<br>
auf dem Handy, dem Tablet in der Küche und am PC.</p>

![Übersicht, Rezept, Kochmodus und Rezept hinzufügen](docs/screenshots.png)

## Was es kann

- **Rezepte hinzufügen** per Link (z. B. Chefkoch), als getippten oder diktierten Text oder per Foto
  einer Rezeptkarte. Die KI von Home Assistant macht daraus einen Entwurf, den du prüfst und speicherst.
- **Mengen umrechnen** nach Portionen oder Backformgröße, US-Einheiten auf Wunsch metrisch.
- **Kochmodus** Schritt für Schritt in großer Schrift, mit den Zutaten des jeweiligen Schritts.
- **Finden** über Suche und Filter: Tags (auch „ohne …“), Gesamtzeit, Status und vorhandene Zutaten.
  Passt nichts genau, zeigt das Kochbuch die nächstbesten Rezepte.
- **Anpinnen** der Rezepte für die nächsten Tage – daraus entsteht eine zusammengefasste **Einkaufsliste**.
- **Offenes Format:** Jedes Rezept ist eine Textdatei im [Cooklang](https://cooklang.org)-Format.
  Die Rezepte liegen in Home Assistant und sind in dessen Backups enthalten – keine Cloud, kein Konto.

## Installation

**Voraussetzung:** Home Assistant OS oder Supervised (mit dem Menüpunkt *Add-ons* bzw. *Apps*) auf
einem PC/Mini-PC (amd64) oder einem Raspberry Pi 4/5, Home Assistant Green oder Yellow (aarch64).
Für das Hinzufügen per KI wird eine KI-Integration mit *AI Task* gebraucht, z. B. Google Gemini.

1. Diesen Knopf antippen – er öffnet dein Home Assistant und fragt, ob die Quelle hinzugefügt werden soll:

   [![Repository zu Home Assistant hinzufügen](https://my.home-assistant.io/badges/supervisor_add_addon_repository.svg)](https://my.home-assistant.io/redirect/supervisor_add_addon_repository/?repository_url=https%3A%2F%2Fgithub.com%2Figotglitches%2Fha-kochbuch)

   Beim ersten Mal fragt die Seite nach der Adresse deines Home Assistant (z. B. `http://homeassistant.local:8123`).
2. Im Add-on-Store erscheint jetzt **Kochbuch**. Antippen → **Installieren**.
3. **Starten** und **In der Seitenleiste anzeigen** einschalten.
4. In der Seitenleiste auf **Kochbuch** tippen. Bei leerem Kochbuch kannst du Beispielrezepte anlegen.

<details>
<summary>Ohne Knopf</summary>

*Einstellungen → Add-ons → Add-on-Store → ⋮ (oben rechts) → Repositories*, dort
`https://github.com/igotglitches/ha-kochbuch` eintragen, **Hinzufügen**, Seite neu laden, weiter mit Schritt 2.
</details>

Mehr zur Bedienung: [Anleitung](kochbuch/DOCS.md) · Änderungen: [Changelog](kochbuch/CHANGELOG.md)

## Mitmachen

Fehler und Wünsche gern als [Issue](https://github.com/igotglitches/ha-kochbuch/issues).
Technische Hinweise für Entwickler stehen in [DEVELOPMENT.md](DEVELOPMENT.md).

## Lizenz

[MIT](LICENSE)
