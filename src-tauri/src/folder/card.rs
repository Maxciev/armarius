//! A book's card: `book.json` in the book's folder. It holds everything Armarius knows about the
//! book, in a form a person can read and another program can use.
//!
//! Fields this version does not know are kept as they are when a card is rewritten, so that a
//! card written by a newer version on another device loses nothing here.

use super::{create, index, lock, names};
use crate::durable;
pub use crate::durable::tmp_path;
use crate::error::{AppError, AppResult};
use crate::sorting::Message;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const CARD_FILE: &str = "book.json";
pub const COVER_FILE: &str = "cover.jpg";
pub const HISTORY_DIR: &str = "history";
pub const EXTRAS_DIR: &str = "extras";
pub const CARD_FORMAT: u32 = 1;
/// How many earlier versions `history/` keeps for a book, unless the library says otherwise
/// (`historyKept` in its `armarius.json`, see `history_kept`); the oldest go first.
pub const HISTORY_KEPT: usize = 20;
/// The most a library can be set to keep.
pub const HISTORY_MOST: usize = 1000;
/// How many times a writer applies its change again to a card another program changed under it
/// before it gives up (see `Open::write`).
const TRIES: usize = 3;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SeriesRef {
    pub name: String,
    /// The book's number in the series. Absent: the book is in the series and has no number there
    /// (an omnibus, a companion); it is not the first, which has the number 1 written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<f64>,
}

/// Two numbers of a series are the same: both absent, or both the same number. A book without a
/// number is not the first.
pub fn same_number(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => (a - b).abs() < 1e-9,
        _ => false,
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BookFile {
    pub name: String,
    /// EPUB, PDF… in upper case.
    pub format: String,
    pub size: u64,
    /// SHA-256 of the file: tells whether a file is already in the library, or was damaged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Set when Armarius made this file from another of the book's files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub converted: Option<Converted>,
}

/// What a file Armarius converted was made from, and how.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Converted {
    /// The format it was made from ("EPUB").
    pub from: String,
    /// SHA-256 of the file it was made from: when that file changes, this one is out of date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_sha256: Option<String>,
    /// The program that made it ("calibre 9.19.0").
    pub engine: String,
    /// When (ISO).
    pub date: String,
}

/// The calibre library a book was copied from.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CalibreOrigin {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Origin {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calibre: Option<CalibreOrigin>,
}

/// Where the reader of a book is in it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Reading {
    /// "reading" or "read".
    pub status: String,
    /// Part read, 0 to 100, as an e-reader last said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    /// When it was last read (ISO).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Who said so: an e-reader's name; absent when the user did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Card {
    /// Version of this file's layout.
    pub format: u32,
    /// The book's identity, the same on every device. Folder and file names are only for people.
    pub id: String,
    pub title: String,
    /// Sorting key ("White Dragon, The"); worked out from the title when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_title: Option<String>,
    pub authors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_sort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<SeriesRef>,
    /// A cycle inside a large saga.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycle: Option<SeriesRef>,
    pub tags: Vec<String>,
    /// ISO 639 codes, as calibre writes them ("eng", "fra").
    pub languages: Vec<String>,
    /// First publication, `YYYY-MM-DD`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub identifiers: BTreeMap<String, String>,
    /// The summary, as HTML.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Stars, from 0.5 to 5.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    /// When the book entered the library.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<String>,
    pub files: Vec<BookFile>,
    /// The cover's file name in the book's folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// Field → where its value comes from, when Armarius set it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<String, Vec<Message>>,
    /// Field → when it was last changed. Lets two versions of a card be merged field by field.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub changed: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    /// When the user last validated this book's details in "To organize"; absent for a book
    /// never gone through.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organized: Option<String>,
    /// Whether the book is being read or was read, and how that is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading: Option<Reading>,
    /// When the user set the book aside (ISO), not to read on; absent for the others. A key of its
    /// own and no status of `reading`: Armarius 0.9.3, which shows a status it does not know as
    /// "not read", writes over it at each e-reader that has the book begun (READING-LIFE.md).
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "a_moment")]
    pub aside: Option<String>,
    /// The days the book was read to its end (`YYYY-MM-DD`), the oldest first: one for each time.
    #[serde(skip_serializing_if = "Vec::is_empty", deserialize_with = "some_days")]
    pub finished: Vec<String>,
    /// Files being given another name: the new name → the name the file has until then, as a
    /// path from the book's folder. The card is written with both names before a file changes
    /// name, and without the old one afterwards: a cut in between leaves a card that still finds
    /// its file (see `Card::parse`). Empty the rest of the time.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub renaming: BTreeMap<String, String>,
    /// The values of the fields of one's own (`fields.rs`), by the field's identity: a text, a
    /// number, a day, yes or no, a list of texts. `changed` and `sources` name each
    /// "fields.<identity>". An Armarius from before them keeps the key as one it does not know.
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub fields: Map<String, Value>,
    /// Anything else found in the file.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Card {
    pub fn calibre_id(&self) -> Option<i64> {
        self.origin.as_ref()?.calibre.as_ref().map(|c| c.id)
    }

    /// The first language, for the rules that depend on it (articles in sorting keys).
    pub fn language(&self) -> &str {
        self.languages.first().map(String::as_str).unwrap_or("")
    }

    pub fn read(dir: &Path) -> AppResult<Card> {
        let path = dir.join(CARD_FILE);
        let bytes = fs::read(&path).map_err(|e| AppError::new("badCard", format!("{}: {e}", path.display())))?;
        Card::parse(dir, &bytes)
    }

    /// The card of the book in `dir`, from the bytes of its file. A file the card names by a new
    /// name it has not taken yet (a cut came between the card and the renaming) is named by the
    /// name it still has.
    pub fn parse(dir: &Path, bytes: &[u8]) -> AppResult<Card> {
        let path = dir.join(CARD_FILE);
        let mut card: Card = serde_json::from_slice(bytes).map_err(|e| AppError::new("badCard", format!("{}: {e}", path.display())))?;
        if card.id.is_empty() {
            return Err(AppError::new("badCard", format!("{}: no id", path.display())));
        }
        if card.format > CARD_FORMAT {
            return Err(AppError::new("newerLibrary", path.display()));
        }
        for (new, old) in std::mem::take(&mut card.renaming) {
            if !plain_name(&new) {
                continue;
            }
            // (only a name inside the book's folder is taken: a file moved in from elsewhere is
            // left to `Open::finish_renaming`)
            if !plain_name(&old) {
                card.renaming.insert(new, old);
            } else if !dir.join(&new).exists() && own_file(dir, &old).is_some() {
                for file in card.files.iter_mut().filter(|f| f.name == new) {
                    file.name = old.clone();
                }
            }
        }
        Ok(card)
    }

    /// Writes the card through a temporary file, forced onto the disk before it takes the card's
    /// name: a half-written card is never left behind, even by a power cut.
    pub fn write(&self, dir: &Path) -> AppResult<()> {
        write_json(&dir.join(CARD_FILE), self)
    }
}

/// A value as the JSON Armarius writes.
pub fn json_bytes<T: Serialize>(value: &T) -> AppResult<Vec<u8>> {
    let mut text = serde_json::to_string_pretty(value).map_err(|e| AppError::new("internal", e))?;
    text.push('\n');
    Ok(text.into_bytes())
}

/// Writes a value as JSON, on the disk before it takes its name (see [`crate::durable`]).
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
    durable::write(path, &json_bytes(value)?)?;
    Ok(())
}

/// Writes a value as JSON in place of the file `seen` was read from, only if the file still holds
/// `seen` (None: only if there is none). False when another program wrote it in the meantime: nothing
/// is written then, nor over a file that is there and cannot be read.
pub fn write_json_unless_changed<T: Serialize>(path: &Path, value: &T, seen: Option<&[u8]>) -> AppResult<bool> {
    let is_as_seen = || match fs::read(path) {
        Ok(bytes) => Some(bytes.as_slice()) == seen,
        Err(error) => seen.is_none() && error.kind() == std::io::ErrorKind::NotFound,
    };
    Ok(durable::write_unless_changed(path, &json_bytes(value)?, is_as_seen)?)
}

// ---------------------------------------------------------------- One writer

/// A book's card held for writing. While it lives, no other writer in Armarius changes the book:
/// they wait for it (see [`lock`]). The card it holds is the card on the disk, read under the
/// lock; each write looks at the file again just before it replaces it.
pub struct Open {
    pub dir: PathBuf,
    /// The card as it is on the disk now: as read, or as this writer last wrote it.
    pub card: Card,
    /// The bytes of the card's file, as read or written.
    seen: Vec<u8>,
    /// The entry this writer put in `history/`, if it did.
    kept: Option<String>,
    _held: lock::Held,
}

impl Open {
    /// Takes the lock of the book whose card is in `dir`, then reads its card.
    pub fn at(dir: &Path) -> AppResult<Open> {
        let id = Card::read(dir)?.id;
        let held = lock::hold([lock::book(&id)]);
        let path = dir.join(CARD_FILE);
        let seen = fs::read(&path).map_err(|e| AppError::new("badCard", format!("{}: {e}", path.display())))?;
        let card = Card::parse(dir, &seen)?;
        // (another book took this folder's place while the lock was awaited)
        if card.id != id {
            return Err(AppError::new("cardChanged", dir.display()));
        }
        let mut open = Open { dir: dir.to_path_buf(), card, seen, kept: None, _held: held };
        open.finish_renaming()?;
        Ok(open)
    }

    /// The book that has this number in the index, held. Where it is is asked again once its lock
    /// is taken: the writer before may have renamed its folder.
    pub fn book(library: &Path, data: &Path, id: i64) -> AppResult<(index::Location, Open)> {
        let mut last = AppError::new("bookNotInLibrary", id);
        for _ in 0..TRIES {
            let location = index::by_id(data, id)?.ok_or_else(|| AppError::new("bookNotInLibrary", id))?;
            match Open::at(&library.join(&location.folder)) {
                Ok(open) if index::by_id(data, id)?.is_some_and(|now| now.folder == location.folder) => return Ok((location, open)),
                Ok(_) => {}
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Keeps the card as it is on the disk now in `history/` (and the cover, `with_cover`, when
    /// it is about to be replaced). Returns the entry's stamp.
    pub fn keep(&mut self, now: i64, with_cover: bool) -> AppResult<String> {
        let stamp = keep_bytes(&self.dir, &self.seen, now, with_cover)?;
        self.kept = Some(stamp.clone());
        Ok(stamp)
    }

    /// The bytes of the card's file, as this writer read or wrote them.
    pub(super) fn bytes(&self) -> &[u8] {
        &self.seen
    }

    /// Writes `card` in place of the one read, only if the file is still as it was read: false when
    /// another program changed it, and nothing is written. (`write` makes a change again on what
    /// that program left; a whole card made from the one read cannot be.)
    pub(super) fn replace(&mut self, card: &Card) -> AppResult<bool> {
        let path = self.dir.join(CARD_FILE);
        let bytes = json_bytes(card)?;
        let seen = &self.seen;
        if !durable::write_unless_changed(&path, &bytes, || fs::read(&path).ok().as_ref() == Some(seen))? {
            return Ok(false);
        }
        self.seen = bytes;
        self.card = card.clone();
        Ok(true)
    }

    /// Writes the card that `change` makes of the card on the disk; nothing when it makes no
    /// change. Returns whether it wrote.
    ///
    /// The file is looked at again just before it is replaced. When another program changed it
    /// since it was read (a sync tool bringing another device's change), what it wrote is not
    /// written over: `change` is made again on the card as that program left it, so that its
    /// change and this one are both kept, and the entry this writer kept in `history/` becomes
    /// that card, so that undoing this change gives that program's back. After `TRIES` times,
    /// nothing is written and the error is "cardChanged". (A field both changed takes this
    /// writer's value: it is the later.)
    pub fn write(&mut self, change: impl Fn(&mut Card)) -> AppResult<bool> {
        let path = self.dir.join(CARD_FILE);
        for _ in 0..TRIES {
            let mut card = self.card.clone();
            change(&mut card);
            if card == self.card {
                return Ok(false);
            }
            let bytes = json_bytes(&card)?;
            let mut there: Option<Vec<u8>> = None;
            let written = durable::write_unless_changed(&path, &bytes, || {
                there = fs::read(&path).ok();
                there.as_deref() == Some(self.seen.as_slice())
            })?;
            if written {
                self.seen = bytes;
                self.card = card;
                return Ok(true);
            }
            let there = there.ok_or_else(|| AppError::new("cardChanged", path.display()))?;
            let theirs = Card::parse(&self.dir, &there).map_err(|e| AppError::new("cardChanged", e.detail))?;
            if theirs.id != self.card.id {
                return Err(AppError::new("cardChanged", path.display()));
            }
            if let Some(stamp) = &self.kept {
                durable::write(&self.dir.join(HISTORY_DIR).join(format!("{stamp}-book.json")), &there)?;
            }
            self.card = theirs;
            self.seen = there;
        }
        Err(AppError::new("cardChanged", path.display()))
    }

    /// Ends the renaming a cut interrupted (see `Card::renaming`): a file still under its old
    /// name takes its new one, and the card forgets the old.
    fn finish_renaming(&mut self) -> AppResult<()> {
        if self.card.renaming.is_empty() {
            return Ok(());
        }
        let dir = self.dir.clone();
        for (new, old) in self.card.renaming.clone() {
            if !dir.join(&new).exists()
                && let Some(from) = to_rename(&dir, &self.card, &new, &old)
            {
                durable::rename_waiting(&from, &dir.join(&new), true)?;
            }
        }
        self.write(|card| card.renaming.clear())?;
        Ok(())
    }
}

// ---------------------------------------------------------------- The files a card names

/// Whether a card may call a file by this name: a name alone, in the book's folder. Not a path
/// (from the folder up, or whole), nor a stream of a file, nor the card itself or its cover.
pub fn plain_name(name: &str) -> bool {
    // (what separates is the system's to say: a `\` is a letter like another in a name on Linux)
    let path = name.contains(|c| std::path::is_separator(c) || c == '\0' || (cfg!(windows) && c == ':'));
    // (Windows leaves out the dots and spaces a name ends with: "book.json." is the card)
    let said = name.trim_end_matches(['.', ' ']);
    !path && !said.is_empty() && ![CARD_FILE, COVER_FILE, super::notes::NOTES_FILE].iter().any(|own| own.eq_ignore_ascii_case(said))
}

/// The file a card calls `name`, when it is the book's own: a plain name (`plain_name`) of a file
/// that is in the book's folder `dir`. Everything that opens, copies, renames, sends or moves a
/// file a card names asks here first (audit, session CR1): a library may come from someone else,
/// and a card written to do harm names a file elsewhere on the disk. Such a file is one that is
/// not there, as a file that is missing.
///
/// A link is followed only to a file of the same folder. (Two names of one file, a hard link,
/// cannot be told apart by any program.)
pub fn own_file(dir: &Path, name: &str) -> Option<PathBuf> {
    if !plain_name(name) {
        return None;
    }
    let path = dir.join(name);
    let what = fs::symlink_metadata(&path).ok()?.file_type();
    let own = what.is_file() || (what.is_symlink() && fs::canonicalize(&path).ok()?.starts_with(fs::canonicalize(dir).ok()?) && path.is_file());
    own.then_some(path)
}

/// Whether two names are those of one file in the book's folder `dir`: the same name, or two that
/// differ by their case alone where the disk makes no difference (Windows, a Mac). No path is
/// followed: one of the two at least is a plain name.
pub fn one_file(dir: &Path, a: &str, b: &str) -> bool {
    let real = |name: &str| fs::canonicalize(dir.join(name)).ok();
    a == b || ((plain_name(a) || plain_name(b)) && super::names::key(a) == super::names::key(b) && real(a).is_some_and(|there| real(b) == Some(there)))
}

/// The extension a book file keeps: ".kepub.epub" whole, else what follows its last dot, else its
/// format as the card has it. Always a name in itself: the card's own words may be a path.
pub fn extension_of(file: &BookFile) -> String {
    if let Some((_, extension)) = crate::bookfile::format_of(Path::new(&file.name)) {
        return extension;
    }
    let last = file.name.rsplit_once('.').map(|(_, e)| e.to_lowercase());
    last.into_iter().chain([file.format.to_lowercase()]).find(|e| plain_name(e)).unwrap_or_else(|| "file".into())
}

/// The file that takes the name `new` in the book's folder `dir`, which the card says is `old` now
/// (`Card::renaming`): one of the book's own, or, for a book being taken in, a file of the library
/// (`adopt::write_loose_book`). That one is written `../../` and its path in the library, no link
/// on the way; it is no other book's; and its bytes are those the card says the file has.
pub fn to_rename(dir: &Path, card: &Card, new: &str, old: &str) -> Option<PathBuf> {
    if !plain_name(new) {
        return None;
    }
    if plain_name(old) {
        return own_file(dir, old);
    }
    let sha256 = card.files.iter().find(|f| f.name == new)?.sha256.as_deref()?;
    let mut at = dir.parent()?.parent()?.to_path_buf();
    let parts: Vec<&str> = old.strip_prefix("../../")?.split('/').collect();
    for (n, part) in parts.iter().enumerate() {
        let what = fs::symlink_metadata(at.join(part)).ok().filter(|_| plain_name(part) && !part.starts_with('.'))?.file_type();
        if n + 1 == parts.len() {
            // (a folder with a card that cannot be read is a book's all the same)
            let another = at.join(CARD_FILE).exists() && Card::read(&at).map_or(true, |card| card.files.iter().any(|f| names::key(&f.name) == names::key(part)));
            if !what.is_file() || another {
                return None;
            }
        } else if !what.is_dir() {
            return None;
        }
        at.push(part);
    }
    create::hash_file(&at).is_ok_and(|(hash, _)| hash == sha256).then_some(at)
}

// ---------------------------------------------------------------- History

/// A version of the card (and of the cover, when it changed) kept before a change.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub stamp: String,
    pub card: PathBuf,
    pub cover: Option<PathBuf>,
}

/// Keeps the current card in `history/` before it is changed, and the current cover too when
/// `with_cover` says it is about to be replaced. Returns the entry's stamp. (A writer of the book
/// keeps what it read instead, with `Open::keep`.)
pub fn backup(dir: &Path, now: i64, with_cover: bool) -> AppResult<String> {
    keep_bytes(dir, &fs::read(dir.join(CARD_FILE))?, now, with_cover)
}

/// How many entries `history/` keeps for each book of the library at `library`: what its
/// `armarius.json` says (`historyKept`, set in "My library"), else `HISTORY_KEPT`. Read at each
/// keeping, so that a number set on another device is followed here as soon as it arrives.
pub fn history_kept(library: &Path) -> usize {
    let set = fs::read(library.join(super::MARKER_FILE)).ok().and_then(|bytes| serde_json::from_slice::<super::Marker>(&bytes).ok()).and_then(|marker| marker.history_kept);
    set.map_or(HISTORY_KEPT, |n| (n as usize).clamp(1, HISTORY_MOST))
}

/// Keeps `card` (the bytes of the book's card) in `history/`, with the current cover when
/// `with_cover`; the oldest entries beyond what the library keeps (`history_kept`) go. A number
/// set lower takes entries away only here, at the next change of each book.
fn keep_bytes(dir: &Path, card: &[u8], now: i64, with_cover: bool) -> AppResult<String> {
    let history = dir.join(HISTORY_DIR);
    fs::create_dir_all(&history)?;
    let base = stamp(now);
    let mut name = base.clone();
    let mut n = 2;
    while history.join(format!("{name}-book.json")).exists() {
        name = format!("{base}-{n}");
        n += 1;
    }
    // what is kept must be on the disk before the card and the cover it was copied from are replaced
    durable::write(&history.join(format!("{name}-book.json")), card)?;
    let cover = dir.join(COVER_FILE);
    if with_cover && cover.is_file() {
        durable::write(&history.join(format!("{name}-cover.jpg")), &fs::read(&cover)?)?;
    }
    let kept = dir.parent().and_then(Path::parent).map_or(HISTORY_KEPT, history_kept);
    let entries = self::history(dir);
    for old in entries.iter().take(entries.len().saturating_sub(kept)).filter(|e| e.stamp != name) {
        forget_entry(dir, &old.stamp);
    }
    Ok(name)
}

/// What ends the stamp of the two versions of a file kept before they are put together
/// (`together.rs`): the one under the file's own name, and the one a sync tool left beside it.
const VERSIONS: [&str; 2] = ["own", "copy"];

/// Whether an entry of `history/` is one of two versions kept before they were put together.
pub(super) fn is_a_version(stamp: &str) -> bool {
    VERSIONS.iter().any(|which| stamp.contains(&format!("-{which}")))
}

/// The two versions kept of the card in `dir`, of every time two were put together: their stamps.
fn versions(dir: &Path) -> Vec<String> {
    history(dir).into_iter().map(|entry| entry.stamp).filter(|stamp| is_a_version(stamp)).collect()
}

/// Whether these bytes are one of the versions of the card put together before.
pub(super) fn was_put_together(dir: &Path, bytes: &[u8]) -> bool {
    versions(dir).iter().any(|stamp| fs::read(dir.join(HISTORY_DIR).join(format!("{stamp}-{CARD_FILE}"))).is_ok_and(|there| there == bytes))
}

/// Does `write`, which keeps two versions of the card in `dir` (`keep_versions`) and writes the
/// one made of them. When it wrote nothing (an error, or None), the versions it kept go: nothing
/// was put together, and they would stop an undo (`first_to_undo`). Only if the card still is
/// `own`, as it was read: a system may say that a file it replaced was not.
pub(super) fn keeping_versions<T>(dir: &Path, own: &[u8], write: impl FnOnce() -> AppResult<Option<T>>) -> AppResult<Option<T>> {
    let before = versions(dir);
    let done = write();
    if !matches!(done, Ok(Some(_))) && fs::read(dir.join(CARD_FILE)).is_ok_and(|now| now == own) {
        for stamp in versions(dir).iter().filter(|stamp| !before.contains(stamp)) {
            forget_entry(dir, stamp);
        }
    }
    done
}

/// The first of these entries (oldest first) an undo may take back: those after the last two
/// versions put together. What a change made before them wrote cannot be told from what the other
/// computer did; Ctrl+Z takes the putting together back.
pub(super) fn first_to_undo(entries: &[HistoryEntry]) -> usize {
    entries.iter().rposition(|entry| is_a_version(&entry.stamp)).map_or(0, |at| at + 1)
}

/// Keeps in `history/` the two versions of a file of the book in `dir` (`name`: its card, its
/// notes) that are about to be put together. One kept there already as such, by a pass a cut
/// ended or by another computer, is not kept twice. They come after every entry there, were it
/// kept by a computer whose clock is ahead (`first_to_undo`). The stamps of the two; the oldest entries
/// beyond what the library keeps go, never these two.
pub(super) fn keep_versions(dir: &Path, name: &str, own: &[u8], copy: &[u8], now: i64) -> AppResult<[String; 2]> {
    let history = dir.join(HISTORY_DIR);
    fs::create_dir_all(&history)?;
    let ending = format!("-{name}");
    let stamps = || -> Vec<String> {
        let mut all: Vec<String> = fs::read_dir(&history).into_iter().flatten().flatten().filter_map(|e| Some(e.file_name().to_string_lossy().strip_suffix(&ending)?.to_string())).collect();
        all.sort_by(|a, b| stamp_order(a).cmp(&stamp_order(b)));
        all
    };
    let last = stamps().iter().map(|there| stamp_order(there).0.split('-').next().unwrap_or_default().to_string()).max().unwrap_or_default();
    let at = stamp(now).max(last);
    let mut kept = Vec::new();
    for (which, bytes) in VERSIONS.iter().zip([own, copy]) {
        let there = stamps();
        let same = there.iter().find(|stamp| is_a_version(stamp) && fs::read(history.join(format!("{stamp}{ending}"))).is_ok_and(|there| there == bytes));
        if let Some(stamp) = same {
            kept.push(stamp.clone());
            continue;
        }
        let base = format!("{at}-{which}");
        let stamp = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|stamp| !there.contains(stamp)).unwrap_or(base);
        durable::write(&history.join(format!("{stamp}{ending}")), bytes)?;
        kept.push(stamp);
        super::cut_point();
    }
    let most = dir.parent().and_then(Path::parent).map_or(HISTORY_KEPT, history_kept);
    let all = stamps();
    for old in all.iter().take(all.len().saturating_sub(most)).filter(|stamp| !kept.contains(stamp)) {
        if name == CARD_FILE {
            forget_entry(dir, old);
        } else {
            let _ = fs::remove_file(history.join(format!("{old}{ending}")));
        }
    }
    let [own, copy] = kept.try_into().map_err(|_| AppError::new("internal", "two versions kept"))?;
    Ok([own, copy])
}

/// Removes one entry of `history/`, and the folder when it was the last.
pub fn forget_entry(dir: &Path, stamp: &str) {
    let history = dir.join(HISTORY_DIR);
    let _ = fs::remove_file(history.join(format!("{stamp}-book.json")));
    let _ = fs::remove_file(history.join(format!("{stamp}-cover.jpg")));
    let _ = fs::remove_dir(&history);
}

/// `20261123T103000Z` → (`20261123T103000Z`, 1); `20261123T103000Z-12` → (…, 12): the order of
/// the entries, the tenth of one second after the ninth.
fn stamp_order(stamp: &str) -> (&str, u32) {
    match stamp.rsplit_once('-') {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => (base, n.parse().unwrap_or(u32::MAX)),
        _ => (stamp, 1),
    }
}

/// Whether `when`, a date as `Card::changed` holds them, is after the entry `stamp` was kept.
pub fn after_entry(when: &str, stamp: &str) -> bool {
    when.replace(['-', ':'], "").as_str() > stamp_order(stamp).0
}

/// The versions kept for a book, oldest first.
pub fn history(dir: &Path) -> Vec<HistoryEntry> {
    let folder = dir.join(HISTORY_DIR);
    let Ok(entries) = fs::read_dir(&folder) else { return vec![] };
    let mut out: Vec<HistoryEntry> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let stamp = name.strip_suffix("-book.json")?.to_string();
            let cover = folder.join(format!("{stamp}-cover.jpg"));
            Some(HistoryEntry { card: e.path(), cover: cover.is_file().then_some(cover), stamp })
        })
        .collect();
    out.sort_by(|a, b| stamp_order(&a.stamp).cmp(&stamp_order(&b.stamp)));
    out
}

// ---------------------------------------------------------------- Dates

/// Days since 1970-01-01 → (year, month, day).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// (year, month, day) → days since 1970-01-01.
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// A date as calibre stores it (`1987-10-31 23:00:00+00:00`) → the day it means (`1987-11-01`).
/// calibre writes a date typed by the user as midnight in their time zone, which in UTC is the
/// evening before for everyone east of Greenwich: an evening hour means the next day.
pub fn calibre_date(raw: &str) -> Option<String> {
    let num = |range: std::ops::Range<usize>| raw.get(range).and_then(|t| t.parse::<i64>().ok());
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let hour = num(11..13).unwrap_or(0);
    let (y, m, d) = if hour > 12 { civil(days(y, m, d) + 1) } else { (y, m, d) };
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

/// Seconds since 1970 → `2026-11-23T10:15:00Z`.
pub fn iso(secs: i64) -> String {
    let (y, m, d) = civil(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", t / 3600, t % 3600 / 60, t % 60)
}

/// What another program wrote in a key of the card, whatever its shape, as text: a shape not
/// expected there does not make the book unreadable, and is not lost when the card is written.
fn as_text(value: Value) -> Option<String> {
    match value {
        Value::Null | Value::Bool(false) => None,
        Value::String(text) => Some(text),
        other => Some(other.to_string()),
    }
}

fn a_moment<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    Value::deserialize(from).map(as_text)
}

fn some_days<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<String>, D::Error> {
    Ok(match Value::deserialize(from)? {
        Value::Array(days) => days.into_iter().filter_map(as_text).collect(),
        one => as_text(one).into_iter().collect(),
    })
}

/// `2026-11-23T10:15:00Z` → seconds since 1970; also with a fraction of a second, which is let go,
/// and with an offset (`+01:00`), as another program may write it (RFC 3339).
pub fn secs_of(date: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| date.get(range).filter(|t| t.bytes().all(|b| b.is_ascii_digit())).and_then(|t| t.parse::<i64>().ok());
    let (y, m, d) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let marks = |at: usize, of: &[u8]| date.as_bytes().get(at).is_some_and(|b| of.contains(b));
    if !(marks(4, b"-") && marks(7, b"-") && marks(10, b"Tt ") && marks(13, b":") && marks(16, b":")) || !(1..=12).contains(&m) || !(1..=31).contains(&d) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let rest = date.get(19..)?;
    let zone = rest.strip_prefix('.').map_or(rest, |fraction| fraction.trim_start_matches(|c: char| c.is_ascii_digit()));
    let offset = match zone.as_bytes() {
        b"Z" | b"z" => 0,
        [sign @ (b'+' | b'-'), h1 @ b'0'..=b'9', h2 @ b'0'..=b'9', b':', m1 @ b'0'..=b'9', m2 @ b'0'..=b'9'] => {
            let two = |a: &u8, b: &u8| i64::from(a - b'0') * 10 + i64::from(b - b'0');
            (two(h1, h2) * 3600 + two(m1, m2) * 60) * if *sign == b'-' { -1 } else { 1 }
        }
        _ => return None,
    };
    Some(days(y, m, d) * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// Seconds since 1970 → `20261123T101500Z`, for file names.
pub fn stamp(secs: i64) -> String {
    iso(secs).replace(['-', ':'], "")
}

// ---------------------------------------------------------------- Sorting keys

const ARTICLES: [(&str, &[&str]); 7] = [
    ("eng", &["the ", "a ", "an "]),
    ("fra", &["le ", "la ", "les ", "l'", "l\u{2019}", "un ", "une ", "des "]),
    ("spa", &["el ", "la ", "lo ", "los ", "las ", "un ", "una ", "unos ", "unas "]),
    ("deu", &["der ", "die ", "das ", "den ", "dem ", "des ", "ein ", "eine ", "einen ", "einem ", "eines "]),
    ("ita", &["il ", "lo ", "la ", "gli ", "le ", "l'", "l\u{2019}", "un ", "uno ", "una ", "un'", "un\u{2019}", "i "]),
    ("por", &["o ", "a ", "os ", "as ", "um ", "uma ", "uns ", "umas "]),
    ("nld", &["de ", "het ", "een "]),
];

/// "The White Dragon" → "White Dragon, The", with the articles of the book's language.
pub fn title_sort(title: &str, language: &str) -> String {
    let title = title.trim();
    let lang = match language {
        "fre" => "fra",
        "ger" => "deu",
        "dut" => "nld",
        "" => "eng",
        other => other,
    };
    let Some((_, articles)) = ARTICLES.iter().find(|(code, _)| *code == lang) else {
        return title.to_string();
    };
    let lower = title.to_lowercase();
    for article in *articles {
        if lower.starts_with(article) && title.is_char_boundary(article.len()) {
            let (head, rest) = title.split_at(article.len());
            let rest = rest.trim();
            if rest.is_empty() {
                break;
            }
            return format!("{rest}, {}", head.trim());
        }
    }
    title.to_string()
}

const NAME_PREFIXES: [&str; 5] = ["mr", "mrs", "ms", "dr", "prof"];
const NAME_SUFFIXES: [&str; 13] = ["jr", "sr", "inc", "ph.d", "phd", "md", "m.d", "i", "ii", "iii", "iv", "junior", "senior"];

/// "Terry Pratchett" → "Pratchett, Terry" (calibre's default rule).
fn one_author_sort(author: &str) -> String {
    if author.contains(',') {
        return author.to_string();
    }
    let bare = |t: &str| t.trim_end_matches('.').to_lowercase();
    let mut tokens: Vec<&str> = author.split_whitespace().collect();
    if tokens.len() < 2 {
        return author.to_string();
    }
    while tokens.first().is_some_and(|t| NAME_PREFIXES.contains(&bare(t).as_str())) {
        tokens.remove(0);
    }
    if tokens.is_empty() {
        return author.to_string();
    }
    let mut suffix: Vec<&str> = Vec::new();
    while tokens.len() > 1 && tokens.last().is_some_and(|t| NAME_SUFFIXES.contains(&bare(t).as_str())) {
        suffix.insert(0, tokens.pop().expect("token"));
    }
    let last = tokens.pop().expect("token");
    let mut out = if tokens.is_empty() { last.to_string() } else { format!("{last}, {}", tokens.join(" ")) };
    if !suffix.is_empty() {
        out.push(' ');
        out.push_str(&suffix.join(" "));
    }
    out
}

pub fn author_sort(authors: &[String]) -> String {
    authors.iter().map(|a| one_author_sort(a)).collect::<Vec<_>>().join(" & ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two names that differ by their case are one file or two, as the disk has it.
    #[test]
    fn one_file_under_two_names_or_two_files() {
        let dir = std::env::temp_dir().join(format!("armarius-one-file-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (a, b) = ("\u{c9}mile.pdf", "\u{e9}mile.pdf");
        fs::write(dir.join(a), b"one").unwrap();
        fs::write(dir.join(b), b"two").unwrap();
        assert_eq!(one_file(&dir, a, b), fs::read_dir(&dir).unwrap().count() == 1);
        assert!(one_file(&dir, a, a) && one_file(&dir, "gone.pdf", "gone.pdf"));
        assert!(!one_file(&dir, a, "other.pdf") && !one_file(&dir, "gone.pdf", "Gone.pdf"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_of_a_book_is_called_by_a_name_alone() {
        for name in ["Mort.epub", "Mort - Terry Pratchett.kepub.epub", "..Mort", "été 1/2.epub".replace('/', "-").as_str(), "a...b.txt", ".hidden.epub", "book.json.epub"] {
            assert!(plain_name(name), "{name}");
        }
        for name in ["", ".", "..", "...", ". .", "../Mort.epub", "a/b.epub", "/etc/passwd", "a\0.epub", "book.json", "Book.JSON", "cover.jpg", "book.json.", "cover.jpg .", "notes.json", "a/"] {
            assert!(!plain_name(name), "{name:?}");
        }
        #[cfg(windows)]
        for name in [r"..\Mort.epub", r"C:\Mort.epub", "C:Mort.epub", r"\\server\share\Mort.epub", r"\\?\C:\Mort.epub", "Mort.epub:hidden"] {
            assert!(!plain_name(name), "{name}");
        }
    }

    #[test]
    fn formats_dates() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_795_429_800), "2026-11-23T10:30:00Z");
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(stamp(1_795_429_800), "20261123T103000Z");
        for said in ["2026-11-23T10:30:00Z", "2026-11-23T10:30:00.123Z", "2026-11-23T11:30:00+01:00", "2026-11-23 05:00:00-05:30"] {
            assert_eq!(secs_of(said), Some(1_795_429_800), "{said}");
        }
        assert_eq!((secs_of(&iso(0)), secs_of(&iso(951_782_400))), (Some(0), Some(951_782_400)));
        for not in ["", "soon", "2026-11-23", "2026-11-23T10:30:00", "2026-13-23T10:30:00Z", "2026-11-23T25:30:00Z", "2026-11-23T10:30:00+1", "+026-11-23T10:30:00Z", "2026-11-23T10:30:00é"] {
            assert_eq!(secs_of(not), None, "{not}");
        }
        assert_eq!(calibre_date("1987-10-31 23:00:00+00:00").as_deref(), Some("1987-11-01"));
        assert_eq!(calibre_date("1986-12-31T22:00:00+00:00").as_deref(), Some("1987-01-01"));
        assert_eq!(calibre_date("1987-11-15T12:00:00+00:00").as_deref(), Some("1987-11-15"));
        assert_eq!(calibre_date("2024-02-28 16:00:00+00:00").as_deref(), Some("2024-02-29"));
        assert_eq!(calibre_date("1987-11-01").as_deref(), Some("1987-11-01"));
        assert_eq!(calibre_date("soon"), None);
    }

    #[test]
    fn makes_sorting_keys() {
        assert_eq!(title_sort("The White Dragon", "eng"), "White Dragon, The");
        assert_eq!(title_sort("A Game of Thrones", ""), "Game of Thrones, A");
        assert_eq!(title_sort("Les Annales du Disque-monde", "fra"), "Annales du Disque-monde, Les");
        assert_eq!(title_sort("L'Assassin royal", "fra"), "Assassin royal, L'");
        assert_eq!(title_sort("The", "eng"), "The");
        assert_eq!(title_sort("Theatre", "eng"), "Theatre");
        assert_eq!(title_sort("Die Stadt", "jpn"), "Die Stadt");
        assert_eq!(author_sort(&["Terry Pratchett".into(), "Neil Gaiman".into()]), "Pratchett, Terry & Gaiman, Neil");
        assert_eq!(author_sort(&["Dr. Martin Luther King Jr.".into()]), "King, Martin Luther Jr.");
        assert_eq!(author_sort(&["Homer".into()]), "Homer");
        assert_eq!(author_sort(&["Le Guin, Ursula K.".into()]), "Le Guin, Ursula K.");
    }

    #[test]
    fn keeps_unknown_fields_and_history() {
        let dir = std::env::temp_dir().join(format!("armarius-card-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(CARD_FILE), r#"{"format": 1, "id": "abc", "title": "Mort", "futureField": {"x": 1}}"#).unwrap();
        let mut card = Card::read(&dir).unwrap();
        assert_eq!(card.title, "Mort");
        fs::write(dir.join(COVER_FILE), b"old cover").unwrap();
        let first = backup(&dir, 1_795_429_800, true).unwrap();
        let second = backup(&dir, 1_795_429_800, false).unwrap();
        assert_eq!((first.as_str(), second.as_str()), ("20261123T103000Z", "20261123T103000Z-2"));
        card.title = "Mort (new)".into();
        card.write(&dir).unwrap();
        let text = fs::read_to_string(dir.join(CARD_FILE)).unwrap();
        assert!(text.contains("\"futureField\"") && text.contains("Mort (new)"));
        let entries = history(&dir);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].cover.is_some() && entries[1].cover.is_none());
        // a card from a newer version is refused rather than rewritten
        fs::write(dir.join(CARD_FILE), r#"{"format": 99, "id": "abc", "title": "Mort"}"#).unwrap();
        assert_eq!(Card::read(&dir).unwrap_err().code, "newerLibrary");
        let _ = fs::remove_dir_all(&dir);
    }

    fn book_folder(name: &str, id: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("armarius-card-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Card { format: CARD_FORMAT, id: id.into(), title: "Mort".into(), tags: vec!["Fantasy".into()], ..Default::default() }.write(&dir).unwrap();
        dir
    }

    #[test]
    fn history_keeps_a_bounded_number_of_entries_in_order() {
        let dir = book_folder("bounded", "card-bounded");
        // twelve in one second, then more in the seconds after: the tenth comes after the ninth
        let mut made = Vec::new();
        for n in 0..12 {
            made.push(backup(&dir, 1_795_429_800, n % 2 == 0).unwrap());
        }
        assert_eq!(history(&dir).iter().map(|e| e.stamp.clone()).collect::<Vec<_>>(), made);
        for n in 0..15 {
            made.push(backup(&dir, 1_795_429_801 + n, true).unwrap());
        }
        let kept = history(&dir);
        assert_eq!(kept.len(), HISTORY_KEPT);
        // the oldest went, with their covers
        assert_eq!(kept.iter().map(|e| e.stamp.clone()).collect::<Vec<_>>(), made[made.len() - HISTORY_KEPT..]);
        let files = fs::read_dir(dir.join(HISTORY_DIR)).unwrap().count();
        assert_eq!(files, HISTORY_KEPT + kept.iter().filter(|e| e.cover.is_some()).count());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_keeps_what_the_library_is_set_to_and_takes_away_only_at_the_next_change() {
        let tmp = std::env::temp_dir().join(format!("armarius-card-kept-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let library = tmp.join("library");
        super::super::ensure_marker(&library, 0).unwrap();
        assert_eq!(history_kept(&library), HISTORY_KEPT);
        let dir = library.join("Pratchett").join("Mort");
        fs::create_dir_all(&dir).unwrap();
        Card { format: CARD_FORMAT, id: "card-kept".into(), title: "Mort".into(), ..Default::default() }.write(&dir).unwrap();
        for n in 0..8 {
            backup(&dir, 1_795_429_800 + n, false).unwrap();
        }
        assert_eq!(history(&dir).len(), 8);
        // set lower: nothing goes now
        assert_eq!(super::super::set_history_kept(&library, 3).unwrap(), 3);
        assert_eq!(history_kept(&library), 3);
        assert_eq!(history(&dir).len(), 8);
        // the library's own marker kept what it had
        let marker = super::super::read_marker(&library).unwrap();
        assert_eq!((marker.app.as_str(), marker.history_kept), ("Armarius", Some(3)));
        // at the book's next change, its oldest go
        let last = backup(&dir, 1_795_429_900, false).unwrap();
        let kept = history(&dir);
        assert_eq!(kept.len(), 3);
        assert_eq!(kept.last().unwrap().stamp, last);
        // set higher: kept as they come; never less than one, nor more than the most
        assert_eq!(super::super::set_history_kept(&library, 0).unwrap(), 1);
        assert_eq!(super::super::set_history_kept(&library, 1_000_000).unwrap(), HISTORY_MOST);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_card_changed_by_another_program_meanwhile_is_not_written_over() {
        let dir = book_folder("changed", "card-changed");
        let mut open = Open::at(&dir).unwrap();
        let stamp = open.keep(1_795_429_800, false).unwrap();
        // a sync tool brings another device's change between the reading and the writing
        let theirs = r#"{"format": 1, "id": "card-changed", "title": "Mort", "tags": ["Fantasy", "From the other computer"], "publisher": "Gollancz"}"#;
        fs::write(dir.join(CARD_FILE), theirs).unwrap();
        assert!(open.write(|card| card.title = "Mort (here)".into()).unwrap());
        let card = Card::read(&dir).unwrap();
        // both changes are kept: this one, and the other program's
        assert_eq!(card.title, "Mort (here)");
        assert_eq!(card.tags, vec!["Fantasy", "From the other computer"]);
        assert_eq!(card.publisher.as_deref(), Some("Gollancz"));
        // undoing this change gives the other program's card back, not the one first read
        assert_eq!(fs::read_to_string(dir.join(HISTORY_DIR).join(format!("{stamp}-book.json"))).unwrap(), theirs);
        drop(open);

        // a program that keeps writing: after a few tries, nothing is written over it
        let mut open = Open::at(&dir).unwrap();
        let other = |n: usize| format!(r#"{{"format": 1, "id": "card-changed", "title": "Theirs {n}"}}"#);
        let tries = std::cell::Cell::new(0);
        let outcome = open.write(|card| {
            tries.set(tries.get() + 1);
            fs::write(dir.join(CARD_FILE), other(tries.get())).unwrap();
            card.tags.push("Mine".into());
        });
        assert_eq!(outcome.unwrap_err().code, "cardChanged");
        assert_eq!(fs::read_to_string(dir.join(CARD_FILE)).unwrap(), other(tries.get()));
        assert!(fs::read_dir(&dir).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(durable::PART)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_card_written_before_its_files_were_renamed_still_finds_them() {
        let dir = book_folder("renaming", "card-renaming");
        fs::write(dir.join("Mort - old.epub"), b"book").unwrap();
        // the card was written with both names, then the power went: the file has its old name
        let mut card = Card::read(&dir).unwrap();
        card.files = vec![BookFile { name: "Mort - new.epub".into(), format: "EPUB".into(), size: 4, sha256: None, converted: None }];
        card.renaming.insert("Mort - new.epub".into(), "Mort - old.epub".into());
        card.write(&dir).unwrap();
        let read = Card::read(&dir).unwrap();
        assert_eq!(read.files[0].name, "Mort - old.epub");
        assert!(read.renaming.is_empty());
        // once renamed, the new name is the one
        fs::rename(dir.join("Mort - old.epub"), dir.join("Mort - new.epub")).unwrap();
        assert_eq!(Card::read(&dir).unwrap().files[0].name, "Mort - new.epub");

        // a file moved in from elsewhere in the library (a folder being taken in): the next writer
        // of the book moves it, and the card forgets where it came from
        let library = dir.join("library");
        let book = library.join("Terry Pratchett/Sourcery");
        fs::create_dir_all(&book).unwrap();
        fs::create_dir_all(library.join("Inbox")).unwrap();
        fs::write(library.join("Inbox/sourcery.epub"), b"sourcery").unwrap();
        let mut card = Card { format: CARD_FORMAT, id: "card-sourcery".into(), title: "Sourcery".into(), ..Default::default() };
        card.files = vec![BookFile { name: "Sourcery.epub".into(), format: "EPUB".into(), size: 8, sha256: Some(create::hash_file(&library.join("Inbox/sourcery.epub")).unwrap().0), converted: None }];
        card.renaming.insert("Sourcery.epub".into(), "../../Inbox/sourcery.epub".into());
        card.write(&book).unwrap();
        let open = Open::at(&book).unwrap();
        assert!(open.card.renaming.is_empty());
        assert_eq!(fs::read(book.join("Sourcery.epub")).unwrap(), b"sourcery");
        assert!(!library.join("Inbox/sourcery.epub").exists());
        assert!(Card::read(&book).unwrap().renaming.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
