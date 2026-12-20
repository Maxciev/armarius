//! The folders likely to hold a library, proposed at the first opening (session 52 of the audit):
//! calibre's libraries first, as calibre itself lists them, then the folders of books, and the
//! Armarius libraries, found near the user's own folders. Nothing is changed, and nothing deep is
//! read: what a folder holds is said once it is chosen (`adopt::inspect`).

use super::{MARKER_FILE, OLD_MARKER_FILE};
use crate::bookfile;
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The most folders proposed.
const MOST: usize = 5;

/// A folder proposed.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Proposed {
    pub target: String,
    /// "calibre", "armarius" or "books".
    pub kind: &'static str,
    /// How many books calibre lists in it; none when not counted.
    pub books: Option<usize>,
}

/// Where to look: the user's folders, and calibre's own settings.
#[derive(Default, Clone, Debug)]
pub struct Places {
    pub home: Option<PathBuf>,
    pub documents: Option<PathBuf>,
    /// The folder of calibre's settings (`global.py.json` in it): `CALIBRE_CONFIG_DIRECTORY`,
    /// else calibre's own place on each system.
    pub calibre_config: Option<PathBuf>,
}

impl Places {
    /// The places of this computer.
    pub fn of_this_computer(home: Option<PathBuf>, documents: Option<PathBuf>, config: Option<PathBuf>) -> Places {
        // (calibre's own variable first, as calibre reads it)
        let calibre_config = std::env::var_os("CALIBRE_CONFIG_DIRECTORY")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| if cfg!(target_os = "macos") { home.as_ref().map(|h| h.join("Library").join("Preferences").join("calibre")) } else { config.map(|c| c.join("calibre")) });
        Places { home, documents, calibre_config }
    }
}

/// The names a folder of books is often given, in the languages of Armarius (compared without
/// regard to case).
const BOOK_FOLDERS: &[&str] = &[
    "books", "ebooks", "e-books", "ebook", "kindle", "livres", "bücher", "buecher", "libros", "libri", "boeken", "livros", "książki", "ksiazki", "книги", "kitaplar", "e-kitaplar", "電子書籍",
    "电子书", "電子書", "전자책", "ספרים", "كتب",
];

/// The folders proposed, calibre's libraries first, at most `MOST`, each once.
pub fn proposed(places: &Places) -> Vec<Proposed> {
    let mut out: Vec<Proposed> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut add = |path: &Path, out: &mut Vec<Proposed>| {
        if out.len() >= MOST || !path.is_dir() {
            return;
        }
        let key = path.to_string_lossy().trim_end_matches(['/', '\\']).to_lowercase();
        if !seen.insert(key) {
            return;
        }
        if let Some(found) = what_it_is(path) {
            out.push(found);
        }
    };
    // calibre's libraries, the one it opens on first, then those it used most
    for library in calibre_libraries(places) {
        add(&library, &mut out);
    }
    // calibre's default place, and every folder near the user's own that holds a library or books
    for root in roots(places) {
        add(&root.join("Calibre Library"), &mut out);
        for child in children(&root) {
            let name = child.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            let named = BOOK_FOLDERS.contains(&name.as_str()) || name.contains("calibre");
            if named || is_library(&child) {
                add(&child, &mut out);
            }
        }
    }
    // calibre's first, the libraries before the folders of books, each kind in the order found
    let rank = |p: &Proposed| match p.kind {
        "calibre" => 0,
        "armarius" => 1,
        _ => 2,
    };
    out.sort_by_key(rank);
    out
}

/// The libraries calibre's settings name: the one it opens on, then those of its list by use.
fn calibre_libraries(places: &Places) -> Vec<PathBuf> {
    let Some(config) = &places.calibre_config else { return Vec::new() };
    let Ok(text) = fs::read_to_string(config.join("global.py.json")) else { return Vec::new() };
    let Ok(settings) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(path) = settings.get("library_path").and_then(|p| p.as_str()) {
        out.push(PathBuf::from(path));
    }
    if let Some(used) = settings.get("library_usage_stats").and_then(|u| u.as_object()) {
        let mut used: Vec<(&String, f64)> = used.iter().map(|(path, n)| (path, n.as_f64().unwrap_or(0.0))).collect();
        used.sort_by(|a, b| b.1.total_cmp(&a.1));
        out.extend(used.into_iter().map(|(path, _)| PathBuf::from(path)));
    }
    out
}

/// The user's folders, and the folders of the drives kept online in the home folder (OneDrive,
/// Dropbox, Google Drive, iCloud Drive), with their own Documents.
fn roots(places: &Places) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(documents) = &places.documents {
        out.push(documents.clone());
    }
    if let Some(home) = &places.home {
        out.push(home.clone());
        for child in children(home) {
            let name = child.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ["onedrive", "dropbox", "google drive", "icloud drive", "iclouddrive"].iter().any(|cloud| name.starts_with(cloud)) {
                out.push(child.join("Documents"));
                out.push(child.join("My Drive"));
                out.push(child);
            }
        }
    }
    out.into_iter().filter(|p| p.is_dir()).collect()
}

/// The folders in a folder, by name, those whose name starts with a dot left out.
fn children(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir).map(|d| d.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()).unwrap_or_default();
    out.retain(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')));
    out.sort();
    out
}

fn is_library(dir: &Path) -> bool {
    dir.join("metadata.db").is_file() || dir.join(MARKER_FILE).is_file() || dir.join(OLD_MARKER_FILE).is_file()
}

/// What a folder proposed is: calibre's, Armarius's, or a folder with a book file near its top.
fn what_it_is(dir: &Path) -> Option<Proposed> {
    let target = dir.to_string_lossy().into_owned();
    if dir.join(MARKER_FILE).is_file() || dir.join(OLD_MARKER_FILE).is_file() {
        return Some(Proposed { target, kind: "armarius", books: None });
    }
    if dir.join("metadata.db").is_file() {
        let (books, _, _) = super::adopt::calibre_counts(dir);
        return Some(Proposed { target, kind: "calibre", books: Some(books) });
    }
    let mut looked = 0;
    has_book(dir, 0, &mut looked).then_some(Proposed { target, kind: "books", books: None })
}

/// Whether a book file is among the first entries of a folder and of its folders, three deep:
/// a look that stays short however large the folder is.
fn has_book(dir: &Path, depth: usize, looked: &mut usize) -> bool {
    if depth > 3 {
        return false;
    }
    let Ok(entries) = fs::read_dir(dir) else { return false };
    let mut folders = Vec::new();
    for entry in entries.flatten() {
        *looked += 1;
        if *looked > 2_000 {
            return false;
        }
        let path = entry.path();
        match entry.file_type() {
            Ok(t) if t.is_dir() => folders.push(path),
            Ok(_) if bookfile::format_of(&path).is_some() => return true,
            _ => {}
        }
    }
    folders.into_iter().any(|folder| has_book(&folder, depth + 1, looked))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("armarius-proposed-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn calibres_libraries_come_first_then_the_folders_of_books_near_the_users_own() {
        let root = tmp("order");
        let (home, documents, config) = (root.join("home"), root.join("home").join("Documents"), root.join("config"));
        // a calibre library named by calibre's settings, away from the home folder
        let named = root.join("elsewhere").join("Bibliothèque calibre");
        super::super::create::tests::calibre_library(&named);
        // calibre's default place, a folder of books, an Armarius library on a drive kept online
        super::super::create::tests::calibre_library(&home.join("Calibre Library"));
        fs::create_dir_all(documents.join("eBooks").join("Asimov")).unwrap();
        fs::write(documents.join("eBooks").join("Asimov").join("Foundation.epub"), b"x").unwrap();
        fs::create_dir_all(home.join("OneDrive").join("Livres")).unwrap();
        fs::write(home.join("OneDrive").join("Livres").join(MARKER_FILE), b"{}").unwrap();
        // what is not proposed: a folder named for books with no book, a folder of other files
        fs::create_dir_all(documents.join("Books")).unwrap();
        fs::write(documents.join("Books").join("notes.txt.bak"), b"x").unwrap();
        fs::create_dir_all(home.join("Pictures")).unwrap();
        fs::write(home.join("Pictures").join("a.epub"), b"x").unwrap();
        fs::create_dir_all(&config).unwrap();
        let settings = serde_json::json!({ "library_path": named.to_string_lossy(), "library_usage_stats": { home.join("Calibre Library").to_string_lossy(): 3, named.to_string_lossy(): 9 } });
        fs::write(config.join("global.py.json"), settings.to_string()).unwrap();

        let found = proposed(&Places { home: Some(home.clone()), documents: Some(documents.clone()), calibre_config: Some(config) });
        let seen: Vec<(&str, String, Option<usize>)> = found.iter().map(|p| (p.kind, Path::new(&p.target).file_name().unwrap().to_string_lossy().into_owned(), p.books)).collect();
        assert_eq!(
            seen,
            vec![
                ("calibre", "Bibliothèque calibre".to_string(), Some(3)),
                ("calibre", "Calibre Library".to_string(), Some(3)),
                ("armarius", "Livres".to_string(), None),
                ("books", "eBooks".to_string(), None),
            ]
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn nothing_is_proposed_on_a_computer_with_no_books_and_no_calibre() {
        let root = tmp("none");
        fs::create_dir_all(root.join("Documents").join("Work")).unwrap();
        // calibre's settings, unreadable or naming a folder gone: passed over
        fs::write(root.join("global.py.json"), b"{ not json").unwrap();
        assert!(proposed(&Places { home: Some(root.clone()), documents: Some(root.join("Documents")), calibre_config: Some(root.clone()) }).is_empty());
        fs::write(root.join("global.py.json"), serde_json::json!({ "library_path": root.join("gone").to_string_lossy() }).to_string()).unwrap();
        assert!(proposed(&Places { home: Some(root.clone()), documents: None, calibre_config: Some(root.clone()) }).is_empty());
        assert!(proposed(&Places::default()).is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}
