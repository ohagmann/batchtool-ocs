//! The script tab: command scripts (`.scr`) of Open CAD Studio, run on every
//! drawing in the editor.
//!
//! Open CAD Studio has no LISP; its scripts are lines for the command line,
//! as in other CAD programs (a blank line is Enter). batchTool writes one
//! script for the whole run: per drawing it opens the drawing, runs the lines
//! of every chosen script, saves and closes it. A line of the plugin after
//! each drawing reports progress, one at the end reports the result.

use std::path::{Path, PathBuf};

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
}

impl Default for ScriptOptions {
    fn default() -> Self {
        ScriptOptions {
            enabled: false,
            scripts: Vec::new(),
            save: true,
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

    /// The lines of the chosen scripts, in order.
    pub fn lines(&self) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for s in self.active() {
            let text = std::fs::read_to_string(&s.path).map_err(|e| format!("{}: {e}", s.path))?;
            out.extend(script_lines(&text));
        }
        Ok(out)
    }

    /// The script for the whole run. `progress(i)` and `finish` are the
    /// plugin's own command lines after drawing `i` and at the end.
    pub fn whole_script(
        &self,
        files: &[PathBuf],
        progress: impl Fn(usize) -> String,
        finish: &str,
    ) -> Result<String, String> {
        let lines = self.lines()?;
        let mut s = String::new();
        for (i, f) in files.iter().enumerate() {
            s += &format!("OPEN \"{}\"\n", f.display());
            for l in &lines {
                s += l;
                s += "\n";
            }
            if self.save {
                s += "QSAVE\n";
            }
            s += "CLOSE\n";
            s += &progress(i);
            s += "\n";
        }
        s += finish;
        s += "\n";
        Ok(s)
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
    fn whole_script_per_drawing() {
        let d = std::env::temp_dir().join(format!("batchtool-scr-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let a = d.join("a.scr");
        let b = d.join("b.scr");
        std::fs::write(&a, "ZOOM E\n").unwrap();
        std::fs::write(&b, "LAYER\n").unwrap();
        let o = ScriptOptions {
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
            save: true,
        };
        assert!(o.problem().is_none());
        let s = o
            .whole_script(
                &[PathBuf::from("/p/x y.dwg")],
                |i| format!("BT_P {i}"),
                "BT_END",
            )
            .unwrap();
        assert_eq!(
            s,
            "OPEN \"/p/x y.dwg\"\nZOOM E\nQSAVE\nCLOSE\nBT_P 0\nBT_END\n"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
