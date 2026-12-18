# Changelog

## 0.4.6

- Alle Symbole (Pin, Einkaufswagen, Uhr, Hand, Flamme, Pfeile, Papierkorb, Kamera …) stammen jetzt aus einem gemeinsamen Satz statt aus Emojis; der Pin erscheint nur noch einmal.
- Editor: Pfeile und Papierkorb sind kräftiger und als Buttons erkennbar; die Kamera am Foto-Button sitzt mittig (#28, #29).
- Beschriftete Buttons (z. B. „Einkaufsliste“, „Filter“) werden auf dem iPhone hoffentlich nicht mehr teilweise ausgeblendet; die runden Enden werden jetzt anders gezeichnet (#25).

## 0.4.5

- Heller Modus: Suchfeld und Filter-Button heben sich besser vom Hintergrund ab (#27).
- Editor: Die Buttons zum Verschieben und Löschen eines Schritts sind als Buttons erkennbar (#28).
- Neues Kamerasymbol am Foto-Button, sauber ausgerichtet (#29).

## 0.4.4

- Rezepte mit dem Tag **nicht nochmal** sind in der Übersicht ausgeblendet; im Filter lassen sie sich wieder anzeigen.

## 0.4.3

- iPhone: Beim Button „Einkaufsliste“ fehlte das Mittelstück (#25).
- Sicherheit: Das Add-on nimmt nur noch Anfragen von Home Assistant an und begrenzt die Größe von Uploads und Bildern (Import höchstens 256 MB auf einmal).
- Sicherheit: Rezept-Links, die ins eigene Heimnetz führen, werden nicht mehr geladen.

## 0.4.2

- Bedienung mit der Tastatur: Man sieht wieder, welcher Button oder welches Feld gerade ausgewählt ist.
- Etwas mehr Kontrast bei Schrittnummern und markierten Mengen im hellen Modus.

## 0.4.1

- Weichere Ecken an Kacheln, Buttons und dem Symbol – jetzt auch in Firefox und auf dem iPhone (#16).
- Buttons mit Beschriftung haben runde Enden.
- Unter Windows sitzt die Schrift mittiger; der Zurück-Pfeil steht auf einer Höhe mit dem Titel.

## 0.4.0

- Technischer Umbau: Das Add-on läuft intern mit einer neuen Programmiersprache (Rust). Für dich ändert sich nichts. Falls dir etwas anders vorkommt als vorher, melde es bitte.

## 0.3.6

- Eigenes Symbol (Kochmütze) im Add-on-Store, überarbeitete Beschreibung und Anleitung.
- Lizenz: MIT.

## 0.3.5

- Einkaufsliste vereinfacht: nur noch die zusammengefasste Liste mit **Liste kopieren** (zum Einfügen in eine andere App); Haken und Senden an Home Assistant entfallen.

## 0.3.4

- Neu: **Einkaufsliste** (#15). Sobald Rezepte angepinnt sind, fasst sie alle Zutaten zusammen – Portionen pro Rezept einstellbar, Vorhandenes abhaken – und setzt sie auf eine To-do-Liste in Home Assistant (oder „Liste kopieren“).

## 0.3.3

- Passt kein Rezept zu allen Filtern, zeigt die Übersicht die Rezepte, die die meisten erfüllen – mit dem Hinweis „Kein Rezept erfüllt alle Filter“ und auf jeder Karte, was fehlt. (#13)
- In Home Assistant entfällt auf der Startseite die zweite „Kochbuch“-Kopfzeile; die übrigen Seiten haben eine flachere Kopfzeile. (#12)
- Lange Rezepttitel werden getrennt statt abgeschnitten (Silbentrennung). (#14)

## 0.3.2

- Filter: Ein zweiter Klick auf einen Tag schließt ihn aus (✕, z. B. „ohne Ofen“), ein dritter hebt das wieder auf. (#11)
- Das **+** im runden Knopf unten rechts sitzt jetzt mittig.

## 0.3.1

- KI zuverlässiger (#9): Bei Überlastung („high demand“) bis zu etwa 3 Minuten lang neue Versuche mit wachsenden Pausen; die Seite zeigt, was gerade passiert. Gibt es eine zweite KI-Entität, springt sie ein.
- Erfassen läuft im Hintergrund weiter, auch wenn die Seite verlassen oder das Handy gesperrt wird.
- Selbstkontrolle: Fehlen Zutaten oder sind Einheiten als Zutat markiert, bekommt die KI ihre Antwort einmal zur Korrektur zurück.
- Kein stiller Notbehelf mehr: Bei einem Fehler gibt es „Erneut versuchen“ und – nur auf Wunsch – „Ohne KI übernehmen“.
- KI erfindet keine Mengen mehr („1 Prise Zimt“), Alternativen („oder Kuhmilch“) bleiben erhalten, Wartezeiten wie „über Nacht“ landen in der Gesamtzeit.
- Diktier-Hinweis ohne Gerätebezug (#10).

## 0.3.0

- Neue Seite „Rezept hinzufügen“ (das **+** unten rechts): Rezept per **Link**, **Text/Diktat** oder **Foto** erfassen. Die KI von Home Assistant (`ai_task`) macht daraus einen Cooklang-Entwurf mit markierten Zutaten, Portionen, Zeiten und Tags. (#6)
- Link: schema.org-Rezeptdaten werden bevorzugt (z. B. Chefkoch), sonst der Seitentext; Foto des Gerichts, Quelle und Autor werden übernommen. Ohne KI entsteht aus schema.org-Daten ein einfacher Entwurf.
- Foto: bis zu 4 Seiten; die Fotos bleiben als „Vorlage“ am Rezept.
- Jede Erfassung endet als Entwurf zum Prüfen; erst „Speichern“ legt das Rezept an.
- Bei Überlastung der KI („high demand“) automatische Wiederholung.
- Systeminfo: Auswahl der KI-Entität fürs Erfassen.
- „Importieren“ ist vom Seitenkopf auf die Seite „Rezept hinzufügen“ umgezogen.
- Umschalter im Filter sauber zentriert.
- Add-on braucht Zugriff auf den Medienordner (`media`), um Fotos an die KI zu übergeben.

## 0.2.10

- Zutatensuche heißt jetzt „Rezeptsuche anhand vorhandener Zutaten“ und steht am Ende des Filterbereichs.
- Pin-Knopf in der Rezeptansicht gut erkennbar: Kontur in Textfarbe, angepinnt ausgefüllt in Akzentfarbe.
- Alte Beispiel-Tags werden zugeordnet: „kuchen“ → „Kuchen & Dessert“, „usa“ → „Amerikanisch“, „backen“ → „Ofen“.

## 0.2.9

- Angepinnte Rezepte ganz oben, über dem Suchfeld, und auch beim Suchen/Filtern sichtbar.
- Tags in der richtigen Schreibweise, auch bei älteren Rezepten: „suppe“ → „Suppe“, „kuchen & dessert“ → „Kuchen & Dessert“ (gilt für alle Tags der Gruppen; beim nächsten Speichern auch in der Datei).

## 0.2.8

- Suche nach vorhandenen Zutaten (Filter → „Zutaten vorhanden“, mit Komma getrennt): Rezept enthält „mindestens eine“ (meiste Treffer zuerst) oder „alle“. Erkennt Mehrzahl und Wortzusammensetzungen (Zwiebeln ↔ Zwiebel, Hackfleisch ↔ Rinderhackfleisch). Karten zeigen „2 von 3 Zutaten“. (#4)
- Läuft jetzt auch auf Raspberry Pi 4/5 und Home Assistant Green/Yellow (aarch64). Installationsknopf in der Anleitung. (#8)

## 0.2.7

- Rezepte anpinnen (📌 in der Rezeptansicht), auch mehrere. Angepinnte stehen oben auf der Startseite, „Liste leeren“ entfernt alle Pins. Die Liste ist auf allen Geräten gleich. (#1)
- Systeminfo-Link vom Kopf ans Seitenende verschoben. (#2)
- Abgelaufene Home-Assistant-Sitzung (HTTP 401, z. B. nach längerer Pause in der App): Das Kochbuch wiederholt die Anfrage automatisch, bis HA die Sitzung erneuert hat, statt „HTTP 401“ anzuzeigen. Gilt auch fürs Speichern. (#3)

## 0.2.6

- Tags in Gruppen (Art, Hauptzutat, Küche, Zubereitung; nicht zugeordnete unter „Weitere“).
- Filter: innerhalb einer Gruppe genügt einer der Haken (z. B. Geflügel oder Fisch), die Gruppen werden kombiniert (… und Ofen).
- Editor: Tags per Haken in denselben Gruppen statt Kommaliste; eigene Tags weiter über ein Eingabefeld.

## 0.2.5

- Krümmungsstetige Ecken (Superellipse, „Squircle“) für Karten, Knöpfe, Eingabefelder und Dialoge – nativ in Chrome/Edge, per Maske gleicher Kontur in Safari/iPhone.
- Flächige Optik: Karten ohne Schatten, Eingabe- und Auswahlfelder gefüllt statt umrandet, einheitliche Auswahlfelder auch in Safari.

## 0.2.4

- Filter: Schieber für die Gesamtzeit in groben Stufen (15, 30, 45 Min., 1, 1½, 2, 3 Std., beliebig).
- Beispielrezepte mit korrekt geschriebenen Tags.

## 0.2.3

- Import von Cooklang-Dateien (mehrere auf einmal, Fotos mit gleichem Dateinamen werden zugeordnet). Doppelte werden übersprungen, Überschreiben nur auf Wunsch.
- Zeiten nach Cooklang-Standard: `prep time` (Arbeitszeit), `cook time` (Koch-/Backzeit), `time required` (Gesamtzeit; sonst Summe). Ältere Schlüssel werden weiter gelesen und beim Speichern umgestellt.
- Zeitangaben in Schritten auf Deutsch („60–75 Min.“ statt „60-75 minutes“).
- Mehr Mengeneinheiten mit Brüchen beim Skalieren (Zehen, Stange, Tasse, Kugel, cm …).
- Rezeptansicht zeigt Autor und Quelle kurz („chefkoch.de · von …“).

## 0.2.2

- Stöbern: Filter jetzt als aufklappbarer Bereich mit Checkboxen statt seitlich scrollender Bänder (funktioniert auch mit der Maus). Mehrere Status (eins davon) und mehrere Tags (alle davon) kombinierbar.
- Tags ohne #-Zeichen.

## 0.2.1

- Add-on beendet sich beim Stoppen/Aktualisieren sauber (keine Supervisor-Warnung „did not handle SIGTERM“ mehr).

## 0.2.0

- Rezepte als Cooklang-Dateien in `/data/recipes` (Metadaten: Titel, Status, Tags, Portionen, Form, Zeiten, Quelle).
- Stöbern: Karten mit Foto, Arbeits- und Gesamtzeit; Suche (auch nach Zutaten), Filter nach Status und Tags.
- Rezeptansicht: Portionen und Backform (Fläche) umrechnen, US-Einheiten und °F in metrisch umrechnen.
- Bearbeiten im Formular mit „+ Zutat“/„+ Zeit“ und Live-Vorschau; Rohtext optional. Löschen verschiebt in den Papierkorb.
- Rezeptfoto hochladen (wird verkleinert).
- Kochmodus: ein Schritt pro Ansicht, große Schrift, skalierte Mengen im Text, Wischen oder Pfeiltasten.
- Beispielrezepte auf Knopfdruck.

## 0.1.0

- Grundgerüst: Add-on startet, Seite „Kochbuch läuft“ in der Seitenleiste.
- Verbindungstest zu Home Assistant und Anzeige der KI-Task-Entitäten.
