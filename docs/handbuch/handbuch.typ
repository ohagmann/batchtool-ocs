// batchTool für Open CAD Studio – Handbuch
// Übersetzen: scripts/handbuch.sh (docs/handbuch/handbuch.typ → docs/handbuch/batchtool-handbuch.pdf).
// Bilder: bilder/*.jpg, nur erfundene Zeichnungen (cargo run -p batchtool-core --example sample_drawings).

#let stand = "02.12.2026"
#let version = "3.0.0"

#set document(title: "batchTool für Open CAD Studio – Handbuch", author: "Oliver Hagmann")
#set text(font: "Liberation Sans", size: 10pt, lang: "de", hyphenate: true)
#set par(justify: true, leading: 0.62em, spacing: 0.9em)
#set heading(numbering: "1.1")
#set page(
  paper: "a4",
  margin: (top: 24mm, bottom: 22mm, left: 22mm, right: 20mm),
  header: context {
    if counter(page).get().first() > 1 {
      set text(size: 8.5pt, fill: luma(90))
      grid(
        columns: (1fr, auto, 1fr),
        align(left)[batchTool für Open CAD Studio], align(center)[Handbuch], align(right)[#stand],
      )
      v(-0.4em)
      line(length: 100%, stroke: 0.4pt + luma(170))
    }
  },
  footer: context {
    set text(size: 8.5pt, fill: luma(90))
    line(length: 100%, stroke: 0.4pt + luma(170))
    v(-0.4em)
    grid(
      columns: (1fr, 1fr),
      align(left)[Version #version],
      align(right)[Seite #counter(page).display() von #counter(page).final().first()],
    )
  },
)

#show heading.where(level: 1): it => {
  set text(size: 17pt, fill: rgb("#2563C9"))
  block(above: 2.2em, below: 1.1em, sticky: true, it)
}
#show heading.where(level: 2): it => {
  set text(size: 12.5pt)
  block(above: 1.4em, below: 0.7em, sticky: true, it)
}
#show heading.where(level: 3): it => {
  set text(size: 10.5pt)
  block(above: 1.1em, below: 0.6em, sticky: true, it)
}

// Bausteine
#let blau = rgb("#2563C9")
#let menu(..teile) = text(weight: "bold", teile.pos().join[ ▸ ])
#let taste(t) = box(
  inset: (x: 3pt, y: 1.5pt),
  outset: (y: 1.5pt),
  radius: 2pt,
  stroke: 0.5pt + luma(150),
  fill: luma(245),
  text(font: "Liberation Mono", size: 8.5pt, t),
)
#let hinweis(titel: "Hinweis", body) = block(
  width: 100%,
  inset: 8pt,
  radius: 3pt,
  fill: rgb("#EEF3FC"),
  stroke: (left: 2.5pt + blau),
  [#text(weight: "bold", fill: blau)[#titel:] #body],
)
#let achtung(body) = block(
  width: 100%,
  inset: 8pt,
  radius: 3pt,
  fill: rgb("#FDF3E7"),
  stroke: (left: 2.5pt + rgb("#b45309")),
  [#text(weight: "bold", fill: rgb("#b45309"))[Achtung:] #body],
)
#let bild(datei, breite: 100%, unterschrift) = figure(
  box(stroke: 0.5pt + luma(180), image("bilder/" + datei, width: breite)),
  caption: unterschrift,
)
#show figure.caption: set text(size: 8.5pt, fill: luma(70))
#show raw: set text(font: "Liberation Mono", size: 8.8pt)
#show raw.where(block: true): it => block(
  width: 100%, inset: 7pt, radius: 3pt, fill: luma(246), stroke: 0.4pt + luma(210), it,
)
#show table.cell.where(y: 0): set text(weight: "bold")
#set table(stroke: 0.4pt + luma(170), inset: 5pt)

#let gewaehrleistung = block(width: 100%, inset: 9pt, radius: 4pt, stroke: 0.8pt + rgb("#b45309"))[
  #text(weight: "bold")[batchTool comes with ABSOLUTELY NO WARRANTY, to the extent permitted by
  applicable law. Use at your own risk; keep backups and check the drawings after a run.]

  batchTool wird ohne jegliche Gewährleistung bereitgestellt, soweit gesetzlich zulässig. Die
  Nutzung erfolgt auf eigenes Risiko; Sicherungen behalten und die Zeichnungen nach einem Lauf
  prüfen.
]

// Titelseite
#page(header: none)[
  #v(40mm)
  #box(width: 22mm, height: 22mm, radius: 5mm, fill: blau,
    align(center + horizon, text(size: 30pt, fill: white, weight: "bold")[bT]))
  #v(8mm)
  #text(size: 30pt, weight: "bold")[batchTool]
  #v(1mm)
  #text(size: 14pt, fill: luma(80))[für Open CAD Studio]
  #v(14mm)
  #text(size: 20pt)[Handbuch]
  #v(3mm)
  #text(size: 11pt)[Viele DWG-Zeichnungen in einem Durchgang: Texte ersetzen, Attributwerte ändern, \
    Layer anlegen, ändern und löschen, Befehlsskripte ausführen]
  #v(1fr)
  #text(size: 10pt, fill: luma(80))[Version #version · Stand #stand \ © 2025–2026 Oliver Hagmann ·
    GNU GPL 3 / CC BY 4.0 (@lizenz) \ English summary: @english]
]

// Titelrückseite
#page(header: none)[
  #v(1fr)
  #gewaehrleistung
  #v(4mm)
  #text(size: 9pt, fill: luma(80))[© 2025–2026 Oliver Hagmann. Das Plugin steht unter der GNU
  General Public License, Version 3, dieses Handbuch unter Creative Commons Namensnennung 4.0
  International (@lizenz). Die Bilder zeigen nur erfundene Zeichnungen.]
]

#outline(title: [Inhalt], depth: 2, indent: 1.2em)
#pagebreak()

= Worum es geht

batchTool ändert viele Zeichnungen auf einmal: In allen DWG-Dateien eines Ordners ersetzt es
Texte, setzt Attributwerte, legt Layer an, färbt, friert, benennt oder löscht sie und führt
eigene Befehlsskripte aus. Was sonst Zeichnung für Zeichnung von Hand geschieht – ein neues
Datum in hundert Planköpfen, ein umbenannter Raum in allen Grundrissen, ein Layer, der überall
eine andere Farbe bekommen soll –, ist so in Sekunden erledigt.

Dieses Plugin ist batchTool für *Open CAD Studio* und der Nachfolger von batchTool 2 für
BricsCAD. Texte, Attribute und Layer bearbeitet es direkt in den Dateien, ohne die Zeichnungen
im Editor zu öffnen: ein paar Millisekunden je Zeichnung, kein Flackern auf dem Bildschirm.
Skripte laufen je Zeichnung in einem Open CAD Studio ohne Fenster (@skripte).

#figure(
  grid(
    columns: (1fr, 1fr),
    gutter: 6pt,
    box(stroke: 0.5pt + luma(180), image("bilder/vorher.jpg")),
    box(stroke: 0.5pt + luma(180), image("bilder/nachher.jpg")),
  ),
  caption: [Eine Zeichnung vor und nach einem Lauf: Texte ersetzt („Room“ → „Raum“, „overview“ →
  „Übersicht“, „and“ → „und“), Datum im Schriftfeld neu, Layer der Texte blau, Layer der Wände
  gefroren],
)

Der Weg durch einen Lauf:

+ Im Reiter *Dateien* den Ordner wählen und prüfen, welche Zeichnungen dazugehören (@dateien).
+ In den Reitern *Text*, *Attribute*, *Layer* und *Skripte* einstellen, was geschehen soll, und
  die Reiter einschalten, die laufen sollen (@text bis @skripte).
+ *Start*. batchTool sichert jede Zeichnung, bevor es sie ändert, und zeigt am Ende, was es
  getan hat (@lauf).

#achtung[*Cloud-Sync pausieren.* Ein Lauf schreibt in kurzer Zeit viele Dateien. Liegen die
Zeichnungen in einem Ordner, den ein Sync-Programm abgleicht (Dropbox, OneDrive, Nextcloud …),
pausiere es für die Dauer des Laufs. Sonst legt es Konfliktkopien an.]

== Der Reiter batchTool <reiter>

#bild("fenster.jpg")[Open CAD Studio mit dem Reiter batchTool und dem Fenster]

Im Menüband steht der Reiter *batchTool*. Der große Knopf #menu[batchTool] öffnet das Fenster;
die Knöpfe daneben öffnen es gleich auf einem bestimmten Reiter.

#bild("reiter.jpg", breite: 55%)[Der Reiter batchTool]

#hinweis[Open CAD Studio übersetzt die Beschriftungen im Menüband selbst; in der deutschen
Oberfläche steht dort deshalb „Attribut“ und „Ebene“, im Fenster „Attribute“ und „Layer“.
Gemeint ist dasselbe.]

== Das Fenster <fenster>

Oben im Fenster stehen die fünf Reiter als Knöpfe: *Dateien*, *Text*, *Attribute*, *Layer*,
*Skripte*. Der gezeigte ist blau. Ein Klick wechselt den Reiter; was eingetragen
ist, bleibt erhalten – auch nach dem Schließen und nach einem Neustart von Open CAD Studio
(@einstellungen).

Jeder Arbeitsreiter hat oben einen Haken (#menu[Text ersetzen], #menu[Attributwerte ersetzen],
#menu[Layer-Operationen ausführen], #menu[Skripte ausführen]). Nur eingeschaltete Reiter laufen.
Unten nennt das Fenster, was beim Start geschieht, zum Beispiel „Beim Start: Text → Attribute
→ Layer → Skripte“. #menu[Start] beginnt den Lauf, #menu[Schließen] schließt das Fenster und
behält die Einstellungen. Fehlt etwas – kein Ordner, kein Suchtext, kein Reiter eingeschaltet –,
bleibt das Fenster offen und nennt es rot.

Die Oberfläche ist deutsch oder englisch, je nach Sprache von Open CAD Studio.

= Installation <installation>

batchTool braucht Open CAD Studio mit Plugin-Schnittstelle 36 oder neuer; Version 2026.48 hat
noch Schnittstelle 33 und lädt es nicht. Das Plugin
besteht aus zwei Dateien:

- `libbatchtool_ocs.so` (Linux) bzw. `batchtool_ocs.dll` (Windows),
- `plugin.toml` (Name, Version, Schnittstelle).

Beide kommen in den Ordner `OpenCADStudio/plugins/batchtool/` in den Einstellungen von Open
CAD Studio – unter Linux `~/.config/OpenCADStudio/plugins/batchtool/`, unter Windows
`%APPDATA%\OpenCADStudio\plugins\batchtool\`. Danach Open CAD Studio neu starten; im Menüband
steht der Reiter *batchTool*. Ein neuer Stand wird genauso eingespielt, entfernt wird das Plugin
mit seinem Ordner.

Selbst bauen (Rust):

```sh
cargo build --release -p batchtool-ocs
```

= Dateien <dateien>

#bild("dateien.jpg", breite: 80%)[Reiter Dateien mit der Liste der Zeichnungen]

== Zeichnungen

/ Ordner: der Ordner mit den Zeichnungen; eintippen oder #menu[Durchsuchen…].
/ Unterordner einbeziehen: auch die Zeichnungen in allen Unterordnern.
/ Einschließen: Muster für den Dateinamen, mehrere mit `;` getrennt. `*` steht für beliebig viele
  Zeichen, `?` für genau eines; Groß- und Kleinschreibung spielen keine Rolle. Leer heißt `*.dwg`.
/ Ausschließen: Muster für Dateinamen, die nicht dazugehören.

#table(
  columns: (auto, 1fr),
  table.header[Einschließen][findet],
  [`*.dwg`], [alle Zeichnungen],
  [`Grundriss*.dwg`], [`Grundriss EG.dwg`, `Grundriss 1.OG.dwg` …],
  [`GA-*.dwg; Schema*.dwg`], [beides],
  [`Plan_??.dwg`], [`Plan_01.dwg` bis `Plan_99.dwg`, nicht `Plan_100.dwg`],
)

batchTool bearbeitet nur DWG-Dateien. Versteckte Dateien und Ordner (Name beginnt mit einem
Punkt) und der eigene Ordner für Sicherungen bleiben außen vor. #menu[Liste aktualisieren] zeigt,
welche Zeichnungen der Lauf bearbeiten wird, mit ihrem Unterordner; der Lauf selbst liest die
Liste beim Start neu.

== Sicherung <sicherung>

Ist #menu[Jede Zeichnung vor dem Ändern sichern] eingeschaltet (Vorgabe), kopiert batchTool jede
Zeichnung, bevor es sie zum ersten Mal schreibt:

#table(
  columns: (auto, 1fr),
  table.header[Einstellung][Sicherung von `Grundriss EG.dwg`],
  [Vorgabe], [`Grundriss EG.dwg.bak` – ein späterer Lauf ersetzt sie],
  [Datum und Uhrzeit im Namen], [`Grundriss EG_20261202_143022.dwg.bak` – jeder Lauf eine neue],
  [Ältere Sicherungen vorher löschen], [löscht vorher die Sicherungen *dieser* Zeichnung (mit
    und ohne Zeitstempel), nicht die anderer Zeichnungen],
  [Ablage: in eigenem Ordner], [im gewählten Ordner, mit denselben Unterordnern wie die
    Zeichnungen (`…/Sicherungen/Altbau/Bestand EG.dwg.bak`)],
)

Zum Zurückholen die Endung `.bak` vom Namen entfernen. Die Sicherung heißt bewusst nicht
`Grundriss EG.bak`: Unter diesem Namen legt das CAD-Programm bei jedem Speichern selbst eine
Sicherung an und würde die von batchTool überschreiben.

*Gesichert und gespeichert wird nur, was sich ändert.* Findet ein Lauf in einer Zeichnung nichts
zu tun, bleibt die Datei unberührt – auch ihr Änderungsdatum. Gespeichert wird im Format, das die
Zeichnung hatte.

== Weiteres

/ Geänderte Zeichnungen zur Prüfung neu lesen: liest jede geschriebene Zeichnung gleich wieder
  ein; lässt sie sich nicht lesen, meldet der Lauf einen Fehler (die Sicherung liegt daneben).
/ Protokoll als Datei: schreibt das Protokoll des Laufs als `batchTool_<Datum>_<Uhrzeit>.log` in
  den Ordner der Zeichnungen (@protokoll).

= Text <text>

#bild("text.jpg", breite: 80%)[Reiter Text: ein Suchpaar oben, zwei weitere in der Tabelle]

== Suchen und ersetzen

#menu[Suchen nach] und #menu[Ersetzen durch] bilden das Hauptpaar. Ersetzt wird jedes Vorkommen,
von links nach rechts; der eingesetzte Text wird nicht noch einmal durchsucht. Groß- und
Kleinschreibung spielen keine Rolle, außer #menu[Groß-/Kleinschreibung beachten] ist an.

#table(
  columns: (auto, auto, auto, 1fr),
  table.header[Art][Suchen][Ersetzen][Wirkung auf „Raum 1, Räume, RAUM1“],
  [Klartext], [`raum`], [`Zimmer`], [„Zimmer 1, Räume, Zimmer1“],
  [Nur ganze Wörter], [`raum`], [`Zimmer`], [„Zimmer 1, Räume, RAUM1“],
  [Regulärer Ausdruck], [`(\w+) (\d)`], [`\2-\1`], [„1-Raum, Räume, RAUM1“],
)

/ Nur ganze Wörter: Ein Treffer zählt nur, wenn kein Buchstabe, keine Ziffer und kein Unterstrich
  ihn fortsetzt. Umlaute und ß sind Buchstaben: `Raum` findet nichts in „Räume“. Beginnt der
  Suchtext mit einem Zeichen wie `-`, darf davor ein Buchstabe stehen: `-01` findet „RLT-01“,
  aber nicht „RLT-011“.
/ Regulärer Ausdruck: Der Suchtext ist ein Muster (Syntax der Rust-Bibliothek `regex`, ähnlich
  Perl). Im Ersatz stehen `\1`, `\2` … für die Gruppen in runden Klammern, wie in batchTool 2.
  Ein fehlerhaftes Muster meldet das Fenster beim Start.

== Weitere Ersetzungen

In der Tabelle stehen weitere Paare. Erst gilt das Paar oben, dann die Zeilen der Tabelle der
Reihe nach; jede arbeitet mit dem Ergebnis der vorigen. Leere Zeilen zählen nicht.
#menu[Add row] fügt eine Zeile an, ✕ entfernt sie.

#menu[CSV einlesen] füllt die Tabelle aus einer Textdatei mit einem Paar je Zeile – getrennt
mit Semikolon oder Komma (das erste Trennzeichen der Datei entscheidet), Werte auch in
Anführungszeichen, eine Kopfzeile „Suchen;Ersetzen“ wird übersprungen. Die Datei ersetzt die
Tabelle.

```
Suchen;Ersetzen
Room;Raum
overview;Übersicht
"Lager; Archiv";Archiv
```

== Textarten und Bereich

/ Einzeilig (TEXT): Texte. Zentrierte und rechtsbündige Texte werden nach dem Ersetzen neu
  ausgerichtet, damit sie an ihrem Platz bleiben (bei TrueType-Schriften; sonst nennt das
  Protokoll sie).
/ Mehrzeilig (MTEXT): Gesucht wird nur im sichtbaren Text. Formatcodes – Schrift, Höhe,
  Absätze, Brüche – bleiben, wie sie sind; ein Text, der über einen Formatwechsel hinweg läuft
  (zur Hälfte fett), wird deshalb nicht als Ganzes gefunden.
/ Bemaßungstext: nur ein überschriebener Bemaßungstext; `<>`, der Platzhalter für den Messwert,
  bleibt stehen („ca. <> mm“).
/ Multiführung: der Text von Multiführungen. (Der Text einer klassischen Führung ist ein MTEXT.)

Unter #menu[Bereich] wird gewählt, wo gesucht wird: *Modellbereich*, *Layouts* (Papierbereich,
oft mit den Schriftfeldern) und *Blockdefinitionen* – dort wirkt eine Änderung in jeder
Einfügung des Blocks. Externe Referenzen werden nie geändert. Texte auf *gesperrten Layern*
bleiben unberührt; das Protokoll nennt ihre Zahl.

= Attribute <attribute>

#bild("attribute.jpg", breite: 80%)[Reiter Attribute: das Datum im Block TITLE neu setzen]

== Filter

/ Blöcke: Blocknamen, mehrere mit `;`. Ein Name ohne `*` und `?` wird als Teil des Namens
  gesucht – `PLANKOPF` findet auch `PLANKOPF_A3` –, mit ihnen als Muster für den ganzen Namen.
  Leer heißt: alle Blöcke.
/ Attribute (Tags): Attributnamen, mehrere mit `;`, genau oder als Muster (`DATUM*`). Leer heißt:
  alle Attribute.

Groß- und Kleinschreibung spielen bei beiden keine Rolle. Für *parametrische Blöcke* (BricsCAD)
und *dynamische Blöcke* zählt ihr eigentlicher Name, nicht der Name der anonymen Kopie
(`*U12`), die das CAD-Programm für jede geänderte Einfügung anlegt.

== Wert

#menu[Suchen nach] und #menu[Ersetzen durch] arbeiten wie im Reiter Text, mit eigenen Haken für
Groß-/Kleinschreibung, ganze Wörter und reguläre Ausdrücke.

*Ohne Suchtext* wird der ganze Wert jedes passenden Attributs durch den Ersatz überschrieben –
so setzt man ein neues Datum, einen neuen Index oder leert ein Feld (Ersatz leer). Das Fenster
weist darauf hin; ohne Suchtext *und* ohne Filter (alle Attribute aller Blöcke) rot.

== Optionen und Bereich

/ Unsichtbare Attribute einbeziehen: sonst bleiben unsichtbare Attribute unberührt.
/ Konstante Attribute einbeziehen: Konstante Attribute stehen nicht in der Einfügung, sondern in
  der Blockdefinition; geändert wird dort, also für jede Einfügung des Blocks.
/ Verschachtelte Blöcke: auch Einfügungen, die selbst in einer Blockdefinition stehen.
/ Bereich: Modellbereich und Layouts.

Zentrierte und rechtsbündige Attribute werden nach der Änderung neu ausgerichtet. Attribute auf
gesperrten Layern bleiben unberührt.

= Layer <layer>

#bild("layer.jpg", breite: 80%)[Reiter Layer: vier Operationen, das Formular für eine fünfte und
die eingelesenen Layer]

== Operationen

Der Reiter hält eine Liste von Operationen, die in jeder Zeichnung der Reihe nach laufen. Mit ▲ ▼
wird die Reihenfolge geändert, ✕ entfernt eine Operation. Unter #menu[Operation hinzufügen]
werden Art, Layer und die Angaben der Art gewählt; #menu[Hinzufügen] hängt sie an die Liste an
und schaltet den Reiter ein.

Der Layer ist ein *Name oder ein Muster* mit `*` und `?` – `TEXT*` trifft alle Layer, die mit
„TEXT“ beginnen. Groß- und Kleinschreibung spielen keine Rolle.

#table(
  columns: (auto, 1fr),
  table.header[Art][Wirkung],
  [Layer anlegen], [neuer Layer mit Farbe; gibt es ihn schon, bleibt er, wie er ist],
  [Layer löschen (mit Objekten)], [löscht die Objekte auf dem Layer in Modellbereich und Layouts
    und danach den Layer],
  [Leere Layer löschen], [löscht Layer, die nichts benutzt (kein Objekt, auch nicht in
    Blockdefinitionen, nicht der aktuelle Layer); Muster leer = alle Layer prüfen],
  [Umbenennen], [ein Layer bekommt einen neuen Namen; seine Objekte ziehen mit],
  [Im Namen ersetzen], [ersetzt in den Namen der passenden Layer einen Teil:
    `ALT_` → `GA-` macht aus `ALT_TEXT` den Layer `GA-TEXT`],
  [Farbe], [Farbnummer 1–255, ein Name (rot, gelb, grün, cyan, blau, magenta, weiß, dunkelgrau,
    hellgrau) oder RGB `255,128,0`; #menu[oder wählen] öffnet die Farbauswahl],
  [Frieren / Tauen], [der aktuelle Layer lässt sich nicht frieren],
  [Ein / Aus], [Layer ein- oder ausschalten],
  [Sperren / Entsperren], [gesperrte Layer schützen ihre Objekte auch vor den Reitern Text und
    Attribute],
  [Linientyp], [fehlt der Linientyp in einer Zeichnung, ergänzt batchTool die Standardlinientypen
    Continuous, Dashed, Hidden, Center, Phantom, Dot, DashDot und Border; andere bleiben dann
    ungeändert],
  [Transparenz], [0 (deckend) bis 90 %],
)

*Was nicht geht, bleibt einfach.* Hat eine Zeichnung den Layer nicht, tut die Operation dort
nichts; die anderen Änderungen der Zeichnung gelten trotzdem. Nie angefasst werden Layer `0`,
`Defpoints` und Layer externer Referenzen (`XREF|LAYER`). Ein gesperrter Layer wird nicht
gelöscht, ebenso ein Layer, den noch eine Blockdefinition benutzt – sonst blieben Objekte ohne
Layer zurück. Umbenennen auf einen Namen, den es schon gibt, unterbleibt. Jeder solche Fall steht
im Protokoll.

== Layer einlesen

#menu[Layer einlesen] liest alle Zeichnungen der Liste und zeigt ihre Layer mit der Zahl der
Zeichnungen und Objekte („WALLS (12 Zeichn., 72 Obj.)“). Das Fenster schließt sich dafür kurz und
öffnet sich danach wieder. Die Layer stehen dann im Formular unter #menu[Vorschlag] zur Auswahl;
#menu[Liste speichern (CSV)] schreibt sie als Tabelle (`Layer;Zeichnungen;Objekte`).

= Skripte <skripte>

#bild("skripte.jpg", breite: 80%)[Reiter Skripte mit dem Ablauf für jede Zeichnung]

Open CAD Studio hat kein LISP. An die Stelle des LISP-Reiters von batchTool 2 treten
*Befehlsskripte* (`.scr`): Textdateien mit einer Zeile je Eingabe in die Befehlszeile, wie man
sie tippen würde; eine leere Zeile ist #taste[Enter].

```
ZOOM E
-PURGE A * N
```

#menu[Skript hinzufügen] nimmt eine Datei in die Liste; der Haken davor schaltet sie ein oder aus,
▲ ▼ ändern die Reihenfolge. #menu[Nach den Skripten speichern] hängt `QSAVE` an.
#menu[Ablauf zeigen] zeigt die Zeilen, die für jede Zeichnung laufen.

== Wie Skripte laufen

Ein Plugin darf in Open CAD Studio keine Zeichnungen öffnen, speichern oder schließen. batchTool
startet deshalb für jede Zeichnung ein *Open CAD Studio ohne Fenster*, das die Zeichnung öffnet,
die Zeilen aller eingeschalteten Skripte ausführt, mit `QSAVE` speichert und sich schließt. Auf
dem Bildschirm flackert nichts; eine Zeichnung braucht einige Zehntelsekunden.

- Die Skripte laufen *nach* Text, Attributen und Layern. Ist einer dieser Reiter eingeschaltet,
  fragt das Schlussfenster, ob die Skripte jetzt laufen sollen (@lauf).
- Vor dem ersten Skript wird jede Zeichnung gesichert, die der Lauf noch nicht gesichert hat.
- Meldet Open CAD Studio in einer Zeichnung einen Fehler (eine rote Zeile, etwa „Unbekannter
  Befehl“), steht sie im Protokoll als Fehler mit dieser Meldung. Was das Skript bis dahin getan
  hat, ist trotzdem gespeichert, wenn `QSAVE` folgt.
- Eine Zeichnung darf höchstens 300 Sekunden brauchen; danach wird ihr Lauf beendet und sie als
  Fehler gemeldet (`time_limit` in den Einstellungen, @einstellungen).
- #menu[Abbrechen] in der Statusleiste beendet die Skripte nach der laufenden Zeichnung – nie
  mitten im Speichern.

Für die Skripte nimmt batchTool das Open CAD Studio, in dem es selbst läuft. Die
Umgebungsvariable `BATCHTOOL_OCS` nennt ein anderes.

= Der Lauf <lauf>

Mit #menu[Start] laufen die eingeschalteten Reiter auf jede Zeichnung der Liste, in der
Reihenfolge Text → Attribute → Layer: Die Zeichnung wird einmal gelesen, alle Änderungen
geschehen im Speicher, dann wird sie – nur wenn sich etwas geändert hat – gesichert und einmal
geschrieben.

== Statusleiste und Abbrechen

#bild("statusleiste.jpg", breite: 80%)[Statusleiste während eines Laufs: Fortschritt, aktuelle Zeichnung,
Abbrechen]

Während des Laufs zeigt die Statusleiste den Fortschritt in Prozent, die Zeichnung, an der
batchTool gerade arbeitet, und #menu[Abbrechen]. Abbrechen beendet den Lauf vor der nächsten
Zeichnung; was bis dahin geändert ist, bleibt geändert. In der Befehlszeile steht je Zeichnung
eine Zeile.

== Schlussfenster

#bild("schluss.jpg", breite: 80%)[Schlussfenster nach Text, Attributen und Layern, mit der Frage
nach den Skripten]

Am Ende zeigt ein Fenster, wie viele Zeichnungen geändert, unverändert, übersprungen oder
fehlerhaft sind, wie viele Texte, Attribute und Layer geändert wurden, die Sicherungen, die
Dauer und das Protokoll. Zeichnungen mit Fehlern stehen rot darunter. Sind Skripte
eingeschaltet, fragt es nach ihnen: #menu[Skripte starten] oder #menu[Ohne Skripte beenden].

#bild("skripte-fertig.jpg", breite: 80%)[Schlussfenster der Skripte]

== Was übersprungen wird

- die in Open CAD Studio *aktive* Zeichnung (sie würde beim nächsten Speichern im Editor
  überschrieben) – bitte schließen; andere offene Zeichnungen kann das Plugin nicht erkennen,
- Zeichnungen mit einer Sperrdatei `.dwl` daneben (in einem CAD-Programm geöffnet),
- schreibgeschützte und leere Dateien.

Objekte auf gesperrten Layern bleiben unberührt (@text, @attribute).

== Protokoll <protokoll>

Das Protokoll steht in der Befehlszeile und – mit #menu[Protokoll als Datei] – als
`batchTool_<Datum>_<Uhrzeit>.log` im Ordner der Zeichnungen:

```
batchTool 3.0.0 – 02.12.2026 16:47:49
Ordner: /home/anna/Projekte/Musterhaus/Zeichnungen
Reiter: Text, Attribute, Layer, Skripte
12 Zeichnungen
[OK] Altbau/Bestand EG.dwg - geändert | Text: 3 von 3 Texten ersetzt
     | Attribute: 1 von 3 ersetzt | Layer: 5 geändert
[--] Grundriss EG.dwg - übersprungen: in Open CAD Studio geöffnet – bitte schließen
[FEHLER] Schnitt A-A.dwg - nicht lesbar: …
…
Skripte:
[OK] Altbau/Bestand EG.dwg - Skripte gelaufen
```

„Text: 3 von 3 Texten ersetzt“ heißt: drei Texte der gewählten Arten gab es, alle drei haben
sich geändert. „Attribute: 1 von 3“ zählt die Attribute der Blöcke, die den Blockfilter
bestanden.

= Befehle und Einstellungen <befehle>

#table(
  columns: (auto, 1fr),
  table.header[Befehl][Wirkung],
  [`BATCHTOOL`, `BT`], [Fenster öffnen; `BATCHTOOL TEXT` öffnet es auf dem Reiter Text (ebenso
    `DATEIEN`, `ATTRIBUTE`, `LAYER`, `SKRIPTE` oder englisch)],
  [`BT_FILES`, `BT_TEXT`, `BT_ATTRIBUTES`, `BT_LAYERS`, `BT_SCRIPTS`], [Fenster auf diesem
    Reiter – die Knöpfe im Menüband],
  [`BT_RUN [datei.json]`], [Text, Attribute und Layer mit den gespeicherten Einstellungen (oder
    denen der Datei) ohne Fenster – für eigene Skripte. Open CAD Studio begrenzt die Dauer eines
    Befehls; sehr große Läufe besser über das Fenster, das sie in Schritte teilt],
)

`BT_PREPARE`, `BT_STEP`, `BT_END`, `BT_SCAN` und `BT_SCRIPT_…` benutzt das Fenster selbst.

== Einstellungsdatei <einstellungen>

Die Einstellungen aller Reiter stehen in `settings.json`: unter Linux in
`~/.config/batchtool/`, unter Windows in `%APPDATA%\batchtool\`, unter macOS in
`~/Library/Application Support/batchtool/`. Die Umgebungsvariable `BATCHTOOL_SETTINGS` nennt eine
andere Datei. Eine Kopie der Datei eignet sich für `BT_RUN`; fehlende Felder haben ihre Vorgabe.

```json
{
  "files": { "folder": "/home/anna/Projekte/Musterhaus/Zeichnungen",
             "subfolders": true, "include": "*.dwg", "backup": true },
  "attributes": { "enabled": true, "blocks": "TITLE", "tags": "DATE",
                  "search": "", "replace": "02.12.2026" },
  "layers": { "enabled": true, "operations": [
    { "op": "freeze", "layer": "WALLS", "freeze": true },
    { "op": "color", "layer": "TEXT*", "color": { "Index": 1 } } ] },
  "scripts": { "time_limit": 300 }
}
```

= Unterschiede zu batchTool 2 <unterschiede>

- *Skripte statt LISP* (@skripte).
- *Sicherung* `<Name>.dwg.bak` statt `<Name>.bak`; nur geänderte Zeichnungen werden gesichert und
  gespeichert, im Format, das sie hatten. „Ältere löschen“ löscht nur die Sicherungen der
  Zeichnung selbst; ein eigener Sicherungsordner behält die Unterordner.
- *Text:* in MTEXT nur der sichtbare Text; „ganze Wörter“ kennt Umlaute; Bemaßungstext,
  Multiführungen, Layouts und Blockdefinitionen wählbar; das Suchfeld oben und die Tabelle
  gelten beide; CSV mit `;` oder `,`; zentrierte Texte werden neu ausgerichtet.
- *Attribute:* eigene Haken für Groß-/Kleinschreibung, ganze Wörter und reguläre Ausdrücke;
  Blockfilter mit Mustern und dem eigentlichen Namen parametrischer Blöcke; „konstant“ und
  „verschachtelt“ wirken.
- *Layer:* Muster statt einzelner Namen; die Schnelloperationen sind Operationen der Liste; fehlt
  ein Layer in einer Zeichnung, bleiben ihre anderen Änderungen erhalten; fehlende
  Standardlinientypen werden ergänzt; Layer, die noch in Blockdefinitionen stecken, werden nicht
  gelöscht.
- *Lauf:* Fortschritt und Abbrechen in der Statusleiste, Schlussfenster mit Fehlern,
  Protokolldatei; alle Einstellungen bleiben erhalten.

= Tipps und Fehlerbehebung <fehler>

#table(
  columns: (1fr, 1fr),
  table.header[Meldung oder Problem][Was tun],
  [„Kein Reiter eingeschaltet“], [Den Haken oben auf dem Reiter setzen, der laufen soll],
  [„Text: kein Suchtext und keine Zeile in der Tabelle“], [Suchtext eintragen oder den Reiter
    Text ausschalten],
  [„Ungültiger regulärer Ausdruck …“], [Muster berichtigen oder den Haken „Regulärer Ausdruck“
    entfernen (dann wird wörtlich gesucht)],
  [Zeichnung „übersprungen: in Open CAD Studio geöffnet“], [Zeichnung schließen, Lauf
    wiederholen – die übrigen sind schon fertig und werden nicht noch einmal geändert],
  [„übersprungen: … Sperrdatei .dwl“], [Zeichnung im anderen Programm schließen; ist keines offen,
    die verwaiste `.dwl` löschen],
  [„… auf gesperrten Layern übergangen“], [Text und Attribute laufen vor den Layern. Erst einen
    Lauf nur mit der Layer-Operation „Entsperren“, dann den eigentlichen Lauf],
  [„Linientyp … fehlt in der Zeichnung“], [Linientyp vorher in die Zeichnungen laden (z. B. per
    Skript) oder einen Standardlinientyp wählen],
  [„… wird noch in Blockdefinitionen benutzt und bleibt“], [Den Layer in den Blöcken ersetzen
    oder die Blöcke bereinigen, dann erneut löschen],
  [Skripte: „Unbekannter Befehl“], [Zeile im Skript prüfen; mit #menu[Ablauf zeigen] sehen, was
    läuft],
  [Skripte: „nach 300 s abgebrochen“], [Skript prüfen (wartet es auf eine Eingabe? eine leere
    Zeile ist Enter) oder `time_limit` erhöhen],
  [Nichts geändert, obwohl der Text da ist], [Bereich prüfen (Layouts? Blockdefinitionen?),
    Textart prüfen, bei MTEXT auf Formatwechsel im Wort achten],
)

*Sichern.* Die Sicherungen von batchTool schützen jede geänderte Zeichnung einzeln. Vor großen
Läufen trotzdem den ganzen Ordner sichern (zum Beispiel als Zip).

= Lizenz <lizenz>

Copyright © 2025–2026 Oliver Hagmann.

- *Programmcode:* GNU General Public License, Version 3 (`LICENSE`), wie die Plugin-Schnittstelle
  von Open CAD Studio.
- *Dieses Handbuch:* Creative Commons Namensnennung 4.0 International (`LICENSE-CC-BY-4.0.txt`).
- Zeichnungen, die mit batchTool bearbeitet werden, sind kein Teil des Programms; für sie gilt
  keine der beiden Lizenzen.
- batchTool 2 für BricsCAD (`batchToolPlugin`) bleibt unter der Business Source License.

#v(4mm)
#gewaehrleistung

#set text(lang: "en")
= English summary <english>

batchTool changes many DWG drawings in one go. It is a plugin for *Open CAD Studio* (plugin
interface 36 or later, newer than version 2026.48) and the successor of batchTool 2 for BricsCAD. Texts,
attributes and layers are changed directly in the files, without opening them in the editor;
scripts run per drawing in an Open CAD Studio without window. The user interface follows the
language of Open CAD Studio (German or English).

*Install:* put `libbatchtool_ocs.so` (Linux) or `batchtool_ocs.dll` (Windows) and `plugin.toml`
into `~/.config/OpenCADStudio/plugins/batchtool/` (Windows `%APPDATA%\OpenCADStudio\plugins\batchtool\`)
and restart Open CAD Studio. The ribbon gets a tab *batchTool*; the command is `BATCHTOOL` (`BT`).

*Tabs:*
- *Files:* folder (with sub-folders), include/exclude patterns (`*`, `?`, several separated by
  `;`), backups as `<name>.dwg.bak` (with time stamp `<name>_YYYYMMDD_hhmmss.dwg.bak`), next to the
  drawing or in a folder of their own, log file.
- *Text:* search and replace in TEXT, MTEXT (visible text only, format codes stay), overridden
  dimension text and multileaders; plain, whole words or regular expression (`\1` in the
  replacement); model space, layouts, block definitions; more pairs as a table or from a CSV file.
- *Attributes:* block filter (part of the name, or a pattern; parametric and dynamic blocks by
  their real name) and tag filter; an empty search overwrites the whole value; invisible, constant
  and nested attributes on request.
- *Layers:* a list of operations on names or patterns – create, delete (with objects), delete
  empty, rename, replace in name, colour, freeze/thaw, on/off, lock/unlock, linetype,
  transparency; *Scan layers* lists the layers of all drawings.
- *Scripts:* `.scr` files, run per drawing, then `QSAVE`.

*Start* runs text → attributes → layers on every drawing; only drawings that change are backed up
and written. Progress and *Cancel* are in the status bar; a closing window shows the summary and
asks whether to run the scripts. The active drawing, drawings with a `.dwl` lock file, read-only
and empty files are skipped; objects on locked layers are left alone. Settings are kept in
`~/.config/batchtool/settings.json` (Windows `%APPDATA%\batchtool\settings.json`).

License: GPL-3.0-only (program), CC BY 4.0 (this manual). No warranty.
