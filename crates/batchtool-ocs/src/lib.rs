//! batchTool as a plugin for Open CAD Studio: the ribbon tab "batchTool", the
//! window with its tabs and the commands `BATCHTOOL`, `BT` and `BT_…`. The
//! work on the drawings is done by `batchtool-core`; here it is set up,
//! started and reported.

// `export_plugin!` of the plugin interface generates the C entry points with
// raw pointers; that is how it is meant to be.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

mod dialog;
mod run;
mod settings;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use batchtool_core::i18n::{self, Language};
use batchtool_core::layers::LayerScan;
use batchtool_core::tr;
use dialog::{label, MainDialog, Page, Shared, State};
use ocs_plugin_api::dialog::{DialogDef, DialogResponse, DialogValue, TextStyle};
use ocs_plugin_api::host::{BuiltinPlugin, CommandStep, HostApi, InteractiveCommand};
use ocs_plugin_api::manifest::{ApiVersion, PluginManifest};
use ocs_plugin_api::ribbon::{CadModule, IconKind, ModuleEvent, RibbonGroup, RibbonItem, ToolDef};

/// Must match `plugin.toml`.
static MANIFEST: PluginManifest = PluginManifest {
    id: "batchtool",
    name: "batchTool",
    version: env!("CARGO_PKG_VERSION"),
    description: "Batch processing of DWG files: replace texts and attribute values, change layers and run command scripts in many drawings at once.",
    api_version: ApiVersion::CURRENT,
    ribbon_order: 45,
    xdata_apps: &[],
    command_prefixes: &["BT_"],
};

/// Open the window (`BATCHTOOL [page]`).
const BATCHTOOL: &str = "BATCHTOOL";
/// Short form of `BATCHTOOL`.
const BT: &str = "BT";
/// The window on one page.
const FILES: &str = "BT_FILES";
const TEXT: &str = "BT_TEXT";
const ATTRIBUTES: &str = "BT_ATTRIBUTES";
const LAYERS: &str = "BT_LAYERS";
const SCRIPTS: &str = "BT_SCRIPTS";
/// Text, attributes and layers with the saved settings (or a settings file),
/// without window: `BT_RUN [settings.json]`.
const RUN: &str = "BT_RUN";
/// Internal: read the layers of the drawings, then open the window again.
pub(crate) const SCAN: &str = "BT_SCAN";
/// Internal steps of a run (see `run.rs`).
pub(crate) const PREPARE: &str = "BT_PREPARE";
pub(crate) const STEP: &str = "BT_STEP";
pub(crate) const END: &str = "BT_END";
pub(crate) const SCRIPT_PREPARE: &str = "BT_SCRIPT_PREPARE";
pub(crate) const SCRIPT_DONE: &str = "BT_SCRIPT_DONE";
pub(crate) const SCRIPT_END: &str = "BT_SCRIPT_END";

/// Note before a run that writes many drawings.
pub(crate) fn cloud_sync() -> String {
    tr!(
        "Falls Sie einen Cloud-Sync nutzen (z. B. Dropbox, OneDrive, Nextcloud): bitte für die Dauer des Laufs pausieren, sonst legt er Konfliktkopien an.",
        "If you use a cloud sync (e.g. Dropbox, OneDrive, Nextcloud): please pause it while the run lasts, otherwise it creates conflict copies."
    )
}

struct Tab;

impl CadModule for Tab {
    fn id(&self) -> &'static str {
        "batchtool"
    }
    fn title(&self) -> &'static str {
        "batchTool"
    }
    fn ribbon_groups(&self) -> &[RibbonGroup] {
        static GROUPS: std::sync::OnceLock<Vec<RibbonGroup>> = std::sync::OnceLock::new();
        GROUPS.get_or_init(|| {
            let tool =
                |id: &'static str, de: &'static str, en: &'static str, glyph: &'static str| {
                    RibbonItem::LargeTool(ToolDef {
                        id,
                        label: label(de, en),
                        icon: IconKind::Glyph(glyph),
                        event: ModuleEvent::Command(id.to_owned()),
                    })
                };
            vec![
                RibbonGroup {
                    title: label("Stapelverarbeitung", "Batch processing"),
                    tools: vec![tool(BATCHTOOL, "batchTool", "batchTool", "🗂")],
                },
                RibbonGroup {
                    title: label("Reiter", "Tabs"),
                    tools: vec![
                        tool(FILES, "Dateien", "Files", "📁"),
                        tool(TEXT, "Text", "Text", "🔤"),
                        tool(ATTRIBUTES, "Attribute", "Attributes", "🏷"),
                        tool(LAYERS, "Layer", "Layers", "☰"),
                        tool(SCRIPTS, "Skripte", "Scripts", "📜"),
                    ],
                },
            ]
        })
    }
}

pub struct BatchTool {
    shared: Shared,
    run: Mutex<Option<run::Run>>,
}

impl Default for BatchTool {
    fn default() -> Self {
        i18n::set_language(Language::from_tag(
            ocs_plugin_api::host_language().as_deref(),
        ));
        let state = State {
            job: settings::load(),
            ..State::default()
        };
        BatchTool {
            shared: Arc::new(Mutex::new(state)),
            run: Mutex::new(None),
        }
    }
}

impl BatchTool {
    fn open(&self, host: &mut dyn HostApi, page: Option<Page>) {
        if let Some(p) = page {
            self.shared.lock().unwrap().page = p;
        }
        host.start_interactive(Box::new(MainDialog::new(self.shared.clone())));
    }

    /// `BT_SCAN`: the layers of all drawings of the list, then the window.
    fn scan(&self, host: &mut dyn HostApi) {
        let files = self.shared.lock().unwrap().job.files.list();
        let message = match files {
            Err(e) => Some((e, TextStyle::Danger)),
            Ok(files) => {
                let mut scan = LayerScan::default();
                let n = files.len();
                for (i, f) in files.iter().enumerate() {
                    match batchtool_core::drawing::Drawing::read(f) {
                        Ok(d) => scan.add(&d),
                        Err(e) => scan.errors.push(format!("{}: {e}", f.display())),
                    }
                    if i % 10 == 9 || i + 1 == n {
                        use ocs_plugin_api::host::PluginNotification;
                        host.notify_plugin(
                            None,
                            PluginNotification::Progress {
                                percent: ((i + 1) * 100 / n.max(1)) as u8,
                            },
                        );
                        host.notify_plugin(
                            None,
                            PluginNotification::Output {
                                text: tr!("Layer einlesen {}/{n}", "Scanning layers {}/{n}", i + 1),
                            },
                        );
                    }
                }
                scan.sort();
                host.push_info(&tr!(
                    "batchTool: {} Layer in {} Zeichnungen.",
                    "batchTool: {} layers in {} drawings.",
                    scan.layers.len(),
                    scan.drawings
                ));
                let msg = tr!(
                    "{} Layer in {} Zeichnungen eingelesen – unten unter \"Layer der Zeichnungen\" und als Vorschlag bei \"Operation hinzufügen\".",
                    "{} layers read from {} drawings – below under \"Layers of the drawings\" and as suggestion under \"Add operation\".",
                    scan.layers.len(),
                    scan.drawings
                );
                self.shared.lock().unwrap().scan = Some(scan);
                Some((msg, TextStyle::Success))
            }
        };
        {
            let mut st = self.shared.lock().unwrap();
            st.page = Page::Layers;
            st.message = message;
        }
        self.open(host, None);
    }
}

type Then = Box<dyn FnMut(&HashMap<String, DialogValue>) -> String + Send>;

/// A dialog as an interactive command: after "OK" the command lines of
/// `then` run; "Cancel", Esc or Enter end it.
struct Ask {
    dialog: DialogDef,
    prompt: String,
    then: Then,
    done: bool,
}

impl InteractiveCommand for Ask {
    fn prompt(&self) -> String {
        self.prompt.clone()
    }
    fn on_point(&mut self, _: [f64; 3]) -> CommandStep {
        self.on_dialog_response(DialogResponse::Cancelled)
    }
    fn on_enter(&mut self) -> CommandStep {
        self.on_dialog_response(DialogResponse::Cancelled)
    }
    fn modal_dialog(&self) -> Option<DialogDef> {
        (!self.done).then(|| self.dialog.clone())
    }
    fn on_dialog_response(&mut self, answer: DialogResponse) -> CommandStep {
        self.done = true;
        match answer {
            DialogResponse::Submitted(values) => CommandStep::Dispatch((self.then)(&values)),
            DialogResponse::Cancelled => CommandStep::Cancel,
        }
    }
}

/// A window with only "OK".
pub(crate) fn notice(host: &mut dyn HostApi, dialog: DialogDef) {
    let title = dialog.title.clone();
    host.start_interactive(Box::new(Ask {
        dialog: dialog.submit_label("OK").cancel_label(""),
        prompt: tr!("{title} – bitte lesen", "{title} – please read"),
        then: Box::new(|_| String::new()),
        done: false,
    }));
}

/// A question: "OK" runs `lines`.
pub(crate) fn ask(host: &mut dyn HostApi, dialog: DialogDef, lines: String) {
    let title = dialog.title.clone();
    host.start_interactive(Box::new(Ask {
        dialog,
        prompt: tr!(
            "{title} – bitte im Fenster antworten",
            "{title} – please answer in the window"
        ),
        then: Box::new(move |_| lines.clone()),
        done: false,
    }));
}

/// Command name (upper case) and the rest of the line.
fn command(line: &str) -> (String, &str) {
    let line = line.trim_start();
    let end = line.find(char::is_whitespace).unwrap_or(line.len());
    (
        line[..end].trim_start_matches(['_', '.']).to_uppercase(),
        &line[end..],
    )
}

impl BuiltinPlugin for BatchTool {
    fn manifest(&self) -> &'static PluginManifest {
        &MANIFEST
    }
    fn ribbon(&self) -> Box<dyn CadModule> {
        Box::new(Tab)
    }
    fn dispatch(&self, host: &mut dyn HostApi, cmd: &str) -> bool {
        let (name, rest) = command(cmd);
        match name.as_str() {
            BATCHTOOL | BT => self.open(host, Page::from_word(rest)),
            FILES => self.open(host, Some(Page::Files)),
            TEXT => self.open(host, Some(Page::Text)),
            ATTRIBUTES => self.open(host, Some(Page::Attributes)),
            LAYERS => self.open(host, Some(Page::Layers)),
            SCRIPTS => self.open(host, Some(Page::Scripts)),
            RUN => self.run_now(host, rest),
            SCAN => self.scan(host),
            PREPARE => self.prepare(host, rest),
            STEP => self.step(host, rest),
            END => self.end(host, rest),
            SCRIPT_PREPARE => self.script_prepare(host, rest),
            SCRIPT_DONE => self.script_done(host, rest),
            SCRIPT_END => self.script_end(host, rest),
            _ => return false,
        }
        true
    }
}

ocs_plugin_api::export_plugin!(BatchTool::default());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_and_rest() {
        assert_eq!(command("bt_step 12"), ("BT_STEP".to_owned(), " 12"));
        assert_eq!(
            command("_.BATCHTOOL text"),
            ("BATCHTOOL".to_owned(), " text")
        );
        assert_eq!(command("BT"), ("BT".to_owned(), ""));
    }

    #[test]
    fn start_lines_name_the_script() {
        let l = run::start_lines(42);
        assert!(l.starts_with("BT_PREPARE 42\nSCRIPT \""));
        assert!(l.ends_with("run.scr\""));
    }
}
