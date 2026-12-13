# Kochbuch

Persönliches digitales Kochbuch für Home Assistant.

## Erste Schritte

Nach dem Start **In der Seitenleiste anzeigen** einschalten; das Kochbuch erscheint dann mit dem
Kochmützen-Symbol. Bei leerem Kochbuch kannst du Beispielrezepte anlegen, eigene Rezepte hinzufügen
oder `.cook`-Dateien importieren.

## Bedienung

- **Finden:** Suchfeld (Titel, Zutat, Tag) und **Filter**: Gesamtzeit, Status, Tags und
  „Rezeptsuche anhand vorhandener Zutaten“. Ein Tag-Haken schränkt ein (✓), ein zweiter Klick schließt
  den Tag aus (✕), ein dritter hebt das auf.
  Rezepte mit dem Tag **nicht nochmal** sind von vornherein ausgeblendet. Passt kein Rezept zu allen Filtern, zeigt das Kochbuch die
  Rezepte, die die meisten erfüllen, und auf jeder Karte, was fehlt.
- **Rezept:** Portionen bzw. Backform ändern rechnet alle Mengen um, US-Einheiten lassen sich metrisch
  anzeigen. 📌 pinnt das Rezept oben auf die Startseite.
- **Kochmodus:** „Kochen starten“ zeigt einen Schritt nach dem anderen in großer Schrift, jeweils mit
  den Zutaten dieses Schritts.

## Daten

Alle Rezepte liegen im Add-on-Ordner `/data` und sind damit in den
Home-Assistant-Backups enthalten. Das Code-Repository enthält keine Rezepte.

Jedes Rezept ist eine Textdatei im [Cooklang](https://cooklang.org)-Format
(`/data/recipes/<name>.cook`), Fotos liegen im gleichnamigen Ordner daneben.
Gelöschte Rezepte landen in `/data/trash` und lassen sich von dort zurückholen.

## Rezepte erfassen

Auf der Startseite unten rechts **+** antippen. Drei Wege, alle mit der KI von Home Assistant
(`ai_task`, z. B. Google Gemini; Auswahl unter **ⓘ Systeminfo → KI fürs Erfassen**):

- **Link**: Adresse einer Rezeptseite einfügen. Strukturierte Rezeptdaten der Seite (schema.org)
  werden bevorzugt, sonst liest die KI den Seitentext. Das Foto des Gerichts wird übernommen.
- **Text**: Rezept frei tippen oder mit der Diktierfunktion deines Geräts einsprechen.
- **Foto**: Rezeptkarte oder Buchseite fotografieren, bis zu 4 Seiten. Die Fotos bleiben als
  „Vorlage“ am Rezept. Dafür legt das Add-on die Fotos kurz in den Medienordner von Home Assistant
  (`/media/kochbuch/erfassen`) und löscht sie nach der Erkennung wieder.

Jede Erfassung endet als **Entwurf**: Du prüfst Titel, Mengen und Schritte und speicherst erst dann.
Unleserliche Stellen markiert die KI mit `[?]`. Ist die KI überlastet, versucht das Add-on es bis zu
etwa 3 Minuten lang erneut (eine zweite KI-Entität in Home Assistant springt dabei ein). Die Erfassung
läuft im Add-on weiter, auch wenn du die Seite verlässt. Entwürfe, die nicht gespeichert werden, verschwinden nach 14 Tagen.

## Einkaufsliste

Pinne die Rezepte an, die du kochen willst (📌 auf der Rezeptseite). Auf der Startseite erscheint dann
im Bereich „Angepinnt“ der Knopf **🛒 Einkaufsliste**. Dort siehst du alle Zutaten zusammengefasst:
gleiche Zutaten werden addiert (auch „Zwiebel“/„Zwiebeln“ oder „weiche Butter“/„Butter“), Packungen und
Stückzahlen auf ganze Stück aufgerundet. Pro Rezept kannst du die Portionen ändern. **Liste kopieren**
legt die Liste in die Zwischenablage, eine Zutat pro Zeile – zum Einfügen in deine Einkaufs-App.

## Rezepte importieren

Auf der Startseite **+** → **Cooklang-Dateien importieren** antippen, eine oder mehrere `.cook`-Dateien wählen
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
