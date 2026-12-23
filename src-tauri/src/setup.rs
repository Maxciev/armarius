//! "My setup" saved as a file (`src/setup.ts`): the window makes the text, the user says where in
//! the system's dialog, and it is written here. The window reads one back by itself.

use crate::error::{AppError, AppResult};
use std::path::{Path, PathBuf};

/// Writes a setup where the user said, whole or not at all, and answers the file written: ".json"
/// is added to a name that has no such ending (the system's dialog does it on Windows alone).
///
/// The window gives the path and the text: a text that is not a setup is not written, so that this
/// command writes nothing but what it is for.
pub fn save(path: &Path, text: &str) -> AppResult<PathBuf> {
    let setup = serde_json::from_str::<serde_json::Value>(text).ok().filter(|v| v.get("armariusSetup").is_some());
    if setup.is_none() {
        return Err(AppError::new("internal", "not a setup"));
    }
    let mut file = path.to_path_buf();
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        let mut name = path.file_name().ok_or_else(|| AppError::io(path.display()))?.to_os_string();
        name.push(".json");
        file.set_file_name(name);
        // (the dialog asked about the name typed, not about this one)
        if file.exists() {
            return Err(AppError::io(format!("{} is there already", file.display())));
        }
    }
    crate::durable::write(&file, text.as_bytes())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test's own, emptied first.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("armarius-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const SETUP: &str = r#"{ "armariusSetup": 1, "settings": { "density": "large" } }"#;

    #[test]
    fn a_setup_is_written_where_the_user_said() {
        let dir = folder("said");
        let file = dir.join("Mon Armarius.json");
        assert_eq!(save(&file, SETUP).unwrap(), file);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), SETUP);
        // saved again over itself: the dialog asked
        let later = SETUP.replace("large", "small");
        save(&file, &later).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), later);
    }

    #[test]
    fn a_name_without_its_ending_takes_it_and_replaces_nothing() {
        let dir = folder("ending");
        let named = dir.join("setup 1.0");
        let written = dir.join("setup 1.0.json");
        assert_eq!(save(&named, SETUP).unwrap(), written);
        assert_eq!(save(&named, SETUP).unwrap_err().code, "io");
        assert!(!named.exists() && written.exists());
    }

    #[test]
    fn nothing_but_a_setup_is_written() {
        let dir = folder("nothing");
        let file = dir.join("x.json");
        for text in ["", "@echo off", "[]", r#"{ "armariusTheme": 1 }"#] {
            assert_eq!(save(&file, text).unwrap_err().code, "internal");
        }
        assert!(!file.exists());
    }

    #[test]
    fn a_folder_that_is_not_there_is_said() {
        let dir = folder("gone");
        assert_eq!(save(&dir.join("gone").join("x.json"), SETUP).unwrap_err().code, "io");
    }
}
