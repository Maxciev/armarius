//! The data folders of the builds named Librarian (identifier `io.github.maxciev.librarian`),
//! moved to Armarius's own (`app.armarius`) at the first start, before any window opens: the
//! settings, index, thumbnails and reading notes in the roaming folder, the interface's own
//! storage (language, theme, columns) in the local one. Nothing is moved when Armarius's folder
//! already exists, and the old folder is never removed before its copy is complete.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The identifier of the builds named Librarian.
pub const OLD_IDENTIFIER: &str = "io.github.maxciev.librarian";
/// Armarius's identifier: the same as `identifier` in `tauri.conf.json` (a test checks it).
pub const IDENTIFIER: &str = "app.armarius";

/// The system folders Tauri puts the data folders in (`app_data_dir`, `app_local_data_dir`).
pub(crate) fn system_folders() -> Vec<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut out: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    out.extend(["APPDATA", "LOCALAPPDATA"].iter().filter_map(|v| var(v)));
    #[cfg(target_os = "macos")]
    out.extend(var("HOME").map(|h| h.join("Library/Application Support")));
    #[cfg(all(unix, not(target_os = "macos")))]
    out.extend(var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share"))));
    out.dedup();
    out
}

/// Moves the old data folders to the new ones. Skipped when a data folder is given by
/// `ARMARIUS_DATA_DIR` (tests, portable use). Failures are only reported: Armarius still starts.
pub fn move_old_data() {
    if std::env::var_os("ARMARIUS_DATA_DIR").is_some_and(|d| !d.is_empty()) {
        return;
    }
    for base in system_folders() {
        if let Err(e) = move_folder(&base.join(OLD_IDENTIFIER), &base.join(IDENTIFIER)) {
            crate::faults::note("start", &format!("could not move {} to {}: {e}", base.join(OLD_IDENTIFIER).display(), IDENTIFIER));
        }
    }
}

/// Moves `old` to `new` when only `old` exists; true when something was moved. A folder that
/// cannot be renamed in one go (another program holding one of its files) is copied instead,
/// into a temporary folder renamed once complete, and the old folder is left where it is.
pub fn move_folder(old: &Path, new: &Path) -> io::Result<bool> {
    if !old.is_dir() || new.exists() {
        return Ok(false);
    }
    if let Some(parent) = new.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::rename(old, new).is_ok() {
        return Ok(true);
    }
    let partial = new.with_extension("moving");
    let _ = fs::remove_dir_all(&partial);
    copy_tree(old, &partial)?;
    fs::rename(&partial, new)?;
    Ok(true)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifier_is_the_one_tauri_uses() {
        let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["identifier"].as_str(), Some(IDENTIFIER));
    }

    #[test]
    fn moves_the_old_folder_once() {
        let base = std::env::temp_dir().join(format!("armarius-migrate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (old, new) = (base.join(OLD_IDENTIFIER), base.join(IDENTIFIER));
        fs::create_dir_all(old.join("thumbs")).unwrap();
        fs::write(old.join("config.json"), "{}").unwrap();
        fs::write(old.join("thumbs/1.jpg"), b"jpg").unwrap();

        assert!(move_folder(&old, &new).unwrap());
        assert!(!old.exists());
        assert_eq!(fs::read(new.join("thumbs/1.jpg")).unwrap(), b"jpg");
        assert!(new.join("config.json").is_file());

        // Armarius's folder already there: the old one, if any, is left alone
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("config.json"), "old").unwrap();
        assert!(!move_folder(&old, &new).unwrap());
        assert_eq!(fs::read_to_string(new.join("config.json")).unwrap(), "{}");
        // nothing to move
        assert!(!move_folder(&base.join("nothing"), &base.join("other")).unwrap());

        // the copy used when a rename is refused
        copy_tree(&new, &base.join("copy")).unwrap();
        assert_eq!(fs::read(base.join("copy/thumbs/1.jpg")).unwrap(), b"jpg");
        let _ = fs::remove_dir_all(&base);
    }
}
