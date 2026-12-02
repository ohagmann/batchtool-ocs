//! Where batchTool keeps its settings, and the folder for its run scripts.

use std::path::PathBuf;

use batchtool_core::job::Job;

/// `settings.json` in the configuration folder of the user:
/// Linux `~/.config/batchtool/`, Windows `%APPDATA%\batchtool\`, macOS
/// `~/Library/Application Support/batchtool/`. `BATCHTOOL_SETTINGS` names
/// another file.
pub fn path() -> PathBuf {
    if let Some(p) = std::env::var_os("BATCHTOOL_SETTINGS").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    config_dir().join("batchtool").join("settings.json")
}

fn config_dir() -> PathBuf {
    if cfg!(windows) {
        if let Some(a) = std::env::var_os("APPDATA") {
            return PathBuf::from(a);
        }
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    if cfg!(target_os = "macos") {
        return home.join("Library/Application Support");
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
}

/// The saved settings; defaults when there are none (or they cannot be read).
pub fn load() -> Job {
    Job::read(&path()).unwrap_or_default()
}

pub fn save(job: &Job) -> Result<(), String> {
    job.write(&path())
}

/// A folder of its own for the scripts of one run.
pub fn run_folder(token: u64) -> PathBuf {
    std::env::temp_dir()
        .join("batchtool")
        .join(token.to_string())
}
