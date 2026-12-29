//! Books whose text is found in another book: a collection and the stories published elsewhere,
//! an omnibus and its volumes, the same book under two titles. Neither the title nor the ISBN
//! says so ("The Complete Robot" and "I, Robot"): only the text does.
//!
//! Each book's text is cut into sentences; a sentence is brought down to its letters and digits
//! (so that quotation marks, hyphens and spacing do not count) and turned into a number. One
//! sentence in four is kept, the same ones in every book, which is enough to say what part of a
//! book is found in another. The numbers are kept in Armarius's data folder (`texts.db`), so a
//! book is read once: the first comparison of a library takes minutes, the next ones seconds.
//!
//! A book is read in the surest of its formats whose text can be read (`bookfile::TEXT_FORMATS`:
//! EPUB, the Kindle formats, FB2, Word, OpenDocument, RTF, plain text, PDF); comics and PDFs that
//! are only pictures of pages are not. The library is only read; nothing is ever removed from here.
//!
//! What two books share is said by its name: the book that holds the other is read again, part by
//! part, and the parts found in the other are named from its own contents. Two books that are the
//! same text are written down (`same`, in `texts.db`), for "Duplicates" to list them.

use super::card::{Card, own_file};
use super::{duplicates, index, lock};
use crate::bookfile;
use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use rayon::prelude::*;
use rusqlite::{Connection, params};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use unicode_normalization::UnicodeNormalization;

/// Changes when the way a text is cut and numbered changes: what was kept is then made again.
const VERSION: i64 = 1;
/// A sentence with fewer letters says nothing ("He nodded." is in every book).
const MIN_LETTERS: usize = 40;
/// One sentence in this many is kept.
const KEEP_ONE_IN: u64 = 4;
/// A sentence found in more books than this is not a story: a copyright page, a publisher's
/// notice, the licence of a free edition.
const TOO_COMMON: usize = 8;
/// Sentences kept that two books must share before anything is said: a chapter offered at the
/// end of another book, a quotation, are not worth a line.
const MIN_SHARED: usize = 30;
/// Sentences kept below which a book is too short for anything to be said of it.
const MIN_KEPT: usize = 8;
/// A short book (a story sold by itself) shares fewer sentences than `MIN_SHARED` with the
/// collection that holds it: it is shown when this much of it is found there.
const SHORT_SHARE: f64 = 0.6;
/// The part of a book that must be found in another for the pair to be shown.
const WORTH_SAYING: f64 = 0.3;
/// Above this in both directions, the two books may be the same text: they are, when neither
/// holds a passage the other has not (`holds_more`), a story, a preface, a chapter of the next
/// book, and when one is about as long as the other (`SAME_LENGTH`).
const SAME_TEXT: f64 = 0.8;
/// A passage: of this many sentences kept that follow one another (some 50 of the book),
const PASSAGE: usize = 12;
/// this many are not in the other book. (Between two editions, the sentences that differ are
/// scattered: a word mended here, a hyphen there.)
const PASSAGE_MISSING: usize = 10;
/// The letters of the shorter for those of the longer: verse, short lines, the scripts whose
/// sentences are short are counted by no sentence kept.
const SAME_LENGTH: f64 = 0.95;
/// Letters below which a book's text is not the book (some 4,000 words): of a comic or an album,
/// only the publisher's pages are read, the same in each of its volumes.
const SAME_LEAST: usize = 20_000;
/// Books read again at a time.
const AGAIN_AT_ONCE: usize = 4;
/// The most names given for what two books share.
const NAMES: usize = 6;
/// A part of a book is found in another when this much of it is there,
const PART_SHARE: f64 = 0.5;
/// and this many of its sentences kept: a page of copyright, a dedication, are no story.
const PART_KEPT: usize = 3;
/// Parts named alike but for their number ("Chapter 1", "Chapter 2"): from this many in one book,
/// their names say nothing of what is shared.
const NUMBERED: usize = 3;

/// A sentence as a number: FNV-1a over its letters and digits, lower-cased, accents apart.
fn sentence_number(letters: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in letters.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash ^ (hash >> 29)
}

/// The sentences of a text that are kept, as numbers, in order and once each.
pub fn print(text: &str) -> Vec<u64> {
    let mut kept = sentences(text);
    kept.sort_unstable();
    kept.dedup();
    kept
}

/// The sentences of a text that are kept, as numbers, as they come in it.
fn sentences(text: &str) -> Vec<u64> {
    let mut kept: Vec<u64> = Vec::new();
    let mut letters = String::new();
    let mut count = 0usize;
    let mut close = |letters: &mut String, count: &mut usize| {
        if *count >= MIN_LETTERS {
            let number = sentence_number(letters);
            if number.is_multiple_of(KEEP_ONE_IN) {
                kept.push(number);
            }
        }
        letters.clear();
        *count = 0;
    };
    for ch in text.chars() {
        if matches!(ch, '.' | '!' | '?' | '…' | '\n' | '。' | '！' | '？') {
            close(&mut letters, &mut count);
        } else if ch.is_alphanumeric() {
            for part in ch.nfkd().filter(|c| c.is_alphanumeric()) {
                letters.extend(part.to_lowercase());
                count += 1;
            }
        }
    }
    close(&mut letters, &mut count);
    kept
}

// ---------------------------------------------------------------- What was read already

fn open(data: &Path) -> AppResult<Connection> {
    std::fs::create_dir_all(data)?;
    let conn = Connection::open(data.join("texts.db"))?;
    conn.busy_timeout(std::time::Duration::from_secs(20))?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS prints (
             uuid TEXT PRIMARY KEY,
             card_mtime INTEGER NOT NULL,
             file TEXT NOT NULL,
             version INTEGER NOT NULL,
             numbers BLOB NOT NULL
         );
         CREATE TABLE IF NOT EXISTS same (
             a TEXT NOT NULL,
             a_file TEXT NOT NULL,
             b TEXT NOT NULL,
             b_file TEXT NOT NULL,
             PRIMARY KEY (a, b)
         );",
    )?;
    Ok(conn)
}

/// What is kept about one book: the card it was read under, the file read, its sentences.
struct Kept {
    card_mtime: i64,
    file: String,
    numbers: Vec<u64>,
}

fn to_blob(numbers: &[u64]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}

fn from_blob(blob: &[u8]) -> Vec<u64> {
    blob.as_chunks::<8>().0.iter().map(|chunk| u64::from_le_bytes(*chunk)).collect()
}

fn load_kept(conn: &Connection) -> AppResult<HashMap<String, Kept>> {
    let mut stmt = conn.prepare("SELECT uuid, card_mtime, file, numbers FROM prints WHERE version = ?1")?;
    let rows = stmt.query_map([VERSION], |r| Ok((r.get::<_, String>(0)?, Kept { card_mtime: r.get(1)?, file: r.get(2)?, numbers: from_blob(&r.get::<_, Vec<u8>>(3)?) })))?;
    let mut out = HashMap::new();
    for row in rows {
        let (uuid, kept) = row?;
        out.insert(uuid, kept);
    }
    Ok(out)
}

/// What is written in place of a file's name for a book no file of which gave any text: such a
/// book is not tried again until its card changes. (Books written down as having nothing before
/// other formats than EPUB were read, or before PDF files were, do not start with this, and are
/// tried once more.)
const NOTHING: &str = "none3:";

/// The files of a book whose text can be read, the surest format first, each with what names
/// its content: its SHA-256 when the card has it, its name and size otherwise.
fn readable(card: &Card) -> Vec<(&str, String)> {
    bookfile::TEXT_FORMATS
        .iter()
        .filter_map(|format| card.files.iter().find(|f| f.format.eq_ignore_ascii_case(format)))
        .map(|file| (file.name.as_str(), file.sha256.clone().unwrap_or_else(|| format!("{}:{}", file.name, file.size))))
        .collect()
}

/// Two books found to be the same text the last time the library was compared: the identity of
/// each, and the file it was read in, as `readable` names it.
pub(crate) type Same = [(String, String); 2];

/// The books that were the same text the last time they were compared. Nothing is compared here,
/// and nothing said while they never were: `find` writes them down.
pub(crate) fn same_texts(data: &Path) -> AppResult<Vec<Same>> {
    if !data.join("texts.db").is_file() {
        return Ok(Vec::new());
    }
    let conn = open(data)?;
    let mut stmt = conn.prepare("SELECT a, a_file, b, b_file FROM same ORDER BY a, b")?;
    let rows = stmt.query_map([], |r| Ok([(r.get(0)?, r.get(1)?), (r.get(2)?, r.get(3)?)]))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Whether the card still has the file a book was compared by: one that has another since may hold
/// another text.
pub(crate) fn still_has(card: &Card, file: &str) -> bool {
    readable(card).iter().any(|(_, now)| now == file)
}

fn keep_same(conn: &Connection, same: &[Same]) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM same", [])?;
    for [(a, a_file), (b, b_file)] in same {
        tx.execute("INSERT OR REPLACE INTO same (a, a_file, b, b_file) VALUES (?1, ?2, ?3, ?4)", params![a, a_file, b, b_file])?;
    }
    Ok(tx.commit()?)
}

/// A book of which nothing was read can be tried again: it has a format that is read now.
fn worth_another_try(book: &Book, kept: &Kept) -> bool {
    kept.numbers.is_empty() && !kept.file.starts_with(NOTHING) && book.formats.iter().any(|format| bookfile::TEXT_FORMATS.iter().any(|known| format.eq_ignore_ascii_case(known)))
}

// ---------------------------------------------------------------- Comparing

/// A book found, in part or whole, in another.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub book: Book,
    /// The part of this book's text found in the other, 0 to 1.
    pub share: f64,
    /// The part of the other book that this one makes up, 0 to 1.
    pub of_whole: f64,
    /// The two are the same text (another title, another edition).
    pub same_text: bool,
    /// What of the other is found in this one, by its names in the other's contents, in their
    /// order, six at most. None when the two are the same text, when the other does not cut
    /// itself in parts (a PDF, a plain text), or when its parts have no name of their own.
    pub names: Vec<String>,
}

/// A book that holds others.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Whole {
    pub book: Book,
    pub parts: Vec<Part>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub wholes: Vec<Whole>,
    /// Books whose text was compared, and books that could not be (no EPUB, or unreadable).
    pub compared: usize,
    pub skipped: usize,
}

/// A number written in Roman letters, as a chapter's is ("XIV"): "civil" is a word.
fn roman(word: &str) -> bool {
    let digits = [(100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")];
    let worth = |c| match c {
        'i' => Some(1),
        'v' => Some(5),
        'x' => Some(10),
        'l' => Some(50),
        'c' => Some(100),
        _ => None,
    };
    let Some(values) = word.chars().map(worth).collect::<Option<Vec<i32>>>() else { return false };
    let mut number: i32 = values.iter().enumerate().map(|(n, value)| if values.get(n + 1).is_some_and(|next| next > value) { -value } else { *value }).sum();
    // (written again from what it is worth, a number is itself)
    let mut again = String::new();
    for (value, letters) in digits {
        while number >= value {
            again.push_str(letters);
            number -= value;
        }
    }
    again == word
}

/// A part's name without its number, in lower case, and whether it had one: "Chapter 12" and
/// "Chapter XII" are both "chapter", and a number alone is nothing.
fn unnumbered(name: &str) -> (String, bool) {
    let folded = name.to_lowercase();
    let words: Vec<&str> = folded.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let bare: Vec<&str> = words.iter().copied().filter(|word| !word.chars().all(char::is_numeric) && !roman(word)).collect();
    (bare.join(" "), bare.len() < words.len())
}

/// The parts of a book found in each of `others`, by their names. `common`: sentences that are in
/// too many books to say anything (`TOO_COMMON`).
fn names_of(parts: &[bookfile::Part], common: &HashSet<u64>, others: &[&[u64]]) -> Vec<Vec<String>> {
    // (a chapter cut in several files is one part: each goes on under the name of the one before)
    let mut named: Vec<(&str, Vec<u64>)> = Vec::new();
    for part in parts {
        let Some(name) = part.name.as_deref().map(str::trim).filter(|name| !name.is_empty()) else { continue };
        let numbers = print(&part.text).into_iter().filter(|number| !common.contains(number));
        match named.last_mut().filter(|(last, _)| *last == name) {
            Some((_, held)) => held.extend(numbers),
            None => named.push((name, numbers.collect())),
        }
    }
    let mut alike: HashMap<String, usize> = HashMap::new();
    named.iter().for_each(|(name, _)| *alike.entry(unnumbered(name).0).or_default() += 1);
    named.retain(|(name, numbers)| {
        let (bare, numbered) = unnumbered(name);
        numbers.len() >= PART_KEPT && !bare.is_empty() && !(numbered && alike[&bare] >= NUMBERED)
    });
    others
        .iter()
        .map(|other| {
            let mut names: Vec<String> = Vec::new();
            for (name, numbers) in &named {
                // (a book's sentences are kept in order)
                let there = numbers.iter().filter(|number| other.binary_search(number).is_ok()).count();
                if there >= PART_KEPT && there as f64 >= numbers.len() as f64 * PART_SHARE && !names.iter().any(|known| known == name) {
                    names.push(name.to_string());
                }
            }
            names.truncate(NAMES);
            names
        })
        .collect()
}

/// Two books that share enough to be shown.
struct Pair<'a> {
    whole: &'a Book,
    part: &'a Book,
    share: f64,
    of_whole: f64,
    same_text: bool,
}

/// A book read again: its parts, its sentences kept as they come, and how many letters it has.
struct Again {
    parts: Vec<bookfile::Part>,
    sentences: Vec<u64>,
    letters: usize,
}

/// Reads a book again, in the file its sentences were read in. None when that file is not there
/// any more, or cannot be read; and for a PDF when only `names` are wanted: it is long to make
/// sense of, and its parts have none.
fn read_again(library: &Path, book: &Book, file: &str, common: &HashSet<u64>, names: bool) -> Option<Again> {
    let dir = library.join(&book.path);
    let card = Card::read(&dir).ok()?;
    let (name, _) = readable(&card).into_iter().find(|(_, now)| now == file)?;
    let is_pdf = card.files.iter().any(|f| f.name == name && f.format.eq_ignore_ascii_case("PDF"));
    if is_pdf && names {
        return None;
    }
    let path = own_file(&dir, name)?;
    // (Windows does not rename a folder a file of which is open: whoever changes this book waits
    // some milliseconds; a PDF is let go of before it is made sense of, which takes seconds)
    let parts = if is_pdf {
        let bytes = {
            let _held = lock::hold([lock::book(&card.id)]);
            std::fs::read(&path).ok()?
        };
        bookfile::pdf_parts(bytes)?
    } else {
        let _held = lock::hold([lock::book(&card.id)]);
        std::panic::catch_unwind(|| bookfile::parts(&path)).ok().flatten()?
    };
    let sentences = parts.iter().flat_map(|part| sentences(&part.text)).filter(|number| !common.contains(number)).collect();
    let letters = parts.iter().map(|part| part.text.chars().filter(|c| c.is_alphanumeric()).count()).sum();
    Some(Again { parts, sentences, letters })
}

/// Whether a book holds a passage the other has not. `other`: its sentences, sorted.
fn holds_more(book: &Again, other: &[u64]) -> bool {
    let missing: Vec<bool> = book.sentences.iter().map(|number| other.binary_search(number).is_err()).collect();
    missing.windows(PASSAGE).any(|passage| passage.iter().filter(|missing| **missing).count() >= PASSAGE_MISSING)
}

/// Whether two books that share nearly all their sentences are the same text, `numbers_a` and
/// `numbers_b` being those sentences, sorted.
fn same_text(a: (&Again, &[u64]), b: (&Again, &[u64])) -> bool {
    let (short, long) = (a.0.letters.min(b.0.letters), a.0.letters.max(b.0.letters));
    short >= SAME_LEAST && short as f64 >= long as f64 * SAME_LENGTH && !holds_more(a.0, b.1) && !holds_more(b.0, a.1)
}

/// Pairs of books that share enough sentences: (a, b) → sentences in common, a < b by position.
/// And the sentences that are in too many books to count.
fn shared(prints: &[&[u64]]) -> (HashMap<(u32, u32), u32>, HashSet<u64>) {
    let mut holders: HashMap<u64, Vec<u32>> = HashMap::new();
    for (book, numbers) in prints.iter().enumerate() {
        for number in *numbers {
            holders.entry(*number).or_default().push(book as u32);
        }
    }
    let mut pairs: HashMap<(u32, u32), u32> = HashMap::new();
    for books in holders.values().filter(|books| books.len() > 1 && books.len() <= TOO_COMMON) {
        for (n, a) in books.iter().enumerate() {
            for b in &books[n + 1..] {
                *pairs.entry((*a, *b)).or_default() += 1;
            }
        }
    }
    let common = holders.into_iter().filter(|(_, books)| books.len() > TOO_COMMON).map(|(number, _)| number).collect();
    (pairs, common)
}

/// Reads the books not read yet (or changed since), then says which books are found in others.
/// `progress` is told how many books were read out of those to read; `cancel` stops the reading,
/// what was read being kept for the next time.
pub fn find(library: &Path, data: &Path, cancel: &AtomicBool, progress: &(dyn Fn(usize, usize) + Sync)) -> AppResult<Found> {
    let books = index::load(data)?;
    let times = index::card_times(data)?;
    let conn = open(data)?;
    let mut kept = load_kept(&conn)?;

    // the books whose card changed since they were read, or that were never read
    let todo: Vec<&Book> = books.iter().filter(|b| b.uuid.as_ref().is_some_and(|uuid| kept.get(uuid).is_none_or(|k| Some(&k.card_mtime) != times.get(&b.id) || worth_another_try(b, k)))).collect();
    let total = todo.len();
    let done = AtomicUsize::new(0);
    let fresh: Mutex<Vec<(String, Kept)>> = Mutex::new(Vec::new());
    progress(0, total);
    todo.par_iter().for_each(|book| {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let (Some(uuid), Some(card_mtime)) = (book.uuid.clone(), times.get(&book.id).copied()) else { return };
        let dir = library.join(&book.path);
        // (a card that cannot be read now is tried again next time)
        if let Ok(card) = Card::read(&dir) {
            let files = readable(&card);
            let before = kept.get(&uuid).filter(|k| !k.numbers.is_empty() && files.iter().any(|(_, file)| *file == k.file));
            let made = match before {
                // the same file as last time under a card that changed: nothing to read again
                Some(before) => Kept { card_mtime, file: before.file.clone(), numbers: before.numbers.clone() },
                // the first of its files that gives text
                None => files
                    .iter()
                    .find_map(|(name, file)| {
                        let numbers = own_file(&dir, name).and_then(|path| bookfile::text(&path)).map(|text| print(&text)).filter(|numbers| !numbers.is_empty())?;
                        Some(Kept { card_mtime, file: file.clone(), numbers })
                    })
                    .unwrap_or_else(|| Kept { card_mtime, file: format!("{NOTHING}{}", files.first().map_or("", |(_, file)| file.as_str())), numbers: Vec::new() }),
            };
            fresh.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((uuid, made));
        }
        progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
    });
    let fresh = fresh.into_inner().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !fresh.is_empty() {
        let tx = conn.unchecked_transaction()?;
        for (uuid, made) in &fresh {
            tx.execute(
                "INSERT INTO prints (uuid, card_mtime, file, version, numbers) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(uuid) DO UPDATE SET card_mtime = ?2, file = ?3, version = ?4, numbers = ?5",
                params![uuid, made.card_mtime, made.file, VERSION, to_blob(&made.numbers)],
            )?;
        }
        tx.commit()?;
        kept.extend(fresh);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(AppError::new("cancelled", ""));
    }

    // books that can be compared, each with its sentences
    let known: Vec<(&Book, &[u64])> = books.iter().filter_map(|b| Some((b, kept.get(b.uuid.as_ref()?)?.numbers.as_slice()))).filter(|(_, numbers)| numbers.len() >= MIN_KEPT).collect();
    let prints: Vec<&[u64]> = known.iter().map(|(_, numbers)| *numbers).collect();
    let (pairs, common) = shared(&prints);

    // what is already said elsewhere, or was set aside by the user, is not said again (the books
    // "Duplicates" lists because their text is the same are this page's own finding: said here too)
    let ignored = duplicates::read_ignored(library);
    let mut said: HashSet<(i64, i64)> = HashSet::new();
    for group in duplicates::find_but_same_texts(library, data).unwrap_or_default() {
        for a in &group.books {
            for b in &group.books {
                said.insert((a.book.id, b.book.id));
            }
        }
    }

    let mut found: Vec<Pair> = Vec::new();
    for ((a, b), count) in pairs {
        let (book_a, numbers_a) = known[a as usize];
        let (book_b, numbers_b) = known[b as usize];
        let (share_a, share_b) = (f64::from(count) / numbers_a.len() as f64, f64::from(count) / numbers_b.len() as f64);
        let most = share_a.max(share_b);
        let enough = (count as usize >= MIN_SHARED && most >= WORTH_SAYING) || (count as usize >= MIN_KEPT && most >= SHORT_SHARE);
        if !enough || said.contains(&(book_a.id, book_b.id)) {
            continue;
        }
        if matches!((&book_a.uuid, &book_b.uuid), (Some(x), Some(y)) if ignored.contains(&duplicates::pair_key(x, y))) {
            continue;
        }
        // the book that holds the other is the one a smaller part of which is shared
        let (whole, part, share, of_whole) = if share_a >= share_b { (book_b, book_a, share_a, share_b) } else { (book_a, book_b, share_b, share_a) };
        found.push(Pair { whole, part, share, of_whole, same_text: of_whole >= SAME_TEXT });
    }

    let file_of = |book: &Book| book.uuid.as_ref().and_then(|uuid| Some((uuid.clone(), kept.get(uuid)?.file.clone())));
    let numbers: HashMap<i64, &[u64]> = known.iter().map(|(book, numbers)| (book.id, *numbers)).collect();
    // (threads of their own: they wait for the lock of a book, and one of those the application
    // shares may be what the holder of that lock waits for)
    let own = rayon::ThreadPoolBuilder::new().num_threads(AGAIN_AT_ONCE).build().map_err(|e| AppError::new("internal", e.to_string()))?;

    // two books that share nearly everything are read again: are they the same text?
    own.install(|| {
        found.par_iter_mut().filter(|pair| pair.same_text).for_each(|pair| {
            // (what cannot be read again is not said to be the same)
            pair.same_text = false;
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let again = |book: &Book| file_of(book).and_then(|(_, file)| read_again(library, book, &file, &common, false));
            let (Some(whole), Some(part)) = (again(pair.whole), again(pair.part)) else { return };
            pair.same_text = same_text((&whole, numbers[&pair.whole.id]), (&part, numbers[&pair.part.id]));
            // (verse, short lines: the longer holds the shorter, whatever the sentences kept say)
            if !pair.same_text && (whole.letters as f64) < part.letters as f64 * SAME_LENGTH {
                (pair.whole, pair.part) = (pair.part, pair.whole);
                (pair.share, pair.of_whole) = (pair.of_whole, pair.share);
            }
        });
    });

    let mut wholes: BTreeMap<i64, Whole> = BTreeMap::new();
    for Pair { whole, part, share, of_whole, same_text } in found {
        wholes.entry(whole.id).or_insert_with(|| Whole { book: whole.clone(), parts: Vec::new() }).parts.push(Part {
            book: part.clone(),
            share: share.min(1.0),
            of_whole: of_whole.min(1.0),
            same_text,
            names: Vec::new(),
        });
    }

    // what the others share, by its names: each book that holds some is read once more
    own.install(|| {
        wholes.par_iter_mut().for_each(|(_, whole)| {
            let mut parts: Vec<&mut Part> = whole.parts.iter_mut().filter(|part| !part.same_text).collect();
            if parts.is_empty() || cancel.load(Ordering::Relaxed) {
                return;
            }
            let Some(read) = file_of(&whole.book).and_then(|(_, file)| read_again(library, &whole.book, &file, &common, true)) else { return };
            let others: Vec<&[u64]> = parts.iter().map(|part| numbers[&part.book.id]).collect();
            for (part, names) in parts.iter_mut().zip(names_of(&read.parts, &common, &others)) {
                part.names = names;
            }
        });
    });
    if cancel.load(Ordering::Relaxed) {
        return Err(AppError::new("cancelled", ""));
    }

    // the same texts, for "Duplicates"
    let same: Vec<Same> = wholes.values().flat_map(|whole| whole.parts.iter().filter(|part| part.same_text).filter_map(|part| Some([file_of(&whole.book)?, file_of(&part.book)?]))).collect();
    keep_same(&conn, &same)?;
    let mut wholes: Vec<Whole> = wholes.into_values().collect();
    for whole in &mut wholes {
        whole.parts.sort_by(|x, y| y.share.total_cmp(&x.share).then_with(|| x.book.sort.cmp(&y.book.sort)));
    }
    wholes.sort_by(|x, y| x.book.author_sort.cmp(&y.book.author_sort).then_with(|| x.book.sort.cmp(&y.book.sort)));
    let compared = known.len();
    Ok(Found { wholes, compared, skipped: books.len() - compared })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::{self, add};
    use std::fs;
    use std::io::Write;
    use std::path::PathBuf;

    /// A story of its own: sentences no other story has.
    fn story(name: &str, sentences: usize) -> String {
        (0..sentences).map(|n| format!("<p>In the {name} tale, traveller number {n} crossed the old stone bridge and counted {} lanterns along the river before midnight.</p>", n * 7 + 3)).collect()
    }

    fn write_book(path: &Path, title: &str, author: &str, chapters: &[String]) {
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("mimetype", options).unwrap();
        zip.write_all(b"application/epub+zip").unwrap();
        zip.start_file("META-INF/container.xml", options).unwrap();
        zip.write_all(br#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
        let items: String = (0..chapters.len()).map(|n| format!(r#"<item id="c{n}" href="part #{n}.xhtml" media-type="application/xhtml+xml"/>"#)).collect();
        let spine: String = (0..chapters.len()).map(|n| format!(r#"<itemref idref="c{n}"/>"#)).collect();
        zip.start_file("content.opf", options).unwrap();
        zip.write_all(
            format!(
                r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>{author}</dc:creator><dc:language>en</dc:language></metadata><manifest>{items}</manifest><spine>{spine}</spine></package>"#
            )
            .as_bytes(),
        )
        .unwrap();
        for (n, chapter) in chapters.iter().enumerate() {
            // (a "#" in a chapter's name, as some real files have)
            zip.start_file(format!("part #{n}.xhtml"), options).unwrap();
            zip.write_all(format!("<html><head><title>x</title><style>p {{ color: red }}</style></head><body><p>Copyright notice of the publishing house, all rights reserved in every country of the world.</p>{chapter}</body></html>").as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn numbers_a_sentence_whatever_its_dress() {
        let plain = print("The quick brown fox jumps over the lazy dog, again and again, until the evening comes.\n");
        let dressed = print("“The quick brown fox jumps over the lazy dog — again and again — until the evening comes!”");
        let accents = print("THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG AGAIN AND AGAIN UNTIL THE EVENING COMES");
        assert_eq!(plain, dressed);
        assert_eq!(plain, accents);
        // short sentences are not kept, and a text is known by a part of its sentences only
        assert!(print("He nodded. She left. It rained.").is_empty());
        let many: String = (0..400).map(|n| format!("Sentence number {n} of this long book speaks of a lighthouse keeper and his many lamps. ")).collect();
        let kept = print(&many).len();
        assert!((60..=140).contains(&kept), "{kept}");
        assert_eq!(print("Élève très appliqué, il relisait chaque soir les leçons de la journée entière."), print("Eleve tres applique, il relisait chaque soir les lecons de la journee entiere."));
    }

    #[test]
    fn reads_other_formats_than_epub() {
        let tmp = std::env::temp_dir().join(format!("armarius-overlap-formats-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        // the same story as an EPUB file and as a plain text file under another name
        let tale = story("harbour", 500);
        write_book(&inbox.join("a.epub"), "The Harbour", "Ann Author", std::slice::from_ref(&tale));
        fs::write(
            inbox.join("Le Port - Ann Author.txt"),
            tale.replace("<p>", "").replace(
                "</p>", "
",
            ),
        )
        .unwrap();
        add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        let cancel = AtomicBool::new(false);
        let found = find(&library, &data, &cancel, &|_, _| {}).unwrap();
        assert_eq!((found.compared, found.skipped), (2, 0));
        assert_eq!(found.wholes.len(), 1);
        assert!(found.wholes[0].parts[0].same_text);

        // a book written down as having no text before its format was read is tried once more
        let conn = open(&data).unwrap();
        let text_book = index::load(&data).unwrap().into_iter().find(|b| b.formats == ["TXT"]).unwrap();
        conn.execute("UPDATE prints SET file = '', numbers = x'' WHERE uuid = ?1", [text_book.uuid.as_ref().unwrap()]).unwrap();
        drop(conn);
        let reads = AtomicUsize::new(0);
        let again = find(&library, &data, &cancel, &|_, total| {
            reads.fetch_max(total, Ordering::SeqCst);
        })
        .unwrap();
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        assert_eq!(again.wholes.len(), 1);
        // a book no file of which gives text is not tried again and again
        let conn = open(&data).unwrap();
        conn.execute("UPDATE prints SET file = ?2, numbers = x'' WHERE uuid = ?1", params![text_book.uuid.as_ref().unwrap(), format!("{NOTHING}x")]).unwrap();
        drop(conn);
        let none = find(&library, &data, &cancel, &|_, total| assert_eq!(total, 0)).unwrap();
        assert_eq!((none.compared, none.skipped, none.wholes.len()), (1, 1, 0));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn finds_the_stories_a_collection_holds() {
        let tmp = std::env::temp_dir().join(format!("armarius-overlap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        let (robots, rest, caves, other) = (story("robot", 500), story("rest", 400), story("caves", 600), story("garden", 500));
        // a collection of two books of stories; a novel that shares nothing; the first book
        // again under another title; a book that only quotes a few lines of another
        write_book(&inbox.join("a.epub"), "I, Robot", "Isaac Asimov", std::slice::from_ref(&robots));
        write_book(&inbox.join("b.epub"), "The Rest of the Robots", "Isaac Asimov", std::slice::from_ref(&rest));
        write_book(&inbox.join("c.epub"), "The Complete Robot", "Isaac Asimov", &[robots.clone(), rest.clone(), story("more", 300)]);
        write_book(&inbox.join("d.epub"), "The Caves of Steel", "Isaac Asimov", std::slice::from_ref(&caves));
        write_book(&inbox.join("e.epub"), "Robots, Tome 1", "Isaac Asimov", std::slice::from_ref(&robots));
        write_book(&inbox.join("f.epub"), "A Garden", "Someone Else", &[other, story("caves", 20)]);
        // a short story sold by itself, which the collection holds too
        write_book(&inbox.join("g.epub"), "A Short Tale", "Isaac Asimov", &[story("more", 70)]);
        add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();

        let reads = AtomicUsize::new(0);
        let cancel = AtomicBool::new(false);
        let found = find(&library, &data, &cancel, &|_, total| {
            reads.fetch_max(total, Ordering::SeqCst);
        })
        .unwrap();
        assert_eq!(reads.load(Ordering::SeqCst), 7);
        assert_eq!((found.compared, found.skipped), (7, 0));
        let named: Vec<(String, Vec<(String, bool)>)> = found.wholes.iter().map(|w| (w.book.title.clone(), w.parts.iter().map(|p| (p.book.title.clone(), p.same_text)).collect())).collect();
        let complete = named.iter().find(|(title, _)| title == "The Complete Robot").expect("the collection");
        let mut held: Vec<&str> = complete.1.iter().map(|(title, _)| title.as_str()).collect();
        held.sort();
        assert_eq!(held, ["A Short Tale", "I, Robot", "Robots, Tome 1", "The Rest of the Robots"]);
        assert!(complete.1.iter().all(|(_, same)| !same));
        // the same text under two titles is said so, once
        let twins: Vec<&(String, Vec<(String, bool)>)> = named.iter().filter(|(title, _)| title == "I, Robot" || title == "Robots, Tome 1").collect();
        assert_eq!(twins.len(), 1, "{named:?}");
        assert!(twins[0].1.iter().any(|(_, same)| *same));
        // the novel, and the book that quotes it, are in no one's list
        assert!(!named.iter().any(|(title, parts)| title == "The Caves of Steel" || title == "A Garden" || parts.iter().any(|(t, _)| t == "The Caves of Steel" || t == "A Garden")), "{named:?}");
        let part = found.wholes.iter().find(|w| w.book.title == "The Complete Robot").unwrap().parts.iter().find(|p| p.book.title == "I, Robot").unwrap();
        assert!(part.share > 0.95 && part.of_whole > 0.3 && part.of_whole < 0.55, "{} {}", part.share, part.of_whole);

        // the second time, no book is read again
        let again = find(&library, &data, &cancel, &|_, total| assert_eq!(total, 0)).unwrap();
        assert_eq!(again.wholes.len(), found.wholes.len());

        // two books the user set apart are no longer shown together
        let ids: Vec<i64> = found
            .wholes
            .iter()
            .filter(|w| w.book.title == "The Complete Robot")
            .flat_map(|w| [w.book.id, w.parts.iter().find(|p| p.book.title == "The Rest of the Robots").unwrap().book.id])
            .collect();
        duplicates::set_apart(&library, &data, &ids).unwrap();
        let after = find(&library, &data, &cancel, &|_, _| {}).unwrap();
        assert_eq!(after.wholes.iter().find(|w| w.book.title == "The Complete Robot").unwrap().parts.len(), 3);

        // stopped: nothing is said, and nothing is lost
        cancel.store(true, Ordering::SeqCst);
        assert_eq!(find(&library, &data, &cancel, &|_, _| {}).unwrap_err().code, "cancelled");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
        let _: PathBuf = tmp;
    }

    /// A chapter under a heading of its own.
    fn chapter(heading: &str, text: &str) -> String {
        format!("<h1>{heading}</h1>{text}")
    }

    #[test]
    fn what_two_books_share_is_named_from_the_larger_one() {
        let tmp = std::env::temp_dir().join(format!("armarius-overlap-names-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        let tales: Vec<String> = ["robbie", "runaround", "reason", "liar"].iter().map(|name| story(name, 120)).collect();
        // two of the four stories of a collection, under other headings in the book of their own
        write_book(&inbox.join("a.epub"), "Two Tales", "Isaac Asimov", &[chapter("First", &tales[1]), chapter("Second", &tales[3])]);
        write_book(
            &inbox.join("b.epub"),
            "The Complete Robot",
            "Isaac Asimov",
            &[chapter("Robbie", &tales[0]), chapter("Runaround", &tales[1]), chapter("Reason", &tales[2]), chapter("Liar!", &tales[3]), chapter("About the author", "<p>He wrote.</p>")],
        );
        // a novel, and the volume that holds it with others: chapters that only have numbers
        let caves: Vec<String> = (1..=4).map(|n| story(&format!("caves {n}"), 100)).collect();
        write_book(&inbox.join("c.epub"), "The Caves of Steel", "Isaac Asimov", &caves);
        let numbered: Vec<String> = caves.iter().chain([&story("sun", 300)]).enumerate().map(|(n, text)| chapter(&format!("Chapter {}", n + 1), text)).collect();
        write_book(&inbox.join("d.epub"), "The Robot Novels", "Isaac Asimov", &numbered);
        // seven stories of one book in another: six are named
        let seven: Vec<String> = (0..7).map(|n| story(&format!("seventh {n}"), 60)).collect();
        write_book(&inbox.join("e.epub"), "Seven", "Ann Author", &seven);
        let words = ["Amber", "Birch", "Cedar", "Date", "Elm", "Fir", "Gorse", "Hazel"];
        let eight: Vec<String> = seven.iter().chain([&story("eighth", 300)]).zip(words).map(|(text, word)| chapter(word, text)).collect();
        write_book(&inbox.join("f.epub"), "Eight", "Ann Author", &eight);
        add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();

        let found = find(&library, &data, &AtomicBool::new(false), &|_, _| {}).unwrap();
        let names = |whole: &str| -> Vec<(String, Vec<String>)> {
            let whole = found.wholes.iter().find(|w| w.book.title == whole).unwrap_or_else(|| panic!("{whole}"));
            whole.parts.iter().map(|p| (p.book.title.clone(), p.names.clone())).collect()
        };
        assert_eq!(names("The Complete Robot"), [("Two Tales".to_string(), vec!["Runaround".to_string(), "Liar!".to_string()])]);
        assert_eq!(names("The Robot Novels"), [("The Caves of Steel".to_string(), Vec::new())]);
        assert_eq!(names("Eight"), [("Seven".to_string(), words[..NAMES].iter().map(|w| w.to_string()).collect())]);
        assert!(same_texts(&data).unwrap().is_empty());
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// One book the same as another but for what is said, and what is then said of the two: found
    /// the same text, and listed as duplicates.
    fn beside(what: &str, first: &[String], second: &[String]) -> (Vec<(bool, Vec<String>)>, usize) {
        let (found, listed) = beside_named(what, first, second);
        (found.into_iter().map(|(_, same, names)| (same, names)).collect(), listed)
    }

    /// The same, with the title of the book said to hold the other.
    fn beside_named(what: &str, first: &[String], second: &[String]) -> (Vec<(String, bool, Vec<String>)>, usize) {
        let tmp = std::env::temp_dir().join(format!("armarius-overlap-beside-{what}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        write_book(&inbox.join("a.epub"), "Novel", "Ann Author", first);
        write_book(&inbox.join("b.epub"), "Novel and More", "Ann Author", second);
        add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        let found = find(&library, &data, &AtomicBool::new(false), &|_, _| {}).unwrap();
        let listed = duplicates::find(&library, &data).unwrap().len();
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
        (found.wholes.into_iter().flat_map(|w| w.parts.into_iter().map(move |p| (w.book.title.clone(), p.same_text, p.names))).collect(), listed)
    }

    #[test]
    fn a_book_that_holds_a_story_more_is_not_the_same_text() {
        let novel = chapter("The Novel", &story("novel", 900));
        let named = vec!["The Novel".to_string()];
        // a story of 80 sentences, 8 % of the book, whichever of the two holds it
        let more = [novel.clone(), chapter("Another Story", &story("other", 80))];
        assert_eq!(beside("more", std::slice::from_ref(&novel), &more), (vec![(false, named.clone())], 0));
        // each has a story of its own beside the same novel
        let own = [novel.clone(), chapter("A Third Story", &story("third", 80))];
        assert_eq!(beside("own", &more, &own), (vec![(false, named.clone())], 0));
        // poems: lines too short for one of them to be kept
        let poems: String = (0..900).map(|n| format!("<p>The moon, verse {n}, is low.</p>")).collect();
        let with_poems = [novel.clone(), chapter("Poems", &poems)];
        // (the longer is said to hold the other, whichever was added first)
        assert_eq!(beside_named("poems", std::slice::from_ref(&novel), &with_poems), (vec![("Novel and More".to_string(), false, named.clone())], 0));
        assert_eq!(beside_named("poems-first", &with_poems, std::slice::from_ref(&novel)), (vec![("Novel".to_string(), false, named)], 0));
    }

    #[test]
    fn two_albums_are_not_the_same_text_for_their_publisher_s_pages() {
        let pages = story("catalogue", 60);
        assert_eq!(beside("albums", std::slice::from_ref(&pages), std::slice::from_ref(&pages)), (vec![(false, Vec::new())], 0));
    }

    #[test]
    fn another_edition_is_the_same_text() {
        // a word in ten sentences mended, all along the book
        let novel = story("novel", 900);
        let mended: String = novel.split_inclusive("</p>").enumerate().map(|(n, p)| if n % 10 == 3 { p.replace("bridge", "footbridge") } else { p.to_string() }).collect();
        assert_eq!(beside("mended", &[novel], &[mended]), (vec![(true, Vec::new())], 1));
    }

    #[test]
    fn the_same_text_brings_no_third_book_in() {
        let tmp = std::env::temp_dir().join(format!("armarius-overlap-third-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        // the right novel; the same novel whose file is another book's; that other book
        let debt = story("debt", 300);
        write_book(&inbox.join("a.epub"), "Wizard", "Terry Author", &[story("wizard", 300)]);
        write_book(&inbox.join("b.epub"), "Wizard", "Terry Author", std::slice::from_ref(&debt));
        write_book(&inbox.join("c.epub"), "Debt", "Terry Author", std::slice::from_ref(&debt));
        add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        find(&library, &data, &AtomicBool::new(false), &|_, _| {}).unwrap();
        let cases =
            || -> Vec<(Vec<String>, Vec<String>)> { duplicates::find(&library, &data).unwrap().into_iter().map(|g| (g.reasons, g.books.into_iter().map(|t| t.book.title).collect())).collect() };
        let mut found = cases();
        found.iter_mut().for_each(|(_, titles)| titles.sort());
        assert_eq!(found, [(vec!["sameText".to_string()], vec!["Debt".to_string(), "Wizard".to_string()]), (vec!["sameTitleAuthor".to_string()], vec!["Wizard".to_string(), "Wizard".to_string()])]);

        // the cards say two volumes, or a book and its translation: "Duplicates" leaves them apart
        let books = index::load(&data).unwrap();
        let debt_book = books.iter().find(|b| b.title == "Debt").unwrap();
        let same = same_texts(&data).unwrap();
        let wrong = books.iter().find(|b| b.title == "Wizard" && same.iter().flatten().any(|(uuid, _)| Some(uuid) == b.uuid.as_ref())).unwrap();
        let change = |book: &Book, with: &dyn Fn(&mut Card)| {
            let dir = library.join(&book.path);
            let mut card = Card::read(&dir).unwrap();
            with(&mut card);
            card.write(&dir).unwrap();
            index::refresh(&library, &data, book.id, &book.path).unwrap();
        };
        change(debt_book, &|card| card.languages = vec!["fra".into()]);
        assert_eq!(cases().len(), 1);
        change(debt_book, &|card| card.languages = vec!["eng".into()]);
        assert_eq!(cases().len(), 2);
        for (book, number) in [(debt_book, 1.0), (wrong, 2.0)] {
            change(book, &|card| card.series = Some(crate::folder::card::SeriesRef { name: "The Sword".into(), index: Some(number) }));
        }
        assert_eq!(cases().len(), 1);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_number_is_no_name() {
        let bare = |name: &str| unnumbered(name);
        assert_eq!(bare("Chapter 12"), ("chapter".to_string(), true));
        assert_eq!(bare("Chapitre XIV."), ("chapitre".to_string(), true));
        assert_eq!(bare("III"), (String::new(), true));
        assert_eq!(bare("Civil Blood"), ("civil blood".to_string(), false));
        assert_eq!(bare("Liar!"), ("liar".to_string(), false));
        assert_eq!(bare("第一章"), ("第一章".to_string(), false));
        assert!(["i", "iv", "ix", "xl", "xcix", "cccxc"].iter().all(|word| roman(word)));
        assert!(!["civil", "ill", "iiii", "vv", "ic", "mix", "lilli"].iter().any(|word| roman(word)));
    }

    #[test]
    fn the_same_text_is_a_duplicate_once_it_was_compared() {
        let tmp = std::env::temp_dir().join(format!("armarius-overlap-same-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        let tale = story("lights", 300);
        write_book(&inbox.join("a.epub"), "Northern Lights", "Philip Pullman", std::slice::from_ref(&tale));
        write_book(&inbox.join("b.epub"), "The Golden Compass", "Philip Pullman", std::slice::from_ref(&tale));
        write_book(&inbox.join("c.epub"), "The Trilogy", "Philip Pullman", &[tale.clone(), story("knife", 300), story("glass", 300)]);
        add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        let books = index::load(&data).unwrap();
        let book = |title: &str| books.iter().find(|b| b.title == title).unwrap();
        let (lights, compass) = (book("Northern Lights"), book("The Golden Compass"));
        let twins = || -> Vec<(Vec<String>, Vec<String>, Vec<i64>)> {
            duplicates::find(&library, &data).unwrap().into_iter().map(|g| (g.reasons, g.cautions, g.books.iter().map(|t| t.book.id).collect())).collect()
        };
        let compare = || find(&library, &data, &AtomicBool::new(false), &|_, _| {}).unwrap();

        // nothing is compared to list the duplicates, and no file is made for it
        assert!(twins().is_empty());
        assert!(!data.join("texts.db").exists());

        // compared: the two are listed, not the volume that holds them; and said by this page still
        let mut ids = vec![lights.id, compass.id];
        ids.sort_unstable();
        let expected = [(vec!["sameText".to_string()], vec!["textTitlesDiffer".to_string()], ids)];
        for _ in 0..2 {
            let found = compare();
            assert_eq!(found.wholes.iter().flat_map(|w| &w.parts).filter(|p| p.same_text).count(), 1);
            assert_eq!(found.wholes.iter().flat_map(|w| &w.parts).filter(|p| !p.same_text).count(), 2);
            assert_eq!(twins(), expected);
        }

        // one of them has another file since: it may hold another text, and is no longer listed
        let dir = library.join(&compass.path);
        let card = Card::read(&dir).unwrap();
        let mut other = card.clone();
        other.files[0].sha256 = Some("0".repeat(64));
        other.write(&dir).unwrap();
        assert!(twins().is_empty());
        card.write(&dir).unwrap();
        assert_eq!(twins(), expected);

        // said not to be the same book: neither list has them, now nor once compared again
        let ignored = library.join(".armarius/not-duplicates.json");
        duplicates::set_apart(&library, &data, &[lights.id, compass.id]).unwrap();
        assert!(twins().is_empty());
        assert!(!compare().wholes.iter().flat_map(|w| &w.parts).any(|p| p.same_text));
        fs::remove_file(&ignored).unwrap();
        assert!(twins().is_empty(), "nothing is said before they are compared again");
        compare();
        assert_eq!(twins(), expected);

        // a book that left the library is in no list
        let gone = library.join(&compass.path);
        fs::remove_dir_all(&gone).unwrap();
        index::read_places(&library, &data, std::slice::from_ref(&compass.path), &[]).unwrap();
        assert!(twins().is_empty());

        // what was compared cannot be read: the other duplicates are listed all the same
        fs::write(data.join("texts.db"), b"this is no database, and is long enough to be seen as none").unwrap();
        assert!(twins().is_empty());
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }
}
