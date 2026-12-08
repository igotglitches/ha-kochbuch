# Kochbuch

Persönliches digitales Kochbuch für Home Assistant.

## Installation

1. **Einstellungen → Add-ons → Add-on-Store**, oben rechts **⋮ → Repositories**.
2. `https://github.com/igotglitches/ha-kochbuch` eintragen, **Hinzufügen**.
3. Im Store **Kochbuch** öffnen, **Installieren**, danach **Starten**.
4. **In Seitenleiste anzeigen** einschalten. Das Kochbuch erscheint mit dem Kochmützen-Symbol.

## Daten

Alle Rezepte liegen im Add-on-Ordner `/data` und sind damit in den
Home-Assistant-Backups enthalten. Das Code-Repository enthält keine Rezepte.

Jedes Rezept ist eine Textdatei im [Cooklang](https://cooklang.org)-Format
(`/data/recipes/<name>.cook`), Fotos liegen im gleichnamigen Ordner daneben.
Gelöschte Rezepte landen in `/data/trash` und lassen sich von dort zurückholen.

## Rezepte importieren

Auf der Startseite oben **Importieren** antippen, eine oder mehrere `.cook`-Dateien wählen
und **Importieren** drücken. Bilder mit gleichem Dateinamen (`Käsekuchen.jpg` zu
`Käsekuchen.cook`) werden zum Rezeptfoto. Vorhandene Rezepte mit gleichem Titel werden nur
überschrieben, wenn du das ausdrücklich ankreuzt; die alte Fassung landet dann im Papierkorb.

## Rezeptformat

```
---
title: Pfannkuchen
status: bewährt          # gesammelt, ausprobiert, bewährt, standard
tags: [süß, schnell]
servings: 4
form: rund 26            # optional, für die Umrechnung auf andere Backformen
prep time: 25 min        # Arbeitszeit
cook time: 20 min        # Koch-/Backzeit
time required: 1 h       # optional: Gesamtzeit, falls mehr als beides zusammen
source: https://…
---

Verrühre @Mehl{250%g} mit @Milch{500%ml} und @Eiern{4} in einer #Schüssel{}.

Lass den Teig ~{20%Minuten} quellen.
```

- `@Zutat{Menge%Einheit}`, Hinweis in Klammern: `@Zwiebel{1}(gewürfelt)`
- `@Salz{=1%Prise}`: Menge wird nicht mitskaliert; `@?Petersilie{}`: optional
- `#Utensil{}`, `~{20%Minuten}` für Zeiten, `= Abschnitt`, `> Notiz`

Im Formular-Editor musst du das nicht tippen: „+ Zutat“ und „+ Zeit“ fügen die Markierungen ein.
