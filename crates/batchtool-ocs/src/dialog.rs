//! The batchTool window: one dialog with a row of tab buttons (Files, Text,
//! Attributes, Layers, Scripts). Plugin dialogs of Open CAD Studio have no
//! tab control; a click on a tab button builds the dialog anew with that
//! page. What is typed is kept in the settings of the run (`Job`) at every
//! event, so a page shows its values again when it comes back.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use batchtool_core::i18n::german;
use batchtool_core::job::Job;
use batchtool_core::layers::{standard_linetypes, LayerColor, LayerOperation, LayerScan};
use batchtool_core::scripts::ScriptEntry;
use batchtool_core::tr;
use ocs_plugin_api::dialog::{
    ButtonStyle, DialogActionResponse, DialogControl, DialogDef, DialogEvent, DialogResponse,
    DialogValue, TextStyle,
};
use ocs_plugin_api::host::{CommandStep, InteractiveCommand};

use crate::{cloud_sync, SCAN};

/// The pages of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Files,
    Text,
    Attributes,
    Layers,
    Scripts,
}

impl Page {
    pub const ALL: [Page; 5] = [
        Page::Files,
        Page::Text,
        Page::Attributes,
        Page::Layers,
        Page::Scripts,
    ];

    fn id(self) -> &'static str {
        match self {
            Page::Files => "page_files",
            Page::Text => "page_text",
            Page::Attributes => "page_attributes",
            Page::Layers => "page_layers",
            Page::Scripts => "page_scripts",
        }
    }

    pub fn label(self) -> String {
        match self {
            Page::Files => tr!("Dateien", "Files"),
            Page::Text => tr!("Text", "Text"),
            Page::Attributes => tr!("Attribute", "Attributes"),
            Page::Layers => tr!("Layer", "Layers"),
            Page::Scripts => tr!("Skripte", "Scripts"),
        }
    }

    /// From a word on the command line (`BATCHTOOL TEXT`).
    pub fn from_word(word: &str) -> Option<Page> {
        match word.trim().to_lowercase().as_str() {
            "dateien" | "files" | "general" => Some(Page::Files),
            "text" => Some(Page::Text),
            "attribute" | "attributes" => Some(Page::Attributes),
            "layer" | "layers" => Some(Page::Layers),
            "skripte" | "scripts" | "script" => Some(Page::Scripts),
            _ => None,
        }
    }
}

/// What the plugin keeps between two openings of the window.
#[derive(Default)]
pub struct State {
    pub job: Job,
    pub page: Page,
    pub scan: Option<LayerScan>,
    /// The drawings found at the last refresh of the list.
    pub preview: Option<Result<Vec<PathBuf>, String>>,
    /// Message for the window when it opens next (after a layer scan).
    pub message: Option<(String, TextStyle)>,
}

pub type Shared = Arc<Mutex<State>>;

/// The kinds of layer operation in the form, in this order.
const OP_KINDS: [&str; 11] = [
    "create",
    "delete",
    "delete_empty",
    "rename",
    "rename_replace",
    "color",
    "freeze",
    "on",
    "lock",
    "linetype",
    "transparency",
];

fn op_kind_label(kind: &str) -> String {
    match kind {
        "create" => tr!("Layer anlegen", "Create layer"),
        "delete" => tr!(
            "Layer löschen (mit Objekten)",
            "Delete layer (with objects)"
        ),
        "delete_empty" => tr!("Leere Layer löschen", "Delete empty layers"),
        "rename" => tr!("Umbenennen", "Rename"),
        "rename_replace" => tr!("Im Namen ersetzen", "Replace in name"),
        "color" => tr!("Farbe", "Colour"),
        "freeze" => tr!("Frieren / Tauen", "Freeze / thaw"),
        "on" => tr!("Ein / Aus", "On / off"),
        "lock" => tr!("Sperren / Entsperren", "Lock / unlock"),
        "linetype" => tr!("Linientyp", "Linetype"),
        _ => tr!("Transparenz", "Transparency"),
    }
}

/// The form for a new layer operation.
#[derive(Clone, Debug)]
struct OpForm {
    kind: usize,
    layer: String,
    new_name: String,
    search: String,
    replace: String,
    color: String,
    /// 0 = freeze/on/lock, 1 = thaw/off/unlock.
    state: usize,
    linetype: String,
    percent: f64,
}

impl Default for OpForm {
    fn default() -> Self {
        OpForm {
            kind: 0,
            layer: String::new(),
            new_name: String::new(),
            search: String::new(),
            replace: String::new(),
            color: "7".into(),
            state: 0,
            linetype: "Dashed".into(),
            percent: 50.0,
        }
    }
}

impl OpForm {
    fn kind(&self) -> &'static str {
        OP_KINDS[self.kind.min(OP_KINDS.len() - 1)]
    }

    fn operation(&self) -> Result<LayerOperation, String> {
        let layer = self.layer.trim().to_owned();
        let color = || {
            LayerColor::parse(&self.color).ok_or_else(|| {
                tr!(
                    "Farbe \"{}\" nicht verstanden: eine Zahl 1–255, ein Name wie rot oder R,G,B.",
                    "Colour \"{}\" not understood: a number 1–255, a name like red, or R,G,B.",
                    self.color
                )
            })
        };
        let op = match self.kind() {
            "create" => LayerOperation::Create {
                name: layer,
                color: if self.color.trim().is_empty() {
                    None
                } else {
                    Some(color()?)
                },
            },
            "delete" => LayerOperation::Delete { layer },
            "delete_empty" => LayerOperation::DeleteEmpty {
                layer: if layer.is_empty() { "*".into() } else { layer },
            },
            "rename" => LayerOperation::Rename {
                layer,
                new_name: self.new_name.trim().to_owned(),
            },
            "rename_replace" => LayerOperation::RenameReplace {
                layer: if layer.is_empty() { "*".into() } else { layer },
                search: self.search.clone(),
                replace: self.replace.clone(),
            },
            "color" => LayerOperation::Color {
                layer,
                color: color()?,
            },
            "freeze" => LayerOperation::Freeze {
                layer,
                freeze: self.state == 0,
            },
            "on" => LayerOperation::On {
                layer,
                on: self.state == 0,
            },
            "lock" => LayerOperation::Lock {
                layer,
                lock: self.state == 0,
            },
            "linetype" => LayerOperation::Linetype {
                layer,
                linetype: self.linetype.trim().to_owned(),
            },
            _ => LayerOperation::Transparency {
                layer,
                percent: self.percent.clamp(0.0, 90.0).round() as u8,
            },
        };
        match op.problem() {
            Some(p) => Err(p),
            None => Ok(op),
        }
    }
}

pub struct MainDialog {
    shared: Shared,
    form: OpForm,
    /// Shown under the tab row (a result, a problem).
    message: Option<(String, TextStyle)>,
    problems: Vec<String>,
    /// The command sequence of the script tab for the first drawing.
    script_preview: Option<Vec<String>>,
    /// What "submit" stands for: start the run or scan the layers.
    pending_scan: bool,
    done: bool,
}

fn text(t: impl Into<String>) -> DialogControl {
    DialogControl::InfoText {
        text: t.into(),
        align_h: None,
    }
}

fn styled(t: impl Into<String>, style: TextStyle) -> DialogControl {
    DialogControl::StyledText {
        text: t.into(),
        style,
        align_h: None,
    }
}

fn heading(t: impl Into<String>) -> DialogControl {
    styled(t, TextStyle::Heading)
}

fn check(id: &str, label: impl Into<String>, value: bool) -> DialogControl {
    DialogControl::Checkbox {
        id: id.into(),
        label: label.into(),
        default: value,
    }
}

fn field(id: &str, label: impl Into<String>, value: &str) -> DialogControl {
    DialogControl::Text {
        id: id.into(),
        label: label.into(),
        default: value.into(),
    }
}

fn button(id: &str, label: impl Into<String>, width: Option<f32>) -> DialogControl {
    DialogControl::Button {
        id: id.into(),
        label: label.into(),
        action: None,
        align_h: None,
        width,
    }
}

fn row(controls: Vec<DialogControl>) -> DialogControl {
    DialogControl::row(controls)
}

fn choice(id: &str, label: impl Into<String>, options: Vec<String>, index: usize) -> DialogControl {
    let index = index.min(options.len().saturating_sub(1));
    DialogControl::Choice {
        id: id.into(),
        label: label.into(),
        options,
        default_index: index,
    }
}

/// Values of the dialog by id.
struct Values<'a>(&'a HashMap<String, DialogValue>);

impl Values<'_> {
    fn text(&self, id: &str) -> Option<String> {
        match self.0.get(id)? {
            DialogValue::Text(t) | DialogValue::FilePath(t) => Some(t.clone()),
            DialogValue::Number(n) => Some(n.to_string()),
            _ => None,
        }
    }
    fn bool(&self, id: &str) -> Option<bool> {
        match self.0.get(id)? {
            DialogValue::Bool(b) => Some(*b),
            _ => None,
        }
    }
    fn choice(&self, id: &str) -> Option<(usize, String)> {
        match self.0.get(id)? {
            DialogValue::Choice { index, text } => Some((*index, text.clone())),
            _ => None,
        }
    }
    fn number(&self, id: &str) -> Option<f64> {
        match self.0.get(id)? {
            DialogValue::Number(n) => Some(*n),
            DialogValue::Text(t) => t.trim().replace(',', ".").parse().ok(),
            _ => None,
        }
    }
    fn table(&self, id: &str) -> Option<Vec<Vec<String>>> {
        match self.0.get(id)? {
            DialogValue::Table(rows) => Some(rows.clone()),
            _ => None,
        }
    }
}

fn set(target: &mut String, v: Option<String>) {
    if let Some(v) = v {
        *target = v;
    }
}

fn set_bool(target: &mut bool, v: Option<bool>) {
    if let Some(v) = v {
        *target = v;
    }
}

impl MainDialog {
    pub fn new(shared: Shared) -> MainDialog {
        let message = shared.lock().unwrap().message.take();
        MainDialog {
            shared,
            form: OpForm::default(),
            message,
            problems: Vec::new(),
            script_preview: None,
            pending_scan: false,
            done: false,
        }
    }

    /// Take over what the dialog shows now.
    fn take_values(&mut self, values: &HashMap<String, DialogValue>) {
        let v = Values(values);
        let mut st = self.shared.lock().unwrap();
        let page = st.page;
        let job = &mut st.job;
        match page {
            Page::Files => {
                let f = &mut job.files;
                set(&mut f.folder, v.text("folder"));
                set_bool(&mut f.subfolders, v.bool("subfolders"));
                set(&mut f.include, v.text("include"));
                set(&mut f.exclude, v.text("exclude"));
                set_bool(&mut f.backup, v.bool("backup"));
                set_bool(&mut f.delete_old_backups, v.bool("delete_old"));
                set_bool(&mut f.timestamp, v.bool("timestamp"));
                if let Some((i, _)) = v.choice("backup_where") {
                    f.own_backup_folder = i == 1;
                }
                set(&mut f.backup_folder, v.text("backup_folder"));
                set_bool(&mut f.validate, v.bool("validate"));
                set_bool(&mut f.log_file, v.bool("log_file"));
            }
            Page::Text => {
                let t = &mut job.text;
                set_bool(&mut t.enabled, v.bool("text_on"));
                set(&mut t.search, v.text("search"));
                set(&mut t.replace, v.text("replace"));
                set_bool(&mut t.case_sensitive, v.bool("case"));
                set_bool(&mut t.whole_words, v.bool("whole_words"));
                set_bool(&mut t.regex, v.bool("regex"));
                set_bool(&mut t.single_line, v.bool("single_line"));
                set_bool(&mut t.multi_line, v.bool("multi_line"));
                set_bool(&mut t.dimensions, v.bool("dimensions"));
                set_bool(&mut t.leaders, v.bool("leaders"));
                set_bool(&mut t.scope.model_space, v.bool("model_space"));
                set_bool(&mut t.scope.layouts, v.bool("layouts"));
                set_bool(&mut t.scope.block_definitions, v.bool("block_definitions"));
                if let Some(rows) = v.table("table") {
                    t.table = rows
                        .into_iter()
                        .map(|r| {
                            (
                                r.first().cloned().unwrap_or_default(),
                                r.get(1).cloned().unwrap_or_default(),
                            )
                        })
                        .collect();
                }
            }
            Page::Attributes => {
                let a = &mut job.attributes;
                set_bool(&mut a.enabled, v.bool("attr_on"));
                set(&mut a.blocks, v.text("blocks"));
                set(&mut a.tags, v.text("tags"));
                set(&mut a.search, v.text("attr_search"));
                set(&mut a.replace, v.text("attr_replace"));
                set_bool(&mut a.case_sensitive, v.bool("attr_case"));
                set_bool(&mut a.whole_words, v.bool("attr_whole_words"));
                set_bool(&mut a.regex, v.bool("attr_regex"));
                set_bool(&mut a.invisible, v.bool("invisible"));
                set_bool(&mut a.constant, v.bool("constant"));
                set_bool(&mut a.nested, v.bool("nested"));
                set_bool(&mut a.scope.model_space, v.bool("attr_model_space"));
                set_bool(&mut a.scope.layouts, v.bool("attr_layouts"));
            }
            Page::Layers => {
                set_bool(&mut job.layers.enabled, v.bool("layer_on"));
                let f = &mut self.form;
                if let Some((i, _)) = v.choice("op_kind") {
                    f.kind = i;
                }
                set(&mut f.layer, v.text("op_layer"));
                set(&mut f.new_name, v.text("op_new_name"));
                set(&mut f.search, v.text("op_search"));
                set(&mut f.replace, v.text("op_replace"));
                set(&mut f.color, v.text("op_color"));
                if let Some((i, _)) = v.choice("op_state") {
                    f.state = i;
                }
                set(&mut f.linetype, v.text("op_linetype"));
                if let Some(n) = v.number("op_percent") {
                    f.percent = n;
                }
            }
            Page::Scripts => {
                let s = &mut job.scripts;
                set_bool(&mut s.enabled, v.bool("scr_on"));
                set_bool(&mut s.save, v.bool("scr_save"));
                for (i, e) in s.scripts.iter_mut().enumerate() {
                    set_bool(&mut e.enabled, v.bool(&format!("scr_{i}")));
                }
            }
        }
    }

    pub fn def(&self) -> DialogDef {
        let st = self.shared.lock().unwrap();
        let title = format!("batchTool {}", env!("CARGO_PKG_VERSION"));
        let mut d = DialogDef::new(title).width(800.0);
        // The tab row.
        // The tab row: the page shown in the primary colour, as the dialog's
        // confirm button (plugin API v36).
        d = d.with_control(row(Page::ALL
            .iter()
            .map(|p| DialogControl::StyledButton {
                id: p.id().into(),
                label: p.label(),
                style: if *p == st.page {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Normal
                },
                action: None,
                align_h: None,
                width: Some(140.0),
            })
            .collect()));
        if let Some((m, style)) = &self.message {
            d = d.with_control(styled(m.clone(), *style));
        }
        let controls = match st.page {
            Page::Files => self.files_page(&st),
            Page::Text => self.text_page(&st),
            Page::Attributes => self.attributes_page(&st),
            Page::Layers => self.layers_page(&st),
            Page::Scripts => self.scripts_page(&st),
        };
        for c in controls {
            d = d.with_control(c);
        }
        // Footer: what runs, and what keeps it from running.
        let tabs = st.job.active_tabs();
        d = d.with_control(if tabs.is_empty() {
            styled(
                tr!(
                    "Kein Reiter eingeschaltet – den Haken oben auf Text, Attribute, Layer oder Skripte setzen.",
                    "No tab switched on – tick the box at the top of Text, Attributes, Layers or Scripts."
                ),
                TextStyle::Warning,
            )
        } else {
            styled(
                tr!(
                    "Beim Start: {} (je Zeichnung in dieser Reihenfolge).",
                    "On start: {} (in this order for each drawing).",
                    tabs.join(" → ")
                ),
                TextStyle::Strong,
            )
        });
        for p in &self.problems {
            d = d.with_control(styled(p.clone(), TextStyle::Danger));
        }
        d.submit_label(tr!("Start", "Start"))
            .cancel_label(tr!("Schließen", "Close"))
    }

    fn files_page(&self, st: &State) -> Vec<DialogControl> {
        let f = &st.job.files;
        let mut c = vec![
            heading(tr!("Zeichnungen", "Drawings")),
            DialogControl::FolderPicker {
                id: "folder".into(),
                label: tr!("Ordner", "Folder"),
                default_path: f.folder.clone(),
            },
            check("subfolders", tr!("Unterordner einbeziehen", "Include sub-folders"), f.subfolders),
            field("include", tr!("Einschließen", "Include"), &f.include),
            field("exclude", tr!("Ausschließen", "Exclude"), &f.exclude),
            styled(
                tr!(
                    "Nur DWG-Dateien. Muster mit * und ? für den Dateinamen, mehrere mit ; trennen (z. B. GA-*.dwg; Plan*.dwg).",
                    "DWG files only. Patterns with * and ? for the file name, several separated by ; (e.g. GA-*.dwg; Plan*.dwg)."
                ),
                TextStyle::Muted,
            ),
            heading(tr!("Sicherung", "Backup")),
            check(
                "backup",
                tr!(
                    "Jede Zeichnung vor dem Ändern sichern (<Name>.dwg.bak)",
                    "Back up each drawing before it is changed (<name>.dwg.bak)"
                ),
                f.backup,
            ),
            check(
                "delete_old",
                tr!(
                    "Ältere Sicherungen dieser Zeichnung vorher löschen",
                    "Delete earlier backups of that drawing first"
                ),
                f.delete_old_backups,
            ),
            check(
                "timestamp",
                tr!(
                    "Datum und Uhrzeit im Namen (<Name>_JJJJMMTT_hhmmss.dwg.bak)",
                    "Date and time in the name (<name>_YYYYMMDD_hhmmss.dwg.bak)"
                ),
                f.timestamp,
            ),
            choice(
                "backup_where",
                tr!("Ablage", "Location"),
                vec![
                    tr!("Im Ordner der Zeichnung", "In the folder of the drawing"),
                    tr!("In eigenem Ordner (mit Unterordnern)", "In a folder of its own (with sub-folders)"),
                ],
                usize::from(f.own_backup_folder),
            ),
        ];
        if f.own_backup_folder {
            c.push(DialogControl::FolderPicker {
                id: "backup_folder".into(),
                label: tr!("Ordner für Sicherungen", "Backup folder"),
                default_path: f.backup_folder.clone(),
            });
        }
        c.push(styled(
            tr!(
                "Gesichert und gespeichert wird nur, was sich ändert. Eine Sicherung ohne Zeitstempel wird beim nächsten Lauf ersetzt.",
                "Only drawings that change are backed up and saved. A backup without time stamp is replaced on the next run."
            ),
            TextStyle::Muted,
        ));
        c.push(heading(tr!("Weiteres", "More")));
        c.push(check(
            "validate",
            tr!(
                "Geänderte Zeichnungen zur Prüfung neu lesen",
                "Read changed drawings again to check them"
            ),
            f.validate,
        ));
        c.push(check(
            "log_file",
            tr!(
                "Protokoll als Datei in den Ordner (batchTool_<Datum>.log)",
                "Log as a file in the folder (batchTool_<date>.log)"
            ),
            f.log_file,
        ));
        c.push(styled(cloud_sync(), TextStyle::Muted));
        c.push(row(vec![
            button("refresh", tr!("Liste aktualisieren", "Refresh list"), None),
            styled(
                tr!(
                    "Welche Zeichnungen der Lauf bearbeitet:",
                    "The drawings the run works on:"
                ),
                TextStyle::Muted,
            ),
        ]));
        match &st.preview {
            None => {}
            Some(Err(e)) => c.push(styled(e.clone(), TextStyle::Danger)),
            Some(Ok(files)) if files.is_empty() => c.push(styled(
                tr!(
                    "Keine passende Zeichnung im Ordner.",
                    "No matching drawing in the folder."
                ),
                TextStyle::Warning,
            )),
            Some(Ok(files)) => {
                c.push(styled(
                    batchtool_core::i18n::count(
                        files.len(),
                        ("Zeichnung", "Zeichnungen"),
                        ("drawing", "drawings"),
                    ),
                    TextStyle::Strong,
                ));
                let root = f.folder();
                for p in files.iter().take(12) {
                    let shown = p.strip_prefix(&root).unwrap_or(p);
                    c.push(text(shown.display().to_string()));
                }
                if files.len() > 12 {
                    c.push(styled(
                        tr!("… und {} weitere", "… and {} more", files.len() - 12),
                        TextStyle::Muted,
                    ));
                }
            }
        }
        c
    }

    fn text_page(&self, st: &State) -> Vec<DialogControl> {
        let t = &st.job.text;
        let mut rows: Vec<Vec<String>> = t
            .table
            .iter()
            .map(|(a, b)| vec![a.clone(), b.clone()])
            .collect();
        if rows.is_empty() {
            rows.push(vec![String::new(), String::new()]);
        }
        vec![
            check("text_on", tr!("Text ersetzen", "Replace text"), t.enabled),
            heading(tr!("Suchen und ersetzen", "Search and replace")),
            field("search", tr!("Suchen nach", "Search for"), &t.search),
            field("replace", tr!("Ersetzen durch", "Replace with"), &t.replace),
            row(vec![
                check("case", tr!("Groß-/Kleinschreibung beachten", "Match case"), t.case_sensitive),
                check("whole_words", tr!("Nur ganze Wörter", "Whole words only"), t.whole_words),
                check("regex", tr!("Regulärer Ausdruck", "Regular expression"), t.regex),
            ]),
            styled(
                tr!(
                    "Regulärer Ausdruck: \\1, \\2 … im Ersatz stehen für die Gruppen in Klammern.",
                    "Regular expression: \\1, \\2 … in the replacement stand for the groups in brackets."
                ),
                TextStyle::Muted,
            ),
            heading(tr!("Textarten", "Kinds of text")),
            row(vec![
                check("single_line", tr!("Einzeilig (TEXT)", "Single-line (TEXT)"), t.single_line),
                check("multi_line", tr!("Mehrzeilig (MTEXT)", "Multi-line (MTEXT)"), t.multi_line),
            ]),
            row(vec![
                check("dimensions", tr!("Bemaßungstext (überschriebener)", "Dimension text (overridden)"), t.dimensions),
                check("leaders", tr!("Multiführung", "Multileader"), t.leaders),
            ]),
            heading(tr!("Bereich", "Where")),
            row(vec![
                check("model_space", tr!("Modellbereich", "Model space"), t.scope.model_space),
                check("layouts", tr!("Layouts", "Layouts"), t.scope.layouts),
                check("block_definitions", tr!("Blockdefinitionen", "Block definitions"), t.scope.block_definitions),
            ]),
            heading(tr!("Weitere Ersetzungen", "More replacements")),
            DialogControl::Table {
                id: "table".into(),
                label: None,
                headers: vec![tr!("Suchen", "Search"), tr!("Ersetzen", "Replace")],
                rows,
                allow_add: true,
                allow_delete: true,
            },
            DialogControl::FilePicker {
                id: "csv".into(),
                label: tr!("CSV einlesen", "Import CSV"),
                default_path: String::new(),
                filter_name: "CSV".into(),
                extensions: vec!["csv".into(), "txt".into()],
                save: false,
            },
            styled(
                tr!(
                    "Erst das Paar oben, dann die Zeilen der Reihe nach – jede arbeitet mit dem Ergebnis der vorigen. CSV: Suchen;Ersetzen (oder mit Komma), eine Zeile je Paar; sie ersetzt die Tabelle.",
                    "First the pair above, then the rows in order – each works on the result of the one before. CSV: search;replace (or with a comma), one row per pair; it replaces the table."
                ),
                TextStyle::Muted,
            ),
        ]
    }

    fn attributes_page(&self, st: &State) -> Vec<DialogControl> {
        let a = &st.job.attributes;
        let mut c = vec![
            check("attr_on", tr!("Attributwerte ersetzen", "Replace attribute values"), a.enabled),
            heading(tr!("Filter", "Filter")),
            field("blocks", tr!("Blöcke", "Blocks"), &a.blocks),
            field("tags", tr!("Attribute (Tags)", "Attributes (tags)"), &a.tags),
            styled(
                tr!(
                    "Leer = alle. Mehrere mit ; trennen. Ein Blockname ohne * und ? wird als Teil des Namens gesucht (PLANKOPF findet auch PLANKOPF_A3), mit ihnen als Muster; Tags genau oder als Muster. Parametrische und dynamische Blöcke zählen mit ihrem eigentlichen Namen.",
                    "Empty = all. Separate several with ;. A block name without * and ? is found as part of the name (TITLE also finds TITLE_A3), with them as a pattern; tags exactly or as a pattern. Parametric and dynamic blocks count with their real name."
                ),
                TextStyle::Muted,
            ),
            heading(tr!("Wert", "Value")),
            field("attr_search", tr!("Suchen nach", "Search for"), &a.search),
            field("attr_replace", tr!("Ersetzen durch", "Replace with"), &a.replace),
            row(vec![
                check("attr_case", tr!("Groß-/Kleinschreibung beachten", "Match case"), a.case_sensitive),
                check("attr_whole_words", tr!("Nur ganze Wörter", "Whole words only"), a.whole_words),
                check("attr_regex", tr!("Regulärer Ausdruck", "Regular expression"), a.regex),
            ]),
        ];
        if a.search.is_empty() {
            if a.overwrites_everything() {
                c.push(styled(
                    tr!(
                        "Ohne Suchtext und ohne Filter wird JEDER Attributwert aller Blöcke durch den Ersatz überschrieben.",
                        "Without search text and filters EVERY attribute value of every block is overwritten with the replacement."
                    ),
                    TextStyle::Danger,
                ));
            } else {
                c.push(styled(
                    tr!(
                        "Ohne Suchtext wird der ganze Wert der passenden Attribute durch den Ersatz überschrieben.",
                        "Without search text the whole value of the matching attributes is overwritten with the replacement."
                    ),
                    TextStyle::Warning,
                ));
            }
        }
        c.extend([
            heading(tr!("Optionen", "Options")),
            check(
                "invisible",
                tr!(
                    "Unsichtbare Attribute einbeziehen",
                    "Include invisible attributes"
                ),
                a.invisible,
            ),
            check(
                "constant",
                tr!(
                    "Konstante Attribute einbeziehen (Wert in der Blockdefinition)",
                    "Include constant attributes (value in the block definition)"
                ),
                a.constant,
            ),
            check(
                "nested",
                tr!(
                    "Verschachtelte Blöcke (Einfügungen in Blockdefinitionen)",
                    "Nested blocks (references in block definitions)"
                ),
                a.nested,
            ),
            heading(tr!("Bereich", "Where")),
            row(vec![
                check(
                    "attr_model_space",
                    tr!("Modellbereich", "Model space"),
                    a.scope.model_space,
                ),
                check("attr_layouts", tr!("Layouts", "Layouts"), a.scope.layouts),
            ]),
        ]);
        c
    }

    fn layers_page(&self, st: &State) -> Vec<DialogControl> {
        let l = &st.job.layers;
        let mut c = vec![
            check(
                "layer_on",
                tr!("Layer-Operationen ausführen", "Run layer operations"),
                l.enabled,
            ),
            heading(tr!("Operationen (der Reihe nach)", "Operations (in order)")),
        ];
        if l.operations.is_empty() {
            c.push(styled(
                tr!("Noch keine Operation.", "No operation yet."),
                TextStyle::Muted,
            ));
        }
        let n = l.operations.len();
        for (i, op) in l.operations.iter().enumerate() {
            let mut r = vec![text(format!("{}. {}", i + 1, op.describe()))];
            if i > 0 {
                r.push(button(&format!("op_up_{i}"), "▲", Some(36.0)));
            }
            if i + 1 < n {
                r.push(button(&format!("op_down_{i}"), "▼", Some(36.0)));
            }
            r.push(button(&format!("op_del_{i}"), "✕", Some(36.0)));
            c.push(row(r));
        }
        let f = &self.form;
        c.push(heading(tr!("Operation hinzufügen", "Add operation")));
        c.push(choice(
            "op_kind",
            tr!("Art", "Kind"),
            OP_KINDS.iter().map(|k| op_kind_label(k)).collect(),
            f.kind,
        ));
        let kind = f.kind();
        let layer_label = if kind == "create" {
            tr!("Name des neuen Layers", "Name of the new layer")
        } else {
            tr!(
                "Layer (Name oder Muster mit * und ?)",
                "Layer (name or pattern with * and ?)"
            )
        };
        c.push(field("op_layer", layer_label, &f.layer));
        if let Some(scan) = &st.scan {
            if !scan.layers.is_empty() && kind != "create" {
                let mut options = vec![tr!(
                    "– aus den eingelesenen Layern wählen –",
                    "– pick from the scanned layers –"
                )];
                options.extend(scan.layers.iter().map(|(n, _, _)| n.clone()));
                c.push(choice(
                    "op_layer_pick",
                    tr!("Vorschlag", "Suggestion"),
                    options,
                    0,
                ));
            }
        }
        match kind {
            "rename" => c.push(field("op_new_name", tr!("Neuer Name", "New name"), &f.new_name)),
            "rename_replace" => {
                c.push(field("op_search", tr!("Im Namen suchen", "Search in name"), &f.search));
                c.push(field("op_replace", tr!("Ersetzen durch", "Replace with"), &f.replace));
            }
            "create" | "color" => {
                c.push(row(vec![
                    field(
                        "op_color",
                        tr!("Farbe (1–255, Name oder R,G,B)", "Colour (1–255, name or R,G,B)"),
                        &f.color,
                    ),
                    DialogControl::Color {
                        id: "op_color_pick".into(),
                        label: tr!("oder wählen", "or pick"),
                        default: [255, 255, 255],
                    },
                ]));
                if let Some(col) = LayerColor::parse(&f.color) {
                    c.push(styled(col.label(), TextStyle::Muted));
                }
            }
            "freeze" => c.push(choice(
                "op_state",
                tr!("Aktion", "Action"),
                vec![tr!("Frieren", "Freeze"), tr!("Tauen", "Thaw")],
                f.state,
            )),
            "on" => c.push(choice(
                "op_state",
                tr!("Aktion", "Action"),
                vec![tr!("Einschalten", "Turn on"), tr!("Ausschalten", "Turn off")],
                f.state,
            )),
            "lock" => c.push(choice(
                "op_state",
                tr!("Aktion", "Action"),
                vec![tr!("Sperren", "Lock"), tr!("Entsperren", "Unlock")],
                f.state,
            )),
            "linetype" => {
                c.push(field("op_linetype", tr!("Linientyp", "Linetype"), &f.linetype));
                c.push(styled(
                    tr!(
                        "Fehlt er in einer Zeichnung, ergänzt batchTool die Standardlinientypen {}; andere bleiben dann ungeändert.",
                        "If a drawing lacks it, batchTool adds the standard linetypes {}; others are then left unchanged.",
                        standard_linetypes().join(", ")
                    ),
                    TextStyle::Muted,
                ));
            }
            "transparency" => c.push(DialogControl::Number {
                id: "op_percent".into(),
                label: tr!("Transparenz in % (0 = deckend, höchstens 90)", "Transparency in % (0 = opaque, at most 90)"),
                default: f.percent,
                min: Some(0.0),
                max: Some(90.0),
                step: Some(5.0),
            }),
            "delete" => c.push(styled(
                tr!(
                    "Löscht die Layer und alle Objekte darauf in Modellbereich und Layouts. Layer 0, Defpoints, gesperrte Layer und Layer, die noch in Blockdefinitionen stecken, bleiben.",
                    "Deletes the layers and all objects on them in model space and layouts. Layer 0, Defpoints, locked layers and layers still used in block definitions stay."
                ),
                TextStyle::Warning,
            )),
            "delete_empty" => c.push(styled(
                tr!(
                    "Löscht Layer, die nichts benutzt (leer = alle Layer prüfen).",
                    "Deletes layers nothing uses (empty = check all layers)."
                ),
                TextStyle::Muted,
            )),
            _ => {}
        }
        c.push(button("op_add", tr!("Hinzufügen", "Add"), None));
        c.push(heading(tr!(
            "Layer der Zeichnungen",
            "Layers of the drawings"
        )));
        c.push(row(vec![
            button("scan", tr!("Layer einlesen", "Scan layers"), None),
            styled(
                tr!(
                    "liest alle Zeichnungen der Liste und zeigt ihre Layer als Vorschläge",
                    "reads all drawings of the list and offers their layers as suggestions"
                ),
                TextStyle::Muted,
            ),
        ]));
        if let Some(scan) = &st.scan {
            c.push(styled(
                tr!(
                    "{} Layer in {} Zeichnungen",
                    "{} layers in {} drawings",
                    scan.layers.len(),
                    scan.drawings
                ),
                TextStyle::Strong,
            ));
            for e in scan.errors.iter().take(3) {
                c.push(styled(e.clone(), TextStyle::Warning));
            }
            let shown: Vec<String> = scan
                .layers
                .iter()
                .take(40)
                .map(|(n, files, objects)| {
                    tr!(
                        "{n} ({files} Zeichn., {objects} Obj.)",
                        "{n} ({files} dwg, {objects} obj.)"
                    )
                })
                .collect();
            c.push(text(shown.join("   ")));
            if scan.layers.len() > 40 {
                c.push(styled(
                    tr!(
                        "… und {} weitere (alle in der CSV)",
                        "… and {} more (all in the CSV)",
                        scan.layers.len() - 40
                    ),
                    TextStyle::Muted,
                ));
            }
            c.push(DialogControl::FilePicker {
                id: "export".into(),
                label: tr!("Liste speichern (CSV)", "Save list (CSV)"),
                default_path: String::new(),
                filter_name: "CSV".into(),
                extensions: vec!["csv".into()],
                save: true,
            });
        }
        c
    }

    fn scripts_page(&self, st: &State) -> Vec<DialogControl> {
        let s = &st.job.scripts;
        let mut c = vec![
            check("scr_on", tr!("Skripte ausführen", "Run scripts"), s.enabled),
            styled(
                tr!(
                    "Open CAD Studio hat kein LISP. Skripte (.scr) sind Zeilen für die Befehlszeile; eine leere Zeile ist Enter. Je Zeichnung startet ein Open CAD Studio ohne Fenster: Zeichnung öffnen, alle eingeschalteten Skripte der Reihe nach, speichern, schließen. Die Skripte laufen nach Text, Attributen und Layern, nach einer Rückfrage.",
                    "Open CAD Studio has no LISP. Scripts (.scr) are lines for the command line; a blank line is Enter. For each drawing an Open CAD Studio without window starts: open the drawing, all scripts switched on in order, save, close. The scripts run after text, attributes and layers, after a question."
                ),
                TextStyle::Muted,
            ),
            heading(tr!("Skripte (der Reihe nach)", "Scripts (in order)")),
        ];
        if s.scripts.is_empty() {
            c.push(styled(
                tr!("Noch kein Skript.", "No script yet."),
                TextStyle::Muted,
            ));
        }
        let n = s.scripts.len();
        for (i, e) in s.scripts.iter().enumerate() {
            let mut r = vec![check(&format!("scr_{i}"), e.path.clone(), e.enabled)];
            if !std::path::Path::new(&e.path).is_file() {
                r.push(styled(tr!("fehlt", "missing"), TextStyle::Danger));
            }
            if i > 0 {
                r.push(button(&format!("scr_up_{i}"), "▲", Some(36.0)));
            }
            if i + 1 < n {
                r.push(button(&format!("scr_down_{i}"), "▼", Some(36.0)));
            }
            r.push(button(&format!("scr_del_{i}"), "✕", Some(36.0)));
            c.push(row(r));
        }
        c.push(DialogControl::FilePicker {
            id: "scr_add".into(),
            label: tr!("Skript hinzufügen", "Add script"),
            default_path: String::new(),
            filter_name: tr!("Skripte", "Scripts"),
            extensions: vec!["scr".into()],
            save: false,
        });
        c.push(check(
            "scr_save",
            tr!(
                "Nach den Skripten speichern (QSAVE)",
                "Save after the scripts (QSAVE)"
            ),
            s.save,
        ));
        c.push(row(vec![
            button("scr_preview", tr!("Ablauf zeigen", "Show sequence"), None),
            styled(
                tr!(
                    "die Befehlszeilen für jede Zeichnung",
                    "the command lines for each drawing"
                ),
                TextStyle::Muted,
            ),
        ]));
        if let Some(lines) = &self.script_preview {
            for l in lines.iter().take(40) {
                c.push(text(if l.is_empty() {
                    tr!("(Enter)", "(Enter)")
                } else {
                    l.clone()
                }));
            }
            if lines.len() > 40 {
                c.push(styled(tr!("…", "…"), TextStyle::Muted));
            }
        }
        c.push(styled(
            tr!(
                "Ein Skript, das in einer Zeichnung einen Fehler meldet, macht sie im Protokoll rot; was es bis dahin getan hat, wird trotzdem gespeichert, wenn QSAVE folgt.",
                "A script that reports an error in a drawing marks it red in the log; what it did up to there is still saved if QSAVE follows."
            ),
            TextStyle::Muted,
        ));
        c
    }

    /// A click or pick: change the settings, say whether to show the dialog
    /// again.
    fn act(&mut self, id: &str, value: Option<&DialogValue>) -> bool {
        if let Some(p) = Page::ALL.iter().find(|p| p.id() == id) {
            self.shared.lock().unwrap().page = *p;
            self.message = None;
            self.problems.clear();
            return true;
        }
        let mut st = self.shared.lock().unwrap();
        match id {
            "refresh" => {
                st.preview = Some(st.job.files.list());
                true
            }
            "folder" => {
                if let Some(DialogValue::FilePath(p) | DialogValue::Text(p)) = value {
                    st.job.files.folder = p.clone();
                }
                st.preview = Some(st.job.files.list());
                true
            }
            "backup_where" | "backup" | "op_kind" | "text_on" | "attr_on" | "layer_on"
            | "scr_on" => true,
            "csv" => {
                let Some(DialogValue::FilePath(p) | DialogValue::Text(p)) = value else {
                    return false;
                };
                match import_csv(&PathBuf::from(p)) {
                    Ok(rows) => {
                        let n = rows.len();
                        st.job.text.table = rows;
                        self.message = Some((
                            tr!("{n} Paare aus {p} eingelesen.", "{n} pairs read from {p}."),
                            TextStyle::Success,
                        ));
                    }
                    Err(e) => self.message = Some((e, TextStyle::Danger)),
                }
                true
            }
            "op_layer_pick" => {
                if let Some(DialogValue::Choice { index, text }) = value {
                    if *index > 0 {
                        self.form.layer = text.clone();
                    }
                }
                true
            }
            "op_color_pick" => {
                if let Some(DialogValue::Color([r, g, b])) = value {
                    self.form.color = format!("{r},{g},{b}");
                }
                true
            }
            "op_color" => true,
            "op_add" => {
                match self.form.operation() {
                    Ok(op) => {
                        self.message = Some((
                            tr!("Hinzugefügt: {}", "Added: {}", op.describe()),
                            TextStyle::Success,
                        ));
                        st.job.layers.operations.push(op);
                        st.job.layers.enabled = true;
                    }
                    Err(e) => self.message = Some((e, TextStyle::Danger)),
                }
                true
            }
            "export" => {
                let Some(DialogValue::FilePath(p) | DialogValue::Text(p)) = value else {
                    return false;
                };
                let mut path = PathBuf::from(p);
                if path.extension().is_none() {
                    path.set_extension("csv");
                }
                if let Some(scan) = &st.scan {
                    self.message = Some(match std::fs::write(&path, scan.csv()) {
                        Ok(()) => (
                            tr!("Gespeichert: {}", "Saved: {}", path.display()),
                            TextStyle::Success,
                        ),
                        Err(e) => (format!("{}: {e}", path.display()), TextStyle::Danger),
                    });
                }
                true
            }
            "scr_add" => {
                let Some(DialogValue::FilePath(p) | DialogValue::Text(p)) = value else {
                    return false;
                };
                if !p.trim().is_empty() && !st.job.scripts.scripts.iter().any(|e| e.path == *p) {
                    st.job.scripts.scripts.push(ScriptEntry {
                        path: p.clone(),
                        enabled: true,
                    });
                    st.job.scripts.enabled = true;
                }
                true
            }
            "scr_preview" => {
                self.script_preview = Some(match st.job.scripts.per_drawing() {
                    Ok(s) => batchtool_core::scripts::script_lines(&s),
                    Err(e) => vec![e],
                });
                true
            }
            _ => {
                let Some((what, i)) = id
                    .rsplit_once('_')
                    .and_then(|(w, i)| Some((w, i.parse::<usize>().ok()?)))
                else {
                    return false;
                };
                let st = &mut *st;
                let ops = &mut st.job.layers.operations;
                let scripts = &mut st.job.scripts.scripts;
                match what {
                    "op_up" if i > 0 && i < ops.len() => ops.swap(i, i - 1),
                    "op_down" if i + 1 < ops.len() => ops.swap(i, i + 1),
                    "op_del" if i < ops.len() => {
                        ops.remove(i);
                    }
                    "scr_up" if i > 0 && i < scripts.len() => scripts.swap(i, i - 1),
                    "scr_down" if i + 1 < scripts.len() => scripts.swap(i, i + 1),
                    "scr_del" if i < scripts.len() => {
                        scripts.remove(i);
                    }
                    _ => return false,
                }
                true
            }
        }
    }

    fn save(&self) {
        let job = self.shared.lock().unwrap().job.clone();
        if let Err(e) = crate::settings::save(&job) {
            eprintln!("[batchtool] {e}");
        }
    }
}

/// Pairs from a CSV file: `search;replace` or `search,replace` per line
/// (the first separator of the file decides), values in quotes allowed.
/// A first line `Suchen;Ersetzen` / `Search;Replace` is a header.
pub fn import_csv(path: &std::path::Path) -> Result<Vec<(String, String)>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = String::from_utf8(bytes.clone())
        .unwrap_or_else(|_| bytes.iter().map(|&b| char::from(b)).collect());
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let sep = if text.lines().next().unwrap_or("").contains(';') {
        ';'
    } else {
        ','
    };
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let fields = split_csv(line, sep);
        if fields.len() < 2 || fields[0].is_empty() {
            continue;
        }
        let header = ["suchen", "search", "suche"];
        if i == 0 && header.contains(&fields[0].to_lowercase().as_str()) {
            continue;
        }
        out.push((fields[0].clone(), fields[1].clone()));
    }
    if out.is_empty() {
        return Err(tr!(
            "Keine Paare in {} (je Zeile: Suchen;Ersetzen).",
            "No pairs in {} (per line: search;replace).",
            path.display()
        ));
    }
    Ok(out)
}

fn split_csv(line: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => out.push(std::mem::take(&mut cur).trim().to_owned()),
            c => cur.push(c),
        }
    }
    out.push(cur.trim().to_owned());
    out
}

impl InteractiveCommand for MainDialog {
    fn prompt(&self) -> String {
        tr!(
            "batchTool – bitte im Fenster einstellen",
            "batchTool – please set up in the window"
        )
    }
    /// A click beside the dialog closes it without answer: then it counts as
    /// "Close", otherwise the command would wait without a dialog.
    fn on_point(&mut self, _: [f64; 3]) -> CommandStep {
        self.on_dialog_response(DialogResponse::Cancelled)
    }
    fn on_enter(&mut self) -> CommandStep {
        self.on_dialog_response(DialogResponse::Cancelled)
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        (!self.done).then(|| self.def())
    }
    fn on_dialog_action(&mut self, event: DialogEvent) -> DialogActionResponse {
        self.take_values(&event.current_values);
        if event.control_id == "scan" {
            // Reading many drawings takes longer than a dialog may wait: the
            // window closes, the scan runs as a command and opens it again.
            self.pending_scan = true;
            return DialogActionResponse::Submit;
        }
        // A path typed into a file or folder field: taken over, acted on
        // only when picked.
        if matches!(
            event.control_id.as_str(),
            "folder" | "backup_folder" | "csv" | "export" | "scr_add"
        ) && event.action != "pick"
        {
            return DialogActionResponse::None;
        }
        // Typing in a text field: only rebuild where the dialog shows
        // something that depends on it.
        if event.action == "change"
            && matches!(
                event.value,
                Some(DialogValue::Text(_)) | Some(DialogValue::Number(_))
            )
        {
            return match event.control_id.as_str() {
                "attr_search" | "blocks" | "tags" | "op_color" => {
                    DialogActionResponse::ReplaceDialog(Box::new(self.def()))
                }
                _ => DialogActionResponse::None,
            };
        }
        if self.act(&event.control_id, event.value.as_ref()) {
            return DialogActionResponse::ReplaceDialog(Box::new(self.def()));
        }
        DialogActionResponse::None
    }
    fn on_dialog_response(&mut self, answer: DialogResponse) -> CommandStep {
        let submitted = match answer {
            DialogResponse::Submitted(values) => {
                self.take_values(&values);
                true
            }
            DialogResponse::Cancelled => false,
        };
        self.save();
        if self.pending_scan {
            self.pending_scan = false;
            self.done = true;
            return CommandStep::Dispatch(SCAN.to_owned());
        }
        if !submitted {
            self.done = true;
            return CommandStep::Cancel;
        }
        let problems = self.shared.lock().unwrap().job.problems();
        if !problems.is_empty() {
            self.problems = problems;
            return CommandStep::NeedPoint;
        }
        self.done = true;
        let st = self.shared.lock().unwrap();
        let files = st.job.files.list().map_or(0, |f| f.len());
        let edits = st.job.text.enabled || st.job.attributes.enabled || st.job.layers.enabled;
        CommandStep::Dispatch(crate::run::start_lines(
            crate::run::new_token(),
            files,
            edits,
        ))
    }
}

/// German or English label for the ribbon (static text).
pub fn label(de: &'static str, en: &'static str) -> &'static str {
    if german() {
        de
    } else {
        en
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(
        id: &str,
        action: &str,
        value: Option<DialogValue>,
        values: &[(&str, DialogValue)],
    ) -> DialogEvent {
        DialogEvent {
            control_id: id.into(),
            action: action.into(),
            value,
            current_values: values
                .iter()
                .map(|(k, v)| ((*k).to_owned(), v.clone()))
                .collect(),
        }
    }

    #[test]
    fn tabs_keep_their_values() {
        let shared: Shared = Arc::default();
        let mut d = MainDialog::new(shared.clone());
        // Files page: a folder typed in.
        d.on_dialog_action(event(
            "include",
            "change",
            Some(DialogValue::Text("GA-*.dwg".into())),
            &[
                ("include", DialogValue::Text("GA-*.dwg".into())),
                ("subfolders", DialogValue::Bool(true)),
            ],
        ));
        // Switch to text, type, switch back.
        assert!(matches!(
            d.on_dialog_action(event("page_text", "click", None, &[])),
            DialogActionResponse::ReplaceDialog(_)
        ));
        d.on_dialog_action(event(
            "text_on",
            "toggle",
            Some(DialogValue::Bool(true)),
            &[
                ("text_on", DialogValue::Bool(true)),
                ("search", DialogValue::Text("alt".into())),
                (
                    "table",
                    DialogValue::Table(vec![
                        vec!["a".into(), "b".into()],
                        vec!["".into(), "".into()],
                    ]),
                ),
            ],
        ));
        d.on_dialog_action(event("page_files", "click", None, &[]));
        let st = shared.lock().unwrap();
        assert_eq!(st.job.files.include, "GA-*.dwg");
        assert!(st.job.files.subfolders);
        assert!(st.job.text.enabled);
        assert_eq!(st.job.text.search, "alt");
        assert_eq!(st.job.text.pairs().len(), 2);
        assert_eq!(st.page, Page::Files);
    }

    #[test]
    fn layer_operations_are_added_moved_and_removed() {
        let shared: Shared = Arc::default();
        shared.lock().unwrap().page = Page::Layers;
        let mut d = MainDialog::new(shared.clone());
        let add = |d: &mut MainDialog, kind: usize, layer: &str| {
            d.on_dialog_action(event(
                "op_add",
                "click",
                None,
                &[
                    (
                        "op_kind",
                        DialogValue::Choice {
                            index: kind,
                            text: String::new(),
                        },
                    ),
                    ("op_layer", DialogValue::Text(layer.into())),
                    (
                        "op_state",
                        DialogValue::Choice {
                            index: 1,
                            text: String::new(),
                        },
                    ),
                ],
            ));
        };
        add(&mut d, 6, "GA-*"); // thaw
        add(&mut d, 1, "OLD"); // delete
        add(&mut d, 6, ""); // missing layer: refused
        {
            let st = shared.lock().unwrap();
            assert_eq!(st.job.layers.operations.len(), 2);
            assert!(st.job.layers.enabled);
            assert_eq!(
                st.job.layers.operations[0],
                LayerOperation::Freeze {
                    layer: "GA-*".into(),
                    freeze: false
                }
            );
        }
        assert!(matches!(d.message, Some((_, TextStyle::Danger))));
        d.on_dialog_action(event("op_up_1", "click", None, &[]));
        d.on_dialog_action(event("op_del_1", "click", None, &[]));
        let st = shared.lock().unwrap();
        assert_eq!(
            st.job.layers.operations,
            vec![LayerOperation::Delete {
                layer: "OLD".into()
            }]
        );
    }

    #[test]
    fn start_with_problems_keeps_the_window_open() {
        let shared: Shared = Arc::default();
        let mut d = MainDialog::new(shared);
        assert!(matches!(
            d.on_dialog_response(DialogResponse::Submitted(HashMap::new())),
            CommandStep::NeedPoint
        ));
        assert!(!d.problems.is_empty());
        assert!(d.modal_dialog().is_some());
    }

    #[test]
    fn csv_with_semicolons_quotes_and_header() {
        let p = std::env::temp_dir().join(format!("batchtool-csv-{}.csv", std::process::id()));
        std::fs::write(&p, "Suchen;Ersetzen\n\"a;b\";c\nx;\n;y\n").unwrap();
        assert_eq!(
            import_csv(&p).unwrap(),
            vec![
                ("a;b".to_owned(), "c".to_owned()),
                ("x".to_owned(), String::new())
            ]
        );
        std::fs::write(&p, "old,new\n").unwrap();
        assert_eq!(
            import_csv(&p).unwrap(),
            vec![("old".to_owned(), "new".to_owned())]
        );
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn every_page_builds() {
        let shared: Shared = Arc::default();
        let d = MainDialog::new(shared.clone());
        for p in Page::ALL {
            shared.lock().unwrap().page = p;
            let def = d.def();
            // The tab row: exactly the page shown in the primary style.
            let DialogControl::Row { controls, .. } = &def.rows[0].controls[0] else {
                panic!("tab row first");
            };
            let primary: Vec<&str> = controls
                .iter()
                .filter_map(|c| match c {
                    DialogControl::StyledButton {
                        id,
                        style: ButtonStyle::Primary,
                        ..
                    } => Some(id.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(primary, [p.id()]);
            assert!(controls.iter().all(|c| match c {
                DialogControl::StyledButton { label, .. } => !label.contains('▸'),
                _ => false,
            }));
        }
    }
}
