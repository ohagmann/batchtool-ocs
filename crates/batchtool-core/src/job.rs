//! A run: the settings of all tabs, the work on one drawing, the report.
//!
//! Per drawing: read it once, then text, attributes, layers in this order,
//! and write it once – only when something changed, after the backup. A tab
//! that cannot do something in a drawing (a layer it does not have) notes it;
//! the other changes are kept. Scripts run afterwards in the editor.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::attributes::{replace_attributes, AttributeOptions};
use crate::drawing::Drawing;
use crate::files::FileOptions;
use crate::layers::{run_operations, LayerOptions};
use crate::replace::Replacer;
use crate::scripts::ScriptOptions;
use crate::text::{replace_texts, TextOptions};
use crate::tr;

/// The settings of all tabs; saved between sessions as JSON.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    pub files: FileOptions,
    pub text: TextOptions,
    pub attributes: AttributeOptions,
    pub layers: LayerOptions,
    pub scripts: ScriptOptions,
}

impl Job {
    pub fn read(path: &Path) -> Result<Job, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The tabs switched on, by name.
    pub fn active_tabs(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.text.enabled {
            v.push(tr!("Text", "Text"));
        }
        if self.attributes.enabled {
            v.push(tr!("Attribute", "Attributes"));
        }
        if self.layers.enabled {
            v.push(tr!("Layer", "Layers"));
        }
        if self.scripts.enabled {
            v.push(tr!("Skripte", "Scripts"));
        }
        v
    }

    /// Everything that keeps the run from starting.
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        p.extend(self.files.problem());
        if self.active_tabs().is_empty() {
            p.push(tr!(
                "Kein Reiter eingeschaltet: bitte Text, Attribute, Layer oder Skripte einschalten.",
                "No tab switched on: please switch on text, attributes, layers or scripts."
            ));
        }
        if self.text.enabled {
            p.extend(self.text.problem());
        }
        if self.attributes.enabled {
            p.extend(self.attributes.problem());
        }
        if self.layers.enabled {
            p.extend(self.layers.problem());
        }
        if self.scripts.enabled {
            p.extend(self.scripts.problem());
        }
        p
    }

    /// The work prepared for the drawings (search patterns compiled once).
    pub fn plan(&self) -> Result<Plan, Vec<String>> {
        let problems = self.problems();
        if !problems.is_empty() {
            return Err(problems);
        }
        let files = self.files.list().map_err(|e| vec![e])?;
        Ok(Plan {
            text: self
                .text
                .enabled
                .then(|| self.text.replacer().map(|r| (self.text.clone(), r)))
                .transpose()
                .map_err(|e| vec![e])?,
            attributes: self
                .attributes
                .enabled
                .then(|| {
                    self.attributes
                        .replacer()
                        .map(|r| (self.attributes.clone(), r))
                })
                .transpose()
                .map_err(|e| vec![e])?,
            layers: self.layers.enabled.then(|| self.layers.clone()),
            files,
            file_options: self.files.clone(),
        })
    }
}

/// What a run does to each drawing.
pub struct Plan {
    pub files: Vec<PathBuf>,
    pub file_options: FileOptions,
    text: Option<(TextOptions, Replacer)>,
    attributes: Option<(AttributeOptions, Replacer)>,
    layers: Option<LayerOptions>,
}

impl Plan {
    /// Whether the drawings are read and written by the plugin (text,
    /// attributes or layers on).
    pub fn edits_drawings(&self) -> bool {
        self.text.is_some() || self.attributes.is_some() || self.layers.is_some()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Changed,
    Unchanged,
    Skipped(String),
    Failed(String),
}

/// What happened to one drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct FileReport {
    pub path: PathBuf,
    pub outcome: Outcome,
    /// ` | Text: … | Attribute: … | Layer: …`
    pub note: String,
    pub backup: Option<PathBuf>,
    pub texts: usize,
    pub attributes: usize,
    pub layers: usize,
    pub time: Duration,
}

impl FileReport {
    fn new(path: &Path) -> FileReport {
        FileReport {
            path: path.to_path_buf(),
            outcome: Outcome::Unchanged,
            note: String::new(),
            backup: None,
            texts: 0,
            attributes: 0,
            layers: 0,
            time: Duration::ZERO,
        }
    }

    /// The log line: `[OK] Plan.dwg - geändert | Text: …`, the drawing
    /// named below `root` (with its sub-folder).
    pub fn line_in(&self, root: &Path) -> String {
        let name = self
            .path
            .strip_prefix(root)
            .ok()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.display().to_string())
            .or_else(|| {
                self.path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        match &self.outcome {
            Outcome::Changed => tr!(
                "[OK] {name} - geändert{}",
                "[OK] {name} - changed{}",
                self.note
            ),
            Outcome::Unchanged => tr!(
                "[--] {name} - unverändert{}",
                "[--] {name} - unchanged{}",
                self.note
            ),
            Outcome::Skipped(why) => tr!(
                "[--] {name} - übersprungen: {why}",
                "[--] {name} - skipped: {why}"
            ),
            Outcome::Failed(why) => tr!("[FEHLER] {name} - {why}", "[ERROR] {name} - {why}"),
        }
    }
}

/// Paths compare like the file system: without regard to case on Windows.
fn same_file(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
            || a.canonicalize()
                .ok()
                .zip(b.canonicalize().ok())
                .is_some_and(|(x, y)| x == y)
    }
}

/// Text, attributes and layers on one drawing. `open` are the drawings open
/// in the editor; they are skipped (the editor would write its own state
/// over the change).
pub fn process_file(
    plan: &Plan,
    path: &Path,
    open: &[PathBuf],
    now: chrono::NaiveDateTime,
) -> FileReport {
    let start = Instant::now();
    let mut r = FileReport::new(path);
    r.outcome = process(plan, path, open, now, &mut r);
    r.time = start.elapsed();
    r
}

fn process(
    plan: &Plan,
    path: &Path,
    open: &[PathBuf],
    now: chrono::NaiveDateTime,
    r: &mut FileReport,
) -> Outcome {
    if open.iter().any(|o| same_file(o, path)) {
        return Outcome::Skipped(tr!(
            "in Open CAD Studio geöffnet – bitte schließen",
            "open in Open CAD Studio – please close it"
        ));
    }
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(_) => {
            return Outcome::Skipped(tr!("Datei nicht mehr vorhanden", "file no longer there"))
        }
    };
    if path.with_extension("dwl").exists() || path.with_extension("DWL").exists() {
        return Outcome::Skipped(tr!(
            "in einem CAD-Programm geöffnet (Sperrdatei .dwl daneben)",
            "open in a CAD program (lock file .dwl next to it)"
        ));
    }
    if meta.permissions().readonly() {
        return Outcome::Skipped(tr!("schreibgeschützt", "read-only"));
    }
    if meta.len() == 0 {
        return Outcome::Skipped(tr!("leere Datei", "empty file"));
    }
    let mut d = match Drawing::read(path) {
        Ok(d) => d,
        Err(e) => return Outcome::Failed(tr!("nicht lesbar: {e}", "cannot be read: {e}")),
    };
    let mut changed = false;
    if let Some((o, rep)) = &plan.text {
        let res = replace_texts(&mut d, o, rep);
        r.note += &res.note();
        r.texts = res.changed;
        changed |= res.changed > 0;
    }
    if let Some((o, rep)) = &plan.attributes {
        let res = replace_attributes(&mut d, o, rep);
        r.note += &res.note();
        r.attributes = res.changed;
        changed |= res.changed > 0;
    }
    if let Some(o) = &plan.layers {
        let res = run_operations(&mut d, &o.operations);
        r.note += &res.note();
        r.layers = res.layers;
        changed |= res.changed();
    }
    if !changed {
        return Outcome::Unchanged;
    }
    if plan.file_options.backup {
        match plan.file_options.back_up(path, now) {
            Ok(b) => r.backup = Some(b),
            Err(e) => {
                return Outcome::Failed(tr!(
                    "keine Sicherung möglich, Zeichnung nicht geändert: {e}",
                    "no backup possible, drawing not changed: {e}"
                ))
            }
        }
    }
    if let Err(e) = d.write(path) {
        return Outcome::Failed(tr!("nicht gespeichert: {e}", "not saved: {e}"));
    }
    if plan.file_options.validate {
        if let Err(e) = Drawing::read(path) {
            return Outcome::Failed(tr!(
                "gespeichert, aber nicht wieder lesbar: {e}",
                "saved, but cannot be read again: {e}"
            ));
        }
        r.note += &tr!(" | geprüft", " | checked");
    }
    Outcome::Changed
}

/// The totals of a run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub files: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub skipped: usize,
    pub failed: usize,
    pub texts: usize,
    pub attributes: usize,
    pub layers: usize,
    pub backups: usize,
    pub cancelled_after: Option<usize>,
    pub time: Duration,
}

impl Totals {
    pub fn add(&mut self, r: &FileReport) {
        self.files += 1;
        match r.outcome {
            Outcome::Changed => self.changed += 1,
            Outcome::Unchanged => self.unchanged += 1,
            Outcome::Skipped(_) => self.skipped += 1,
            Outcome::Failed(_) => self.failed += 1,
        }
        self.texts += r.texts;
        self.attributes += r.attributes;
        self.layers += r.layers;
        self.backups += usize::from(r.backup.is_some());
    }

    /// The summary, line by line.
    pub fn lines(&self, total: usize) -> Vec<String> {
        let mut v = Vec::new();
        if let Some(n) = self.cancelled_after {
            v.push(tr!(
                "Abgebrochen nach {n} von {total} Zeichnungen.",
                "Cancelled after {n} of {total} drawings."
            ));
        }
        v.push(tr!("Zeichnungen: {}", "Drawings: {}", self.files));
        v.push(tr!("Geändert: {}", "Changed: {}", self.changed));
        v.push(tr!("Unverändert: {}", "Unchanged: {}", self.unchanged));
        v.push(tr!("Übersprungen: {}", "Skipped: {}", self.skipped));
        v.push(tr!("Fehler: {}", "Errors: {}", self.failed));
        v.push(tr!("Texte ersetzt: {}", "Texts replaced: {}", self.texts));
        v.push(tr!(
            "Attribute ersetzt: {}",
            "Attributes replaced: {}",
            self.attributes
        ));
        v.push(tr!("Layer geändert: {}", "Layers changed: {}", self.layers));
        v.push(tr!("Sicherungen: {}", "Backups: {}", self.backups));
        v.push(tr!(
            "Dauer: {:.1} s",
            "Time: {:.1} s",
            self.time.as_secs_f64()
        ));
        v
    }
}

/// The log file of a run, in the drawing folder:
/// `batchTool_YYYYMMDD_HHMMSS.log`.
pub fn log_path(folder: &Path, now: chrono::NaiveDateTime) -> PathBuf {
    folder.join(format!("batchTool_{}.log", now.format("%Y%m%d_%H%M%S")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::LayerOperation;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("batchtool-job-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn now() -> chrono::NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 12, 2)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
    }

    #[test]
    fn a_run_changes_only_what_matches_and_backs_up_first() {
        let d = folder("run");
        crate::sample::write_drawing(&d.join("a.dwg")).unwrap();
        crate::sample::write_drawing(&d.join("b.dwg")).unwrap();
        std::fs::write(d.join("empty.dwg"), b"").unwrap();
        let job = Job {
            files: FileOptions {
                folder: d.display().to_string(),
                ..FileOptions::default()
            },
            text: TextOptions {
                enabled: true,
                search: "Room 101".into(),
                replace: "Office".into(),
                ..TextOptions::default()
            },
            attributes: AttributeOptions {
                enabled: true,
                tags: "DATE".into(),
                replace: "2026-12-02".into(),
                ..AttributeOptions::default()
            },
            layers: LayerOptions {
                enabled: true,
                operations: vec![
                    LayerOperation::Freeze {
                        layer: "WALLS".into(),
                        freeze: true,
                    },
                    LayerOperation::Freeze {
                        layer: "NOT_THERE".into(),
                        freeze: true,
                    },
                ],
            },
            ..Job::default()
        };
        assert!(job.problems().is_empty(), "{:?}", job.problems());
        let plan = job.plan().unwrap();
        assert_eq!(plan.files.len(), 3);
        let mut totals = Totals::default();
        let reports: Vec<FileReport> = plan
            .files
            .iter()
            .map(|f| process_file(&plan, f, &[d.join("b.dwg")], now()))
            .collect();
        for r in &reports {
            totals.add(r);
        }
        assert_eq!(
            reports[0].outcome,
            Outcome::Changed,
            "{}",
            reports[0].line_in(&d)
        );
        assert!(matches!(reports[1].outcome, Outcome::Skipped(_)));
        assert!(matches!(reports[2].outcome, Outcome::Skipped(_)));
        assert_eq!(
            (
                totals.changed,
                totals.texts,
                totals.attributes,
                totals.layers,
                totals.backups
            ),
            (1, 1, 1, 1, 1)
        );
        assert!(d.join("a.dwg.bak").is_file());
        // The written drawing has the changes.
        let a = Drawing::read(&d.join("a.dwg")).unwrap();
        assert!(a
            .doc
            .entities()
            .any(|e| matches!(e, document::EntityType::Text(t) if t.value == "Office")));
        assert!(a.doc.layers.get("WALLS").unwrap().flags.frozen);
        // A second run: nothing left to do, nothing written.
        let modified = std::fs::metadata(d.join("a.dwg"))
            .unwrap()
            .modified()
            .unwrap();
        let job2 = Job {
            layers: LayerOptions::default(),
            attributes: AttributeOptions::default(),
            ..job
        };
        let plan = job2.plan().unwrap();
        let r = process_file(&plan, &d.join("a.dwg"), &[], now());
        assert_eq!(r.outcome, Outcome::Unchanged, "{}", r.line_in(&d));
        assert_eq!(
            std::fs::metadata(d.join("a.dwg"))
                .unwrap()
                .modified()
                .unwrap(),
            modified
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn settings_round_trip_and_tolerate_missing_fields() {
        let d = folder("json");
        let job = Job {
            text: TextOptions {
                enabled: true,
                table: vec![("a".into(), "b".into())],
                ..TextOptions::default()
            },
            layers: LayerOptions {
                enabled: true,
                operations: vec![LayerOperation::Transparency {
                    layer: "X".into(),
                    percent: 30,
                }],
            },
            ..Job::default()
        };
        job.write(&d.join("s.json")).unwrap();
        assert_eq!(Job::read(&d.join("s.json")).unwrap(), job);
        let partial: Job = serde_json::from_str(r#"{"text":{"search":"x"}}"#).unwrap();
        assert_eq!(partial.text.search, "x");
        assert!(partial.text.single_line);
        assert_eq!(partial.files.include, "*.dwg");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn problems_name_what_is_missing() {
        let p = Job::default().problems();
        assert_eq!(p.len(), 2, "{p:?}"); // no folder, no tab
    }
}
