//! What the application does as it starts (`lib.rs`): the book files it was opened with, and the
//! library it was told to use.

use super::scratch;
use crate::library::{self, Config};
use std::fs;

#[test]
fn only_book_files_it_was_opened_with_are_taken() {
    // Windows starts Armarius with the files double-clicked, and with its own options
    let root = scratch("arguments");
    for name in ["Mort.epub", "Mort.kepub.epub", "Notes.txt.bak", "Cover.jpg"] {
        fs::write(root.join(name), b"x").unwrap();
    }
    fs::create_dir_all(root.join("A folder.epub")).unwrap();
    let path = |name: &str| root.join(name).to_string_lossy().into_owned();
    let given = vec![
        "C:/Program Files/Armarius/armarius.exe".to_string(),
        "--flag".to_string(),
        path("Mort.epub"),
        path("Mort.kepub.epub"),
        path("Notes.txt.bak"),
        path("Cover.jpg"),
        path("A folder.epub"),
        path("Gone.epub"),
    ];
    assert_eq!(crate::book_arguments(given), [path("Mort.epub"), path("Mort.kepub.epub")]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_library_folder_is_asked_for_only_once_there_is_one() {
    let root = scratch("folder");
    let data = root.join("data");
    // no library at all, then a calibre library read but no folder of Armarius's own yet
    assert_eq!(crate::library_folder(&data).unwrap_err().code, "noLibrary");
    fs::create_dir_all(&data).unwrap();
    library::write_config(&data, &Config { calibre_library: "D:/Calibre Library".into(), imported_at: 1, library_folder: None }).unwrap();
    assert_eq!(crate::library_folder(&data).unwrap_err().code, "noLibraryFolder");
    library::write_config(&data, &Config { calibre_library: String::new(), imported_at: 1, library_folder: Some("D:/Books".into()) }).unwrap();
    assert_eq!(crate::library_folder(&data).unwrap(), std::path::PathBuf::from("D:/Books"));
    let _ = fs::remove_dir_all(&root);
}
