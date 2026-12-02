//! The script tab: command scripts (`.scr`) of Open CAD Studio, run on every
//! drawing.
//!
//! Open CAD Studio has no LISP; its scripts are lines for the command line,
//! as in other CAD programs (a blank line is Enter). A plugin may not open,
//! save or close drawings in the editor, so batchTool runs the scripts in a
//! second Open CAD Studio without window (`--each`), one drawing at a time:
//! it opens the drawing, runs the lines of every chosen script, saves (QSAVE)
//! and closes it. Nothing flickers on the screen, every drawing gets its own
//! result, and a run can be cancelled between two drawings.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::tr;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScriptEntry {
    pub path: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScriptOptions {
    pub enabled: bool,
    pub scripts: Vec<ScriptEntry>,
    /// Save each drawing after the scripts (QSAVE).
    pub save: bool,
    /// Seconds one drawing may take before its run is stopped.
    pub time_limit: u64,
}

impl Default for ScriptOptions {
    fn default() -> Self {
        ScriptOptions {
            enabled: false,
            scripts: Vec::new(),
            save: true,
            time_limit: 300,
        }
    }
}

impl ScriptOptions {
    pub fn active(&self) -> Vec<&ScriptEntry> {
        self.scripts.iter().filter(|s| s.enabled).collect()
    }

    pub fn problem(&self) -> Option<String> {
        let active = self.active();
        if active.is_empty() {
            return Some(tr!(
                "Skripte: kein Skript eingeschaltet.",
                "Scripts: no script switched on."
            ));
        }
        active
            .iter()
            .find(|s| !Path::new(&s.path).is_file())
            .map(|s| {
                tr!(
                    "Skripte: die Datei gibt es nicht: {}",
                    "Scripts: the file does not exist: {}",
                    s.path
                )
            })
    }

    /// What runs on each drawing: the lines of the chosen scripts in order,
    /// then QSAVE.
    pub fn per_drawing(&self) -> Result<String, String> {
        let mut out = String::new();
        for s in self.active() {
            let text = std::fs::read_to_string(&s.path).map_err(|e| format!("{}: {e}", s.path))?;
            for l in script_lines(&text) {
                out += &l;
                out += "\n";
            }
        }
        if self.save {
            out += "QSAVE\n";
        }
        Ok(out)
    }
}

/// The lines of a script file: line ends of any kind, a final line end
/// dropped (a blank line before it stays: it is an Enter).
pub fn script_lines(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    if text.is_empty() {
        return Vec::new();
    }
    text.split('\n')
        .map(|l| l.trim_end_matches('\r').to_owned())
        .collect()
}

/// How a script run on one drawing ended.
#[derive(Clone, Debug, PartialEq)]
pub enum ScriptRun {
    Ok,
    /// The lines Open CAD Studio marked as errors (or the exit code).
    Failed(Vec<String>),
    TimedOut,
    Cancelled,
}

/// Run `script` on `drawing` in an Open CAD Studio without window (`exe
/// --each script drawing`), in the folder of the drawing. `tick` is called
/// about every 100 ms while it runs; it returns `true` to cancel.
pub fn run_on_drawing(
    exe: &Path,
    script: &Path,
    drawing: &Path,
    limit: Duration,
    mut tick: impl FnMut() -> bool,
) -> Result<ScriptRun, String> {
    let mut cmd = Command::new(exe);
    cmd.arg("--each").arg(script).arg(drawing);
    if let Some(dir) = drawing.parent().filter(|d| !d.as_os_str().is_empty()) {
        cmd.current_dir(dir);
    }
    // No console window flashing up for each drawing.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{}: {e}", exe.display()))?;
    let readers: Vec<_> = [
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    .map(|mut r| {
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = r.read_to_string(&mut s);
            s
        })
    })
    .collect();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(status);
        }
        if tick() {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(ScriptRun::Cancelled);
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    // Stopped: the readers end with the pipes, without waiting for them.
    let Some(status) = status else {
        return Ok(ScriptRun::TimedOut);
    };
    let output: String = readers.into_iter().filter_map(|r| r.join().ok()).collect();
    let errors: Vec<String> = output
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('✕'))
        .map(|l| l.trim_start_matches('✕').trim().to_owned())
        .collect();
    if status.success() && errors.is_empty() {
        Ok(ScriptRun::Ok)
    } else if errors.is_empty() {
        Ok(ScriptRun::Failed(vec![format!("exit {status}")]))
    } else {
        Ok(ScriptRun::Failed(errors))
    }
}

/// The Open CAD Studio to run scripts with: `BATCHTOOL_OCS`, otherwise the
/// program the plugin runs in (Open CAD Studio starts its plugins as itself).
pub fn ocs_program() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("BATCHTOOL_OCS").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    std::env::current_exe().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_keep_blank_lines_but_not_the_last_line_end() {
        assert_eq!(script_lines("A\r\n\r\nB\n"), ["A", "", "B"]);
        assert_eq!(script_lines("A\n\n"), ["A", ""]);
        assert!(script_lines("").is_empty());
    }

    #[test]
    fn per_drawing_script() {
        let d = std::env::temp_dir().join(format!("batchtool-scr-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let a = d.join("a.scr");
        let b = d.join("b.scr");
        std::fs::write(&a, "ZOOM E\n\n").unwrap();
        std::fs::write(&b, "LAYER\n").unwrap();
        let mut o = ScriptOptions {
            enabled: true,
            scripts: vec![
                ScriptEntry {
                    path: a.display().to_string(),
                    enabled: true,
                },
                ScriptEntry {
                    path: b.display().to_string(),
                    enabled: false,
                },
            ],
            ..ScriptOptions::default()
        };
        assert!(o.problem().is_none());
        assert_eq!(o.per_drawing().unwrap(), "ZOOM E\n\nQSAVE\n");
        o.save = false;
        o.scripts[1].enabled = true;
        assert_eq!(o.per_drawing().unwrap(), "ZOOM E\n\nLAYER\n");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// With a stand-in program: exit code, error lines, time limit, cancel.
    #[cfg(unix)]
    #[test]
    fn running_a_program_per_drawing() {
        let d = std::env::temp_dir().join(format!("batchtool-run-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let fake = |name: &str, body: &str| {
            let p = d.join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p
        };
        let s = d.join("s.scr");
        let x = d.join("x.dwg");
        let run = |exe: &Path, limit: u64, cancel: bool| {
            run_on_drawing(exe, &s, &x, Duration::from_millis(limit), || cancel).unwrap()
        };
        assert_eq!(run(&fake("ok", "echo fine"), 5000, false), ScriptRun::Ok);
        assert_eq!(
            run(
                &fake("bad", "echo '✕ UNGÜLTIG: Unbekannter Befehl: X'; exit 1"),
                5000,
                false
            ),
            ScriptRun::Failed(vec!["UNGÜLTIG: Unbekannter Befehl: X".into()])
        );
        assert!(matches!(
            run(&fake("code", "exit 3"), 5000, false),
            ScriptRun::Failed(_)
        ));
        assert_eq!(
            run(&fake("slow", "sleep 5"), 300, false),
            ScriptRun::TimedOut
        );
        assert_eq!(
            run(&fake("slow2", "sleep 5"), 5000, true),
            ScriptRun::Cancelled
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
