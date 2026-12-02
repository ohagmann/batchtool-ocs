//! A run, in steps Open CAD Studio calls one after the other.
//!
//! Open CAD Studio ends a plugin command that stays silent for 30 s and any
//! that runs longer than a few minutes. A run over many drawings therefore
//! goes through a script the plugin writes: one line `BT_STEP` per ten
//! drawings and `BT_END` at the end. Each line is a short command of its own;
//! "Cancel" in the status bar stops the run before the next drawing, the
//! remaining lines then do nothing. The scripts of the script tab run after
//! that, in a second script, once the user agrees.

use std::path::{Path, PathBuf};
use std::time::Instant;

use batchtool_core::job::{log_path, process_file, Job, Outcome, Plan, Totals};
use batchtool_core::tr;
use ocs_plugin_api::dialog::{DialogControl, DialogDef, TextStyle};
use ocs_plugin_api::host::{HostApi, HostNotification, PluginNotification};

use crate::settings::run_folder;
use crate::{notice, BatchTool, END, PREPARE, SCRIPT_DONE, SCRIPT_END, SCRIPT_PREPARE, STEP};

/// Drawings per `BT_STEP`.
pub const STEP_FILES: usize = 10;

pub fn new_token() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn quoted(p: &Path) -> String {
    format!("\"{}\"", p.display())
}

/// The command lines that start a run with the saved settings.
pub fn start_lines(token: u64) -> String {
    format!(
        "{PREPARE} {token}\nSCRIPT {}",
        quoted(&run_folder(token).join("run.scr"))
    )
}

fn script_lines(token: u64) -> String {
    format!(
        "{SCRIPT_PREPARE} {token}\nSCRIPT {}",
        quoted(&run_folder(token).join("scripts.scr"))
    )
}

/// What a run keeps from step to step.
pub struct Run {
    token: u64,
    job: Job,
    plan: Option<Plan>,
    problems: Vec<String>,
    next: usize,
    totals: Totals,
    log: Vec<String>,
    /// Lines of drawings that failed, for the closing window.
    failures: Vec<String>,
    started: Instant,
    now: chrono::NaiveDateTime,
    progress: Progress,
}

impl Run {
    fn files(&self) -> &[PathBuf] {
        self.plan.as_ref().map_or(&[], |p| &p.files)
    }
}

/// Progress for the status bar and the wish to cancel.
#[derive(Default)]
struct Progress {
    percent: Option<u8>,
    line_at: Option<Instant>,
    cancelled: bool,
}

impl Progress {
    const LINE_EVERY: std::time::Duration = std::time::Duration::from_millis(150);

    fn report(&mut self, host: &mut dyn HostApi, i: usize, n: usize, text: &str) {
        let percent = (i * 100).checked_div(n).map_or(100, |p| p.min(100) as u8);
        if self.percent != Some(percent) {
            self.percent = Some(percent);
            host.notify_plugin(None, PluginNotification::Progress { percent });
        }
        if i == n || self.line_at.is_none_or(|t| t.elapsed() >= Self::LINE_EVERY) {
            self.line_at = Some(Instant::now());
            host.notify_plugin(
                None,
                PluginNotification::Output {
                    text: text.to_owned(),
                },
            );
        }
    }

    fn cancel_wanted(&mut self, host: &mut dyn HostApi) -> bool {
        while let Some((_, n)) = host.try_recv_notification() {
            if matches!(n, HostNotification::Cancel) {
                self.cancelled = true;
            }
        }
        self.cancelled
    }
}

fn token_of(rest: &str) -> Option<u64> {
    rest.split_whitespace().next()?.parse().ok()
}

impl BatchTool {
    /// `BT_PREPARE <token>`: plan the run with the saved settings and write
    /// its script.
    pub(crate) fn prepare(&self, host: &mut dyn HostApi, rest: &str) {
        let Some(token) = token_of(rest) else {
            host.push_error("BT_PREPARE <token>");
            return;
        };
        let job = self.shared.lock().unwrap().job.clone();
        let folder = run_folder(token);
        let script = folder.join("run.scr");
        let now = chrono::Local::now().naive_local();
        let (plan, problems) = match job.plan() {
            Ok(p) => (Some(p), Vec::new()),
            Err(p) => (None, p),
        };
        let mut lines = Vec::new();
        let mut log = vec![
            format!(
                "batchTool {} – {}",
                env!("CARGO_PKG_VERSION"),
                now.format("%d.%m.%Y %H:%M:%S")
            ),
            tr!("Ordner: {}", "Folder: {}", job.files.folder),
            tr!("Reiter: {}", "Tabs: {}", job.active_tabs().join(", ")),
        ];
        if let Some(plan) = &plan {
            let n = plan.files.len();
            log.push(batchtool_core::i18n::count(
                n,
                ("Zeichnung", "Zeichnungen"),
                ("drawing", "drawings"),
            ));
            host.push_info(&tr!(
                "batchTool: {} – {}",
                "batchTool: {} – {}",
                batchtool_core::i18n::count(
                    n,
                    ("Zeichnung", "Zeichnungen"),
                    ("drawing", "drawings")
                ),
                job.active_tabs().join(" → ")
            ));
            if plan.edits_drawings() {
                for _ in 0..n.div_ceil(STEP_FILES) {
                    lines.push(format!("{STEP} {token}"));
                }
            }
        }
        for p in &problems {
            host.push_error(p);
        }
        lines.push(format!("{END} {token}"));
        let written = std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::write(&script, lines.join("\n") + "\n"));
        if let Err(e) = written {
            host.push_error(&format!("{}: {e}", script.display()));
        }
        *self.run.lock().unwrap() = Some(Run {
            token,
            job,
            plan,
            problems,
            next: 0,
            totals: Totals::default(),
            log,
            failures: Vec::new(),
            started: Instant::now(),
            now,
            progress: Progress::default(),
        });
    }

    /// `BT_STEP <token>`: the next drawings.
    pub(crate) fn step(&self, host: &mut dyn HostApi, rest: &str) {
        let mut guard = self.run.lock().unwrap();
        let Some(run) = guard.as_mut().filter(|r| Some(r.token) == token_of(rest)) else {
            host.push_error(&tr!(
                "batchTool: dieser Lauf ist nicht mehr da (Open CAD Studio neu gestartet?).",
                "batchTool: this run is gone (Open CAD Studio restarted?)."
            ));
            return;
        };
        let Some(plan) = run.plan.as_ref() else {
            return;
        };
        let n = plan.files.len();
        if run.progress.cancelled || run.next >= n {
            return;
        }
        let open: Vec<PathBuf> = host.document_path(host.tab_id()).into_iter().collect();
        let end = (run.next + STEP_FILES).min(n);
        while run.next < end {
            if run.progress.cancel_wanted(host) {
                run.totals.cancelled_after = Some(run.next);
                break;
            }
            let path = plan.files[run.next].clone();
            let report = process_file(plan, &path, &open, run.now);
            let line = report.line();
            match report.outcome {
                Outcome::Failed(_) => {
                    host.push_error(&line);
                    run.failures.push(line.clone());
                }
                _ => host.push_output(&line),
            }
            run.log.push(line);
            run.totals.add(&report);
            run.next += 1;
            let name = path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            run.progress.report(
                host,
                run.next,
                n,
                &format!("batchTool {}/{n}: {name}", run.next),
            );
        }
    }

    /// `BT_END <token>`: the summary, the log file, and the scripts if any.
    pub(crate) fn end(&self, host: &mut dyn HostApi, rest: &str) {
        let mut guard = self.run.lock().unwrap();
        let Some(run) = guard.as_mut().filter(|r| Some(r.token) == token_of(rest)) else {
            host.push_error(&tr!(
                "batchTool: dieser Lauf ist nicht mehr da.",
                "batchTool: this run is gone."
            ));
            return;
        };
        if !run.problems.is_empty() {
            let mut d = DialogDef::new(tr!(
                "batchTool – nicht gestartet",
                "batchTool – not started"
            ))
            .width(720.0);
            for p in &run.problems {
                d = d.with_control(styled(p, TextStyle::Danger));
            }
            notice(host, d);
            return;
        }
        let edits = run.plan.as_ref().is_some_and(Plan::edits_drawings);
        let n = run.files().len();
        run.totals.time = run.started.elapsed();
        let summary = run.totals.lines(n);
        let mut log_note = None;
        if edits {
            run.log.push(String::new());
            run.log.extend(summary.iter().cloned());
            for l in &summary {
                host.push_info(l);
            }
            if run.job.files.log_file {
                let p = log_path(&run.job.files.folder(), run.now);
                log_note = Some(match std::fs::write(&p, run.log.join("\n") + "\n") {
                    Ok(()) => (
                        tr!("Protokoll: {}", "Log: {}", p.display()),
                        TextStyle::Muted,
                    ),
                    Err(e) => (format!("{}: {e}", p.display()), TextStyle::Danger),
                });
            }
        }
        let scripts = run.job.scripts.enabled && run.totals.cancelled_after.is_none() && n > 0;
        let t = &run.totals;
        let title = if t.cancelled_after.is_some() {
            tr!("batchTool – abgebrochen", "batchTool – cancelled")
        } else if t.failed > 0 {
            tr!(
                "batchTool – fertig, mit Fehlern",
                "batchTool – done, with errors"
            )
        } else {
            tr!("batchTool – fertig", "batchTool – done")
        };
        let mut d = DialogDef::new(title).width(760.0);
        if edits {
            let (style, headline) = if t.cancelled_after.is_some() {
                (TextStyle::Warning, summary[0].clone())
            } else if t.failed > 0 {
                (
                    TextStyle::Danger,
                    tr!(
                        "{} Zeichnungen mit Fehlern.",
                        "{} drawings with errors.",
                        t.failed
                    ),
                )
            } else {
                (
                    TextStyle::Success,
                    tr!(
                        "{} von {} Zeichnungen geändert.",
                        "{} of {} drawings changed.",
                        t.changed,
                        t.files
                    ),
                )
            };
            d = d.with_control(styled(&headline, style));
            for l in summary
                .iter()
                .skip(usize::from(t.cancelled_after.is_some()))
            {
                d = d.with_control(text(l));
            }
            for f in run.failures.iter().take(10) {
                d = d.with_control(styled(f, TextStyle::Danger));
            }
            if run.failures.len() > 10 {
                d = d.with_control(styled(
                    &tr!(
                        "… {} weitere im Protokoll",
                        "… {} more in the log",
                        run.failures.len() - 10
                    ),
                    TextStyle::Muted,
                ));
            }
            if let Some((l, s)) = &log_note {
                d = d.with_control(styled(l, *s));
            }
        }
        if !scripts {
            notice(host, d);
            return;
        }
        d = d
            .with_control(styled(
                &tr!(
                    "Jetzt die Skripte auf {} ausführen?",
                    "Run the scripts on {} now?",
                    batchtool_core::i18n::count(n, ("Zeichnung", "Zeichnungen"), ("drawing", "drawings"))
                ),
                TextStyle::Heading,
            ))
            .with_control(text(&tr!(
                "Open CAD Studio öffnet jede Zeichnung, führt die Skripte aus, speichert und schließt sie – sichtbar, der Bildschirm kann dabei schnell flackern. Ein laufendes Skript lässt sich nicht anhalten. {}",
                "Open CAD Studio opens each drawing, runs the scripts, saves and closes it – visibly; the screen may flicker quickly. A running script cannot be stopped. {}",
                if run.job.files.backup {
                    tr!("Vorher wird jede Zeichnung gesichert.", "Each drawing is backed up first.")
                } else {
                    tr!("Es wird nichts gesichert.", "Nothing is backed up.")
                }
            )))
            .with_control(styled(&crate::cloud_sync(), TextStyle::Muted))
            .submit_label(tr!("Skripte starten", "Start scripts"))
            .cancel_label(tr!("Ohne Skripte beenden", "Finish without scripts"));
        let lines = script_lines(run.token);
        crate::ask(host, d, lines);
    }

    /// `BT_SCRIPT_PREPARE <token>`: back the drawings up and write the
    /// script of the script tab.
    pub(crate) fn script_prepare(&self, host: &mut dyn HostApi, rest: &str) {
        let mut guard = self.run.lock().unwrap();
        let Some(run) = guard.as_mut().filter(|r| Some(r.token) == token_of(rest)) else {
            host.push_error(&tr!(
                "batchTool: dieser Lauf ist nicht mehr da.",
                "batchTool: this run is gone."
            ));
            return;
        };
        let token = run.token;
        let path = run_folder(token).join("scripts.scr");
        let mut files = run.files().to_vec();
        // Not the drawing open here: OPEN would switch to it, CLOSE close it.
        if let Some(open) = host.document_path(host.tab_id()) {
            let before = files.len();
            files.retain(|f| f != &open);
            if files.len() < before {
                host.push_output(&tr!(
                    "Übersprungen (in Open CAD Studio geöffnet): {}",
                    "Skipped (open in Open CAD Studio): {}",
                    open.display()
                ));
            }
        }
        if run.job.files.backup {
            let mut backups = 0;
            for (i, f) in files.iter().enumerate() {
                match run.job.files.back_up(f, run.now) {
                    Ok(_) => backups += 1,
                    Err(e) => host.push_error(&tr!("Keine Sicherung: {e}", "No backup: {e}")),
                }
                run.progress.report(
                    host,
                    i + 1,
                    files.len(),
                    &tr!("Sichern {}/{}", "Backing up {}/{}", i + 1, files.len()),
                );
            }
            host.push_info(&tr!(
                "{backups} Zeichnungen gesichert.",
                "{backups} drawings backed up."
            ));
        }
        let script = run.job.scripts.whole_script(
            &files,
            |i| format!("{SCRIPT_DONE} {token} {}", i + 1),
            &format!("{SCRIPT_END} {token}"),
        );
        let script = match script {
            Ok(s) => s,
            Err(e) => {
                host.push_error(&e);
                format!("{SCRIPT_END} {token}\n")
            }
        };
        run.started = Instant::now();
        run.next = 0;
        run.totals.files = files.len();
        if let Err(e) = std::fs::write(&path, script) {
            host.push_error(&format!("{}: {e}", path.display()));
        }
    }

    /// `BT_SCRIPT_DONE <token> <i>`: drawing `i` went through the scripts.
    pub(crate) fn script_done(&self, host: &mut dyn HostApi, rest: &str) {
        let mut guard = self.run.lock().unwrap();
        let Some(run) = guard.as_mut().filter(|r| Some(r.token) == token_of(rest)) else {
            return;
        };
        let i: usize = rest
            .split_whitespace()
            .nth(1)
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        run.next = i;
        let n = run.totals.files;
        host.push_output(&tr!(
            "batchTool Skripte: {i}/{n}",
            "batchTool scripts: {i}/{n}"
        ));
    }

    /// `BT_SCRIPT_END <token>`: the scripts are through.
    pub(crate) fn script_end(&self, host: &mut dyn HostApi, rest: &str) {
        let guard = self.run.lock().unwrap();
        let Some(run) = guard.as_ref().filter(|r| Some(r.token) == token_of(rest)) else {
            return;
        };
        let secs = run.started.elapsed().as_secs_f64();
        let mut d = DialogDef::new(tr!(
            "batchTool – Skripte fertig",
            "batchTool – scripts done"
        ))
        .width(720.0);
        d = d.with_control(styled(
            &tr!(
                "Die Skripte sind auf {} von {} Zeichnungen gelaufen ({:.0} s).",
                "The scripts ran on {} of {} drawings ({:.0} s).",
                run.next,
                run.totals.files,
                secs
            ),
            TextStyle::Success,
        ));
        d = d.with_control(text(&tr!(
            "Ob ein Skript in einer Zeichnung etwas bewirkt hat, zeigt die Befehlszeile.",
            "Whether a script did something in a drawing shows in the command line."
        )));
        drop(guard);
        notice(host, d);
    }

    /// `BT_RUN [settings.json]`: text, attributes and layers with saved (or
    /// given) settings, without window, in one command – for scripts. The
    /// script tab is not run here.
    pub(crate) fn run_now(&self, host: &mut dyn HostApi, rest: &str) {
        let arg = rest.trim().trim_matches('"');
        let job = if arg.is_empty() {
            crate::settings::load()
        } else {
            match Job::read(Path::new(arg)) {
                Ok(j) => j,
                Err(e) => {
                    host.push_error(&e);
                    return;
                }
            }
        };
        let job = Job {
            scripts: Default::default(),
            ..job
        };
        let plan = match job.plan() {
            Ok(p) => p,
            Err(problems) => {
                for p in problems {
                    host.push_error(&p);
                }
                return;
            }
        };
        let now = chrono::Local::now().naive_local();
        let open: Vec<PathBuf> = host.document_path(host.tab_id()).into_iter().collect();
        let mut totals = Totals::default();
        let mut progress = Progress::default();
        let mut log = Vec::new();
        let started = Instant::now();
        let n = plan.files.len();
        for (i, f) in plan.files.iter().enumerate() {
            if progress.cancel_wanted(host) {
                totals.cancelled_after = Some(i);
                break;
            }
            let r = process_file(&plan, f, &open, now);
            let line = r.line();
            if matches!(r.outcome, Outcome::Failed(_)) {
                host.push_error(&line);
            } else {
                host.push_output(&line);
            }
            log.push(line);
            totals.add(&r);
            progress.report(host, i + 1, n, &format!("batchTool {}/{n}", i + 1));
        }
        totals.time = started.elapsed();
        for l in totals.lines(n) {
            host.push_info(&l);
            log.push(l);
        }
        if job.files.log_file {
            let p = log_path(&job.files.folder(), now);
            if let Err(e) = std::fs::write(&p, log.join("\n") + "\n") {
                host.push_error(&format!("{}: {e}", p.display()));
            }
        }
    }
}

fn styled(t: &str, style: TextStyle) -> DialogControl {
    DialogControl::StyledText {
        text: t.to_owned(),
        style,
        align_h: None,
    }
}

fn text(t: &str) -> DialogControl {
    DialogControl::InfoText {
        text: t.to_owned(),
        align_h: None,
    }
}
