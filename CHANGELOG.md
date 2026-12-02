# Changelog

Format nach [Keep a Changelog](https://keepachangelog.com/de/1.1.0/). batchTool für Open CAD Studio setzt die
Versionen von batchTool 2 für BricsCAD (Repository `batchToolPlugin`, BSL) fort.

## [3.0.0] - unveröffentlicht

### Neu
- **batchTool als Plugin für Open CAD Studio** (Rust, GPL-3.0-only), Plugin-Schnittstelle 36 (Open CAD Studio
  nach v2026.48). Menüband-Reiter „batchTool“, Befehle `BATCHTOOL`/`BT`, `BT_…`. Oberfläche deutsch und englisch nach
  der Sprache von Open CAD Studio.
- Ein Fenster mit den Reitern Dateien, Text, Attribute, Layer, Skripte; der gezeigte ist blau (Knopf im
  Hauptfarbton, neu in Schnittstelle 36). Die Einstellungen aller Reiter bleiben erhalten (`settings.json`).
- Text, Attribute und Layer bearbeitet batchTool im Zeichnungsmodell von Open CAD Studio, ohne Editor: jede
  Zeichnung wird einmal gelesen und nur bei einer Änderung einmal geschrieben (im Format, das sie hatte). 400
  Testzeichnungen in 2,6 s.
- Lauf in Schritten zu 10 Zeichnungen (Open CAD Studio beendet stumme und sehr lange Plugin-Befehle), Fortschritt
  und Abbrechen in der Statusleiste, Schlussfenster mit Zusammenfassung und Fehlern, Protokolldatei
  `batchTool_<Datum>.log` im Ordner.
- Skript-Reiter statt LISP (Open CAD Studio hat kein LISP): `.scr`-Dateien laufen je Zeichnung in einem Open CAD
  Studio ohne Fenster (`--each`), danach `QSAVE`; Ergebnis je Zeichnung, Zeitgrenze, Abbrechen nach der laufenden
  Zeichnung, kein Flackern.
- Text: MTEXT nur im sichtbaren Text (Formatcodes bleiben), ganze Wörter mit Umlauten, Bemaßungstext und
  Multiführungen, Bereiche Modellbereich/Layouts/Blockdefinitionen, CSV mit `;` oder `,`, zentrierte und
  rechtsbündige Texte werden neu ausgerichtet (TrueType-Breiten wie in openCirt).
- Attribute: eigene Optionen für Groß-/Kleinschreibung, ganze Wörter, reguläre Ausdrücke; Blockfilter mit `*`/`?`
  und dem eigentlichen Namen parametrischer (BricsCAD) und dynamischer Blöcke; konstante Attribute (in der
  Blockdefinition) und verschachtelte Blöcke.
- Layer: Namen oder Muster mit `*`/`?`; neu „Leere Layer löschen“, „Im Namen ersetzen“, „Sperren/Entsperren“;
  Farbe als Index, Name oder RGB; fehlende Standard-Linientypen werden ergänzt; „Layer einlesen“ mit Zahl der
  Zeichnungen und Objekte je Layer, als Vorschlag im Formular und als CSV.
- Übersprungen werden die aktive Zeichnung, Zeichnungen mit `.dwl` daneben, schreibgeschützte und leere Dateien;
  Objekte auf gesperrten Layern bleiben unberührt.
- `BT_RUN [einstellungen.json]` für Skripte.
- Handbuch (Typst → PDF, 17 Seiten, Bilder nur aus erfundenen Zeichnungen, englische Kurzfassung), CC BY 4.0.

### Geändert gegenüber batchTool 2
- Sicherung `<Name>.dwg.bak` (mit Zeitstempel `<Name>_JJJJMMTT_hhmmss.dwg.bak`) statt `<Name>.bak`, die jedes
  spätere Speichern im CAD-Programm überschreibt; „ältere löschen“ löscht nur die der Zeichnung selbst; ein eigener
  Sicherungsordner behält die Unterordner.
- Das Suchfeld und die Tabelle der Ersetzungen gelten beide (erst das Feld, dann die Zeilen).
- Ein Layer, den eine Zeichnung nicht hat, verwirft ihre anderen Änderungen nicht mehr.
- Layer, die noch in Blockdefinitionen stecken, werden nicht gelöscht (es blieben Objekte ohne Layer).
- Transparenz wird richtig umgerechnet.

### Entfallen
- LISP-Reiter (siehe Skripte), „Verify required attributes“, Kurzbefehle ohne Wirkung, Löschen von
  `bmk_counters.tmp` (Rest aus openCirt).

### Geprüft
- 45 Tests (Ersetzen, MTEXT, Text, Attribute, Layer, Dateien, Sicherungen, Lauf, Skripte, Fenster).
- Open CAD Studio v2026.48 unter Linux auf einem eigenen Testbildschirm: alle Reiter, Layer einlesen, Lauf über 8
  und 400 erfundene Zeichnungen (zweiter Lauf: nichts geändert, nichts geschrieben), Skripte auf 400 Zeichnungen,
  Abbrechen, englische Oberfläche.
- Testbuild mit Schnittstelle 36: lädt neben openCirt und openCableDesign, blauer Reiter, Lauf über 12 erfundene
  Zeichnungen mit Text, Attributen, Layern und Skripten.
- BricsCAD V27: `AUDIT` ohne Fehler bei von batchTool geschriebenen und danach per Skript gespeicherten
  Zeichnungen; Texte, Attribute und Layer wie erwartet.
