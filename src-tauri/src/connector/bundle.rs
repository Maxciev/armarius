//! The one file Claude Desktop opens to be connected: a bundle (`.mcpb`), a zip that says what the
//! connector is and which program to start. Armarius makes it for this computer: it names the
//! Armarius installed here, and holds no program. (The form is version 0.3 of the manifest of
//! github.com/modelcontextprotocol/mcpb, read on 2026-12-23.)
//!
//! Claude Desktop shows what the file is and asks before it installs it: Armarius changes no
//! setting of another program.

use super::hosts::Launch;
use super::tools;
use crate::error::{AppError, AppResult};
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};

const ICON: &[u8] = include_bytes!("../../icons/icon.png");
/// The manifest asks for a file of the bundle as the program's own; what is started is the
/// `command`. So this one says where the program is, to whoever looks inside.
const ENTRY: &str = "server/armarius";

/// Writes the bundle where the user said, whole or not at all, and answers the file written:
/// ".mcpb" is added to a name without it (the system's dialog does it on Windows alone).
pub fn save(path: &Path, launch: &Launch) -> AppResult<PathBuf> {
    if launch.fleeting {
        return Err(AppError::new("internal", "this Armarius runs from a folder of the moment"));
    }
    let mut file = path.to_path_buf();
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mcpb")) {
        let mut name = path.file_name().ok_or_else(|| AppError::io(path.display()))?.to_os_string();
        name.push(".mcpb");
        file.set_file_name(name);
        // (the dialog asked about the name typed, not about this one)
        if file.exists() {
            return Err(AppError::io(format!("{} is there already", file.display())));
        }
    }
    crate::durable::write(&file, &made(launch)?)?;
    Ok(file)
}

fn made(launch: &Launch) -> AppResult<Vec<u8>> {
    let failed = |e: zip::result::ZipError| AppError::io(e);
    let plain = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let entry = format!("This file starts nothing by itself. The connector is Armarius, installed on this computer:\n{} {}\n", launch.command, launch.args.join(" "));
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    // (a Mac asks that the program's own file may be run)
    for (name, bytes, mode) in [("manifest.json", manifest(launch).to_string().into_bytes(), 0o644), ("icon.png", ICON.to_vec(), 0o644), (ENTRY, entry.into_bytes(), 0o755)] {
        zip.start_file(name, plain.unix_permissions(mode)).map_err(failed)?;
        zip.write_all(&bytes)?;
    }
    Ok(zip.finish().map_err(failed)?.into_inner())
}

fn manifest(launch: &Launch) -> Value {
    let tools: Vec<Value> = tools::all().map(|tool| json!({ "name": tool.name, "description": tool.title })).collect();
    json!({
        "manifest_version": "0.3",
        "name": "armarius",
        "display_name": "Armarius",
        "version": env!("CARGO_PKG_VERSION"),
        "description": "Works with your e-book library in Armarius: finds books, proposes how to organize them, tries themes. You decide in Armarius what is kept.",
        "long_description": "Starts the Armarius installed on this computer, and works with nothing else. What it may do is chosen in Armarius, Settings › Assistant, where it is also turned off. It writes nothing in the library: it proposes, and you accept or refuse in Armarius. If Armarius is moved to another folder, make this file again.",
        "author": { "name": env!("CARGO_PKG_AUTHORS") },
        "icon": "icon.png",
        "server": { "type": "binary", "entry_point": ENTRY, "mcp_config": { "command": launch.command, "args": launch.args, "env": {} } },
        "tools": tools,
        "license": env!("CARGO_PKG_LICENSE"),
        "compatibility": { "platforms": [if cfg!(target_os = "macos") { "darwin" } else { "win32" }] },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_bundle_names_the_armarius_of_this_computer() {
        let folder = std::env::temp_dir().join(format!("armarius-bundle-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let data = folder.join("a trial, à l'essai");
        let launch = super::super::hosts::launch("claudeDesktop", Some(&data));
        let file = save(&folder.join("Armarius 1.0"), &launch).unwrap();
        assert_eq!(file, folder.join("Armarius 1.0.mcpb"));
        assert_eq!(save(&folder.join("Armarius 1.0"), &launch).unwrap_err().code, "io", "nothing is replaced unasked");
        save(&file, &launch).unwrap();

        let mut zip = zip::ZipArchive::new(std::fs::File::open(&file).unwrap()).unwrap();
        let mut read = |name: &str| {
            let mut bytes = Vec::new();
            let mut entry = zip.by_name(name).unwrap();
            entry.read_to_end(&mut bytes).unwrap();
            (bytes, entry.unix_mode().unwrap_or_default() & 0o777)
        };
        let manifest: Value = serde_json::from_slice(&read("manifest.json").0).unwrap();
        let started = &manifest["server"]["mcp_config"];
        assert_eq!(started["command"], std::env::current_exe().unwrap().to_string_lossy().as_ref());
        assert_eq!(started["args"], json!(["--mcp", "--data-dir", data.to_string_lossy()]));
        // what the maker's own check asks (its `validate`): the icon a PNG, the program's file there, and to be run
        assert!(read(manifest["icon"].as_str().unwrap()).0.starts_with(b"\x89PNG"));
        // (a zip made on Windows holds no such right, and none is asked there)
        let (said, mode) = read(manifest["server"]["entry_point"].as_str().unwrap());
        assert!(String::from_utf8(said).unwrap().contains(&launch.command) && (mode == 0o755 || !cfg!(unix)), "{mode:o}");
        for asked in ["name", "version", "description"] {
            assert!(manifest[asked].as_str().is_some_and(|said| !said.is_empty()), "{asked}");
        }
        assert!(manifest["author"]["name"].is_string());
        assert_eq!(manifest["tools"].as_array().unwrap().len(), tools::all().count());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn none_is_made_from_a_folder_of_the_moment() {
        let launch = Launch { fleeting: true, ..super::super::hosts::launch("claudeDesktop", None) };
        assert!(save(&std::env::temp_dir().join("never.mcpb"), &launch).is_err());
        assert!(!std::env::temp_dir().join("never.mcpb").exists());
    }
}
