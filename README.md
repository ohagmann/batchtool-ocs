# batchTool für Open CAD Studio

*[English below](#english)*

batchTool bearbeitet viele DWG-Zeichnungen in einem Durchgang: Texte ersetzen, Attributwerte ändern,
Layer anlegen, ändern oder löschen und eigene Befehlsskripte auf jede Zeichnung anwenden. Es ist ein Plugin für
[Open CAD Studio](https://github.com/HakanSeven12/OpenCADStudio) und der Nachfolger von batchTool 2 für BricsCAD
([batchToolPlugin](https://github.com/ohagmann/batchToolPlugin)).

Text, Attribute und Layer bearbeitet batchTool direkt im Zeichnungsmodell von Open CAD Studio
(`opencaddocument`), ohne die Zeichnungen im Editor zu öffnen – ein paar Millisekunden je Zeichnung, kein
Flackern. Skripte laufen je Zeichnung in einem Open CAD Studio ohne Fenster.

**Handbuch:** [docs/handbuch/batchtool-handbuch.pdf](docs/handbuch/batchtool-handbuch.pdf) (Quelle `handbuch.typ`, bauen mit
`scripts/handbuch.sh`).

## Bedienung

Menüband-Reiter **batchTool** oder Befehl `BATCHTOOL` (kurz `BT`). Das Fenster hat fünf Reiter:

| Reiter | Inhalt |
|---|---|
| **Dateien** | Ordner (mit Unterordnern), Muster zum Ein- und Ausschließen (`*`, `?`, mehrere mit `;`), Sicherung, Protokolldatei, Liste der Zeichnungen |
| **Text** | Suchen und Ersetzen in TEXT, MTEXT, überschriebenem Bemaßungstext und Multiführungen; Klartext, ganze Wörter oder regulärer Ausdruck (`\1` im Ersatz); Modellbereich, Layouts, Blockdefinitionen; weitere Paare als Tabelle oder aus einer CSV-Datei |
| **Attribute** | Attributwerte von Blockreferenzen; Filter nach Blockname (auch der eigentliche Name parametrischer und dynamischer Blöcke) und Tag; leerer Suchtext = ganzen Wert überschreiben; unsichtbare, konstante und verschachtelte Attribute auf Wunsch |
| **Layer** | eine Liste von Operationen, der Reihe nach: anlegen, löschen (mit Objekten), leere löschen, umbenennen, im Namen ersetzen, Farbe (Index oder RGB), frieren/tauen, ein/aus, sperren/entsperren, Linientyp, Transparenz – Layername oder Muster mit `*` und `?`; „Layer einlesen“ zeigt die Layer aller Zeichnungen als Vorschläge und speichert sie als CSV |
| **Skripte** | Befehlsskripte (`.scr`), der Reihe nach je Zeichnung, danach `QSAVE` |

Mit **Start** laufen die eingeschalteten Reiter auf jede Zeichnung, in der Reihenfolge Text → Attribute → Layer.
Jede Zeichnung wird einmal gelesen und – nur wenn sich etwas ändert – einmal geschrieben, vorher gesichert.
Fortschritt und **Abbrechen** stehen in der Statusleiste. Am Ende zeigt ein Fenster die Zusammenfassung; sind
Skripte eingeschaltet, fragt es, ob sie jetzt laufen sollen.

Die Einstellungen aller Reiter bleiben erhalten (`~/.config/batchtool/settings.json`, unter Windows
`%APPDATA%\batchtool\settings.json`). Die Oberfläche ist deutsch oder englisch, wie Open CAD Studio.

### Sicherungen

Vor dem Ändern kopiert batchTool eine Zeichnung nach `<Name>.dwg.bak` (mit Zeitstempel
`<Name>_JJJJMMTT_hhmmss.dwg.bak`), im Ordner der Zeichnung oder in einem eigenen Ordner mit denselben
Unterordnern. Nicht `<Name>.bak`: das ist die Sicherung des CAD-Programms, die jedes spätere Speichern
überschreibt. Zum Zurückholen `.bak` vom Namen entfernen.

### Was übersprungen wird

Die in Open CAD Studio aktive Zeichnung, Zeichnungen mit einer Sperrdatei `.dwl` daneben (in einem CAD-Programm
offen), schreibgeschützte und leere Dateien. Objekte auf gesperrten Layern bleiben unverändert. Andere in Open
CAD Studio offene Zeichnungen kann das Plugin nicht erkennen – bitte vorher schließen.

### Skripte

Open CAD Studio hat kein LISP. Skripte sind Zeilen für die Befehlszeile; eine leere Zeile ist Enter. Ein Plugin
darf in Open CAD Studio keine Zeichnungen öffnen, speichern oder schließen. batchTool startet deshalb je
Zeichnung ein Open CAD Studio ohne Fenster (`OpenCADStudio --each <skript> <zeichnung>`), das die Zeichnung
öffnet, die Zeilen aller eingeschalteten Skripte ausführt, mit `QSAVE` speichert und schließt. Meldet Open CAD
Studio dabei einen Fehler, steht die Zeichnung im Protokoll als Fehler. Abbrechen wartet die laufende Zeichnung
ab. `BATCHTOOL_OCS` nennt ein anderes Open CAD Studio für die Skripte.

### Befehle

| Befehl | Wirkung |
|---|---|
| `BATCHTOOL`, `BT` | Fenster öffnen (`BATCHTOOL TEXT` öffnet den Reiter Text usw.) |
| `BT_FILES`, `BT_TEXT`, `BT_ATTRIBUTES`, `BT_LAYERS`, `BT_SCRIPTS` | Fenster auf diesem Reiter öffnen |
| `BT_RUN [einstellungen.json]` | Text, Attribute und Layer mit den gespeicherten (oder angegebenen) Einstellungen, ohne Fenster – für Skripte. Sehr große Läufe trennt besser das Fenster in Schritte (Open CAD Studio begrenzt die Dauer eines Befehls) |

`BT_PREPARE`, `BT_STEP`, `BT_END`, `BT_SCAN`, `BT_SCRIPT_…` benutzt das Fenster selbst.

## Unterschiede zu batchTool 2 (BricsCAD)

- Kein LISP-Reiter, dafür Skripte (`.scr`), siehe oben.
- Sicherung `<Name>.dwg.bak` statt `<Name>.bak`; nur geänderte Zeichnungen werden gesichert und gespeichert, im
  Format, das sie hatten.
- Text: in MTEXT wird nur der sichtbare Text durchsucht, Formatcodes bleiben unberührt; „ganze Wörter“ kennt
  Umlaute; Bemaßungstext und Multiführungen, Layouts und Blockdefinitionen sind wählbar; das Feld oben und die
  Tabelle gelten beide; zentrierte und rechtsbündige Texte werden neu ausgerichtet.
- Attribute: eigene Optionen für Groß-/Kleinschreibung, ganze Wörter und reguläre Ausdrücke; Blockfilter mit
  Mustern und dem eigentlichen Namen parametrischer Blöcke; „konstant“ und „verschachtelt“ wirken.
- Layer: Muster statt einzelner Namen; die Schnelloperationen sind Operationen der Liste; fehlt ein Layer in einer
  Zeichnung, bleiben ihre anderen Änderungen erhalten; ein Standard-Linientyp, der fehlt, wird ergänzt; die
  Transparenz wird richtig umgerechnet; Layer, die noch in Blockdefinitionen stecken, werden nicht gelöscht.
- Kein Aufräumen von `bmk_counters.tmp` mehr (Rest aus openCirt).

## Installation

Open CAD Studio mit Plugin-Schnittstelle 36 oder neuer (v2026.48 hat 33 und lädt batchTool 3.0.0 nicht). Die Plugin-Datei (`libbatchtool_ocs.so`,
`batchtool_ocs.dll`) und `crates/batchtool-ocs/plugin.toml` in den Plugin-Ordner von Open CAD Studio legen:
`~/.config/OpenCADStudio/plugins/batchtool/` (Linux), `%APPDATA%\OpenCADStudio\plugins\batchtool\` (Windows).
Open CAD Studio neu starten.

## Bauen

```sh
cargo build --release -p batchtool-ocs
cargo test --workspace
```

Zum Ausprobieren legt `cargo run -p batchtool-core --example sample_drawings -- <ordner> 20` erfundene
Zeichnungen an; `--example dump -- <zeichnung.dwg>` zeigt Texte, Attribute und Layer einer Zeichnung.

| Teil | Inhalt |
|---|---|
| `crates/batchtool-core` | die Arbeit an den Zeichnungen, ohne Oberfläche, mit Tests |
| `crates/batchtool-ocs` | das Plugin: Menüband, Fenster, Lauf in Schritten |

## Lizenz

Programmcode: GPL-3.0-only (wie die Plugin-Schnittstelle von Open CAD Studio), siehe [LICENSE](LICENSE).
Handbuch: CC BY 4.0, siehe [LICENSE-CC-BY-4.0.txt](LICENSE-CC-BY-4.0.txt).
batchTool 2 für BricsCAD bleibt unter der Business Source License.

---

## English

batchTool changes many DWG drawings in one go: replace texts, change attribute values, create, change or delete
layers and run command scripts on every drawing. It is a plugin for
[Open CAD Studio](https://github.com/HakanSeven12/OpenCADStudio) and the successor of batchTool 2 for BricsCAD.

Texts, attributes and layers are changed directly in the drawing model of Open CAD Studio, without opening the
drawings in the editor – a few milliseconds per drawing, no flicker. Scripts run per drawing in an Open CAD
Studio without window.

**Use:** ribbon tab **batchTool** or command `BATCHTOOL` (`BT`). Tabs: **Files** (folder, include/exclude
patterns, backups, log file), **Text** (TEXT, MTEXT, overridden dimension text, multileaders; plain, whole words
or regular expression; model space, layouts, block definitions; more pairs as a table or from CSV),
**Attributes** (block and tag filters, effective names of parametric/dynamic blocks; empty search overwrites the
value), **Layers** (a list of operations on names or `*`/`?` patterns; scan the layers of all drawings),
**Scripts** (`.scr` files, run per drawing, then QSAVE). **Start** runs text → attributes → layers on every
drawing, writes only drawings that change and backs them up first as `<name>.dwg.bak`. Progress and **Cancel**
are in the status bar.

The language follows Open CAD Studio (German or English). Settings are kept in
`~/.config/batchtool/settings.json` (Windows `%APPDATA%\batchtool\settings.json`).

**Install:** Open CAD Studio with plugin interface 36 or later (v2026.48 has 33 and does not load it). Put the plugin library and `crates/batchtool-ocs/plugin.toml` into
`~/.config/OpenCADStudio/plugins/batchtool/` (Windows `%APPDATA%\OpenCADStudio\plugins\batchtool\`) and restart.

**Manual** (German, with an English summary): [docs/handbuch/batchtool-handbuch.pdf](docs/handbuch/batchtool-handbuch.pdf).

**License:** GPL-3.0-only (code), CC BY 4.0 (manual).
