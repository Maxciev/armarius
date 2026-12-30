//! Names of folders and files in a library: readable, and valid on every system and sync service.
//!
//! And every folder renamed at once (`plan`, then `rename_all`): each book's folder becomes
//! `Author/Title`, as an adding names it, without the number calibre puts after a title
//! (`Mort (123)`). A book keeps all that is known by its card's id: its number in the index, its
//! thumbnail, its shelves, its place on each e-reader, its reading; and what is in its folder
//! (its files, its earlier cards in `history/`) moves with it, in one rename. The index is told
//! each folder's new name; it does not read the library again.

use super::card::CARD_FILE;
use super::undo::Way;
use super::{index, lock};
use crate::calibre::Book;
use crate::durable;
use crate::error::AppResult;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use unicode_normalization::UnicodeNormalization;

/// Longest author folder, book folder and file name (in characters). Short enough for the whole
/// path to stay under the 260 characters some Windows tools and sync services still require.
pub const MAX_AUTHOR: usize = 40;
pub const MAX_TITLE: usize = 60;
const MAX_FILE_TITLE: usize = 50;
const MAX_FILE_AUTHOR: usize = 30;

/// The same names in bytes, on every system: Linux holds a name to 255 bytes, where Windows and
/// macOS count its characters, and a library goes from one to the other. A letter is one byte in
/// English, two in Russian, Greek, Arabic or Hebrew, three in Chinese, Japanese or Korean, four
/// for the rarest. What Armarius puts after a name counts too: a number (` (2)`) or what the
/// system's bin adds (`.trashinfo`) after a folder's…
const MAX_BYTES: usize = 230;
/// … a number, the extension (`.kepub.epub`) and what a file being written ends with
/// (`.1234567-12345.part`, see `durable`) after a file's: `Title - Author` is 213 bytes at most.
const MAX_FILE_TITLE_BYTES: usize = 130;
const MAX_FILE_AUTHOR_BYTES: usize = 80;

const RESERVED: [&str; 22] =
    ["con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9"];

/// One path component: no character a file system or a sync service refuses, no trailing dot or
/// space, never empty. Letters of every script are kept as they are. At most `max` characters, and
/// no more bytes than Linux holds a name to (`MAX_BYTES`).
pub fn clean(text: &str, max: usize) -> String {
    clean_within(text, max, MAX_BYTES)
}

/// `clean`, in at most `bytes` bytes (in UTF-8), never cut inside a letter.
fn clean_within(text: &str, max: usize, bytes: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.nfc() {
        let c = match c {
            '<' | '>' | '"' | '|' | '?' | '*' => continue,
            ':' | '/' | '\\' => ' ',
            c if c.is_control() => ' ',
            c => c,
        };
        if c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    let mut held = 0;
    let mut out: String = out
        .chars()
        .take(max)
        .take_while(|c| {
            held += c.len_utf8();
            held <= bytes
        })
        .collect();
    while out.ends_with(['.', ' ']) {
        out.pop();
    }
    let out = out.trim_start_matches(['.', ' ']).to_string();
    if out.is_empty() {
        return "Unknown".to_string();
    }
    // "CON", "NUL.txt"… are devices on Windows, not files
    let stem = out.split('.').next().unwrap_or("").to_lowercase();
    if RESERVED.contains(&stem.as_str()) {
        return format!("{out}_");
    }
    out
}

/// Two names that the same folder cannot both hold on Windows or macOS.
pub fn key(path: &str) -> String {
    path.nfc().collect::<String>().to_lowercase().replace('\\', "/")
}

pub fn author_dir(authors: &[String]) -> String {
    clean(authors.first().map(String::as_str).unwrap_or(""), MAX_AUTHOR)
}

/// The book's folder, relative to the library (`Author/Title`), not yet in `taken`.
/// A second book with the same author and title gets `Title (2)`.
pub fn book_dir(authors: &[String], title: &str, taken: &HashSet<String>) -> String {
    let author = author_dir(authors);
    let title = clean(title, MAX_TITLE);
    let mut rel = format!("{author}/{title}");
    let mut n = 2;
    while taken.contains(&key(&rel)) {
        rel = format!("{author}/{title} ({n})");
        n += 1;
    }
    rel
}

/// A book file's name without its extension: `Title - Author`.
pub fn file_stem(authors: &[String], title: &str) -> String {
    let title = clean_within(title, MAX_FILE_TITLE, MAX_FILE_TITLE_BYTES);
    match authors.first() {
        Some(author) if !author.trim().is_empty() => format!("{title} - {}", clean_within(author, MAX_FILE_AUTHOR, MAX_FILE_AUTHOR_BYTES)),
        _ => title,
    }
}

// ---------------------------------------------------------------- Every folder renamed

/// Why a folder cannot be renamed: the whole path of a file in it would be too long for the
/// systems and sync services that stop at 260 characters…
pub const TOO_LONG: &str = "tooLong";
/// … two books would take one name, or the name is taken by a folder that stays…
pub const SAME_NAME: &str = "sameName";
/// … the system refuses it: a file of it is open in another program.
pub const IN_USE: &str = "inUse";
/// How many folders in use are waited for a moment each, when every folder is renamed.
const HELD_MOST: usize = 30;

/// The longest path the folders are kept under, in characters (see `MAX_AUTHOR`).
const MAX_PATH: usize = 259;
/// How many folders the index is told of at once, and how many examples the plan gives.
const BATCH: usize = 200;
const EXAMPLES: usize = 10;

/// One folder renamed, or to be.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    pub id: i64,
    pub title: String,
    pub from: String,
    pub to: String,
}

/// A folder that cannot be renamed, and why (`TOO_LONG`, `SAME_NAME`, `IN_USE`, or what the
/// system said).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Cannot {
    #[serde(flatten)]
    pub book: Move,
    pub why: String,
}

/// What renaming every folder would do, before anything is done.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// Books in the library.
    pub books: usize,
    /// Folders that would take another name.
    pub folders: usize,
    /// Ten of them.
    pub examples: Vec<Move>,
    /// Those that cannot, and why.
    pub cannot: Vec<Cannot>,
    /// calibre's database is in the folder: calibre would no longer find the books renamed.
    pub calibre: bool,
}

/// What renaming every folder did.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Renamed {
    pub renamed: usize,
    pub cannot: Vec<Cannot>,
    /// Stopped before the last: what is renamed stays renamed (Ctrl+Z takes it back).
    pub stopped: bool,
}

/// The folder a book's card asks for: `Author/Title`, without a number.
pub fn wanted(authors: &[String], title: &str) -> String {
    format!("{}/{}", author_dir(authors), clean(title, MAX_TITLE))
}

/// The longest path of a file under `dir`, from `dir`, in characters (with the separator).
fn longest_inside(dir: &Path) -> usize {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().chars().count() + 1;
            if entry.file_type().is_ok_and(|t| t.is_dir()) { name + longest_inside(&entry.path()) } else { name }
        })
        .max()
        .unwrap_or(0)
}

/// The folders to rename, in an order each finds its name free (a folder whose name another
/// wants goes first), and those that cannot be.
fn moves(library: &Path, books: &[Book]) -> (Vec<Move>, Vec<Cannot>) {
    let root = library.to_string_lossy().chars().count();
    let at: HashMap<String, i64> = books.iter().map(|b| (key(&b.path), b.id)).collect();
    let mut wanting: HashMap<String, Vec<Move>> = HashMap::new();
    for book in books {
        let to = wanted(&book.authors, &book.title);
        // (a folder named as it should be but for its case is renamed: Windows says it is the same)
        if to != book.path {
            wanting.entry(key(&to)).or_default().push(Move { id: book.id, title: book.title.clone(), from: book.path.clone(), to });
        }
    }
    let mut cannot = Vec::new();
    let mut todo: HashMap<i64, Move> = HashMap::new();
    for (target, mut all) in wanting {
        // (a name held by a book of the index is looked at below: it may move away first)
        if all.len() > 1 {
            cannot.extend(all.drain(..).map(|book| Cannot { book, why: SAME_NAME.into() }));
            continue;
        }
        let one = all.remove(0);
        // a folder that is no book of the index (a stray, a folder with no card) keeps its name
        if !at.contains_key(&target) && library.join(&one.to).exists() && key(&one.from) != target {
            cannot.push(Cannot { book: one, why: SAME_NAME.into() });
            continue;
        }
        let longer = one.to.chars().count().saturating_sub(one.from.chars().count());
        if longer > 0 && root + 1 + one.to.chars().count() + longest_inside(&library.join(&one.from)).max(CARD_FILE.len() + 1) > MAX_PATH {
            cannot.push(Cannot { book: one, why: TOO_LONG.into() });
            continue;
        }
        todo.insert(one.id, one);
    }
    // a name taken by a book that does not move away stays taken, as far as that goes
    loop {
        let stuck: Vec<i64> = todo.values().filter(|m| key(&m.from) != key(&m.to)).filter(|m| at.get(&key(&m.to)).is_some_and(|holder| !todo.contains_key(holder))).map(|m| m.id).collect();
        if stuck.is_empty() {
            break;
        }
        for id in stuck {
            if let Some(book) = todo.remove(&id) {
                cannot.push(Cannot { book, why: SAME_NAME.into() });
            }
        }
    }
    // those whose name is free now first, then those whose name another frees, and so on
    let mut order = Vec::with_capacity(todo.len());
    let mut freed: HashSet<i64> = HashSet::new();
    while !todo.is_empty() {
        let ready: Vec<i64> = todo.values().filter(|m| key(&m.from) == key(&m.to) || at.get(&key(&m.to)).is_none_or(|holder| freed.contains(holder))).map(|m| m.id).collect();
        if ready.is_empty() {
            // a ring (two books that would swap names): none can go first
            cannot.extend(todo.drain().map(|(_, book)| Cannot { book, why: SAME_NAME.into() }));
            break;
        }
        let mut ready: Vec<Move> = ready.into_iter().filter_map(|id| todo.remove(&id)).collect();
        ready.sort_by(|a, b| a.from.cmp(&b.from));
        freed.extend(ready.iter().map(|m| m.id));
        order.extend(ready);
    }
    cannot.sort_by(|a, b| a.book.from.cmp(&b.book.from));
    (order, cannot)
}

/// What renaming every folder would do: how many folders, ten of them, those that cannot be
/// renamed and why. Nothing is changed. (A folder in use is known only when it is renamed.)
pub fn plan(library: &Path, data: &Path) -> AppResult<Plan> {
    let books = index::load(data)?;
    let (order, cannot) = moves(library, &books);
    let mut examples: Vec<Move> = order.iter().take(EXAMPLES).cloned().collect();
    examples.sort_by(|a, b| a.from.cmp(&b.from));
    Ok(Plan { books: books.len(), folders: order.len(), examples, cannot, calibre: library.join("metadata.db").is_file() })
}

/// Why the system refused a rename, in the words of `Cannot`.
fn refused(error: &std::io::Error) -> String {
    if durable::in_use(error) { IN_USE.to_string() } else { error.to_string() }
}

/// Renames one book's folder, `from` to `to`, its lock held: its folder goes in one rename, the
/// author's folder it leaves goes when it is empty. The index is not told (`index::moved` is).
/// `wait`: a file open in it is given a moment to be let go of (`durable::rename_folder`).
fn rename_one(library: &Path, uuid: &str, from: &str, to: &str, wait: bool) -> Result<(), String> {
    let _held = lock::hold([lock::book(uuid)]);
    let dir = library.join(from);
    if !dir.join(CARD_FILE).is_file() {
        return Err(format!("{from} is no longer there"));
    }
    let target = library.join(to);
    if target.exists() && key(from) != key(to) {
        return Err(SAME_NAME.into());
    }
    if let Some(author) = target.parent() {
        fs::create_dir_all(author).map_err(|e| refused(&e))?;
    }
    if let Err(e) = durable::rename_folder(&dir, &target, wait) {
        if let Some(author) = target.parent() {
            let _ = fs::remove_dir(author);
        }
        return Err(refused(&e));
    }
    // (the new name reaches the disk with the folder it is written in)
    #[cfg(not(windows))]
    for folder in [target.parent(), dir.parent()].into_iter().flatten() {
        let _ = fs::File::open(folder).and_then(|folder| folder.sync_all());
    }
    if let Some(author) = dir.parent()
        && key(&author.to_string_lossy()) != key(&target.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default())
    {
        let _ = fs::remove_dir(author);
    }
    Ok(())
}

/// One book's folder renamed, and the index told: a turn of Ctrl+Z (`undo.rs`).
pub(crate) fn move_book(library: &Path, data: &Path, id: i64, uuid: &str, from: &str, to: &str) -> Result<(), String> {
    let times = index::moving(data, &[id]).map_err(|e| e.detail)?;
    let done = rename_one(library, uuid, from, to, true);
    let moved: Vec<(i64, String)> = if done.is_ok() { vec![(id, to.to_string())] } else { vec![] };
    index::moved(data, &moved, &times).map_err(|e| e.detail)?;
    done
}

/// Renames every folder `Author/Title`, as `plan` says, in batches: the books of a batch are
/// marked in the index first (`index::moving`), so that a cut while they move leaves an index
/// that reads the folder at the next opening; each folder is renamed under its book's lock; then
/// the index is told their new names in one write. `cancel` stops it between two folders;
/// `progress` hears (done, in all). Each folder renamed is noted (a `Way::Folder`) for Ctrl+Z.
pub fn rename_all(library: &Path, data: &Path, cancel: &AtomicBool, progress: &dyn Fn(usize, usize), noted: &mut Vec<Way>) -> AppResult<Renamed> {
    let books = index::load(data)?;
    let uuid: HashMap<i64, String> = books.iter().filter_map(|b| Some((b.id, b.uuid.clone()?))).collect();
    let (order, cannot) = moves(library, &books);
    let mut done = Renamed { cannot, ..Default::default() };
    let total = order.len();
    progress(0, total);
    let mut seen = 0;
    // (a disk that refuses every folder is not waited for at each of thousands)
    let mut held = 0;
    for batch in order.chunks(BATCH) {
        if cancel.load(Ordering::SeqCst) {
            done.stopped = true;
            break;
        }
        let ids: Vec<i64> = batch.iter().map(|m| m.id).collect();
        let times = index::moving(data, &ids)?;
        super::cut_point();
        let mut moved = Vec::new();
        for (n, one) in batch.iter().enumerate() {
            if n > 0 && cancel.load(Ordering::SeqCst) {
                done.stopped = true;
                break;
            }
            let outcome = match uuid.get(&one.id) {
                Some(uuid) => rename_one(library, uuid, &one.from, &one.to, held < HELD_MOST),
                None => Err(format!("{} has no card's id in the index", one.from)),
            };
            match outcome {
                Ok(()) => {
                    moved.push((one.id, one.to.clone()));
                    noted.push(Way::Folder { id: one.id, book: uuid[&one.id].clone(), title: one.title.clone(), from: one.from.clone(), to: one.to.clone() });
                }
                Err(why) => {
                    held += usize::from(why == IN_USE);
                    done.cannot.push(Cannot { book: one.clone(), why });
                }
            }
            seen += 1;
            progress(seen, total);
            super::cut_point();
        }
        index::moved(data, &moved, &times)?;
        done.renamed += moved.len();
        super::cut_point();
        if done.stopped {
            break;
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_names_for_every_system() {
        assert_eq!(clean("Mort: a novel?", 60), "Mort a novel");
        assert_eq!(clean("  What / If\\ ", 60), "What If");
        assert_eq!(clean("Vol. 1...", 60), "Vol. 1");
        assert_eq!(clean("...", 60), "Unknown");
        assert_eq!(clean("CON", 60), "CON_");
        assert_eq!(clean("銀河英雄伝説", 60), "銀河英雄伝説");
        assert_eq!(clean("abcdef. ghi", 7), "abcdef");
        // decomposed accents are stored composed, so the same name is the same folder everywhere
        assert_eq!(clean("Be\u{301}lial", 60), "B\u{e9}lial");
    }

    #[test]
    fn numbers_books_with_the_same_name() {
        let authors = vec!["Terry Pratchett".to_string()];
        let mut taken = HashSet::new();
        let first = book_dir(&authors, "Mort", &taken);
        assert_eq!(first, "Terry Pratchett/Mort");
        taken.insert(key(&first));
        // case does not make a different folder on Windows
        assert_eq!(book_dir(&authors, "MORT", &taken), "Terry Pratchett/MORT (2)");
        assert_eq!(file_stem(&authors, "Mort"), "Mort - Terry Pratchett");
        assert_eq!(file_stem(&[], "Mort"), "Mort");
    }

    /// Linux holds a name to 255 bytes: the longest names Armarius gives, in the scripts whose
    /// letters take the most, with all that is put after them. Before session 70 of the audit, a
    /// file being written had some 265 bytes in Japanese, and Linux refused it.
    #[test]
    fn a_name_is_held_to_what_linux_takes() {
        // (1 to 4 bytes a letter)
        for letter in ["a", "é", "д", "ש", "ع", "語", "책", "𠮷"] {
            let (authors, title) = (vec![letter.repeat(300)], letter.repeat(300));
            let stem = file_stem(&authors, &title);
            // the longest number a program has on Linux, and more files than a session writes
            let writing = format!("{stem} (99).kepub.epub.4194304-9999999{}", crate::durable::PART);
            assert!(writing.len() <= 255, "{letter}: {} bytes", writing.len());
            for part in wanted(&authors, &title).split('/') {
                assert!(format!("{part} (999).2.trashinfo").len() <= 255, "{letter}: {} bytes", part.len());
            }
            // enough is left to tell a book by
            assert!(stem.chars().count() >= 32 + 3 + 20, "{letter}: {stem}");
        }
        // nothing changes for the names that fit: English, French, Russian at their longest
        for letter in ["a", "é", "д"] {
            assert_eq!(file_stem(&[letter.repeat(300)], &letter.repeat(300)), format!("{} - {}", letter.repeat(MAX_FILE_TITLE), letter.repeat(MAX_FILE_AUTHOR)));
        }
        // never inside a letter, and no space left at the cut
        assert_eq!(clean_within("日本語", 60, 7), "日本");
        assert_eq!(clean_within("日本 語", 60, 8), "日本");
    }

    /// The same on the disk: a book whose title and author are the longest, in Japanese, comes in,
    /// changes its title, and its folder and its file take the new name.
    #[test]
    fn a_book_of_the_longest_japanese_name_is_written_and_renamed() {
        let tmp = std::env::temp_dir().join(format!("armarius-bytes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        crate::folder::open(&data, &library, 0).unwrap();
        let opf =
            crate::bookfile::tests::MORT_OPF.replace("<dc:title>Mort</dc:title>", &format!("<dc:title>{}</dc:title>", "銀河英雄伝説".repeat(12))).replace("Terry Pratchett", &"田中芳樹".repeat(12));
        crate::bookfile::tests::write_epub(&inbox.join("a.epub"), &opf, None);
        let report = crate::folder::add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        assert_eq!(report.added.len(), 1, "{report:?}");
        let book = index::load(&data).unwrap().remove(0);
        assert_eq!(book.title.chars().count(), 72);
        let files = |folder: &str| fs::read_dir(library.join(folder)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".epub")).collect::<Vec<_>>();
        assert_eq!(files(&book.path), [format!("{}.epub", file_stem(&book.authors, &book.title))]);
        // the title changed
        let mut open = crate::folder::card::Open::at(&library.join(&book.path)).unwrap();
        let title = "책".repeat(80);
        let folder = crate::folder::apply::tidy(&library, &data, &book.path, &mut open, |card| card.title = title.clone()).unwrap();
        drop(open);
        assert_eq!(folder, wanted(&book.authors, &title));
        assert_eq!(files(&folder), [format!("{}.epub", file_stem(&book.authors, &title))]);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A library whose books are in folders named as calibre names them (`Title (12)`), as a
    /// library taken over from calibre in place has them.
    fn calibre_named(name: &str, titles: &[(&str, &str)]) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
        let tmp = std::env::temp_dir().join(format!("armarius-rename-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        crate::folder::open(&data, &library, 0).unwrap();
        for (n, (title, author)) in titles.iter().enumerate() {
            fs::write(inbox.join(format!("{title} - {author}.mobi")), format!("book {n}")).unwrap();
        }
        crate::folder::add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        for (n, book) in index::load(&data).unwrap().into_iter().enumerate() {
            let (author, title) = book.path.split_once('/').unwrap();
            let title = title.split(" (").next().unwrap();
            fs::rename(library.join(&book.path), library.join(format!("{author}/{title} ({})", 10 + n))).unwrap();
        }
        index::scan(&library, &data, |_, _| {}).unwrap();
        (tmp, library, data)
    }

    #[test]
    fn every_folder_renamed_keeps_each_book_and_comes_back() {
        let (tmp, library, data) = calibre_named("all", &[("Mort", "Terry Pratchett"), ("Eric", "Terry Pratchett"), ("Dune", "Frank Herbert"), ("Emma", "Jane Austen")]);
        let before = index::load(&data).unwrap();
        let thumbs: Vec<(Option<String>, Option<String>)> = before.iter().map(|b| (b.uuid.clone(), b.thumb.clone())).collect();
        fs::write(library.join("metadata.db"), b"calibre's own file").unwrap();

        let plan = plan(&library, &data).unwrap();
        assert_eq!((plan.books, plan.folders, plan.cannot.len(), plan.calibre), (4, 4, 0, true));
        assert_eq!(plan.examples.iter().map(|m| m.to.as_str()).collect::<Vec<_>>(), ["Frank Herbert/Dune", "Jane Austen/Emma", "Terry Pratchett/Eric", "Terry Pratchett/Mort"]);
        // nothing changed yet
        assert_eq!(index::load(&data).unwrap(), before);

        let cancel = AtomicBool::new(false);
        let told = std::sync::Mutex::new(Vec::new());
        let mut ways = Vec::new();
        let done = rename_all(&library, &data, &cancel, &|d, t| told.lock().unwrap().push((d, t)), &mut ways).unwrap();
        assert_eq!((done.renamed, done.cannot.len(), done.stopped, ways.len()), (4, 0, false, 4));
        assert_eq!(told.lock().unwrap().last(), Some(&(4, 4)));
        let after = index::load(&data).unwrap();
        // the same books, under the same numbers, with the same thumbnails, in their new folders
        assert_eq!(after.iter().map(|b| (b.uuid.clone(), b.thumb.clone())).collect::<Vec<_>>(), thumbs);
        assert_eq!(after.iter().map(|b| b.id).collect::<Vec<_>>(), before.iter().map(|b| b.id).collect::<Vec<_>>());
        for book in &after {
            assert_eq!(book.path, wanted(&book.authors, &book.title));
            assert_eq!(crate::folder::card::Card::read(&library.join(&book.path)).unwrap().id, *book.uuid.as_ref().unwrap());
        }
        // the index was told, not made to read: nothing marked to be read, and a reading finds it as it is
        assert!(!index::stale(&data));
        assert_eq!(index::read_places(&library, &data, &[], &["Terry Pratchett".to_string(), "Frank Herbert".to_string()]).unwrap().books, vec![]);
        // calibre's file is not touched; no folder is left empty
        assert_eq!(fs::read(library.join("metadata.db")).unwrap(), b"calibre's own file");
        assert_eq!(fs::read_dir(library.join("Terry Pratchett")).unwrap().count(), 2);

        // Ctrl+Z: each folder its earlier name
        crate::folder::undo::record(&data, &library, crate::folder::undo::What { kind: crate::folder::undo::Kind::Rename, count: 4, name: String::new() }, ways, 0).unwrap();
        let bins = crate::folder::undo::Bins { take: &|_| Err("no".into()), restore: &|_| Err("no".into()) };
        let back = crate::folder::undo::turn(&library, &data, None, true, 0, &cancel, &|_, _| {}, &bins).unwrap();
        assert_eq!((back.count, back.left.len()), (4, 0));
        assert_eq!(index::load(&data).unwrap().iter().map(|b| b.path.clone()).collect::<Vec<_>>(), before.iter().map(|b| b.path.clone()).collect::<Vec<_>>());
        assert!(before.iter().all(|b| library.join(&b.path).join(CARD_FILE).is_file()));
        // a library that opens again, read from scratch, finds the same books
        index::close(&data);
        let _ = fs::remove_dir_all(&data);
        assert_eq!(crate::folder::open(&data, &library, 0).unwrap().books, 4);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn what_cannot_be_renamed_is_said_with_why() {
        let (tmp, library, data) = calibre_named("cannot", &[("Mort", "Terry Pratchett"), ("Eric", "Terry Pratchett"), ("Dune", "Frank Herbert"), ("Emma", "Jane Austen")]);
        let books = index::load(&data).unwrap();
        let path = |title: &str| books.iter().find(|b| b.title == title).unwrap().path.clone();
        // two books that would take one name: a second Mort, its card changed by hand
        let eric = library.join(path("Eric"));
        let mut card = crate::folder::card::Card::read(&eric).unwrap();
        card.title = "Mort".into();
        card.write(&eric).unwrap();
        // a folder in the way that is no book
        fs::create_dir_all(library.join("Jane Austen/Emma")).unwrap();
        // a file whose path would be too long once its folder is renamed `Frank Herbert/Dune`
        // (in a folder of a shorter name than it would take: a calibre number only makes it shorter)
        let dune = library.join("F/D");
        fs::create_dir_all(library.join("F")).unwrap();
        fs::rename(library.join(path("Dune")), &dune).unwrap();
        let room = MAX_PATH - library.to_string_lossy().chars().count() - "/Frank Herbert/Dune/".len();
        fs::write(dune.join(format!("{}.txt", "x".repeat(room - 2))), b"notes").unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();

        let plan = plan(&library, &data).unwrap();
        let why: Vec<(String, String)> = plan.cannot.iter().map(|c| (c.book.title.clone(), c.why.clone())).collect();
        assert_eq!(plan.folders, 0, "{plan:?}");
        assert_eq!(why, [("Dune".to_string(), TOO_LONG.to_string()), ("Emma".into(), SAME_NAME.into()), ("Mort".into(), SAME_NAME.into()), ("Mort".into(), SAME_NAME.into())]);
        let cancel = AtomicBool::new(false);
        let done = rename_all(&library, &data, &cancel, &|_, _| {}, &mut Vec::new()).unwrap();
        assert_eq!((done.renamed, done.cannot.len()), (0, 4));
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A file of the book's opened now, and let go of after `ms`.
    fn read_for(file: &Path, ms: u64) -> std::thread::JoinHandle<()> {
        let held = fs::File::open(file).unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            drop(held);
        })
    }

    /// Windows gives no folder another name while a file in it is read: a cover read for its
    /// thumbnail, a file looked at by an antivirus. That lasts a moment, and the folder kept its
    /// old name for good.
    #[test]
    fn a_folder_whose_cover_is_read_for_a_moment_gets_its_name() {
        let (tmp, library, data) = calibre_named("read", &[("Mort", "Terry Pratchett"), ("Dune", "Frank Herbert")]);
        let books = index::load(&data).unwrap();
        let mort = books.iter().find(|b| b.title == "Mort").unwrap();
        let dir = library.join(&mort.path);
        fs::write(dir.join("cover.jpg"), b"a cover").unwrap();
        // every folder renamed
        let reading = read_for(&dir.join("cover.jpg"), 100);
        let done = rename_all(&library, &data, &AtomicBool::new(false), &|_, _| {}, &mut Vec::new()).unwrap();
        reading.join().unwrap();
        assert_eq!((done.renamed, done.cannot.len()), (2, 0), "{:?}", done.cannot);
        // the title edited
        let folder = index::by_id(&data, mort.id).unwrap().unwrap().folder;
        let mut open = crate::folder::card::Open::at(&library.join(&folder)).unwrap();
        let reading = read_for(&library.join(&folder).join("cover.jpg"), 100);
        let named = crate::folder::apply::tidy(&library, &data, &folder, &mut open, |card| card.title = "Mort, again".into()).unwrap();
        reading.join().unwrap();
        assert_eq!(named, "Terry Pratchett/Mort, again");
        assert!(library.join(&named).join(CARD_FILE).is_file() && !library.join(&folder).exists());
        // read all the while: the folder keeps its name, and that is not waited for long
        #[cfg(windows)]
        {
            let held = fs::File::open(library.join(&named).join("cover.jpg")).unwrap();
            let mut open = crate::folder::card::Open::at(&library.join(&named)).unwrap();
            let started = std::time::Instant::now();
            assert_eq!(crate::folder::apply::tidy(&library, &data, &named, &mut open, |card| card.title = "Mort".into()).unwrap(), named);
            assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
            drop(held);
        }
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_in_use_is_left_and_said() {
        use std::os::windows::fs::OpenOptionsExt;
        let (tmp, library, data) = calibre_named("in-use", &[("Mort", "Terry Pratchett"), ("Dune", "Frank Herbert")]);
        let books = index::load(&data).unwrap();
        let mort = books.iter().find(|b| b.title == "Mort").unwrap();
        let file = fs::read_dir(library.join(&mort.path)).unwrap().flatten().find(|e| e.file_name().to_string_lossy().ends_with(".mobi")).unwrap().path();
        // opened by another program that shares it with no one
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
        let cancel = AtomicBool::new(false);
        let done = rename_all(&library, &data, &cancel, &|_, _| {}, &mut Vec::new()).unwrap();
        drop(held);
        assert_eq!(done.renamed, 1);
        assert_eq!(done.cannot.iter().map(|c| (c.book.title.as_str(), c.why.as_str())).collect::<Vec<_>>(), [("Mort", IN_USE)]);
        // it is where it was, and the index says so
        assert_eq!(index::by_id(&data, mort.id).unwrap().unwrap().folder, mort.path);
        assert!(library.join(&mort.path).join(CARD_FILE).is_file());
        assert!(!index::stale(&data));
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_name_freed_by_another_is_taken_after_it() {
        // Mort sits where Eric's card wants to go, and wants another name itself
        let (tmp, library, data) = calibre_named("order", &[("Mort", "Terry Pratchett"), ("Eric", "Terry Pratchett")]);
        let books = index::load(&data).unwrap();
        let (mort, eric) = (books.iter().find(|b| b.title == "Mort").unwrap(), books.iter().find(|b| b.title == "Eric").unwrap());
        fs::rename(library.join(&mort.path), library.join("Terry Pratchett/Eric")).unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();
        let done = rename_all(&library, &data, &AtomicBool::new(false), &|_, _| {}, &mut Vec::new()).unwrap();
        assert_eq!((done.renamed, done.cannot.len()), (2, 0), "{:?}", done.cannot);
        assert_eq!(index::by_id(&data, mort.id).unwrap().unwrap().folder, "Terry Pratchett/Mort");
        assert_eq!(index::by_id(&data, eric.id).unwrap().unwrap().folder, "Terry Pratchett/Eric");
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }
}
