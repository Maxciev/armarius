//! Adding books to the library: files (or folders of files) the user picks or drops.
//!
//! Each file is copied into a new book folder, with a card filled from what the file says about
//! itself and its cover when it has one. The original file is left where it is. A file that is
//! already in the library (the very same bytes) is not added twice.

use super::card::{tmp_path, BookFile, Card, SeriesRef, CARD_FILE, CARD_FORMAT, COVER_FILE};
use super::create::{copy_checked, hash_file};
use super::{card, index, names, read_marker};
use crate::bookfile::{self, FileMeta};
use crate::error::{AppError, AppResult};
use crate::library::{self, LibraryView};
use crate::sorting::Message;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64};

/// How deep a dropped folder is searched for books.
const MAX_DEPTH: usize = 8;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Skipped {
    /// The file that was not added.
    pub file: String,
    /// The book already in the library (for a duplicate) or what went wrong.
    pub detail: String,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct AddReport {
    /// Index ids of the books added.
    pub added: Vec<i64>,
    /// Files already in the library, byte for byte.
    pub duplicates: Vec<Skipped>,
    pub failed: Vec<Skipped>,
    /// Files that are not books (in the folders given).
    pub ignored: usize,
    pub view: Option<LibraryView>,
}

/// The book files among the paths given: the files themselves, and those found in the folders.
fn collect(paths: &[PathBuf], library: &Path) -> (Vec<PathBuf>, usize) {
    fn walk(path: &Path, depth: usize, library: &Path, books: &mut Vec<PathBuf>, ignored: &mut usize) {
        // never take the library's own files as new books
        if fs::canonicalize(path).is_ok_and(|p| fs::canonicalize(library).is_ok_and(|l| p.starts_with(l))) {
            return;
        }
        if path.is_dir() {
            if depth >= MAX_DEPTH {
                return;
            }
            let mut entries: Vec<PathBuf> = fs::read_dir(path).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
            entries.sort();
            for entry in entries {
                if !entry.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
                    walk(&entry, depth + 1, library, books, ignored);
                }
            }
        } else if path.is_file() {
            if bookfile::format_of(path).is_some() {
                books.push(path.to_path_buf());
            } else {
                *ignored += 1;
            }
        }
    }
    let (mut books, mut ignored) = (Vec::new(), 0);
    for path in paths {
        walk(path, 0, library, &mut books, &mut ignored);
    }
    let mut seen = HashSet::new();
    books.retain(|p| seen.insert(p.clone()));
    (books, ignored)
}

/// Files that are the same book in several formats: same folder, same name, another extension.
pub(super) fn group(files: Vec<PathBuf>) -> Vec<Vec<PathBuf>> {
    let mut order: Vec<(PathBuf, String)> = Vec::new();
    let mut groups: HashMap<(PathBuf, String), Vec<PathBuf>> = HashMap::new();
    for file in files {
        let key = (file.parent().map(Path::to_path_buf).unwrap_or_default(), bookfile::stem_of(&file).to_lowercase());
        if !groups.contains_key(&key) {
            order.push(key.clone());
        }
        groups.entry(key).or_default().push(file);
    }
    order.into_iter().filter_map(|key| groups.remove(&key)).collect()
}

pub(super) fn card_from_file(meta: &FileMeta, now: i64) -> Card {
    let language = meta.languages.first().map(String::as_str).unwrap_or("");
    Card {
        format: CARD_FORMAT,
        id: uuid::Uuid::new_v4().to_string(),
        title: meta.title.clone(),
        sort_title: Some(card::title_sort(&meta.title, language)),
        authors: meta.authors.clone(),
        author_sort: Some(card::author_sort(&meta.authors)).filter(|s| !s.is_empty()),
        series: meta.series.clone().map(|name| SeriesRef { name, index: Some(meta.series_index.unwrap_or(1.0)) }),
        tags: meta.tags.clone(),
        languages: meta.languages.clone(),
        published: meta.published.clone(),
        publisher: meta.publisher.clone(),
        identifiers: meta.identifiers.clone(),
        description: meta.description.clone(),
        // the same shape as the dates that came from calibre, so that "recently added" sorts them together
        added: Some(card::iso(now).replace('T', " ").replace('Z', "+00:00")),
        // nothing was checked against a source yet: say where these values come from
        sources: ["title", "authors"].into_iter().map(|field| (field.to_string(), vec![Message::new("bookFile")])).collect(),
        ..Default::default()
    }
}

/// Adds one book (one or several formats of it). Returns its folder, or the duplicate found.
fn add_book(library: &Path, files: &[PathBuf], known: &mut BTreeMap<String, String>, taken: &mut HashSet<String>, now: i64) -> Result<Result<String, Skipped>, Skipped> {
    let failed = |file: &Path, detail: String| Skipped { file: file.display().to_string(), detail };
    // the same bytes as a file of the library: nothing to add
    let mut fresh: Vec<(&PathBuf, String)> = Vec::new();
    for file in files {
        let (hash, _) = hash_file(file).map_err(|e| failed(file, e.to_string()))?;
        match known.get(&hash) {
            Some(title) if files.len() == 1 => return Ok(Err(Skipped { file: file.display().to_string(), detail: title.clone() })),
            Some(_) => {}
            None => fresh.push((file, hash)),
        }
    }
    let Some((first, _)) = fresh.first() else {
        let file = &files[0];
        return Ok(Err(Skipped { file: file.display().to_string(), detail: bookfile::stem_of(file) }));
    };
    // the EPUB knows most about the book
    let source = fresh.iter().map(|(f, _)| *f).find(|f| bookfile::format_of(f).is_some_and(|(format, _)| format == "EPUB" || format == "KEPUB")).unwrap_or(first);
    let meta = bookfile::read(source);
    let mut card = card_from_file(&meta, now);

    let mut folder = names::book_dir(&card.authors, &card.title, taken);
    while library.join(&folder).exists() {
        taken.insert(names::key(&folder));
        folder = names::book_dir(&card.authors, &card.title, taken);
    }
    taken.insert(names::key(&folder));
    let dir = library.join(&folder);
    let outcome = (|| -> Result<(), Skipped> {
        fs::create_dir_all(&dir).map_err(|e| failed(&dir, e.to_string()))?;
        let stem = names::file_stem(&card.authors, &card.title);
        let (cancel, copied) = (AtomicBool::new(false), AtomicU64::new(0));
        for (file, hash) in &fresh {
            let Some((format, extension)) = bookfile::format_of(file) else { continue };
            let name = format!("{stem}.{extension}");
            if card.files.iter().any(|f| f.name == name) {
                continue;
            }
            let (written, size) = copy_checked(file, &dir.join(&name), &cancel, &copied).map_err(|e| failed(file, e))?;
            debug_assert_eq!(&written, hash);
            card.files.push(BookFile { name, format, size, sha256: Some(written) });
        }
        if let Some(jpeg) = &meta.cover {
            let target = dir.join(COVER_FILE);
            let tmp = tmp_path(&target);
            fs::write(&tmp, jpeg).and_then(|_| fs::rename(&tmp, &target)).map_err(|e| failed(&target, e.to_string()))?;
            card.cover = Some(COVER_FILE.to_string());
        }
        card.write(&dir).map_err(|e| failed(&dir.join(CARD_FILE), e.detail))
    })();
    if let Err(problem) = outcome {
        // leave nothing half done (only what was just created here)
        if !dir.join(CARD_FILE).exists() {
            let _ = fs::remove_dir_all(&dir);
            if let Some(parent) = dir.parent() {
                let _ = fs::remove_dir(parent);
            }
        }
        return Err(problem);
    }
    for (_, hash) in fresh {
        known.insert(hash, card.title.clone());
    }
    Ok(Ok(folder))
}

/// Adds the book files among `paths` (files, or folders searched for books) to the library.
pub fn add<F>(library: &Path, data: &Path, paths: &[PathBuf], now: i64, progress: F) -> AppResult<AddReport>
where
    F: Fn(usize, usize),
{
    read_marker(library).ok_or_else(|| AppError::new("libraryUnreachable", library.display()))?;
    // the index must know every file of the folder before duplicates are looked for
    index::scan(library, data, |_, _| {})?;
    let mut known = index::file_hashes(data)?;
    let mut taken: HashSet<String> = index::folders(data)?.iter().map(|f| names::key(f)).collect();

    let (files, ignored) = collect(paths, library);
    let groups = group(files);
    let mut report = AddReport { ignored, ..Default::default() };
    let mut folders: Vec<String> = Vec::new();
    progress(0, groups.len());
    for (n, files) in groups.iter().enumerate() {
        match add_book(library, files, &mut known, &mut taken, now) {
            Ok(Ok(folder)) => folders.push(folder),
            Ok(Err(duplicate)) => report.duplicates.push(duplicate),
            Err(problem) => report.failed.push(problem),
        }
        progress(n + 1, groups.len());
    }
    if !folders.is_empty() {
        index::scan(library, data, |_, _| {})?;
        let by_folder: HashMap<String, i64> = index::load(data)?.into_iter().map(|b| (b.path, b.id)).collect();
        report.added = folders.iter().filter_map(|f| by_folder.get(f).copied()).collect();
    }
    report.view = library::load(data)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bookfile::tests::{png, write_epub, MORT_OPF};

    #[test]
    fn adds_books_once() {
        let tmp = std::env::temp_dir().join(format!("librarian-add-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("Downloads"));
        // an empty folder becomes an empty library; a folder with other things in it does not
        fs::create_dir_all(tmp.join("photos")).unwrap();
        fs::write(tmp.join("photos/holiday.jpg"), b"x").unwrap();
        assert_eq!(crate::folder::open(&data, &tmp.join("photos"), 0).unwrap_err().code, "targetNotEmpty");
        let view = crate::folder::open(&data, &library, 0).unwrap();
        assert_eq!((view.kind, view.books.len(), view.calibre_library.as_str()), ("folder", 0, ""));
        fs::create_dir_all(inbox.join("more/.hidden")).unwrap();
        write_epub(&inbox.join("download (3).epub"), MORT_OPF, Some(("images/the cover.png", &png(80, 120))));
        fs::write(inbox.join("download (3).pdf"), b"the same book, as a PDF").unwrap();
        fs::write(inbox.join("more/Sourcery - Terry Pratchett.mobi"), b"another book").unwrap();
        fs::write(inbox.join("more/readme.txt.bak"), b"not a book").unwrap();
        fs::write(inbox.join("more/.hidden/Secret - Nobody.epub"), b"hidden").unwrap();

        let report = add(&library, &data, std::slice::from_ref(&inbox), 1_795_429_800, |_, _| {}).unwrap();
        assert_eq!((report.added.len(), report.duplicates.len(), report.failed.len(), report.ignored), (2, 0, 0, 1));
        // the EPUB names the book; the PDF of the same name is the same book
        let dir = library.join("Terry Pratchett/Mort");
        let card = Card::read(&dir).unwrap();
        assert_eq!((card.title.as_str(), card.sort_title.as_deref()), ("Mort", Some("Mort")));
        assert_eq!(card.series, Some(SeriesRef { name: "Discworld".into(), index: Some(4.0) }));
        assert_eq!(card.added.as_deref(), Some("2026-11-23 10:30:00+00:00"));
        assert_eq!(card.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), vec!["Mort - Terry Pratchett.epub", "Mort - Terry Pratchett.pdf"]);
        assert!(card.files.iter().all(|f| f.sha256.as_ref().is_some_and(|h| h.len() == 64)));
        assert_eq!(fs::read(dir.join("Mort - Terry Pratchett.pdf")).unwrap(), b"the same book, as a PDF");
        assert!(dir.join(COVER_FILE).is_file());
        // a file without a record is named after itself
        assert_eq!(Card::read(&library.join("Terry Pratchett/Sourcery")).unwrap().title, "Sourcery");
        // the originals are still there
        assert!(inbox.join("download (3).epub").is_file());
        let view = report.view.unwrap();
        assert_eq!(view.books.len(), 2);
        assert!(view.books.iter().all(|b| report.added.contains(&b.id)));

        // the same files again: nothing is added, and the user is told which book they are
        let again = add(&library, &data, &[inbox.join("download (3).epub"), inbox.join("more")], 1_795_429_900, |_, _| {}).unwrap();
        assert_eq!((again.added.len(), again.duplicates.len()), (0, 2));
        assert_eq!(again.duplicates[0].detail, "Mort");
        assert_eq!(again.view.unwrap().books.len(), 2);

        // another book with the same title and author gets its own folder
        fs::write(inbox.join("Mort - Terry Pratchett.azw3"), b"another edition").unwrap();
        let third = add(&library, &data, &[inbox.join("Mort - Terry Pratchett.azw3")], 1_795_430_000, |_, _| {}).unwrap();
        assert_eq!(third.added.len(), 1);
        assert!(library.join("Terry Pratchett/Mort (2)/Mort - Terry Pratchett.azw3").is_file());

        // the library's own folder is never taken as a source
        let own = add(&library, &data, std::slice::from_ref(&library), 1_795_430_100, |_, _| {}).unwrap();
        assert_eq!((own.added.len(), own.duplicates.len(), own.ignored), (0, 0, 0));
        // opening the folder again (from another device, say) finds the same books
        let _ = fs::remove_dir_all(&data);
        assert_eq!(crate::folder::open(&data, &library, 0).unwrap().books.len(), 3);
        let _ = fs::remove_dir_all(&tmp);
    }
}
