//! The folder of the library that this computer alone writes in (AFTER-1.0.md, "This computer"):
//!
//! ```text
//! <library>/.armarius/computers/<identity>/
//! ```
//!
//! The identity is that of this copy of Armarius: sixteen hexadecimal characters, made once and kept
//! as `id` in `computer.json` of its data folder. This is the least of it, for the journal of
//! reading: the names of the computers and the places they reached are session RD1's
//! (`folder/computers.rs`), which keeps the same identity in the same file. Once both are in, this
//! file goes, and `folder` is asked there.

use super::{card, read_marker};
use crate::error::{AppError, AppResult};
use serde_json::{Map, Value};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

pub const COMPUTERS_DIR: &str = ".armarius/computers";
const OWN_FILE: &str = "computer.json";

static OWN: Mutex<()> = Mutex::new(());

fn is_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn id(data: &Path) -> AppResult<String> {
    let _one = OWN.lock().unwrap_or_else(PoisonError::into_inner);
    let path = data.join(OWN_FILE);
    let mut own: Map<String, Value> = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(e) if e.kind() == ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(AppError::io(format!("{}: {e}", path.display()))),
    };
    if let Some(id) = own.get("id").and_then(Value::as_str).filter(|id| is_id(id)) {
        return Ok(id.to_string());
    }
    let id = uuid::Uuid::new_v4().simple().to_string()[16..].to_string();
    own.insert("id".into(), id.clone().into());
    fs::create_dir_all(data)?;
    card::write_json(&path, &own)?;
    Ok(id)
}

/// This computer's own folder in the library (not made here). A library that is not there (its disk
/// unplugged) is an error: its folder is never made again under its name.
pub fn folder(library: &Path, data: &Path) -> AppResult<PathBuf> {
    read_marker(library).ok_or_else(|| AppError::new("libraryUnreachable", library.display()))?;
    Ok(library.join(COMPUTERS_DIR).join(id(data)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::ensure_marker;

    #[test]
    fn a_computer_keeps_its_folder() {
        let tmp = std::env::temp_dir().join(format!("armarius-this-computer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, here, there) = (tmp.join("library"), tmp.join("here"), tmp.join("there"));
        // no library there: nothing is made
        assert_eq!(folder(&library, &here).unwrap_err().code, "libraryUnreachable");
        assert!(!library.exists());
        ensure_marker(&library, 0).unwrap();
        let mine = folder(&library, &here).unwrap();
        assert_eq!(folder(&library, &here).unwrap(), mine);
        assert_ne!(folder(&library, &there).unwrap(), mine);
        // what else the file says is kept, and an identity made elsewhere is taken
        fs::write(here.join(OWN_FILE), r#"{"id":"0123456789abcdef","name":"The study"}"#).unwrap();
        assert!(folder(&library, &here).unwrap().ends_with("0123456789abcdef"));
        fs::write(here.join(OWN_FILE), r#"{"id":"../..","name":"The study"}"#).unwrap();
        assert!(!folder(&library, &here).unwrap().to_string_lossy().contains(".."));
        assert!(fs::read_to_string(here.join(OWN_FILE)).unwrap().contains("The study"));
        let _ = fs::remove_dir_all(&tmp);
    }
}
