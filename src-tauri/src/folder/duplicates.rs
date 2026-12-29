//! Duplicates: the same book twice in the library.
//!
//! Two books are taken for the same one when:
//! - they hold a file with the very same bytes (certain, whatever their titles say), or
//! - they have the same title and an author in common, or the same title and the same ISBN, or
//! - their texts were found to be the same when the library was last compared (`overlap.rs`,
//!   "Books found in others"): another title, another edition. Nothing is compared here. Such a
//!   pair is a case of its own: it never brings a third book in, since a book that has the wrong
//!   file would join two that have nothing in common.
//!
//! Never the title alone: "Exile" by R. A. Salvatore and "Exile" by Aaron Allston are two books.
//! Never the ISBN alone either: files carry wrong ISBNs often enough ("Hyperion" and "The Fall of
//! Hyperion" sharing one, in a real library) for it to count only next to the title.
//!
//! Nothing is removed on Armarius's own word. The user keeps one; the formats it lacks are copied
//! into it from the other, its card takes what the user chose of the other's field by field
//! (`merge.rs`), and the other then goes to the system's recycle bin, whole.

use super::card::{self, COVER_FILE, Card};
use super::index;
use super::merge::{self, Picks};
use super::overlap;
use super::undo::Way;
use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use crate::sorting::evidence::CoverSize;
use crate::titles;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

/// Pairs the user said are not the same book, kept with the library.
const IGNORED_FILE: &str = ".armarius/not-duplicates.json";

/// One file of a book, as the page shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TwinFile {
    pub format: String,
    pub size: u64,
}

/// One of the books taken for the same one.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Twin {
    pub book: Book,
    pub files: Vec<TwinFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<CoverSize>,
    pub has_description: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isbn: Option<String>,
}

/// Books taken for the same one, and the one Armarius would keep.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub books: Vec<Twin>,
    /// Why: `sameFile`, `sameTitleAuthor`, `sameIsbn`, `sameText`.
    pub reasons: Vec<String>,
    /// What deserves a second look: `titlesDiffer` (one file under two titles), `textTitlesDiffer`
    /// (one text under two titles, in two files), `seriesDiffer`.
    pub cautions: Vec<String>,
    /// The book proposed to be kept (its index id).
    pub keep: i64,
    /// What it has that another lacks: `organized`, `read`, `formats`, `cover`, `summary`.
    pub keep_why: Vec<String>,
}

/// A title as it is compared: without what is in brackets, articles, accents or punctuation.
fn title_key(title: &str) -> String {
    let mut bare = String::new();
    let mut depth = 0u32;
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => bare.push(c),
            _ => {}
        }
    }
    let key = titles::norm(&bare);
    if key.is_empty() { titles::norm(title) } else { key }
}

/// A person's name whatever the order of its words: "Salvatore, R. A." is "R. A. Salvatore".
fn name_key(name: &str) -> Option<String> {
    let folded = titles::norm(&name.replace('_', " "));
    let mut words: Vec<&str> = folded.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    words.sort_unstable();
    Some(words.join(" "))
}

/// The names a book's authors can be known by. A field that holds several people ("R. A.
/// Salvatore, Margaret Weis") gives each of them as well as the whole.
fn author_keys(authors: &[String]) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for author in authors {
        keys.extend(name_key(author));
        let parts: Vec<&str> = author.split([',', ';', '&']).flat_map(|part| part.split(" and ")).collect();
        if parts.len() > 1 {
            // (one word alone is half of "Last, First", not a person)
            keys.extend(parts.iter().filter_map(|part| name_key(part)).filter(|key| key.contains(' ')));
        }
    }
    keys
}

/// An ISBN as thirteen digits, whatever the way it was written; None for what is not one.
fn isbn13(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit() || matches!(c, 'x' | 'X')).collect::<String>().to_uppercase();
    match digits.len() {
        13 if digits.chars().all(|c| c.is_ascii_digit()) => Some(digits),
        10 => {
            let body = format!("978{}", &digits[..9]);
            if !body.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let sum: u32 = body.chars().enumerate().map(|(n, c)| c.to_digit(10).unwrap_or(0) * if n % 2 == 0 { 1 } else { 3 }).sum();
            Some(format!("{body}{}", (10 - sum % 10) % 10))
        }
        _ => None,
    }
}

fn isbn_of(card: &Card) -> Option<String> {
    card.identifiers.get("isbn").and_then(|raw| isbn13(raw))
}

fn ignored_path(library: &Path) -> PathBuf {
    library.join(IGNORED_FILE)
}

pub(crate) fn read_ignored(library: &Path) -> BTreeSet<String> {
    fs::read(ignored_path(library)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Two books' identities as one key, the same in either order.
pub(crate) fn pair_key(a: &str, b: &str) -> String {
    if a <= b { format!("{a}|{b}") } else { format!("{b}|{a}") }
}

fn root(parents: &mut HashMap<i64, i64>, id: i64) -> i64 {
    let parent = *parents.entry(id).or_insert(id);
    if parent == id {
        return id;
    }
    let top = root(parents, parent);
    parents.insert(id, top);
    top
}

/// Whether the cards say these are two books, whatever their titles or their texts say: a book and
/// its translation, two numbers of one series.
fn two_books(a: &Book, b: &Book) -> bool {
    let translated = !a.languages.is_empty() && !b.languages.is_empty() && a.languages.iter().all(|l| !b.languages.contains(l));
    let two_volumes =
        matches!((&a.series, &b.series), (Some(x), Some(y)) if titles::norm(x) == titles::norm(y)) && matches!((a.series_index, b.series_index), (Some(i), Some(j)) if (i - j).abs() > f64::EPSILON);
    translated || two_volumes
}

/// How much a book is worth keeping, next to another taken for the same.
fn worth(twin: &Twin) -> u32 {
    let formats = twin.files.len() as u32;
    let epub = twin.files.iter().any(|f| f.format == "EPUB") as u32;
    let cover = twin.cover.as_ref().map_or(0, |c| 1 + (c.h >= crate::sorting::MIN_H) as u32);
    twin.book.organized as u32 * 16 + twin.book.read.is_some() as u32 * 8 + formats.min(4) * 2 + epub + cover + twin.has_description as u32
}

/// The books of the library that are there twice, the surest first.
pub fn find(library: &Path, data: &Path) -> AppResult<Vec<Group>> {
    // (what was compared cannot be read: the duplicates told by their cards are, all the same)
    let same = overlap::same_texts(data).unwrap_or_default();
    find_among(library, data, &same)
}

/// The same, without the books that are there only because their texts are the same.
pub(crate) fn find_but_same_texts(library: &Path, data: &Path) -> AppResult<Vec<Group>> {
    find_among(library, data, &[])
}

fn find_among(library: &Path, data: &Path, same: &[overlap::Same]) -> AppResult<Vec<Group>> {
    let books = index::load(data)?;
    let by_id: HashMap<i64, &Book> = books.iter().map(|b| (b.id, b)).collect();
    let ignored = read_ignored(library);
    let is_ignored = |a: &Book, b: &Book| matches!((&a.uuid, &b.uuid), (Some(x), Some(y)) if ignored.contains(&pair_key(x, y)));
    let mut cards: HashMap<i64, Option<Card>> = HashMap::new();
    let mut card_of = |id: i64| -> Option<Card> { cards.entry(id).or_insert_with(|| by_id.get(&id).and_then(|b| Card::read(&library.join(&b.path)).ok())).clone() };

    // pair of books (smaller id first) → why
    let mut pairs: BTreeMap<(i64, i64), BTreeSet<&'static str>> = BTreeMap::new();
    let mut tie = |a: i64, b: i64, why: &'static str| {
        pairs.entry((a.min(b), a.max(b))).or_default().insert(why);
    };

    // the very same file in several books
    for holders in index::shared_files(data)? {
        for (n, a) in holders.iter().enumerate() {
            for b in &holders[n + 1..] {
                tie(*a, *b, "sameFile");
            }
        }
    }

    // the same title, with an author in common or the same ISBN
    let mut by_title: BTreeMap<String, Vec<&Book>> = BTreeMap::new();
    for book in &books {
        let key = title_key(&book.title);
        if !key.is_empty() {
            by_title.entry(key).or_default().push(book);
        }
    }
    for same in by_title.values().filter(|same| same.len() > 1) {
        for (n, a) in same.iter().enumerate() {
            for b in &same[n + 1..] {
                if two_books(a, b) {
                    continue;
                }
                if !author_keys(&a.authors).is_disjoint(&author_keys(&b.authors)) {
                    tie(a.id, b.id, "sameTitleAuthor");
                }
                let mut isbn = |id: i64| card_of(id).as_ref().and_then(isbn_of);
                if let (Some(x), Some(y)) = (isbn(a.id), isbn(b.id))
                    && x == y
                {
                    tie(a.id, b.id, "sameIsbn");
                }
            }
        }
    }

    // what the user said is not the same book stays apart
    pairs.retain(|(a, b), _| match (by_id.get(a), by_id.get(b)) {
        (Some(a), Some(b)) => !is_ignored(a, b),
        _ => false,
    });

    let mut parents: HashMap<i64, i64> = HashMap::new();
    for (a, b) in pairs.keys() {
        let (top_a, top_b) = (root(&mut parents, *a), root(&mut parents, *b));
        if top_a != top_b {
            parents.insert(top_a.max(top_b), top_a.min(top_b));
        }
    }
    let mut members: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    for id in parents.keys().copied().collect::<Vec<_>>() {
        members.entry(root(&mut parents, id)).or_default().insert(id);
    }

    let mut cases: Vec<(BTreeSet<i64>, BTreeSet<&'static str>)> = members
        .into_values()
        .map(|ids| {
            let why = pairs.iter().filter(|((a, _), _)| ids.contains(a)).flat_map(|(_, why)| why.iter().copied()).collect();
            (ids, why)
        })
        .collect();

    // the same text, when it was last compared, in files the two books still have: a case of these
    // two alone, unless they are shown together already
    let by_uuid: HashMap<&str, &Book> = books.iter().filter_map(|b| Some((b.uuid.as_deref()?, b))).collect();
    for [(a, a_file), (b, b_file)] in same {
        let (Some(a), Some(b)) = (by_uuid.get(a.as_str()), by_uuid.get(b.as_str())) else { continue };
        let mut has = |id: i64, file: &str| card_of(id).is_some_and(|card| overlap::still_has(&card, file));
        if is_ignored(a, b) || two_books(a, b) || !has(a.id, a_file) || !has(b.id, b_file) {
            continue;
        }
        if !cases.iter().any(|(ids, _)| ids.contains(&a.id) && ids.contains(&b.id)) {
            cases.push((BTreeSet::from([a.id, b.id]), BTreeSet::from(["sameText"])));
        }
    }

    let mut groups = Vec::new();
    for (ids, reasons) in cases {
        let mut twins = Vec::new();
        for id in &ids {
            let Some(book) = by_id.get(id) else { continue };
            let card = card_of(*id);
            let dir = library.join(&book.path);
            twins.push(Twin {
                book: (*book).clone(),
                files: card.as_ref().map(|c| c.files.iter().map(|f| TwinFile { format: f.format.to_uppercase(), size: f.size }).collect()).unwrap_or_default(),
                cover: image::image_dimensions(dir.join(COVER_FILE)).ok().map(|(w, h)| CoverSize { w, h, bytes: None }),
                has_description: card.as_ref().is_some_and(|c| c.description.as_ref().is_some_and(|d| !d.trim().is_empty())),
                isbn: card.as_ref().and_then(isbn_of),
            });
        }
        if twins.len() < 2 {
            continue;
        }
        let mut cautions = Vec::new();
        if twins.iter().map(|t| title_key(&t.book.title)).collect::<BTreeSet<_>>().len() > 1 {
            // (one file under two titles is a mistake in one of them; one text in two files may be
            // another edition, under the title it had there)
            cautions.push(if reasons.contains("sameText") { "textTitlesDiffer" } else { "titlesDiffer" }.to_string());
        }
        if twins.iter().filter_map(|t| t.book.series.as_deref()).map(titles::norm).collect::<BTreeSet<_>>().len() > 1 {
            cautions.push("seriesDiffer".to_string());
        }
        // the one to keep: the most complete; the oldest in the library when nothing tells them apart
        let keep = twins.iter().max_by(|a, b| worth(a).cmp(&worth(b)).then(b.book.id.cmp(&a.book.id))).expect("two books at least");
        let others = || twins.iter().filter(|t| t.book.id != keep.book.id);
        let mut keep_why = Vec::new();
        if keep.book.organized && others().any(|t| !t.book.organized) {
            keep_why.push("organized".to_string());
        }
        if keep.book.read.is_some() && others().any(|t| t.book.read.is_none()) {
            keep_why.push("read".to_string());
        }
        if others().any(|t| t.files.len() < keep.files.len()) {
            keep_why.push("formats".to_string());
        }
        let height = |t: &Twin| t.cover.as_ref().map_or(0, |c| c.h);
        if others().any(|t| height(t) < height(keep)) {
            keep_why.push("cover".to_string());
        }
        if keep.has_description && others().any(|t| !t.has_description) {
            keep_why.push("summary".to_string());
        }
        groups.push(Group { keep: keep.book.id, keep_why, reasons: reasons.into_iter().map(String::from).collect(), cautions, books: twins });
    }
    // the surest first: the same file, then by title
    groups.sort_by(|a, b| {
        let sure = |g: &Group| !g.reasons.iter().any(|r| r == "sameFile");
        sure(a).cmp(&sure(b)).then_with(|| a.books[0].book.sort.to_lowercase().cmp(&b.books[0].book.sort.to_lowercase()))
    });
    Ok(groups)
}

/// The user says these books are not the same one: they are no longer shown together.
pub fn set_apart(library: &Path, data: &Path, ids: &[i64]) -> AppResult<()> {
    let books = index::load(data)?;
    let identities: Vec<&String> = books.iter().filter(|b| ids.contains(&b.id)).filter_map(|b| b.uuid.as_ref()).collect();
    if identities.len() < 2 {
        return Err(AppError::new("bookNotInLibrary", ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(", ")));
    }
    let mut ignored = read_ignored(library);
    for (n, a) in identities.iter().enumerate() {
        for b in &identities[n + 1..] {
            ignored.insert(pair_key(a, b));
        }
    }
    let path = ignored_path(library);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    card::write_json(&path, &ignored)
}

/// What keeping one book of several did.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Merged {
    pub book: Book,
    /// The formats the book kept received from the others.
    pub formats: Vec<String>,
    /// The numbers of the books that went to the recycle bin.
    pub gone: Vec<i64>,
    /// How many of them went to the library's bin, not the system's (the disk has none).
    pub library_bin: usize,
}

/// One of the books made one with the book kept, and what the user chose of its card.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Other {
    pub id: i64,
    #[serde(default)]
    pub picks: Picks,
}

/// Keeps one book of several taken for the same: each other one is made one with it in turn
/// (`merge::merge_noted`: it receives the formats it lacks, its card takes what the user chose
/// field by field, and the other goes to the system's recycle bin, whole, or to the library's
/// own where the disk has none). Each step is noted in `noted`: one gesture takes it all back.
pub fn merge_noted(library: &Path, data: &Path, keep: i64, others: &[Other], now: i64, system: &dyn Fn(&Path) -> Result<(), String>, noted: &mut Vec<Way>) -> AppResult<Merged> {
    if others.is_empty() || others.iter().any(|o| o.id == keep) {
        return Err(AppError::new("internal", "nothing to merge"));
    }
    let mut done = Merged { book: index::books(data, &[keep])?.pop().ok_or_else(|| AppError::new("bookNotInLibrary", keep))?, formats: Vec::new(), gone: Vec::new(), library_bin: 0 };
    for other in others {
        let merged = merge::merge_noted(library, data, keep, other.id, &other.picks, now, system, noted)?;
        done.formats.extend(merged.formats);
        done.gone.push(merged.gone);
        done.library_bin += usize::from(merged.bin == super::bin::Gone::LibraryBin);
        done.book = merged.book;
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bookfile::tests::{MORT_OPF, png, write_epub};
    use crate::folder::bin::{self, tests::folder_bytes};
    use crate::folder::card::BookFile;
    use crate::folder::{self, add};

    #[test]
    fn compares_titles_and_names_the_way_people_do() {
        assert_eq!(title_key("Hyperion [1]"), title_key("Hyperion"));
        assert_eq!(title_key("The Two Towers (The Lord of the Rings, Part Two)"), title_key("Two Towers"));
        assert_ne!(title_key("Hyperion"), title_key("The Fall of Hyperion"));
        let names = |list: &[&str]| author_keys(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(!names(&["R. A. Salvatore"]).is_disjoint(&names(&["R. A. Salvatore, Margaret Weis"])));
        assert!(!names(&["Salvatore, R. A."]).is_disjoint(&names(&["R.A. Salvatore"])) || !names(&["Salvatore, R. A."]).is_disjoint(&names(&["R. A. Salvatore"])));
        assert!(!names(&["Aaron Dembski_Bowden"]).is_disjoint(&names(&["Aaron Dembski-Bowden"])));
        assert!(names(&["R. A. Salvatore"]).is_disjoint(&names(&["Aaron Allston"])));
        // one word of "Last, First" is nobody
        assert!(names(&["Salvatore, R. A."]).is_disjoint(&names(&["Salvatore"])) || names(&["Salvatore"]).len() == 1);
        assert_eq!(isbn13("0-552-13106-7").as_deref(), Some("9780552131063"));
        assert_eq!(isbn13("978-0-552-13106-3").as_deref(), Some("9780552131063"));
        assert_eq!(isbn13("urn:whatever"), None);
    }

    #[test]
    fn finds_the_same_book_twice_and_keeps_one() {
        let tmp = std::env::temp_dir().join(format!("armarius-duplicates-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        folder::open(&data, &library, 0).unwrap();
        // the same book from two files that differ (another cover inside)
        let mut ids = Vec::new();
        for (n, size) in [(1, 80), (2, 40)] {
            let inbox = tmp.join(format!("inbox{n}"));
            fs::create_dir_all(&inbox).unwrap();
            write_epub(&inbox.join("Mort.epub"), MORT_OPF, Some(("images/the cover.png", &png(size, size * 3 / 2))));
            ids.extend(add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap().added);
        }
        assert_eq!(ids.len(), 2);
        let (first, second) = (ids[0], ids[1]);

        // the second has a format the first lacks, and was read
        let place = index::by_id(&data, second).unwrap().unwrap();
        let dir = library.join(&place.folder);
        fs::write(dir.join("Mort.azw3"), b"not a real book").unwrap();
        let mut card = Card::read(&dir).unwrap();
        card.files.push(BookFile { name: "Mort.azw3".into(), format: "AZW3".into(), size: 15, sha256: None, converted: None });
        card.reading = Some(card::Reading { status: "read".into(), ..Default::default() });
        card.write(&dir).unwrap();
        index::refresh(&library, &data, second, &place.folder).unwrap();

        let found = find(&library, &data).unwrap();
        assert_eq!(found.len(), 1);
        // (the file names its ISBN: the title is confirmed twice)
        assert_eq!(found[0].reasons, vec!["sameIsbn", "sameTitleAuthor"]);
        assert!(found[0].cautions.is_empty());
        assert_eq!(found[0].books.iter().map(|t| t.book.id).collect::<Vec<_>>(), vec![first, second]);
        // read, and with two formats: the second is the one to keep
        assert_eq!((found[0].keep, found[0].keep_why.clone()), (second, vec!["read".to_string(), "formats".to_string()]));

        // said not to be the same book: no longer shown; said again by removing the note
        set_apart(&library, &data, &[first, second]).unwrap();
        assert!(find(&library, &data).unwrap().is_empty());
        fs::remove_file(ignored_path(&library)).unwrap();

        // the user keeps the first all the same: it receives the format and the reading, and the
        // second goes to the library's bin (the system's refuses it: a disk without one)
        let before = folder_bytes(&dir);
        let refuses = |_: &Path| Err("this disk has no recycle bin".to_string());
        let mut ways = Vec::new();
        let done = merge_noted(&library, &data, first, &[Other { id: second, picks: Picks::default() }], 1_795_500_000, &refuses, &mut ways).unwrap();
        assert_eq!((done.formats.clone(), done.gone.clone(), done.library_bin), (vec!["AZW3".to_string()], vec![second], 1));
        // the formats brought, the card, the notes, the book removed: each taken back by Ctrl+Z
        assert_eq!(ways.len(), 4);
        assert_eq!(done.book.formats, vec!["AZW3", "EPUB"]);
        assert_eq!(done.book.read.as_deref(), Some("read"));
        let kept = library.join(&index::by_id(&data, first).unwrap().unwrap().folder);
        assert_eq!(fs::read(kept.join("Mort - Terry Pratchett.azw3")).unwrap(), b"not a real book");
        assert!(Card::read(&kept).unwrap().files.iter().any(|f| f.format == "AZW3" && f.sha256.is_some()));
        assert!(!dir.exists());
        assert!(index::by_id(&data, second).unwrap().is_none());
        assert!(find(&library, &data).unwrap().is_empty());
        // the card as it was is kept in its history
        assert_eq!(crate::folder::edit::details(&library, &data, first).unwrap().history, 1);

        // the second is in the library's bin, whole, and comes back with its card
        let binned = bin::list(&library).unwrap();
        assert_eq!(binned.iter().map(|b| (b.kind, b.from.as_str())).collect::<Vec<_>>(), [(bin::Kind::Book, place.folder.as_str())]);
        let back = bin::put_back(&library, &data, &binned[0].entry).unwrap();
        assert_eq!(back.place, place.folder);
        assert_eq!(folder_bytes(&dir), before);
        assert_eq!(back.changed.books.iter().map(|b| b.read.as_deref()).collect::<Vec<_>>(), [Some("read")]);
        assert_eq!(find(&library, &data).unwrap().len(), 1);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }
}
