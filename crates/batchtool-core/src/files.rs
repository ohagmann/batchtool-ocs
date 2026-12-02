//! The files tab: which drawings, and their backups.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{pattern, tr};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileOptions {
    pub folder: String,
    pub subfolders: bool,
    /// Patterns separated by `;`, e.g. `*.dwg` or `GA-*.dwg; Plan*.dwg`.
    pub include: String,
    /// Patterns separated by `;`, against the file name.
    pub exclude: String,
    /// Copy a drawing before it is changed.
    pub backup: bool,
    /// Delete the earlier backups of that drawing first.
    pub delete_old_backups: bool,
    /// Date and time in the name of the backup.
    pub timestamp: bool,
    /// Backups in a folder of their own (with the sub-folders of the
    /// drawings), not next to the drawing.
    pub own_backup_folder: bool,
    pub backup_folder: String,
    /// Read every written drawing again to check it.
    pub validate: bool,
    /// Write the log of each run as a file into the folder.
    pub log_file: bool,
}

impl Default for FileOptions {
    fn default() -> Self {
        FileOptions {
            folder: String::new(),
            subfolders: false,
            include: "*.dwg".into(),
            exclude: "*.bak".into(),
            backup: true,
            delete_old_backups: false,
            timestamp: false,
            own_backup_folder: false,
            backup_folder: String::new(),
            validate: false,
            log_file: true,
        }
    }
}

impl FileOptions {
    pub fn folder(&self) -> PathBuf {
        PathBuf::from(self.folder.trim())
    }

    pub fn problem(&self) -> Option<String> {
        let folder = self.folder();
        if self.folder.trim().is_empty() {
            return Some(tr!(
                "Bitte einen Ordner mit Zeichnungen wählen.",
                "Please choose a folder with drawings."
            ));
        }
        if !folder.is_dir() {
            return Some(tr!(
                "Den Ordner gibt es nicht: {}",
                "The folder does not exist: {}",
                folder.display()
            ));
        }
        if self.backup && self.own_backup_folder && self.backup_folder.trim().is_empty() {
            return Some(tr!(
                "Bitte einen Ordner für die Sicherungen wählen oder \"im Ordner der Zeichnung\".",
                "Please choose a folder for the backups or \"in the folder of the drawing\"."
            ));
        }
        None
    }

    /// The drawings: DWG files of the folder (and its sub-folders) that
    /// match an include pattern and no exclude pattern, sorted by path
    /// without regard to case. Hidden files and folders are left out.
    pub fn list(&self) -> Result<Vec<PathBuf>, String> {
        if self.folder.trim().is_empty() || !self.folder().is_dir() {
            return Err(self.problem().unwrap_or_default());
        }
        let include = if self.include.trim().is_empty() {
            "*.dwg".to_owned()
        } else {
            self.include.clone()
        };
        let backup_folder = (self.backup && self.own_backup_folder)
            .then(|| PathBuf::from(self.backup_folder.trim()))
            .filter(|p| !p.as_os_str().is_empty());
        let mut out = Vec::new();
        let mut open = vec![self.folder()];
        while let Some(dir) = open.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let path = e.path();
                let Ok(kind) = e.file_type() else { continue };
                if kind.is_dir() {
                    // Never the backups themselves.
                    if self.subfolders && backup_folder.as_deref() != Some(path.as_path()) {
                        open.push(path);
                    }
                    continue;
                }
                if !kind.is_file() || !is_dwg(&path) {
                    continue;
                }
                if pattern::matches_any(&include, &name)
                    && !pattern::matches_any(&self.exclude, &name)
                {
                    out.push(path);
                }
            }
        }
        out.sort_by(|a, b| {
            let (x, y) = (
                a.to_string_lossy().to_lowercase(),
                b.to_string_lossy().to_lowercase(),
            );
            x.cmp(&y).then(a.cmp(b))
        });
        out.dedup();
        Ok(out)
    }

    /// Where the backup of `drawing` goes: `Plan.dwg.bak`, with time stamp
    /// `Plan_20261202_143022.dwg.bak`. Not `Plan.bak`: that name is the CAD
    /// program's own backup, which every later save overwrites.
    pub fn backup_path(&self, drawing: &Path, now: chrono::NaiveDateTime) -> PathBuf {
        let dir = self.backup_dir(drawing);
        let stem = stem(drawing);
        let ext = extension(drawing);
        if self.timestamp {
            dir.join(format!("{stem}_{}.{ext}.bak", now.format("%Y%m%d_%H%M%S")))
        } else {
            dir.join(format!("{stem}.{ext}.bak"))
        }
    }

    fn backup_dir(&self, drawing: &Path) -> PathBuf {
        let own = PathBuf::from(self.backup_folder.trim());
        let here = drawing.parent().map(Path::to_path_buf).unwrap_or_default();
        if !self.own_backup_folder || own.as_os_str().is_empty() {
            return here;
        }
        // Keep the sub-folders below the drawing folder.
        match here.strip_prefix(self.folder()) {
            Ok(rel) => own.join(rel),
            Err(_) => own,
        }
    }

    /// Copy `drawing` before it is written. Returns the backup.
    pub fn back_up(&self, drawing: &Path, now: chrono::NaiveDateTime) -> Result<PathBuf, String> {
        let target = self.backup_path(drawing, now);
        let dir = target.parent().map(Path::to_path_buf).unwrap_or_default();
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        if self.delete_old_backups {
            for old in earlier_backups(&dir, &stem(drawing), &extension(drawing)) {
                let _ = std::fs::remove_file(old);
            }
        }
        std::fs::copy(drawing, &target).map_err(|e| format!("{}: {e}", target.display()))?;
        Ok(target)
    }
}

fn is_dwg(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dwg"))
}

/// The file name without its last extension (`Plan.EG.dwg` → `Plan.EG`).
fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "dwg".into())
}

/// Backups of the drawing `stem`.`ext` in `dir`: `<stem>.<ext>.bak` and
/// `<stem>_YYYYMMDD_HHMMSS.<ext>.bak` – those of other drawings stay.
fn earlier_backups(dir: &Path, stem: &str, ext: &str) -> Vec<PathBuf> {
    let stem_l = stem.to_lowercase();
    let suffix = format!(".{}.bak", ext.to_lowercase());
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let Some(base) = name.strip_suffix(&suffix) else {
                return false;
            };
            if base == stem_l {
                return true;
            }
            let Some(ts) = base.strip_prefix(&stem_l).and_then(|r| r.strip_prefix('_')) else {
                return false;
            };
            ts.len() == 15
                && ts.as_bytes()[8] == b'_'
                && ts
                    .bytes()
                    .enumerate()
                    .all(|(i, b)| i == 8 || b.is_ascii_digit())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("batchtool-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    #[test]
    fn list_filters_sorts_and_recurses() {
        let d = tmp("list");
        for n in [
            "b.dwg",
            "A.DWG",
            "c.dxf",
            "Plan.EG.dwg",
            "x.bak",
            ".hidden.dwg",
            "sub/z.dwg",
            "sub/skip_me.dwg",
        ] {
            touch(&d.join(n));
        }
        let mut o = FileOptions {
            folder: d.display().to_string(),
            include: "*.dwg; *.dxf".into(),
            exclude: "SKIP*".into(),
            ..FileOptions::default()
        };
        let names = |o: &FileOptions| -> Vec<String> {
            o.list()
                .unwrap()
                .iter()
                .map(|p| p.strip_prefix(&d).unwrap().display().to_string())
                .collect()
        };
        assert_eq!(names(&o), ["A.DWG", "b.dwg", "Plan.EG.dwg"]);
        o.subfolders = true;
        assert_eq!(names(&o), ["A.DWG", "b.dwg", "Plan.EG.dwg", "sub/z.dwg"]);
        o.include = "p*".into();
        assert_eq!(names(&o), ["Plan.EG.dwg"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn backups_keep_full_names_and_only_delete_their_own() {
        let d = tmp("bak");
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 2)
            .unwrap()
            .and_hms_opt(14, 30, 22)
            .unwrap();
        let dwg = d.join("Plan.EG.dwg");
        touch(&dwg);
        touch(&d.join("Plan.OG.dwg"));
        let mut o = FileOptions {
            folder: d.display().to_string(),
            ..FileOptions::default()
        };
        assert_eq!(o.back_up(&dwg, now).unwrap(), d.join("Plan.EG.dwg.bak"));
        // A second run overwrites.
        assert_eq!(o.back_up(&dwg, now).unwrap(), d.join("Plan.EG.dwg.bak"));
        o.timestamp = true;
        assert_eq!(
            o.back_up(&dwg, now).unwrap(),
            d.join("Plan.EG_20261202_143022.dwg.bak")
        );
        touch(&d.join("Plan.OG.dwg.bak"));
        touch(&d.join("Plan.EG2.dwg.bak"));
        touch(&d.join("Plan.EG.bak"));
        o.delete_old_backups = true;
        let later = now + chrono::Duration::seconds(1);
        o.back_up(&dwg, later).unwrap();
        let mut left: Vec<String> = std::fs::read_dir(&d)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".bak"))
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "Plan.EG.bak",
                "Plan.EG2.dwg.bak",
                "Plan.EG_20261202_143023.dwg.bak",
                "Plan.OG.dwg.bak"
            ]
        );
        // Own folder keeps the sub-folders.
        let sub = d.join("sub/Plan.dwg");
        touch(&sub);
        let o = FileOptions {
            folder: d.display().to_string(),
            own_backup_folder: true,
            backup_folder: d.join("backups").display().to_string(),
            ..FileOptions::default()
        };
        assert_eq!(
            o.back_up(&sub, now).unwrap(),
            d.join("backups/sub/Plan.dwg.bak")
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
