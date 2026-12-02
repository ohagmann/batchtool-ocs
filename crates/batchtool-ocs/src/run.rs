//! A run, in steps Open CAD Studio calls one after the other.
//!
//! Open CAD Studio ends a plugin command that stays silent for 30 s and any
//! that runs longer than a few minutes. "Start" in the window therefore sends
//! a list of command lines: `BT_PREPARE`, one `BT_STEP` per ten drawings and
//! `BT_END`. Each line is a short command of its own; "Cancel" in the status
//! bar stops the run before the next drawing, the remaining lines then do
//! nothing. The script tab runs afterwards the same way (`BT_SCRIPT_…`) once
//! the user agrees: each drawing in an Open CAD Studio without window.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use batchtool_core::job::{log_path, process_file, Job, Outcome, Plan, Totals};
use batchtool_core::scripts::{ocs_program, run_on_drawing, ScriptRun};
use batchtool_core::tr;
use ocs_plugin_api::dialog::{DialogControl, DialogDef, TextStyle};
use ocs_plugin_api::host::{HostApi, HostNotification, PluginNotification};

use crate::settings::run_folder;
use crate::{notice, BatchTool, END, PREPARE, SCRIPT_END, SCRIPT_PREPARE, SCRIPT_STEP, STEP};

/// Drawings per step.
pub const STEP_FILES: usize = 10;

pub fn new_token() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The command lines of a run over `files` drawings. One step more than
/// needed, in case a drawing came into the folder meanwhile.
pub fn start_lines(token: u64, files: usize, edits: bool) -> String {
    let mut l = vec![format!("{PREPARE} {token}")];
    if edits {
        for _ in 0..files.div_ceil(STEP_FILES) + 1 {
            l.push(format!("{STEP} {token}"));
        }
    }
    l.push(format!("{END} {token}"));
    l.join("\n")
}

fn script_lines(token: u64, files: usize) -> String {
    let mut l = vec![format!("{SCRIPT_PREPARE} {token}")];
    for _ in 0..files.div_ceil(STEP_FILES) {
        l.push(format!("{SCRIPT_STEP} {token}"));
    }
    l.push(format!("{SCRIPT_END} {token}"));
    l.join("\n")
}

/// The script tab of a run.
#[derive(Default)]
struct ScriptStage {
    files: Vec<PathBuf>,
    script: PathBuf,
    program: PathBuf,
    next: usize,
    ok: usize,
    failed: usize,
    skipped: usize,
    backups: usize,
    /// Drawings backed up before text/attributes/layers of this run already.
    backed_up_before: usize,
    failures: Vec<String>,
    started: Option<Instant>,
    cancelled_after: Option<usize>,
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
    scripts: ScriptStage,
    /// Drawings backed up in this run.
    backed_up: std::collections::HashSet<PathBuf>,
}

impl Run {
    fn files(&self) -> &[PathBuf] {
        self.plan.as_ref().map_or(&[], |p| &p.files)
    }

    fn write_log(&self) -> Option<(String, TextStyle)> {
        if !self.job.files.log_file {
            return None;
        }
        let p = log_path(&self.job.files.folder(), self.now);
        Some(match std::fs::write(&p, self.log.join("\n") + "\n") {
            Ok(()) => (
                tr!("Protokoll: {}", "Log: {}", p.display()),
                TextStyle::Muted,
            ),
            Err(e) => (format!("{}: {e}", p.display()), TextStyle::Danger),
        })
    }
}

/// Progress for the status bar and the wish to cancel.
#[derive(Default)]
struct Progress {
    percent: Option<u8>,
    line_at: Option<Instant>,
    cancelled: bool,
    /// "Cancelling after this drawing" is shown.
    cancel_told: bool,
}

impl Progress {
    const LINE_EVERY: Duration = Duration::from_millis(150);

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

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The drawing below the folder of the run, with its sub-folder.
fn shown(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .ok()
        .filter(|r| !r.as_os_str().is_empty())
        .map_or_else(|| file_name(p), |r| r.display().to_string())
}

fn gone(host: &mut dyn HostApi) {
    host.push_error(&tr!(
        "batchTool: dieser Lauf ist nicht mehr da (Open CAD Studio neu gestartet?).",
        "batchTool: this run is gone (Open CAD Studio restarted?)."
    ));
}

impl BatchTool {
    /// `BT_PREPARE <token>`: plan the run with the saved settings.
    pub(crate) fn prepare(&self, host: &mut dyn HostApi, rest: &str) {
        let Some(token) = token_of(rest) else {
            host.push_error("BT_PREPARE <token>");
            return;
        };
        let job = self.shared.lock().unwrap().job.clone();
        let now = chrono::Local::now().naive_local();
        let (plan, problems) = match job.plan() {
            Ok(p) => (Some(p), Vec::new()),
            Err(p) => (None, p),
        };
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
            let count = batchtool_core::i18n::count(
                plan.files.len(),
                ("Zeichnung", "Zeichnungen"),
                ("drawing", "drawings"),
            );
            log.push(count.clone());
            host.push_info(&format!(
                "batchTool: {count} – {}",
                job.active_tabs().join(" → ")
            ));
        }
        for p in &problems {
            host.push_error(p);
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
            scripts: ScriptStage::default(),
            backed_up: Default::default(),
        });
    }

    /// `BT_STEP <token>`: the next drawings.
    pub(crate) fn step(&self, host: &mut dyn HostApi, rest: &str) {
        let mut guard = self.run.lock().unwrap();
        let Some(run) = guard.as_mut().filter(|r| Some(r.token) == token_of(rest)) else {
            return gone(host);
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
            let line = report.line_in(&run.job.files.folder());
            if let Outcome::Failed(_) = report.outcome {
                host.push_error(&line);
                run.failures.push(line.clone());
            } else {
                host.push_output(&line);
            }
            run.log.push(line);
            if report.backup.is_some() {
                run.backed_up.insert(path.clone());
            }
            run.totals.add(&report);
            run.next += 1;
            run.progress.report(
                host,
                run.next,
                n,
                &format!("batchTool {}/{n}: {}", run.next, file_name(&path)),
            );
        }
    }

    /// `BT_END <token>`: the summary, the log file, and the question for
    /// the scripts.
    pub(crate) fn end(&self, host: &mut dyn HostApi, rest: &str) {
        let mut guard = self.run.lock().unwrap();
        let Some(run) = guard.as_mut().filter(|r| Some(r.token) == token_of(rest)) else {
            return gone(host);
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
            return notice(host, d);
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
            log_note = run.write_log();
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
        } else if scripts && !edits {
            tr!("batchTool – Skripte", "batchTool – scripts")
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
            return notice(host, d);
        }
        let count =
            batchtool_core::i18n::count(n, ("Zeichnung", "Zeichnungen"), ("drawing", "drawings"));
        d = d
            .with_control(styled(
                &tr!("Jetzt die Skripte auf {count} ausführen?", "Run the scripts on {count} now?"),
                TextStyle::Heading,
            ))
            .with_control(text(&tr!(
                "Je Zeichnung startet ein Open CAD Studio ohne Fenster, führt die Skripte aus{} und schließt die Zeichnung. Abbrechen geht zwischen zwei Zeichnungen (Statusleiste). {}",
                "For each drawing an Open CAD Studio without window starts, runs the scripts{} and closes the drawing. Cancelling works between two drawings (status bar). {}",
                if run.job.scripts.save {
                    tr!(", speichert", ", saves")
                } else {
                    tr!(" (ohne zu speichern)", " (without saving)")
                },
                if run.job.files.backup {
                    tr!(
                        "Was dieser Lauf noch nicht gesichert hat, wird vorher gesichert.",
                        "What this run has not backed up yet is backed up first."
                    )
                } else {
                    tr!("Es wird nichts gesichert.", "Nothing is backed up.")
                }
            )))
            .with_control(styled(&crate::cloud_sync(), TextStyle::Muted))
            .submit_label(tr!("Skripte starten", "Start scripts"))
            .cancel_label(tr!("Ohne Skripte beenden", "Finish without scripts"));
        let lines = script_lines(run.token, n);
        crate::ask(host, d, lines);
    }

    /// `BT_SCRIPT_PREPARE <token>`: the drawings and the script for each.
    pub(crate) fn script_prepare(&self, host: &mut dyn HostApi, rest: &str) {
        let mut guard = self.run.lock().unwrap();
        let Some(run) = guard.as_mut().filter(|r| Some(r.token) == token_of(rest)) else {
            return gone(host);
        };
        let folder = run_folder(run.token);
        let script = folder.join("per-drawing.scr");
        let mut stage = ScriptStage {
            files: run.files().to_vec(),
            script: script.clone(),
            started: Some(Instant::now()),
            ..ScriptStage::default()
        };
        let program = ocs_program();
        let written = run.job.scripts.per_drawing().and_then(|s| {
            std::fs::create_dir_all(&folder)
                .and_then(|()| std::fs::write(&script, s))
                .map_err(|e| format!("{}: {e}", script.display()))
        });
        match (written, program) {
            (Ok(()), Some(p)) => {
                stage.program = p;
                host.push_info(&tr!(
                    "batchTool: Skripte auf {} Zeichnungen …",
                    "batchTool: scripts on {} drawings …",
                    stage.files.len()
                ));
                run.log.push(String::new());
                run.log.push(tr!("Skripte:", "Scripts:"));
            }
            (Err(e), _) => {
                host.push_error(&e);
                stage.files.clear();
            }
            (_, None) => {
                host.push_error(&tr!(
                    "Open CAD Studio für die Skripte nicht gefunden (BATCHTOOL_OCS setzen).",
                    "Open CAD Studio for the scripts not found (set BATCHTOOL_OCS)."
                ));
                stage.files.clear();
            }
        }
        run.progress = Progress::default();
        run.scripts = stage;
    }

    /// `BT_SCRIPT_STEP <token>`: the scripts on the next drawings.
    pub(crate) fn script_step(&self, host: &mut dyn HostApi, rest: &str) {
        let mut guard = self.run.lock().unwrap();
        let Some(run) = guard.as_mut().filter(|r| Some(r.token) == token_of(rest)) else {
            return gone(host);
        };
        let n = run.scripts.files.len();
        if run.progress.cancelled || run.scripts.next >= n {
            return;
        }
        let open = host.document_path(host.tab_id());
        let limit = Duration::from_secs(run.job.scripts.time_limit.max(10));
        let end = (run.scripts.next + STEP_FILES).min(n);
        while run.scripts.next < end {
            if run.progress.cancel_wanted(host) {
                run.scripts.cancelled_after = Some(run.scripts.next);
                break;
            }
            let path = run.scripts.files[run.scripts.next].clone();
            let name = shown(&run.job.files.folder(), &path);
            let skip = if open.as_deref() == Some(path.as_path()) {
                Some(tr!(
                    "in Open CAD Studio geöffnet – bitte schließen",
                    "open in Open CAD Studio – please close it"
                ))
            } else if path.with_extension("dwl").exists() {
                Some(tr!(
                    "in einem CAD-Programm geöffnet (Sperrdatei .dwl daneben)",
                    "open in a CAD program (lock file .dwl next to it)"
                ))
            } else {
                None
            };
            let line = if let Some(why) = skip {
                run.scripts.skipped += 1;
                tr!(
                    "[--] {name} - übersprungen: {why}",
                    "[--] {name} - skipped: {why}"
                )
            } else {
                let mut backup_failed = None;
                // Backed up in this run already: that backup is the state before it.
                if run.job.files.backup && run.backed_up.contains(&path) {
                    run.scripts.backed_up_before += 1;
                } else if run.job.files.backup {
                    match run.job.files.back_up(&path, run.now) {
                        Ok(_) => run.scripts.backups += 1,
                        Err(e) => backup_failed = Some(e),
                    }
                }
                if let Some(e) = backup_failed {
                    run.scripts.failed += 1;
                    tr!(
                        "[FEHLER] {name} - keine Sicherung möglich, Skripte nicht ausgeführt: {e}",
                        "[ERROR] {name} - no backup possible, scripts not run: {e}"
                    )
                } else {
                    let mut last_alive = Instant::now();
                    let progress = &mut run.progress;
                    // Cancelling waits for this drawing: stopping Open CAD
                    // Studio in the middle of QSAVE could leave half a file.
                    let outcome = run_on_drawing(
                        &run.scripts.program,
                        &run.scripts.script,
                        &path,
                        limit,
                        || {
                            // Keep the command alive for Open CAD Studio.
                            if last_alive.elapsed() > Duration::from_secs(2) {
                                last_alive = Instant::now();
                                let _ = host.tab_id();
                            }
                            if progress.cancel_wanted(host) && !progress.cancel_told {
                                progress.cancel_told = true;
                                host.notify_plugin(
                                    None,
                                    PluginNotification::Output {
                                        text: tr!(
                                            "batchTool: wird nach dieser Zeichnung abgebrochen …",
                                            "batchTool: cancelling after this drawing …"
                                        ),
                                    },
                                );
                            }
                            false
                        },
                    );
                    match outcome {
                        Ok(ScriptRun::Ok) => {
                            run.scripts.ok += 1;
                            tr!(
                                "[OK] {name} - Skripte gelaufen",
                                "[OK] {name} - scripts done"
                            )
                        }
                        Ok(ScriptRun::Failed(errors)) => {
                            run.scripts.failed += 1;
                            tr!(
                                "[FEHLER] {name} - {}",
                                "[ERROR] {name} - {}",
                                errors.join(" / ")
                            )
                        }
                        Ok(ScriptRun::TimedOut) => {
                            run.scripts.failed += 1;
                            tr!(
                                "[FEHLER] {name} - nach {} s abgebrochen (Zeitgrenze)",
                                "[ERROR] {name} - stopped after {} s (time limit)",
                                limit.as_secs()
                            )
                        }
                        Ok(ScriptRun::Cancelled) => {
                            run.scripts.cancelled_after = Some(run.scripts.next);
                            tr!(
                                "[--] {name} - abgebrochen, Zeichnung nicht gespeichert",
                                "[--] {name} - cancelled, drawing not saved"
                            )
                        }
                        Err(e) => {
                            run.scripts.failed += 1;
                            tr!("[FEHLER] {name} - {e}", "[ERROR] {name} - {e}")
                        }
                    }
                }
            };
            if line.starts_with("[FEHLER]") || line.starts_with("[ERROR]") {
                host.push_error(&line);
                run.scripts.failures.push(line.clone());
            } else {
                host.push_output(&line);
            }
            run.log.push(line);
            if run.scripts.cancelled_after.is_some() {
                break;
            }
            run.scripts.next += 1;
            if run.progress.cancelled {
                run.scripts.cancelled_after = Some(run.scripts.next);
                break;
            }
            let i = run.scripts.next;
            run.progress.report(
                host,
                i,
                n,
                &tr!(
                    "batchTool Skripte {i}/{n}: {name}",
                    "batchTool scripts {i}/{n}: {name}"
                ),
            );
        }
    }

    /// `BT_SCRIPT_END <token>`: the summary of the scripts.
    pub(crate) fn script_end(&self, host: &mut dyn HostApi, rest: &str) {
        let mut guard = self.run.lock().unwrap();
        let Some(run) = guard.as_mut().filter(|r| Some(r.token) == token_of(rest)) else {
            return gone(host);
        };
        let s = &run.scripts;
        let n = s.files.len();
        let secs = s.started.map_or(0.0, |t| t.elapsed().as_secs_f64());
        let mut lines = Vec::new();
        if let Some(k) = s.cancelled_after {
            lines.push(tr!(
                "Abgebrochen nach {k} von {n} Zeichnungen.",
                "Cancelled after {k} of {n} drawings."
            ));
        }
        lines.push(tr!("Skripte gelaufen: {}", "Scripts done: {}", s.ok));
        lines.push(tr!("Fehler: {}", "Errors: {}", s.failed));
        lines.push(tr!("Übersprungen: {}", "Skipped: {}", s.skipped));
        lines.push(if s.backed_up_before > 0 {
            tr!(
                "Sicherungen: {} (dazu {} schon vor Text/Attributen/Layern gesichert)",
                "Backups: {} (plus {} backed up before text/attributes/layers)",
                s.backups,
                s.backed_up_before
            )
        } else {
            tr!("Sicherungen: {}", "Backups: {}", s.backups)
        });
        lines.push(tr!("Dauer: {secs:.1} s", "Time: {secs:.1} s"));
        for l in &lines {
            host.push_info(l);
        }
        run.log.extend(lines.iter().cloned());
        let log_note = run.write_log();
        let s = &run.scripts;
        let title = if s.cancelled_after.is_some() {
            tr!(
                "batchTool – Skripte abgebrochen",
                "batchTool – scripts cancelled"
            )
        } else if s.failed > 0 {
            tr!(
                "batchTool – Skripte mit Fehlern",
                "batchTool – scripts with errors"
            )
        } else {
            tr!("batchTool – Skripte fertig", "batchTool – scripts done")
        };
        let mut d = DialogDef::new(title).width(760.0);
        let style = if s.failed > 0 {
            TextStyle::Danger
        } else if s.cancelled_after.is_some() {
            TextStyle::Warning
        } else {
            TextStyle::Success
        };
        d = d.with_control(styled(
            &tr!(
                "Die Skripte sind auf {} von {n} Zeichnungen gelaufen.",
                "The scripts ran on {} of {n} drawings.",
                s.ok
            ),
            style,
        ));
        for l in &lines {
            d = d.with_control(text(l));
        }
        for f in s.failures.iter().take(10) {
            d = d.with_control(styled(f, TextStyle::Danger));
        }
        if let Some((l, st)) = &log_note {
            d = d.with_control(styled(l, *st));
        }
        notice(host, d);
    }

    /// `BT_RUN [settings.json]`: text, attributes and layers with saved (or
    /// given) settings, without window, in one command – for scripts. The
    /// script tab is not run here. Large runs may hit the time limit Open
    /// CAD Studio sets for one command; the window splits them into steps.
    pub(crate) fn run_now(&self, host: &mut dyn HostApi, rest: &str) {
        let arg = rest.trim().trim_matches('"');
        let job = if arg.is_empty() {
            crate::settings::load()
        } else {
            match Job::read(Path::new(arg)) {
                Ok(j) => j,
                Err(e) => return host.push_error(&e),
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
            let line = r.line_in(&job.files.folder());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_a_run() {
        assert_eq!(
            start_lines(7, 25, true),
            "BT_PREPARE 7\nBT_STEP 7\nBT_STEP 7\nBT_STEP 7\nBT_STEP 7\nBT_END 7"
        );
        assert_eq!(start_lines(7, 25, false), "BT_PREPARE 7\nBT_END 7");
        assert_eq!(
            script_lines(7, 10),
            "BT_SCRIPT_PREPARE 7\nBT_SCRIPT_STEP 7\nBT_SCRIPT_END 7"
        );
    }
}
