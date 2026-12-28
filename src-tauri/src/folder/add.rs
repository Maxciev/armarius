//! Adding books to the library: files (or folders of files) the user picks or drops.
//!
//! Each file is moved into a new book folder, with a card filled from what the file says about
//! itself and its cover when it has one. Moving is done the safe way round: the file is copied,
//! the copy is forced onto the disk, read back and compared, the card is written the same way,
//! and only then is the original taken away, to the system's recycle bin. Where there is no bin
//! or it refuses the file, the original stays and the report says so. A file that is already in
//! the library (the very same bytes) is not added twice, and stays where it is; so does a file
//! that sits on an e-reader.

use super::card::{BookFile, CARD_FILE, CARD_FORMAT, COVER_FILE, Card, SeriesRef};
use super::create::{copy_checked, hash_file};
use super::{card, index, names, read_marker};
use crate::bookfile::{self, FileMeta};
use crate::calibre::Book;
use crate::durable;
use crate::error::{AppError, AppResult};
use crate::sorting::Message;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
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

/// An original file that is still where it was, though its book is now in the library.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Left {
    pub file: String,
    /// "reader": the file is on an e-reader, which keeps its books; "failed": it could not be taken away.
    pub reason: &'static str,
    /// What the system said, for "failed". For "reader", empty on an e-reader in use, and the
    /// disk's name on one that only may be an e-reader (`Keeper`), and is not called one.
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
    /// Original files taken away once their copy was safe in the library.
    pub moved: usize,
    /// Original files of added books that are still where they were.
    pub left: Vec<Left>,
    /// The books added, as the window shows them (in the order of `added`): the window puts them
    /// in the library it shows, which is not sent again.
    pub books: Vec<Book>,
}

/// A place that keeps its books: a file under it is copied, never taken away.
#[derive(Clone, Debug, PartialEq)]
pub struct Keeper {
    pub root: PathBuf,
    /// The name of a disk of the computer that may be an e-reader, by its folders or its name, and
    /// that the user has not said is one; None for an e-reader in use.
    pub unsure: Option<String>,
}

/// What becomes of the original files once their books are in the library.
pub struct Originals<'a> {
    /// The e-readers plugged in, and the disks that may be one (`device::keeping`).
    pub readers: &'a [Keeper],
    /// Takes one original away.
    pub discard: &'a dyn Fn(&Path) -> Result<(), String>,
}

/// The place that keeps this file (or this folder), when it is on one.
fn keeper_of<'a>(readers: &'a [Keeper], file: &Path) -> Option<&'a Keeper> {
    let real = fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    readers.iter().find(|reader| fs::canonicalize(&reader.root).is_ok_and(|root| real.starts_with(root)))
}

/// Takes an original away, to the system's recycle bin and nowhere else. Only ever called once
/// the copy in the library is on the disk, read back and found identical. The bin is asked only
/// on a disk that has one (`bin::system`): on a network share Windows would delete for good.
fn discard(file: &Path) -> Result<(), String> {
    to_bin(file, &super::bin::system)
}

/// An original leaves only for a place it can be taken back from. Where the bin refuses it or
/// the disk has none (a USB key, a network folder), the original stays where it is and the
/// report says why: it is never deleted for good here, nor put in the library's bin (it is not
/// the library's).
fn to_bin(file: &Path, bin: &dyn Fn(&Path) -> Result<(), String>) -> Result<(), String> {
    bin(file)?;
    if file.exists() {
        return Err("the recycle bin did not take the file".into());
    }
    Ok(())
}

/// What the paths given hold, before anything is done with them.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    /// Books found (several formats of one book count once).
    pub books: usize,
    /// How many of the paths are folders.
    pub folders: usize,
    /// Of `books`, those whose files will still be where they are once added: on a place that
    /// keeps its books (`Keeper`), or on a disk seen to have no recycle bin.
    pub staying: usize,
}

/// Counts the books among `paths` without touching anything: asked before a whole folder is moved.
/// `readers` are the places given to `add_moving`, so that the question says what will be done.
pub fn look(library: &Path, paths: &[PathBuf], readers: &[Keeper]) -> Look {
    look_with(library, paths, readers, &super::bin::none_seen)
}

/// `look`, `binless` saying whether the disk of a folder has no recycle bin.
fn look_with(library: &Path, paths: &[PathBuf], readers: &[Keeper], binless: &dyn Fn(&Path) -> bool) -> Look {
    let (files, _) = collect(paths, library);
    let books = group(files);
    // (the files of one book are in one folder: each folder is looked at once, whatever it holds)
    let mut kept: HashMap<&Path, bool> = HashMap::new();
    let mut stays = |folder| *kept.entry(folder).or_insert_with(|| keeper_of(readers, folder).is_some() || binless(folder));
    let staying = books.iter().filter(|files| files[0].parent().is_some_and(&mut stays)).count();
    Look { books: books.len(), folders: paths.iter().filter(|p| p.is_dir()).count(), staying }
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
        series: meta.series.clone().map(|name| SeriesRef { name, index: meta.series_index }),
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

/// What an adding asks of the library as it goes: whether a file is in it already, and which
/// folders an author's books have taken. The index is asked, for each file and each author, and
/// what this adding brought is kept beside it: nothing of the whole library is read.
struct Known<'a> {
    data: &'a Path,
    /// Files added by this adding: SHA-256 → title of their book.
    brought: HashMap<String, String>,
    /// Folders taken (as `names::key` has them), under the authors looked at.
    taken: HashSet<String>,
    authors: HashSet<String>,
}

impl Known<'_> {
    /// The title of the book of the library (or of this adding) that holds a file of this content.
    fn title_of(&self, hash: &str) -> Result<Option<String>, String> {
        match self.brought.get(hash) {
            Some(title) => Ok(Some(title.clone())),
            None => index::title_with_file(self.data, hash).map_err(|e| e.detail),
        }
    }

    /// The folders the index has under this author's: taken.
    fn look_under(&mut self, author: &str) -> Result<(), String> {
        if self.authors.insert(names::key(author)) {
            self.taken.extend(index::folder_keys_under(self.data, author).map_err(|e| e.detail)?);
        }
        Ok(())
    }
}

/// Adds one book (one or several formats of it). Returns its folder and the files that were
/// copied into it, or the duplicate found.
fn add_book(library: &Path, files: &[PathBuf], known: &mut Known, now: i64) -> Result<Result<(String, Vec<PathBuf>), Skipped>, Skipped> {
    let failed = |file: &Path, detail: String| Skipped { file: file.display().to_string(), detail };
    // the same bytes as a file of the library: nothing to add
    let mut fresh: Vec<(&PathBuf, String)> = Vec::new();
    for file in files {
        let (hash, _) = hash_file(file).map_err(|e| failed(file, e.to_string()))?;
        match known.title_of(&hash).map_err(|e| failed(file, e))? {
            Some(title) if files.len() == 1 => return Ok(Err(Skipped { file: file.display().to_string(), detail: title.clone() })),
            Some(_) => {}
            None => fresh.push((file, hash)),
        }
    }
    let Some((first, _)) = fresh.first() else {
        let file = &files[0];
        return Ok(Err(Skipped { file: file.display().to_string(), detail: bookfile::stem_of(file) }));
    };
    // the EPUB knows most about the book, then the Kindle formats, then the PDF
    let source = fresh.iter().map(|(f, _)| *f).min_by_key(|f| bookfile::knows_most(f)).unwrap_or(first);
    let meta = bookfile::read(source);
    let mut card = card_from_file(&meta, now);

    known.look_under(&names::author_dir(&card.authors)).map_err(|e| failed(source, e))?;
    let taken = &mut known.taken;
    let mut folder = names::book_dir(&card.authors, &card.title, taken);
    while library.join(&folder).exists() {
        taken.insert(names::key(&folder));
        folder = names::book_dir(&card.authors, &card.title, taken);
    }
    taken.insert(names::key(&folder));
    let dir = library.join(&folder);
    let mut brought: Vec<PathBuf> = Vec::new();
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
            // the original may be taken away afterwards: the copy must be the file that was looked at
            if &written != hash {
                return Err(failed(file, "the file changed while it was being added".into()));
            }
            card.files.push(BookFile { name, format, size, sha256: Some(written), converted: None });
            brought.push((*file).clone());
        }
        if let Some(jpeg) = &meta.cover {
            let target = dir.join(COVER_FILE);
            durable::write(&target, jpeg).map_err(|e| failed(&target, e.to_string()))?;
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
        known.brought.insert(hash, card.title.clone());
    }
    Ok(Ok((folder, brought)))
}

/// Adds the book files among `paths` (files, or folders searched for books) to the library,
/// leaving every original where it is.
pub fn add<F>(library: &Path, data: &Path, paths: &[PathBuf], now: i64, progress: F) -> AppResult<AddReport>
where
    F: Fn(usize, usize),
{
    add_with(library, data, paths, None, now, progress)
}

/// Moves the book files among `paths` into the library: once a book is safely in, its original
/// files are taken away, except those on one of the `readers`.
pub fn add_moving<F>(library: &Path, data: &Path, paths: &[PathBuf], readers: &[Keeper], now: i64, progress: F) -> AppResult<AddReport>
where
    F: Fn(usize, usize),
{
    add_with(library, data, paths, Some(&Originals { readers, discard: &discard }), now, progress)
}

/// Adds books; `originals` says what becomes of the files given (nothing, when `None`).
pub fn add_with<F>(library: &Path, data: &Path, paths: &[PathBuf], originals: Option<&Originals>, now: i64, progress: F) -> AppResult<AddReport>
where
    F: Fn(usize, usize),
{
    let (files, ignored) = collect(paths, library);
    add_files(library, data, files, ignored, originals, now, progress)
}

/// Adds books from book files already chosen (`ignored` is how many files were passed over in
/// choosing them). The files may be in the library itself: a book's folder an adding cut before
/// its card, set aside under a hidden name (`found::add_left`).
pub(crate) fn add_files<F>(library: &Path, data: &Path, files: Vec<PathBuf>, ignored: usize, originals: Option<&Originals>, now: i64, progress: F) -> AppResult<AddReport>
where
    F: Fn(usize, usize),
{
    let marker = read_marker(library).ok_or_else(|| AppError::new("libraryUnreachable", library.display()))?;
    // Duplicates are looked for in the index: one never read to the end, or of another library,
    // is read first. Otherwise it is taken as it is, the folder being watched: a book put in the
    // folder by another hand a moment before, and not read yet, can be added a second time (the
    // page of duplicates finds it).
    if !index::holds(data, &marker.id) {
        index::scan(library, data, |_, _| {})?;
    }
    let mut known = Known { data, brought: HashMap::new(), taken: HashSet::new(), authors: HashSet::new() };

    let groups = group(files);
    let mut report = AddReport { ignored, ..Default::default() };
    let mut folders: Vec<String> = Vec::new();
    progress(0, groups.len());
    for (n, files) in groups.iter().enumerate() {
        match add_book(library, files, &mut known, now) {
            Ok(Ok((folder, brought))) => {
                folders.push(folder);
                // the book is in the library, card and all: its originals can go
                for (rule, file) in originals.iter().flat_map(|rule| brought.iter().map(move |file| (rule, file))) {
                    let left = |reason, detail| Left { file: file.display().to_string(), reason, detail };
                    if let Some(keeper) = keeper_of(rule.readers, file) {
                        report.left.push(left("reader", keeper.unsure.clone().unwrap_or_default()));
                    } else if let Err(problem) = (rule.discard)(file) {
                        report.left.push(left("failed", problem));
                    } else {
                        report.moved += 1;
                    }
                }
            }
            Ok(Err(duplicate)) => report.duplicates.push(duplicate),
            Err(problem) => report.failed.push(problem),
        }
        progress(n + 1, groups.len());
    }
    // The new folders alone are read into the index (their thumbnails made), and their books
    // sent back.
    if !folders.is_empty() {
        index::read_places(library, data, &folders, &[])?;
        for folder in &folders {
            if let Some(book) = index::book_at(data, folder)? {
                report.added.push(book.id);
                report.books.push(book);
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bookfile::tests::{MORT_OPF, png, write_epub};

    #[test]
    fn adds_books_once() {
        let tmp = std::env::temp_dir().join(format!("armarius-add-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("Downloads"));
        // an empty folder becomes an empty library; a folder with other things in it does not
        fs::create_dir_all(tmp.join("photos")).unwrap();
        fs::write(tmp.join("photos/holiday.jpg"), b"x").unwrap();
        assert_eq!(crate::folder::open(&data, &tmp.join("photos"), 0).unwrap_err().code, "targetNotEmpty");
        let view = crate::folder::open(&data, &library, 0).unwrap();
        assert_eq!((view.folder.as_str(), view.books), (library.to_string_lossy().as_ref(), 0));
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
        // the books added are sent back, as the window shows them
        assert_eq!(report.books.iter().map(|b| b.id).collect::<Vec<_>>(), report.added);
        assert_eq!(report.books.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), vec!["Mort", "Sourcery"]);
        assert_eq!(report.books[0].path, "Terry Pratchett/Mort");
        assert!(report.books[0].has_cover && report.books[0].thumb.as_ref().is_some_and(|t| crate::library::thumbs_dir(&data).join(t).is_file()));

        // the same files again: nothing is added, and the user is told which book they are
        let again = add(&library, &data, &[inbox.join("download (3).epub"), inbox.join("more")], 1_795_429_900, |_, _| {}).unwrap();
        assert_eq!((again.added.len(), again.duplicates.len()), (0, 2));
        assert_eq!(again.duplicates[0].detail, "Mort");
        assert!(again.books.is_empty());
        assert_eq!(index::load(&data).unwrap().len(), 2);

        // another book with the same title and author gets its own folder
        fs::write(inbox.join("Mort - Terry Pratchett.azw3"), b"another edition").unwrap();
        let third = add(&library, &data, &[inbox.join("Mort - Terry Pratchett.azw3")], 1_795_430_000, |_, _| {}).unwrap();
        assert_eq!(third.added.len(), 1);
        assert!(library.join("Terry Pratchett/Mort (2)/Mort - Terry Pratchett.azw3").is_file());

        // the library's own folder is never taken as a source
        let own = add(&library, &data, std::slice::from_ref(&library), 1_795_430_100, |_, _| {}).unwrap();
        assert_eq!((own.added.len(), own.duplicates.len(), own.ignored), (0, 0, 0));
        // opening the folder again (from another device, say) finds the same books
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&data);
        assert_eq!(crate::folder::open(&data, &library, 0).unwrap().books, 3);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn an_adding_reads_its_own_folders_alone() {
        let tmp = std::env::temp_dir().join(format!("armarius-add-alone-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("Downloads"));
        crate::folder::open(&data, &library, 0).unwrap();
        fs::create_dir_all(&inbox).unwrap();
        fs::write(inbox.join("Mort - Terry Pratchett.epub"), b"a book").unwrap();
        let first = add(&library, &data, &[inbox.join("Mort - Terry Pratchett.epub")], 0, |_, _| {}).unwrap();
        assert_eq!(first.added.len(), 1);

        // a book put in the folder by another hand, which the index has not read (nothing watches
        // the folder here); and a folder of the name the next book would take, not a book
        let by_hand = library.join("Terry Pratchett/Eric");
        fs::create_dir_all(&by_hand).unwrap();
        Card { format: crate::folder::card::CARD_FORMAT, id: "by-hand".into(), title: "Eric".into(), authors: vec!["Terry Pratchett".into()], ..Default::default() }.write(&by_hand).unwrap();
        fs::create_dir_all(library.join("Terry Pratchett/Sourcery")).unwrap();
        fs::write(inbox.join("Sourcery - Terry Pratchett.mobi"), b"another book").unwrap();
        fs::write(inbox.join("again.epub"), b"a book").unwrap();
        let second = add(&library, &data, &[inbox.join("Sourcery - Terry Pratchett.mobi"), inbox.join("again.epub")], 0, |_, _| {}).unwrap();
        // the new book only: its folder is read, not the library's
        assert_eq!((second.added.len(), second.duplicates.len()), (1, 1));
        assert_eq!(second.duplicates[0].detail, "Mort");
        assert_eq!(second.books[0].path, "Terry Pratchett/Sourcery (2)");
        let known: Vec<String> = index::load(&data).unwrap().into_iter().map(|b| b.title).collect();
        assert_eq!(known.len(), 2, "the book put by hand is not read by an adding: {known:?}");
        // the book just added is known by its content at the next adding
        let third = add(&library, &data, &[inbox.join("Sourcery - Terry Pratchett.mobi")], 0, |_, _| {}).unwrap();
        assert_eq!(third.duplicates.len(), 1);

        // an index lost (deleted, or set aside) is read whole first: the duplicates are found in it
        index::close(&data);
        fs::remove_file(index::index_path(&data)).unwrap();
        fs::write(inbox.join("Mort again.epub"), b"a book").unwrap();
        let after = add(&library, &data, &[inbox.join("Mort again.epub")], 0, |_, _| {}).unwrap();
        assert_eq!((after.added.len(), after.duplicates.len()), (0, 1));
        assert_eq!(index::load(&data).unwrap().len(), 3);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn moves_books_into_the_library() {
        let tmp = std::env::temp_dir().join(format!("armarius-move-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("Downloads"), tmp.join("reader"));
        crate::folder::open(&data, &library, 0).unwrap();
        fs::create_dir_all(inbox.join("more")).unwrap();
        fs::create_dir_all(&reader).unwrap();
        write_epub(&inbox.join("download (3).epub"), MORT_OPF, None);
        fs::write(inbox.join("download (3).pdf"), b"the same book, as a PDF").unwrap();
        fs::write(inbox.join("more/Sourcery - Terry Pratchett.mobi"), b"another book").unwrap();
        fs::write(inbox.join("more/Stuck - Nobody.epub"), b"a file that will not go").unwrap();
        fs::write(inbox.join("more/notes.md"), b"not a book").unwrap();
        fs::write(reader.join("Eric - Terry Pratchett.epub"), b"a book read on the reader").unwrap();

        // counting first changes nothing
        let readers = [Keeper { root: reader.clone(), unsure: None }];
        let seen = |paths: &[&Path], binless: &dyn Fn(&Path) -> bool| {
            let look = look_with(&library, &paths.iter().map(|p| p.to_path_buf()).collect::<Vec<_>>(), &readers, binless);
            (look.books, look.folders, look.staying)
        };
        assert_eq!(seen(&[&inbox], &|_| false), (3, 1, 0));
        assert_eq!(seen(&[&inbox.join("download (3).epub")], &|_| false), (1, 0, 0));
        // … and says which books will still be where they are: all of them on an e-reader, some
        // when folders of two places are given, those of a disk with no recycle bin
        assert_eq!(seen(&[&reader], &|_| false), (1, 1, 1));
        assert_eq!(seen(&[&inbox, &reader], &|_| false), (4, 2, 1));
        assert_eq!(seen(&[&inbox], &|dir| dir.ends_with("more")), (3, 1, 2));
        assert!(inbox.join("download (3).epub").is_file());

        // taken away for good here: a test leaves nothing in the system's recycle bin
        let take = |file: &Path| if file.ends_with("Stuck - Nobody.epub") { Err("in use".to_string()) } else { fs::remove_file(file).map_err(|e| e.to_string()) };
        let rule = Originals { readers: &readers, discard: &take };
        let report = add_with(&library, &data, &[inbox.clone(), reader.clone()], Some(&rule), 1_795_429_800, |_, _| {}).unwrap();
        assert_eq!((report.added.len(), report.failed.len(), report.ignored, report.moved), (4, 0, 1, 3));
        // each book is in its place, both formats of the first one together
        let dir = library.join("Terry Pratchett/Mort");
        assert_eq!(fs::read(dir.join("Mort - Terry Pratchett.pdf")).unwrap(), b"the same book, as a PDF");
        assert!(dir.join("Mort - Terry Pratchett.epub").is_file());
        assert_eq!(fs::read(library.join("Terry Pratchett/Sourcery/Sourcery - Terry Pratchett.mobi")).unwrap(), b"another book");
        // … and no longer where it was
        assert!(!inbox.join("download (3).epub").exists() && !inbox.join("download (3).pdf").exists());
        assert!(!inbox.join("more/Sourcery - Terry Pratchett.mobi").exists());
        // what is not a book is not touched
        assert!(inbox.join("more/notes.md").is_file());
        // an e-reader keeps its books; an original that will not go is said to be still there
        assert!(reader.join("Eric - Terry Pratchett.epub").is_file());
        assert!(library.join("Terry Pratchett/Eric/Eric - Terry Pratchett.epub").is_file());
        assert!(inbox.join("more/Stuck - Nobody.epub").is_file() && library.join("Nobody/Stuck/Stuck - Nobody.epub").is_file());
        let mut left: Vec<(&str, &str)> = report.left.iter().map(|l| (l.reason, l.detail.as_str())).collect();
        left.sort_unstable();
        assert_eq!(left, vec![("failed", "in use"), ("reader", "")]);

        // a file the library already has is not added, and stays where it is
        fs::write(inbox.join("again.mobi"), b"another book").unwrap();
        let again = add_with(
            &library,
            &data,
            std::slice::from_ref(&inbox),
            Some(&Originals { readers: &readers, discard: &|f: &Path| fs::remove_file(f).map_err(|e| e.to_string()) }),
            1_795_429_900,
            |_, _| {},
        )
        .unwrap();
        assert_eq!((again.added.len(), again.duplicates.len(), again.moved, again.left.len()), (0, 2, 0, 0));
        assert!(inbox.join("again.mobi").is_file() && inbox.join("more/Stuck - Nobody.epub").is_file());
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn an_original_the_bin_does_not_take_stays() {
        let tmp = std::env::temp_dir().join(format!("armarius-add-bin-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let file = tmp.join("Mort - Terry Pratchett.epub");
        fs::write(&file, b"the only copy outside the library").unwrap();

        // a disk without a bin: what the system says is passed on, and the file is not touched
        assert_eq!(to_bin(&file, &|_| Err("no recycle bin on this disk".into())), Err("no recycle bin on this disk".to_string()));
        assert_eq!(fs::read(&file).unwrap(), b"the only copy outside the library");
        // a bin that says yes and takes nothing is not believed
        assert!(to_bin(&file, &|_| Ok(())).is_err());
        assert!(file.is_file());
        // a bin that takes the file (deleted here: a test leaves nothing in the system's bin)
        assert_eq!(to_bin(&file, &|f| fs::remove_file(f).map_err(|e| e.to_string())), Ok(()));
        assert!(!file.exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_file_that_names_a_series_and_no_number_gives_none() {
        let named = |index: Option<f64>| FileMeta { title: "Undeath Ascendant".into(), series: Some("Warhammer Chronicles".into()), series_index: index, ..Default::default() };
        // (the book is not made the first of its series; a number the file says is believed, a 1 too)
        assert_eq!(card_from_file(&named(None), 0).series, Some(SeriesRef { name: "Warhammer Chronicles".into(), index: None }));
        assert_eq!(card_from_file(&named(Some(1.0)), 0).series.unwrap().index, Some(1.0));
        assert_eq!(card_from_file(&named(Some(0.0)), 0).series.unwrap().index, Some(0.0));
    }
}
