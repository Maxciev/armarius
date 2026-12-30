//! One book and its files: two books that are the same one made one, another file attached to
//! a book as a format.
//!
//! **Two made one.** The book kept receives the formats it lacks from the other, each copied,
//! forced onto the disk and read back before anything else is done; then its card takes, field by
//! field, what the user chose, as two cards of a sync conflict are settled (`found.rs`): each
//! field where the two differ is offered with a choice already made (the one that has a value,
//! else the one changed last), which the user can turn; then the other book's folder goes to the
//! recycle bin, whole (or the library's, where the disk has none). Until that last rename both
//! books are whole in their folders: Armarius stopped at any moment leaves the book kept with
//! some formats more, and the other where it was. The highlights and notes of the two are put
//! together in the book kept (`notes.rs`) before the other goes.
//!
//! **A file attached.** A book file the user gives (a button on the book's page, or the file
//! dropped on it) is copied into the book's folder the same way and named on its card. A format
//! the book has already is not replaced unless the user said so; replaced, the earlier file goes
//! to the library's bin, from which Ctrl+Z brings it back.
//!
//! Each is one gesture of the journal (`undo.rs`): Ctrl+Z takes the formats brought in to the
//! library's bin, puts back the card the book kept had, and takes the other book out of the bin.

use super::apply::{tidy, write_cover};
use super::card::{self, BookFile, COVER_FILE, Card, Open, extension_of, own_file};
use super::create::{copy_checked, hash_file};
use super::found::{self, Side};
use super::undo::{Way, changed_back, files_back};
use super::{bin, edit, index, lock, marks, names, notes, people, waiting};
use crate::bookfile;
use crate::calibre::Book;
use crate::durable;
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64};

/// Which of the two books a field, or the cover, is taken from.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Pick {
    Keep,
    Other,
}

/// A field where the two cards differ, as the window offers it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    /// Its name in the card (`title`, `authors`, `series`…).
    pub name: String,
    /// Its value in each card; absent where the card has none.
    pub keep: Option<Value>,
    pub other: Option<Value>,
    /// The choice made before the user turns it.
    pub proposed: Pick,
}

/// Two books side by side, before they are made one.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub keep: Book,
    pub other: Book,
    /// Where the cards differ, in the order of a book's page.
    pub fields: Vec<Choice>,
    /// How many fields are the same in both.
    pub same: usize,
    /// The formats the book kept will receive.
    pub formats: Vec<String>,
    /// Both have a cover: which to keep is a choice (`cover_proposed`).
    pub covers: bool,
    pub cover_proposed: Pick,
}

/// What the user chose: a field not named takes its proposed value.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Picks {
    pub fields: BTreeMap<String, Pick>,
    pub cover: Option<Pick>,
}

/// What making two books one did.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Merged {
    /// The book kept, as the index has it now.
    pub book: Book,
    /// The other's number, gone from the library.
    pub gone: i64,
    /// The formats it received.
    pub formats: Vec<String>,
    /// Where the other's folder went.
    pub bin: bin::Gone,
}

/// The fields of a card that are no choice: who the book is, its files (the formats of both are
/// kept), its cover (a choice of its own) and Armarius's own bookkeeping.
const NOT_CHOSEN: [&str; 5] = ["id", "format", "files", "cover", "renaming"];

/// The fields of a card that are Armarius's own record of the book, not what the user reads of it:
/// not offered as a choice, and taken as the choice made before the user's says (`proposed`: the
/// date added the earlier; when it was organized, and where it came from, the book that has one,
/// else the one changed last). The days finished are those of both, and "set aside" goes with the
/// reading chosen (`merge_noted`).
const NOT_ASKED: [&str; 5] = ["added", "organized", "origin", "aside", "finished"];

fn fields_of(card: &Card) -> AppResult<Map<String, Value>> {
    match serde_json::to_value(card).map_err(|e| AppError::new("internal", e))? {
        Value::Object(fields) => Ok(super::fields::apart(fields)),
        _ => Err(AppError::new("internal", "a card that is no object")),
    }
}

fn empty(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) => text.trim().is_empty(),
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(items)) => items.is_empty(),
        _ => false,
    }
}

/// The choice made before the user's: the book that has a value; for the reading, the further
/// on; for the date it was added, the earlier; else the card that changed it last, as the dates
/// each card gives its fields say, and the book kept when they say nothing.
fn proposed(name: &str, keep: &Map<String, Value>, other: &Map<String, Value>) -> Pick {
    let (mine, theirs) = (keep.get(name), other.get(name));
    if empty(mine) {
        return Pick::Other;
    }
    if empty(theirs) {
        return Pick::Keep;
    }
    match name {
        "reading" => {
            let rank = |v: Option<&Value>| match v.and_then(|v| v.get("status")).and_then(Value::as_str) {
                Some("read") => 2,
                Some(_) => 1,
                None => 0,
            };
            if rank(theirs) > rank(mine) { Pick::Other } else { Pick::Keep }
        }
        "added" => {
            if theirs.and_then(Value::as_str) < mine.and_then(Value::as_str) {
                Pick::Other
            } else {
                Pick::Keep
            }
        }
        _ => match (found::when_changed(keep, name), found::when_changed(other, name)) {
            (Some(a), Some(b)) if b > a => Pick::Other,
            (None, Some(_)) => Pick::Other,
            _ => Pick::Keep,
        },
    }
}

/// Where the cards differ, each with its choice made, and how many fields are the same.
fn choices(keep: &Map<String, Value>, other: &Map<String, Value>) -> (Vec<Choice>, usize) {
    let (fields, same) = found::compare(keep, other, None);
    let choices = fields
        .into_iter()
        .filter(|f| !NOT_CHOSEN.contains(&f.name.as_str()) && !NOT_ASKED.contains(&f.name.as_str()))
        .map(|f| Choice { proposed: proposed(&f.name, keep, other), name: f.name, keep: f.original, other: f.copy })
        .collect();
    (choices, same)
}

/// The formats `other` has that `keep` lacks.
fn brought<'a>(keep: &Card, other: &'a Card) -> Vec<&'a BookFile> {
    let mut out: Vec<&BookFile> = Vec::new();
    for file in &other.files {
        if !keep.files.iter().chain(out.iter().copied()).any(|f| f.format.eq_ignore_ascii_case(&file.format)) {
            out.push(file);
        }
    }
    out
}

/// The formats of which the book kept has a file of its own, not the other's.
pub(super) fn another_file(keep: &Card, other: &Card) -> Vec<String> {
    let same = |a: &BookFile, b: &BookFile| a.format.eq_ignore_ascii_case(&b.format) && a.sha256.is_some() && a.sha256 == b.sha256;
    keep.files.iter().filter(|own| !other.files.iter().any(|f| same(own, f))).map(|own| own.format.clone()).collect()
}

fn place(data: &Path, id: i64) -> AppResult<index::Location> {
    index::by_id(data, id)?.ok_or_else(|| AppError::new("bookNotInLibrary", id))
}

/// The two books side by side, the choices made before the user's.
pub fn compare(library: &Path, data: &Path, keep: i64, other: i64) -> AppResult<Comparison> {
    if keep == other {
        return Err(AppError::new("internal", "one book is not two"));
    }
    let (a, b) = (place(data, keep)?, place(data, other)?);
    let (dir_a, dir_b) = (library.join(&a.folder), library.join(&b.folder));
    let (card_a, card_b) = (Card::read(&dir_a)?, Card::read(&dir_b)?);
    let (mine, theirs) = (fields_of(&card_a)?, fields_of(&card_b)?);
    let (mut fields, same) = choices(&mine, &theirs);
    // (the marks of another than the library's first person are not the cards': theirs are put
    // together by `people::join`, and the first's as proposed, which is no question to ask them)
    if index::shown(data)?.is_some() {
        fields.retain(|field| !["reading", "rating"].contains(&field.name.as_str()));
    }
    let (cover_a, cover_b) = (dir_a.join(COVER_FILE).is_file(), dir_b.join(COVER_FILE).is_file());
    // the larger cover, when both have one
    let height = |dir: &Path| image::image_dimensions(dir.join(COVER_FILE)).map_or(0, |(_, h)| h);
    let cover_proposed = if !cover_a || (cover_b && height(&dir_b) > height(&dir_a)) { Pick::Other } else { Pick::Keep };
    Ok(Comparison {
        keep: index::view(keep, &a.folder, &people::as_shown(library, data, card_a.clone())?, cover_a),
        other: index::view(other, &b.folder, &people::as_shown(library, data, card_b.clone())?, cover_b),
        formats: brought(&card_a, &card_b).iter().map(|f| f.format.to_uppercase()).collect(),
        fields,
        same,
        covers: cover_a && cover_b,
        cover_proposed: if cover_a && cover_b {
            cover_proposed
        } else if cover_b {
            Pick::Other
        } else {
            Pick::Keep
        },
    })
}

/// A file name free in `dir`: the name itself, else "name (2).ext"… The name of the file that is
/// to be named (`own`), if it is in `dir` already, is free for it. A name the card gives already
/// (`named`) is not, though its file may be missing: one would be taken for the other.
fn free_name(dir: &Path, stem: &str, extension: &str, named: &[BookFile], own: Option<&str>) -> String {
    let on_card = |name: &str| named.iter().any(|f| names::key(&f.name) == names::key(name));
    let mut names = (1..).map(|n| if n == 1 { format!("{stem}.{extension}") } else { format!("{stem} ({n}).{extension}") });
    names.find(|name| own == Some(name.as_str()) || !(dir.join(name).exists() || on_card(name))).expect("a free name")
}

/// Copies the files given into `dir`, named after the book (`stem`), each checked; none of them
/// is left when one fails. The card's entries for them. `named`: the files the card names already.
fn copy_in(dir: &Path, stem: &str, named: &[BookFile], files: &[(PathBuf, &BookFile)]) -> AppResult<Vec<BookFile>> {
    let (cancel, copied) = (AtomicBool::new(false), AtomicU64::new(0));
    let mut written: Vec<BookFile> = Vec::new();
    for (source, file) in files {
        let name = free_name(dir, stem, &extension_of(file), named, None);
        match copy_checked(source, &dir.join(&name), &cancel, &copied) {
            Ok((sha256, size)) => written.push(BookFile { name, format: file.format.to_uppercase(), size, sha256: Some(sha256), converted: file.converted.clone() }),
            Err(e) => {
                for done in &written {
                    let _ = fs::remove_file(dir.join(&done.name));
                }
                return Err(AppError::new("duplicateCopyFailed", e));
            }
        }
    }
    Ok(written)
}

/// Writes onto the open card the files just copied into its folder: one way back, which takes
/// them to the library's bin.
fn note_files_in(open: &mut Open, id: i64, files: Vec<BookFile>, now: i64, noted: &mut Vec<Way>) -> AppResult<()> {
    if files.is_empty() {
        return Ok(());
    }
    let back_changed = open.card.changed.get("files").cloned();
    let stamp = card::iso(now);
    open.write(|card| {
        for file in &files {
            if !card.files.iter().any(|f| f.name == file.name) {
                card.files.push(file.clone());
            }
        }
        card.changed.insert("files".into(), stamp.clone());
    })?;
    noted.push(Way::Files { id, book: open.card.id.clone(), title: open.card.title.clone(), files, on: true, entries: vec![], at: vec![], back_changed, left_changed: Some(stamp) });
    Ok(())
}

/// Makes `other` one with `keep`: `keep` receives the formats it lacks, and on its card each field
/// where the two differ is taken as `picks` says (else as proposed); the cover too. Then `other`'s
/// folder goes to the system's recycle bin (`system`), else the library's. Each step is noted for
/// Ctrl+Z in `noted`: the formats brought in, the card, the notes brought, the book removed.
#[allow(clippy::too_many_arguments)]
pub fn merge_noted(library: &Path, data: &Path, keep: i64, other: i64, picks: &Picks, now: i64, system: &dyn Fn(&Path) -> Result<(), String>, noted: &mut Vec<Way>) -> AppResult<Merged> {
    if keep == other {
        return Err(AppError::new("internal", "one book is not two"));
    }
    let (kept_at, other_at) = (place(data, keep)?, place(data, other)?);
    let (dir, from) = (library.join(&kept_at.folder), library.join(&other_at.folder));
    // both books held to the end: neither changes while it is read, copied or removed
    let _held = lock::hold([lock::book(&Card::read(&dir)?.id), lock::book(&Card::read(&from)?.id)]);
    let mut open = Open::at(&dir)?;
    let theirs = Card::read(&from)?;
    // (notes that could not go with the book stop all of it, before anything is written)
    notes::can_bring(&dir, &from)?;
    people::can_join(library)?;

    // the formats it lacks, copied and checked before anything is written
    let stem = names::file_stem(&open.card.authors, &open.card.title);
    // (one that is not there stops all of it: the other book does not go with a file not brought)
    let missing = |file: &BookFile| AppError::new("duplicateCopyFailed", format!("{}: not in the book's folder", file.name));
    let sources: Vec<(PathBuf, &BookFile)> = brought(&open.card, &theirs).into_iter().map(|f| Ok((own_file(&from, &f.name).ok_or_else(|| missing(f))?, f))).collect::<AppResult<_>>()?;
    let added = copy_in(&dir, &stem, &open.card.files, &sources)?;
    let formats: Vec<String> = added.iter().map(|f| f.format.clone()).collect();
    let another_file = another_file(&open.card, &theirs);
    super::cut_point();
    note_files_in(&mut open, keep, added, now, noted)?;
    super::cut_point();

    // the card, field by field
    let (mine, other_fields) = (fields_of(&open.card)?, fields_of(&theirs)?);
    let (fields, _) = found::compare(&mine, &other_fields, None);
    let mut sides: BTreeMap<String, Side> = BTreeMap::new();
    for field in &fields {
        let pick = if NOT_CHOSEN.contains(&field.name.as_str()) {
            Pick::Keep
        } else if NOT_ASKED.contains(&field.name.as_str()) {
            proposed(&field.name, &mine, &other_fields)
        } else {
            picks.fields.get(&field.name).copied().unwrap_or_else(|| proposed(&field.name, &mine, &other_fields))
        };
        sides.insert(field.name.clone(), if pick == Pick::Keep { Side::Original } else { Side::Copy });
    }
    let mut chosen: Card = serde_json::from_value(Value::Object(super::fields::together(found::merged(&mine, &other_fields, None, &sides)?))).map_err(|e| AppError::new("internal", e))?;
    // the identifiers of both: the one chosen, then what the other adds
    let (first, second) = if sides.get("identifiers") == Some(&Side::Copy) { (&theirs, &open.card) } else { (&open.card, &theirs) };
    chosen.identifiers = first.identifiers.clone();
    for (kind, value) in &second.identifiers {
        chosen.identifiers.entry(kind.clone()).or_insert_with(|| value.clone());
    }
    chosen.finished = marks::days_of(open.card.finished.iter().chain(&theirs.finished).cloned());
    chosen.aside = match sides.get("reading") {
        Some(Side::Copy) => theirs.aside.clone(),
        Some(Side::Original) => open.card.aside.clone(),
        None => open.card.aside.clone().or_else(|| theirs.aside.clone()),
    };
    if marks::is_read(&chosen) {
        chosen.aside = None;
    }
    let has_cover = dir.join(COVER_FILE).is_file();
    let other_cover = from.join(COVER_FILE).is_file()
        && match picks.cover {
            Some(pick) => pick == Pick::Other,
            None => !has_cover,
        };
    chosen.cover = if other_cover { Some(COVER_FILE.to_string()) } else { open.card.cover.clone() };
    let whole = |card: &Card| Card { format: card.format, id: card.id.clone(), files: card.files.clone(), renaming: card.renaming.clone(), ..chosen.clone() };
    let mut folder = kept_at.folder.clone();
    if whole(&open.card) != open.card || other_cover {
        let cover = if other_cover { Some(fs::read(from.join(COVER_FILE))?) } else { None };
        let kept = open.keep(now, cover.is_some())?;
        if let Some(cover) = &cover {
            write_cover(&dir, cover)?;
            super::cut_point();
        }
        // (its folder renamed when the title or the author chosen is the other's, as an edit does:
        // marked in the index first, so that a cut before the index is told reads it again)
        index::moving(data, &[keep])?;
        let called = waiting::called(library, data, &open.card, &kept_at.folder);
        folder = tidy(library, data, &kept_at.folder, &mut open, |card| *card = whole(card))?;
        noted.push(Way::card_moved(keep, &open.card, kept, called, &waiting::called(library, data, &open.card, &folder)));
        super::cut_point();
    }
    let brought = notes::bring(&library.join(&folder), Some(&from), &another_file, &notes::Brought::new(), false, now)?;
    noted.push(Way::Notes { id: keep, book: open.card.id.clone(), title: open.card.title.clone(), other: theirs.id.clone(), another_file, brought });
    super::cut_point();
    people::join(library, keep, &open.card, &theirs.id, now, noted)?;
    super::cut_point();
    drop(open);
    let book = index::refresh(library, data, keep, &folder)?;
    super::cut_point();

    // the other goes, whole, last; and not with a note that is not in the book kept
    if !notes::all_in(Some(&library.join(&folder)), &from)? {
        return Err(AppError::new("notesChanged", from.display()));
    }
    let bin = edit::remove_noted(library, data, other, system, noted)?;
    Ok(Merged { book, gone: other, formats, bin })
}

/// What attaching a file did.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Attached {
    pub book: Book,
    /// The format attached ("EPUB").
    pub format: String,
    /// It took the place of the book's file of that format, which went to the library's bin.
    pub replaced: bool,
}

/// Attaches the book file at `source` to the book `id` as a format: copied into its folder,
/// checked, and named on its card; the file given is left where it is. A format the book has is
/// replaced only with `replace` (else the error "formatThere", naming it), its earlier file going
/// to the library's bin. Noted for Ctrl+Z in `noted`.
///
/// An earlier file that cannot be moved (open in another program, on Windows) leaves the book as it
/// was, the file brought in taken away: once it is closed, the same gesture does it. Should even
/// that fail, what was done is in `noted`, with the error.
pub fn attach_noted(library: &Path, data: &Path, id: i64, source: &Path, replace: bool, now: i64, noted: &mut Vec<Way>) -> AppResult<Attached> {
    let (format, _) = bookfile::format_of(source).ok_or_else(|| AppError::new("notABookFile", source.display()))?;
    let (sha256, size) = hash_file(source).map_err(|e| AppError::new("bookFileMissing", format!("{}: {e}", source.display())))?;
    let (location, mut open) = Open::book(library, data, id)?;
    let dir = open.dir.clone();
    if open.card.files.iter().any(|f| f.sha256.as_deref() == Some(sha256.as_str())) {
        return Err(AppError::new("alreadyInBook", &open.card.title));
    }
    let earlier: Option<BookFile> = open.card.files.iter().find(|f| f.format.eq_ignore_ascii_case(&format)).cloned();
    if earlier.is_some() && !replace {
        return Err(AppError::new("formatThere", &format));
    }
    let stem = names::file_stem(&open.card.authors, &open.card.title);
    let given = BookFile { name: source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), format: format.clone(), size, sha256: Some(sha256.clone()), converted: None };
    let mut added = copy_in(&dir, &stem, &open.card.files, &[(source.to_path_buf(), &given)])?;
    if added.first().and_then(|f| f.sha256.as_deref()) != Some(sha256.as_str()) {
        for file in &added {
            let _ = fs::remove_file(dir.join(&file.name));
        }
        return Err(AppError::new("duplicateCopyFailed", format!("{}: the file changed while it was being attached", source.display())));
    }
    let mut new = added.remove(0);
    let first_way = noted.len();
    // (read before the card names the new file: what Ctrl+Z puts back)
    let had = (open.card.files.clone(), open.card.changed.get("files").cloned());
    super::cut_point();
    note_files_in(&mut open, id, vec![new.clone()], now, noted)?;
    super::cut_point();

    if let Some(earlier) = &earlier {
        // off the card, then to the library's bin, from which Ctrl+Z brings it back
        let at = had.0.iter().position(|f| f.name == earlier.name).into_iter().collect();
        let (book, title) = (open.card.id.clone(), open.card.title.clone());
        let out = |entry: String| Way::Files {
            id,
            book,
            title,
            files: vec![earlier.clone()],
            on: false,
            entries: vec![entry],
            at,
            back_changed: had.1.clone(),
            left_changed: Some(had.1.clone().unwrap_or_default()),
        };
        open.write(|card| card.files.retain(|f| f.name != earlier.name))?;
        super::cut_point();
        let entry = match bin::file_away(library, &dir, &open.card, earlier, &open.card.title) {
            Ok(entry) => entry,
            Err(error) => {
                // the card first, then the file it no longer names: a cut between the two leaves
                // a file more, never a card naming a file that is gone
                let as_it_was = open.write(|card| {
                    card.files.retain(|f| f.name != new.name);
                    files_back(card, &had.0);
                    changed_back(card, "files", &had.1);
                });
                if as_it_was.is_ok() {
                    noted.truncate(first_way);
                    let _ = fs::remove_file(dir.join(&new.name));
                    let _ = index::refresh(library, data, id, &location.folder);
                } else {
                    // (off the card and still in the folder: Ctrl+Z puts it back on the card)
                    noted.insert(first_way, out(String::new()));
                }
                return Err(error);
            }
        };
        // (noted before the file brought in: Ctrl+Z takes the new one away before the earlier comes
        // back to its name, and Ctrl+Shift+Z the other way round)
        noted.insert(first_way, out(entry));
        // the new file takes the name the earlier had, when it is the book's own (when it is not,
        // the new one has the book's own name already, and keeps it): the card names both while it
        // changes name (`Card::renaming`), so that a cut leaves it found
        let wanted = free_name(&dir, &stem, &extension_of(&new), &open.card.files, Some(&new.name));
        if wanted != new.name {
            let was = new.name.clone();
            open.write(|card| {
                for file in card.files.iter_mut().filter(|f| f.name == was) {
                    file.name = wanted.clone();
                }
                card.renaming.insert(wanted.clone(), was.clone());
            })?;
            super::cut_point();
            if durable::rename_waiting(&dir.join(&was), &dir.join(&wanted), true).is_err() {
                // (open elsewhere: it keeps its name)
                open.write(|card| {
                    for file in card.files.iter_mut().filter(|f| f.name == wanted) {
                        file.name = was.clone();
                    }
                })?;
            } else {
                new.name = wanted;
            }
            super::cut_point();
            open.write(|card| card.renaming.clear())?;
        }
    }
    drop(open);
    let book = index::refresh(library, data, id, &location.folder)?;
    Ok(Attached { book, format, replaced: earlier.is_some() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bookfile::tests::{MORT_OPF, png, write_epub};
    use crate::folder::bin::tests::folder_bytes;
    use crate::folder::undo::{self, Bins, Kind, What};
    use crate::folder::{self, add, fields, shelves};
    use std::sync::atomic::AtomicBool;

    struct Place {
        tmp: PathBuf,
        library: PathBuf,
        data: PathBuf,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            index::close(&self.data);
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }

    /// A library of Mort twice, from two files that differ: the second read, with a format more.
    fn two_morts(name: &str) -> (Place, i64, i64) {
        let tmp = std::env::temp_dir().join(format!("armarius-merge-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        folder::open(&data, &library, 0).unwrap();
        let mut ids = Vec::new();
        for (n, size) in [(1, 80), (2, 60)] {
            let inbox = tmp.join(format!("inbox{n}"));
            fs::create_dir_all(&inbox).unwrap();
            let opf = if n == 2 { MORT_OPF.replace("<dc:title>Mort</dc:title>", "<dc:title>Mort (a novel)</dc:title>") } else { MORT_OPF.to_string() };
            write_epub(&inbox.join("Mort.epub"), &opf, Some(("images/the cover.png", &png(size, size * 3 / 2))));
            ids.extend(add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap().added);
        }
        let second = ids[1];
        let at = library.join(index::by_id(&data, second).unwrap().unwrap().folder);
        fs::write(at.join("Mort.azw3"), b"not a real book").unwrap();
        let mut card = Card::read(&at).unwrap();
        card.files.push(BookFile { name: "Mort.azw3".into(), format: "AZW3".into(), size: 15, sha256: None, converted: None });
        card.reading = Some(card::Reading { status: "read".into(), ..Default::default() });
        card.publisher = Some("Corgi".into());
        card.changed.insert("publisher".into(), "2026-12-01T00:00:00Z".into());
        card.write(&at).unwrap();
        index::refresh(&library, &data, second, &index::by_id(&data, second).unwrap().unwrap().folder).unwrap();
        (Place { tmp, library, data }, ids[0], second)
    }

    fn refusing() -> Bins<'static> {
        Bins { take: &|_| Err("no bin here".into()), restore: &|_| Err("no bin here".into()) }
    }

    fn turn(place: &Place, back: bool) -> undo::Turned {
        let cancel = AtomicBool::new(false);
        undo::turn(&place.library, &place.data, None, back, 2_000_000_000, &cancel, &|_, _| {}, &refusing()).unwrap()
    }

    /// "Undo the last change" after two books made one gives the book its own values back, those
    /// the other book had dated before included.
    #[test]
    fn the_last_change_undone_after_two_books_made_one() {
        let (place, first, second) = two_morts("undone-by-its-page");
        let at = place.library.join(index::by_id(&place.data, second).unwrap().unwrap().folder);
        let mut card = Card::read(&at).unwrap();
        card.changed.insert("title".into(), "2026-12-01T00:00:00Z".into());
        card.write(&at).unwrap();
        let read = || Card::read(&place.library.join(index::by_id(&place.data, first).unwrap().unwrap().folder)).unwrap();
        let before = read();
        let refuses = |_: &Path| Err("no bin".to_string());
        merge_noted(&place.library, &place.data, first, second, &Picks::default(), 1_795_500_000, &refuses, &mut Vec::new()).unwrap();
        assert_ne!(read().title, before.title);
        crate::folder::edit::undo(&place.library, &place.data, first).unwrap();
        assert_eq!((read().title, read().publisher), (before.title, before.publisher));
    }

    #[test]
    fn two_books_made_one_field_by_field_and_taken_back() {
        let (place, first, second) = two_morts("one");
        // the second added earlier, and organized: Armarius's own record, which differs
        let second_at = place.library.join(index::by_id(&place.data, second).unwrap().unwrap().folder);
        let mut card = Card::read(&second_at).unwrap();
        card.added = Some("1960-01-01T00:00:00Z".into());
        card.organized = Some("2026-10-17T07:29:58Z".into());
        card.write(&second_at).unwrap();
        let compared = compare(&place.library, &place.data, first, second).unwrap();
        // which is no choice offered: no field by its name, no date as the program writes it
        assert!(compared.fields.iter().all(|f| !NOT_ASKED.contains(&f.name.as_str())));
        assert_eq!(compared.formats, vec!["AZW3"]);
        assert!(compared.covers);
        // the first's cover is the larger
        assert_eq!(compared.cover_proposed, Pick::Keep);
        let pick = |name: &str| compared.fields.iter().find(|f| f.name == name).map(|f| f.proposed);
        // the title differs: the first's, as nothing says the other changed it later
        assert_eq!(pick("title"), Some(Pick::Keep));
        // only the second has a publisher and a reading
        assert_eq!((pick("publisher"), pick("reading")), (Some(Pick::Other), Some(Pick::Other)));
        // who the book is and its files are no choice
        assert!(compared.fields.iter().all(|f| !NOT_CHOSEN.contains(&f.name.as_str())));

        let first_dir = place.library.join(index::by_id(&place.data, first).unwrap().unwrap().folder);
        let first_before = folder_bytes(&first_dir);
        let second_folder = index::by_id(&place.data, second).unwrap().unwrap().folder;
        let second_before = folder_bytes(&place.library.join(&second_folder));
        // the user takes the second's title, and the second's cover (a pick of a field not
        // offered is not followed)
        let picks = Picks { fields: [("title".to_string(), Pick::Other), ("added".to_string(), Pick::Keep)].into(), cover: Some(Pick::Other) };
        let mut ways = Vec::new();
        let refuses = |_: &Path| Err("this disk has no recycle bin".to_string());
        let done = merge_noted(&place.library, &place.data, first, second, &picks, 1_795_500_000, &refuses, &mut ways).unwrap();
        assert_eq!((done.formats.clone(), done.bin, done.gone), (vec!["AZW3".to_string()], bin::Gone::LibraryBin, second));
        assert_eq!(done.book.title, "Mort (a novel)");
        assert_eq!(done.book.formats, vec!["AZW3", "EPUB"]);
        assert_eq!(done.book.read.as_deref(), Some("read"));
        let kept = place.library.join(&done.book.path);
        let card = Card::read(&kept).unwrap();
        assert_eq!(card.publisher.as_deref(), Some("Corgi"));
        // the earlier date added, and organized as the one organized was
        assert_eq!((card.added.as_deref(), card.organized.as_deref()), (Some("1960-01-01T00:00:00Z"), Some("2026-10-17T07:29:58Z")));
        let azw3 = card.files.iter().find(|f| f.format == "AZW3").unwrap();
        assert_eq!(fs::read(kept.join(&azw3.name)).unwrap(), b"not a real book");
        assert!(azw3.sha256.is_some());
        // the cover is the second's
        assert_eq!(fs::read(kept.join(COVER_FILE)).unwrap(), second_before[COVER_FILE]);
        assert!(index::by_id(&place.data, second).unwrap().is_none());
        assert_eq!(ways.len(), 4);
        undo::record(&place.data, &place.library, What { kind: Kind::Merge, count: 2, name: done.book.title.clone() }, ways, 1_795_500_000).unwrap();

        // Ctrl+Z: the format brought goes, the card and cover come back, the other is back whole
        let back = turn(&place, true);
        assert_eq!((back.count, back.left.len()), (4, 0), "{:?}", back.left.iter().map(|l| &l.error).collect::<Vec<_>>());
        let first_now = place.library.join(index::by_id(&place.data, first).unwrap().unwrap().folder);
        assert_eq!(folder_bytes(&first_now).into_iter().filter(|(k, _)| !k.starts_with("history")).collect::<BTreeMap<_, _>>(), first_before);
        let second_back = index::load(&place.data).unwrap().into_iter().find(|b| b.title == "Mort (a novel)").unwrap();
        assert_eq!(folder_bytes(&place.library.join(&second_back.path)), second_before);

        // Ctrl+Shift+Z: made one again, the same way
        let again = turn(&place, false);
        assert_eq!((again.count, again.left.len()), (4, 0), "{:?}", again.left.iter().map(|l| &l.error).collect::<Vec<_>>());
        let books = index::load(&place.data).unwrap();
        assert_eq!(books.len(), 1);
        assert_eq!((books[0].title.as_str(), books[0].formats.clone()), ("Mort (a novel)", vec!["AZW3".to_string(), "EPUB".to_string()]));
    }

    #[test]
    fn the_notes_of_two_books_made_one_are_kept_together_and_taken_back() {
        use crate::folder::notes::{self, NOTES_FILE, NoteDraft, tests::highlight};
        let (place, first, second) = two_morts("notes");
        let (library, data) = (&place.library, &place.data);
        let now = 1_795_500_000;
        let texts = |id: i64| notes::get(library, data, id).unwrap().iter().map(|n| n.text.clone()).collect::<Vec<_>>();
        let dir_of = |id: i64| library.join(index::by_id(data, id).unwrap().unwrap().folder);
        notes::put(library, data, first, &highlight("the first's", 0.1), now).unwrap();
        notes::put(library, data, second, &highlight("the second's", 0.2), now).unwrap();
        notes::put(library, data, second, &NoteDraft { format: "AZW3".into(), ..highlight("in the format brought", 0.3) }, now).unwrap();
        let removed = notes::put(library, data, second, &highlight("removed", 0.4), now).unwrap();
        notes::remove(library, data, second, &removed.id, now).unwrap();
        let theirs = fs::read(dir_of(second).join(NOTES_FILE)).unwrap();

        // notes that could not go with the book stop the whole gesture before it begins
        fs::write(dir_of(second).join(NOTES_FILE), "{ cut").unwrap();
        let refuses = |_: &Path| Err("this disk has no recycle bin".to_string());
        let merge = |ways: &mut Vec<Way>| merge_noted(library, data, first, second, &Picks::default(), now, &refuses, ways);
        let mut ways = Vec::new();
        let before = (folder_bytes(&dir_of(first)), folder_bytes(&dir_of(second)));
        assert_eq!(merge(&mut ways).unwrap_err().code, "badNotes");
        assert!(ways.is_empty() && (folder_bytes(&dir_of(first)), folder_bytes(&dir_of(second))) == before);
        fs::write(dir_of(second).join(NOTES_FILE), &theirs).unwrap();

        let done = merge(&mut ways).unwrap();
        assert_eq!(texts(first), ["the first's", "the second's", "in the format brought"]);
        // a place is exact in its own file: the book kept has another EPUB, and took the AZW3
        let cfis: Vec<bool> = notes::get(library, data, first).unwrap().iter().map(|n| n.cfi.is_some()).collect();
        assert_eq!(cfis, [true, false, true]);
        assert_eq!(ways.iter().filter(|way| matches!(way, Way::Notes { .. })).count(), 1);
        undo::record(data, library, What { kind: Kind::Merge, count: 2, name: done.book.title }, ways, now).unwrap();

        // Ctrl+Z: the notes brought go, but the one changed since; the other book has its own back
        let kept = notes::get(library, data, first).unwrap().remove(1);
        notes::put(library, data, first, &NoteDraft { id: Some(kept.id), words: "since".into(), ..highlight("the second's", 0.2) }, now + 100).unwrap();
        let back = turn(&place, true);
        assert!(back.left.is_empty(), "{:?}", back.left);
        assert_eq!(texts(first), ["the first's", "the second's"]);
        let second = index::load(data).unwrap().into_iter().find(|b| b.id != first).unwrap().id;
        assert_eq!(fs::read(dir_of(second).join(NOTES_FILE)).unwrap(), theirs);

        // done again, they are back, with what the other book was given in between
        notes::put(library, data, second, &highlight("in between", 0.9), now + 200).unwrap();
        let again = turn(&place, false);
        assert!(again.left.is_empty(), "{:?}", again.left);
        assert_eq!(texts(first), ["the first's", "the second's", "in the format brought", "in between"]);
        assert_eq!(notes::get(library, data, first).unwrap()[1].words, "since");
        // and taken back once more
        assert!(turn(&place, true).left.is_empty());
        assert_eq!(texts(first), ["the first's", "the second's"]);

        // made one again by hand, not by Ctrl+Shift+Z: the removal the taking back left in the
        // book kept does not win over the notes of the book that goes
        let second = index::load(data).unwrap().into_iter().find(|b| b.id != first).unwrap().id;
        merge_noted(library, data, first, second, &Picks::default(), now, &refuses, &mut Vec::new()).unwrap();
        assert_eq!(texts(first), ["the first's", "the second's", "in the format brought", "in between"]);
    }

    /// Two Morts whose second has a note; the texts each book shows.
    fn with_a_note(name: &str) -> (Place, i64, i64) {
        let (place, first, second) = two_morts(name);
        notes::put(&place.library, &place.data, second, &notes::tests::highlight("the second's", 0.2), 1_795_500_000).unwrap();
        (place, first, second)
    }

    /// These books read by another person than the library's first, each on a day of its own.
    fn read_by_zoe(place: &Place, books: &[i64]) {
        // (a library made again where another was)
        people::opened_again(&place.library);
        let zoe = people::add(&place.library, "Zoé", 0).unwrap()[1].id.clone();
        for (n, id) in books.iter().enumerate() {
            let book = Card::read(&place.library.join(index::by_id(&place.data, *id).unwrap().unwrap().folder)).unwrap().id;
            let mark = |card: &mut Card| {
                (card.finished, card.rating) = (vec![format!("202{n}-03-14")], Some(n as f64 + 1.0));
                card.reading = Some(card::Reading { status: "read".into(), ..Default::default() });
                for field in ["reading", "finished", "rating"] {
                    card.changed.insert(field.into(), format!("202{n}-03-14T12:00:00Z"));
                }
            };
            assert!(people::OpenMark::open(&place.library, &zoe, &book).unwrap().write(0, &mark).unwrap());
        }
    }

    fn texts(place: &Place, id: i64) -> Vec<String> {
        notes::get(&place.library, &place.data, id).unwrap().into_iter().map(|n| n.text).collect()
    }

    fn merge_recorded(place: &Place, keep: i64, other: i64, system: &dyn Fn(&Path) -> Result<(), String>) {
        let mut ways = Vec::new();
        merge_noted(&place.library, &place.data, keep, other, &Picks::default(), 1_795_500_000, system, &mut ways).unwrap();
        undo::record(&place.data, &place.library, What { kind: Kind::Merge, count: 2, name: "Mort".into() }, ways, 1_795_500_000).unwrap();
    }

    fn other_than(place: &Place, id: i64) -> i64 {
        index::load(&place.data).unwrap().into_iter().find(|b| b.id != id).unwrap().id
    }

    #[test]
    fn a_book_without_notes_goes_into_one_whose_notes_do_not_read() {
        let (place, first, second) = two_morts("unread");
        let file = notes_file(&place, first);
        fs::write(&file, "{ cut").unwrap();
        merge_recorded(&place, first, second, &|_| Err("no bin here".into()));
        assert_eq!((index::load(&place.data).unwrap().len(), fs::read(&file).unwrap()), (1, b"{ cut".to_vec()));
    }

    #[test]
    fn a_merge_taken_back_then_made_the_other_way_round_keeps_the_notes() {
        let (place, first, second) = with_a_note("round");
        merge_recorded(&place, first, second, &|_| Err("no bin here".into()));
        assert!(turn(&place, true).left.is_empty());
        let second = other_than(&place, first);
        assert_eq!((texts(&place, first).len(), texts(&place, second)), (0, vec!["the second's".to_string()]));
        // the book the first merge wrote the removal in is now the one that leaves
        merge_recorded(&place, second, first, &|_| Err("no bin here".into()));
        assert_eq!(texts(&place, second), ["the second's"]);
        assert!(notes::get(&place.library, &place.data, second).unwrap()[0].cfi.is_some(), "with its exact place");
    }

    #[test]
    fn a_merge_taken_back_without_its_other_book_leaves_the_notes_where_they_are() {
        let (place, first, second) = with_a_note("emptied");
        // the system's bin takes the folder, and is emptied since
        merge_recorded(&place, first, second, &|dir| fs::remove_dir_all(dir).map_err(|e| e.to_string()));
        let back = turn(&place, true);
        assert_eq!(back.left.len(), 2, "the other book did not come back, and the format it brought stays");
        assert_eq!(texts(&place, first), ["the second's"], "their only place");
    }

    #[test]
    fn a_merge_done_again_brings_the_notes_made_in_between_or_stops() {
        let (place, first, second) = two_morts("between");
        let refuses = |_: &Path| Err("no bin here".to_string());
        merge_recorded(&place, first, second, &refuses);
        assert!(turn(&place, true).left.is_empty());
        let second = other_than(&place, first);
        let file = place.library.join(index::by_id(&place.data, second).unwrap().unwrap().folder).join(notes::NOTES_FILE);
        notes::put(&place.library, &place.data, second, &notes::tests::highlight("in between", 0.2), 1_795_500_100).unwrap();
        // its notes cannot be read just now: the book stays
        let bytes = fs::read(&file).unwrap();
        fs::write(&file, "{ cut").unwrap();
        let stopped = turn(&place, false);
        assert_eq!((stopped.left.len(), stopped.stopped, index::load(&place.data).unwrap().len()), (1, true, 2));
        // and once they can, the gesture goes to its end with them
        fs::write(&file, bytes).unwrap();
        assert!(turn(&place, false).left.is_empty());
        assert_eq!(index::load(&place.data).unwrap().len(), 1);
        assert_eq!(texts(&place, first), ["in between"]);
    }

    fn put(place: &Place, id: i64, draft: &notes::NoteDraft, now: i64) -> notes::Note {
        notes::put(&place.library, &place.data, id, draft, now).unwrap()
    }

    fn notes_file(place: &Place, id: i64) -> PathBuf {
        place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder).join(notes::NOTES_FILE)
    }

    fn refuses(_: &Path) -> Result<(), String> {
        Err("no bin here".into())
    }

    #[test]
    fn a_merge_done_again_brings_the_notes_whatever_became_of_their_step() {
        // the taking back could not write the notes of the book kept (another program's file)
        let (place, first, second) = with_a_note("step-left");
        merge_recorded(&place, first, second, &refuses);
        let file = notes_file(&place, first);
        let bytes = fs::read(&file).unwrap();
        fs::write(&file, "{ cut").unwrap();
        assert_eq!(turn(&place, true).left.len(), 1);
        fs::write(&file, bytes).unwrap();
        put(&place, other_than(&place, first), &notes::tests::highlight("in between", 0.5), 1_795_500_100);
        assert!(turn(&place, false).left.is_empty());
        assert_eq!(index::load(&place.data).unwrap().len(), 1);
        assert_eq!(texts(&place, first), ["the second's", "in between"]);
        // and that step is one to take back again
        assert!(turn(&place, true).left.is_empty());
        assert_eq!(texts(&place, first), Vec::<String>::new());
        assert_eq!(texts(&place, other_than(&place, first)), ["the second's", "in between"]);
    }

    #[test]
    fn a_merge_whose_taking_back_was_stopped_brings_the_notes_when_done_again() {
        let (place, first, second) = with_a_note("step-done");
        merge_recorded(&place, first, second, &refuses);
        // stopped once the other book is back
        let cancel = AtomicBool::new(false);
        let bins = undo::Bins { take: &refuses, restore: &refuses };
        let stop = |_: usize, _: usize| cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(undo::turn(&place.library, &place.data, None, true, 1_795_500_050, &cancel, &stop, &bins).unwrap().stopped);
        put(&place, other_than(&place, first), &notes::tests::highlight("in between", 0.5), 1_795_500_100);
        assert!(turn(&place, false).left.is_empty());
        assert_eq!(index::load(&place.data).unwrap().len(), 1);
        assert_eq!(texts(&place, first), ["the second's", "in between"]);
        // what the merge had brought the first time is still known as brought
        assert!(turn(&place, true).left.is_empty());
        assert_eq!(texts(&place, first), Vec::<String>::new());
    }

    /// The journal's only gesture, as a version that knew nothing of notes wrote it; without the
    /// steps of the book kept too when `bare`.
    fn as_an_earlier_version(place: &Place, bare: bool) {
        let file = fs::read_dir(place.data.join("gestures")).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "json")).unwrap();
        let mut entry: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        entry["steps"].as_array_mut().unwrap().retain(|step| {
            let way = step["way"].to_string();
            !way.contains("brought") && (!bare || way.contains("entry\"") && !way.contains("entries"))
        });
        fs::write(&file, serde_json::to_vec(&entry).unwrap()).unwrap();
    }

    #[test]
    fn a_merge_noted_by_an_earlier_version_brings_the_notes_when_done_again() {
        for bare in [false, true] {
            let (place, first, second) = two_morts(if bare { "earlier-bare" } else { "earlier" });
            merge_recorded(&place, first, second, &refuses);
            as_an_earlier_version(&place, bare);
            assert!(turn(&place, true).left.is_empty());
            put(&place, other_than(&place, first), &notes::tests::highlight("in between", 0.5), 1_795_500_100);
            let again = turn(&place, false);
            if bare {
                // nothing says which book was kept: the one with notes stays
                assert_eq!((again.left.len(), index::load(&place.data).unwrap().len()), (1, 2));
                assert_eq!(texts(&place, other_than(&place, first)), ["in between"]);
            } else {
                assert!(again.left.is_empty());
                assert_eq!((index::load(&place.data).unwrap().len(), texts(&place, first)), (1, vec!["in between".to_string()]));
            }
        }
    }

    #[test]
    fn words_written_on_one_note_in_both_books_are_both_kept() {
        let (place, first, second) = with_a_note("both");
        let words = |id: i64| notes::get(&place.library, &place.data, id).unwrap().into_iter().map(|n| n.words).collect::<Vec<_>>();
        let write = |id: i64, words: &str, now: i64| {
            let note = notes::get(&place.library, &place.data, id).unwrap().remove(0);
            put(&place, id, &notes::NoteDraft { id: Some(note.id), words: words.into(), ..notes::tests::highlight("the second's", 0.2) }, now)
        };
        merge_recorded(&place, first, second, &refuses);
        write(first, "in the one kept", 1_795_500_010);
        assert!(turn(&place, true).left.is_empty());
        let second = other_than(&place, first);
        write(second, "in the other", 1_795_500_100);
        assert!(turn(&place, false).left.is_empty());
        let both = |id: i64| words(id).into_iter().collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>();
        assert_eq!(both(first), ["in the one kept", "in the other"]);
        // each goes back to its book
        assert!(turn(&place, true).left.is_empty());
        let second = other_than(&place, first);
        assert_eq!((words(first), words(second)), (vec!["in the one kept".to_string()], vec!["in the other".to_string()]));
        // and once more, by hand and again: no third
        merge_recorded(&place, first, second, &refuses);
        assert_eq!(both(first), ["in the one kept", "in the other"]);
        assert_eq!(words(first).len(), 2);
        assert!(turn(&place, true).left.is_empty() && turn(&place, false).left.is_empty());
        assert_eq!(words(first).len(), 2);
        // then the other way round: the book that goes has the mark a taking back left
        assert!(turn(&place, true).left.is_empty());
        let second = other_than(&place, first);
        merge_recorded(&place, second, first, &refuses);
        assert_eq!(both(second), ["in the one kept", "in the other"]);
    }

    #[test]
    fn words_replaced_after_a_merge_follow_the_book_whichever_way_the_next_one_goes() {
        let (place, first, second) = two_morts("replaced");
        let words = |id: i64| notes::get(&place.library, &place.data, id).unwrap().into_iter().map(|n| n.words).collect::<std::collections::BTreeSet<_>>();
        let draft = |id: Option<String>, words: &str| notes::NoteDraft { id, words: words.into(), ..notes::tests::highlight("a passage", 0.2) };
        let note = put(&place, first, &draft(None, "as first written"), 1_795_500_000);
        merge_recorded(&place, second, first, &refuses);
        put(&place, second, &draft(Some(note.id), "in other words"), 1_795_500_010);
        assert!(turn(&place, true).left.is_empty());
        let first = other_than(&place, second);
        merge_recorded(&place, second, first, &refuses);
        assert!(turn(&place, true).left.is_empty());
        let first = other_than(&place, second);
        merge_recorded(&place, first, second, &refuses);
        assert_eq!(words(first).into_iter().collect::<Vec<_>>(), ["as first written", "in other words"]);
    }

    #[test]
    fn a_note_removed_after_a_merge_was_taken_back_stays_removed_when_it_is_done_again() {
        let (place, first, second) = with_a_note("removed-since");
        merge_recorded(&place, first, second, &refuses);
        assert!(turn(&place, true).left.is_empty());
        let second = other_than(&place, first);
        let note = notes::get(&place.library, &place.data, second).unwrap().remove(0);
        notes::remove(&place.library, &place.data, second, &note.id, 1_795_500_100).unwrap();
        assert!(turn(&place, false).left.is_empty());
        assert_eq!((index::load(&place.data).unwrap().len(), texts(&place, first).len()), (1, 0));
    }

    #[test]
    fn a_file_attached_and_a_format_replaced_come_back() {
        let (place, first, _) = two_morts("attach");
        let pdf = place.tmp.join("Mort.pdf");
        fs::write(&pdf, b"Mort, as a PDF").unwrap();
        let mut ways = Vec::new();
        let done = attach_noted(&place.library, &place.data, first, &pdf, false, 1_795_500_000, &mut ways).unwrap();
        assert_eq!((done.format.as_str(), done.replaced), ("PDF", false));
        assert_eq!(done.book.formats, vec!["EPUB", "PDF"]);
        let dir = place.library.join(&done.book.path);
        assert_eq!(fs::read(dir.join("Mort - Terry Pratchett.pdf")).unwrap(), b"Mort, as a PDF");
        // the file given is left where it is
        assert!(pdf.is_file());
        undo::record(&place.data, &place.library, What { kind: Kind::Attach, count: 1, name: "Mort".into() }, std::mem::take(&mut ways), 1_795_500_000).unwrap();
        // the same file again is in the book already; another PDF is not put in its place unasked
        assert_eq!(attach_noted(&place.library, &place.data, first, &pdf, false, 1_795_500_100, &mut ways).unwrap_err().code, "alreadyInBook");
        let other = place.tmp.join("Mort, another.pdf");
        fs::write(&other, b"another edition, as a PDF").unwrap();
        assert_eq!(attach_noted(&place.library, &place.data, first, &other, false, 1_795_500_100, &mut ways).unwrap_err().code, "formatThere");
        let notes = place.tmp.join("notes.md");
        fs::write(&notes, b"no book").unwrap();
        assert_eq!(attach_noted(&place.library, &place.data, first, &notes, false, 1_795_500_100, &mut ways).unwrap_err().code, "notABookFile");
        assert!(ways.is_empty());

        // asked: the other PDF takes the place and the name of the first, which goes to the library's bin
        let replaced = attach_noted(&place.library, &place.data, first, &other, true, 1_795_500_200, &mut ways).unwrap();
        assert!(replaced.replaced);
        assert_eq!(fs::read(dir.join("Mort - Terry Pratchett.pdf")).unwrap(), b"another edition, as a PDF");
        assert_eq!(Card::read(&dir).unwrap().files.iter().filter(|f| f.format == "PDF").count(), 1);
        assert!(Card::read(&dir).unwrap().renaming.is_empty());
        undo::record(&place.data, &place.library, What { kind: Kind::Attach, count: 1, name: "Mort".into() }, ways, 1_795_500_200).unwrap();

        // Ctrl+Z: the first PDF is back, the other in the bin
        turn(&place, true);
        let card = Card::read(&dir).unwrap();
        let pdfs: Vec<&BookFile> = card.files.iter().filter(|f| f.format == "PDF").collect();
        assert_eq!(pdfs.len(), 1);
        assert_eq!(fs::read(dir.join(&pdfs[0].name)).unwrap(), b"Mort, as a PDF");
        // Ctrl+Z again: no PDF; Ctrl+Shift+Z twice: the other one
        turn(&place, true);
        assert!(Card::read(&dir).unwrap().files.iter().all(|f| f.format != "PDF"));
        assert_eq!(fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".pdf")).count(), 0);
        turn(&place, false);
        turn(&place, false);
        let card = Card::read(&dir).unwrap();
        let pdf = card.files.iter().find(|f| f.format == "PDF").unwrap();
        assert_eq!(fs::read(dir.join(&pdf.name)).unwrap(), b"another edition, as a PDF");
    }

    /// Attaches a PDF of these bytes to the book, as a gesture of its own: its number.
    fn attached(place: &Place, id: i64, bytes: &[u8]) -> u64 {
        let given = place.tmp.join("given.pdf");
        fs::write(&given, bytes).unwrap();
        let mut ways = Vec::new();
        attach_noted(&place.library, &place.data, id, &given, true, 1_795_500_000, &mut ways).unwrap();
        undo::record(&place.data, &place.library, What { kind: Kind::Attach, count: 1, name: "Mort".into() }, ways, 1_795_500_000).unwrap().unwrap()
    }

    fn turn_with(place: &Place, number: Option<u64>, back: bool, bins: &Bins) -> undo::Turned {
        undo::turn(&place.library, &place.data, number, back, 2_000_000_000, &AtomicBool::new(false), &|_, _| {}, bins).unwrap()
    }

    /// Found by the reader of #308: "Undo" on the message of a file attached, once another took its
    /// place and its name, took that one to the library's bin while the card still named it.
    #[test]
    fn undo_on_an_older_attachment_leaves_the_file_that_took_its_place() {
        let (place, id, _) = two_morts("attach-early");
        let first = attached(&place, id, b"the first PDF");
        attached(&place, id, b"the second PDF");
        let dir = place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
        let own = vec!["Mort - Terry Pratchett.pdf".to_string()];
        let binned = bin::list(&place.library).unwrap().len();
        // (pressed twice: refused, it keeps its turn)
        for _ in 0..2 {
            let turned = turn_with(&place, Some(first), true, &refusing());
            assert_eq!(pdfs(&dir), (own.clone(), own.clone()));
            assert_eq!(fs::read(dir.join(&own[0])).unwrap(), b"the second PDF");
            assert_eq!((turned.count, turned.left.iter().map(|l| l.error.code).collect::<Vec<_>>()), (0, vec!["changedSince"]));
            assert_eq!(bin::list(&place.library).unwrap().len(), binned);
        }
        // Ctrl+Z twice: the first PDF, then none
        assert!(turn(&place, true).left.is_empty());
        assert_eq!(fs::read(dir.join(&own[0])).unwrap(), b"the first PDF");
        assert!(turn(&place, true).left.is_empty());
        assert_eq!(pdfs(&dir), (vec![], vec![]));
    }

    /// The same when that file had itself taken the place of another: the earliest does not come
    /// back beside the one there now.
    #[test]
    fn undo_on_an_older_replacement_brings_no_second_file_of_the_format() {
        let (place, id, _) = two_morts("replace-early");
        let dir = with_a_pdf_named(&place, id, "scan0001.pdf");
        let first = attached(&place, id, b"the first PDF");
        let second = attached(&place, id, b"the second PDF");
        let own = vec!["Mort - Terry Pratchett.pdf".to_string()];
        let turned = turn_with(&place, Some(first), true, &refusing());
        assert_eq!(pdfs(&dir), (own.clone(), own.clone()));
        assert_eq!(fs::read(dir.join(&own[0])).unwrap(), b"the second PDF");
        assert_eq!((turned.count, turned.left.len()), (0, 2));
        // Ctrl+Z twice: the first PDF, then the one the book had
        assert!(turn(&place, true).left.is_empty());
        assert_eq!(fs::read(dir.join(&own[0])).unwrap(), b"the first PDF");
        assert!(turn(&place, true).left.is_empty());
        assert_eq!(pdfs(&dir), (vec!["scan0001.pdf".into()], vec!["scan0001.pdf".into()]));
        assert_eq!(fs::read(dir.join("scan0001.pdf")).unwrap(), b"the earlier PDF");
        // "Redo" on the message of the second is refused, then Ctrl+Shift+Z twice does both again
        let turned = turn_with(&place, Some(second), false, &refusing());
        assert_eq!((turned.count, turned.left.len()), (0, 2));
        assert_eq!(pdfs(&dir), (vec!["scan0001.pdf".into()], vec!["scan0001.pdf".into()]));
        for bytes in [&b"the first PDF"[..], b"the second PDF"] {
            assert!(turn(&place, false).left.is_empty());
            assert_eq!(pdfs(&dir).0.len(), 1);
            assert_eq!(fs::read(dir.join(&pdfs(&dir).0[0])).unwrap(), bytes);
        }
    }

    /// The bin emptied, the PDF replaced has no way back; the one that replaced it, taken off by
    /// Ctrl+Z, still has its own.
    #[test]
    fn a_file_attached_comes_back_though_the_one_it_replaced_is_gone() {
        for earlier in ["scan0001.pdf", "Mort - Terry Pratchett.pdf"] {
            let (place, id, _) = two_morts("replaced-gone");
            let dir = with_a_pdf_named(&place, id, earlier);
            attached(&place, id, b"the new PDF");
            let entries: Vec<String> = bin::list(&place.library).unwrap().into_iter().map(|b| b.entry).collect();
            assert_eq!(bin::empty(&place.library, &entries).unwrap(), 1);
            assert_eq!(turn(&place, true).left.iter().map(|l| l.error.code).collect::<Vec<_>>(), vec!["notInBin"]);
            assert_eq!(pdfs(&dir), (vec![], vec![]));
            assert!(turn(&place, false).left.is_empty());
            let own = vec!["Mort - Terry Pratchett.pdf".to_string()];
            assert_eq!(pdfs(&dir), (own.clone(), own.clone()));
            assert_eq!(fs::read(dir.join(&own[0])).unwrap(), b"the new PDF");
        }
    }

    /// A replacement taken back halfway (the new PDF gone, the earlier not back yet): the program
    /// killed there, or stopped and another gesture noted since. Ctrl+Z brings the earlier back.
    #[test]
    fn a_replacement_taken_back_halfway_gives_the_earlier_file_back() {
        for killed in [true, false] {
            for earlier in ["scan0001.pdf", "Mort - Terry Pratchett.pdf"] {
                let (place, id, _) = two_morts("replaced-halfway");
                let dir = with_a_pdf_named(&place, id, earlier);
                attached(&place, id, b"the new PDF");
                let journal = || fs::read_dir(place.data.join("gestures")).unwrap().flatten().map(|e| (e.path(), fs::read(e.path()).unwrap())).collect::<Vec<_>>();
                let before = journal();
                let cancel = AtomicBool::new(false);
                let stop = |_: usize, _: usize| cancel.store(true, std::sync::atomic::Ordering::SeqCst);
                assert!(undo::turn(&place.library, &place.data, None, true, 2_000_000_000, &cancel, &stop, &refusing()).unwrap().stopped);
                assert_eq!(pdfs(&dir), (vec![], vec![]));
                if killed {
                    // (the journal is written at the end of a turn only)
                    journal().iter().for_each(|(path, _)| fs::remove_file(path).unwrap());
                    before.iter().for_each(|(path, bytes)| fs::write(path, bytes).unwrap());
                } else {
                    undo::record(&place.data, &place.library, What { kind: Kind::Sent, count: 1, name: String::new() }, vec![], 1_795_500_000).unwrap();
                    assert!(turn(&place, true).kept);
                }
                assert!(turn(&place, true).left.is_empty());
                assert_eq!(pdfs(&dir), (vec![earlier.to_string()], vec![earlier.to_string()]));
                assert_eq!(fs::read(dir.join(earlier)).unwrap(), b"the earlier PDF");
            }
        }
    }

    /// Turns the last gesture as a program killed after its first step does: the books are changed, and
    /// the journal, written at the end of a turn only, says nothing of it.
    fn killed_after_a_step(place: &Place, back: bool) {
        let journal = || fs::read_dir(place.data.join("gestures")).unwrap().flatten().map(|e| (e.path(), fs::read(e.path()).unwrap())).collect::<Vec<_>>();
        let before = journal();
        let cancel = AtomicBool::new(false);
        let stop = |_: usize, _: usize| cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(undo::turn(&place.library, &place.data, None, back, 2_000_000_000, &cancel, &stop, &refusing()).unwrap().stopped);
        journal().iter().for_each(|(path, _)| fs::remove_file(path).unwrap());
        before.iter().for_each(|(path, bytes)| fs::write(path, bytes).unwrap());
    }

    /// Found by the second reader of #317: a replacement turned by a program killed halfway, then
    /// turned whole, left the card naming a PDF that was in the library's bin.
    #[test]
    fn a_replacement_killed_halfway_loses_neither_file() {
        for earlier in ["scan0001.pdf", "Mort - Terry Pratchett.pdf"] {
            let (place, id, _) = two_morts("replaced-killed");
            let dir = with_a_pdf_named(&place, id, earlier);
            attached(&place, id, b"the new PDF");
            let there = |name: &str, bytes: &[u8]| {
                assert_eq!(pdfs(&dir), (vec![name.to_string()], vec![name.to_string()]));
                assert_eq!(fs::read(dir.join(name)).unwrap(), bytes);
                assert_eq!(bin::list(&place.library).unwrap().len(), 1, "the other one, and it alone");
            };
            for _ in 0..2 {
                killed_after_a_step(&place, true);
                assert!(turn(&place, true).left.is_empty());
                there(earlier, b"the earlier PDF");
                killed_after_a_step(&place, false);
                assert!(turn(&place, false).left.is_empty());
                there("Mort - Terry Pratchett.pdf", b"the new PDF");
            }
        }
    }

    /// The new PDF gone from the library's bin: the earlier one does not leave with nothing to take
    /// its place, whether the program was killed halfway before or not.
    #[test]
    fn a_replacement_whose_file_is_gone_is_not_done_again() {
        for killed in [true, false] {
            let (place, id, _) = two_morts("replacement-gone");
            let dir = with_a_pdf_named(&place, id, "scan0001.pdf");
            attached(&place, id, b"the new PDF");
            let empty = || {
                let new = binned_file(&place, "Mort - Terry Pratchett.pdf");
                assert_eq!(bin::empty(&place.library, &[new]).unwrap(), 1);
            };
            if killed {
                killed_after_a_step(&place, true);
                empty();
                assert_eq!(turn(&place, true).left.len(), 1);
            } else {
                assert!(turn(&place, true).left.is_empty());
                empty();
            }
            let turned = turn(&place, false);
            assert_eq!(turned.count, 0);
            assert_eq!(pdfs(&dir), (vec!["scan0001.pdf".into()], vec!["scan0001.pdf".into()]));
            assert_eq!(fs::read(dir.join("scan0001.pdf")).unwrap(), b"the earlier PDF");
        }
    }

    /// A step given up brings nothing, though its file is in the bin: the new PDF taken off by a
    /// Ctrl+Z that was stopped, then another gesture. The earlier one does not leave for it.
    #[test]
    fn a_replacement_half_given_up_leaves_the_earlier_file() {
        for earlier in ["scan0001.pdf", "Mort - Terry Pratchett.pdf"] {
            let (place, id, _) = two_morts("replacement-half");
            let dir = with_a_pdf_named(&place, id, earlier);
            attached(&place, id, b"the new PDF");
            let cancel = AtomicBool::new(false);
            let stop = |_: usize, _: usize| cancel.store(true, std::sync::atomic::Ordering::SeqCst);
            assert!(undo::turn(&place.library, &place.data, None, true, 2_000_000_000, &cancel, &stop, &refusing()).unwrap().stopped);
            undo::record(&place.data, &place.library, What { kind: Kind::Sent, count: 1, name: String::new() }, vec![], 1_795_500_000).unwrap();
            assert!(turn(&place, true).kept);
            for back in [true, false, true, false] {
                let turned = turn(&place, back);
                assert_eq!(pdfs(&dir), (vec![earlier.to_string()], vec![earlier.to_string()]));
                assert!(turned.what.is_none() || turned.count + turned.left.len() > 0, "nothing done is said");
            }
        }
    }

    /// The new PDF is in the bin and cannot come out of it, its place taken: the earlier one stays.
    #[test]
    fn a_replacement_that_cannot_come_leaves_the_earlier_file() {
        let (place, id, _) = two_morts("replacement-taken");
        let dir = with_a_pdf_named(&place, id, "scan0001.pdf");
        attached(&place, id, b"the new PDF");
        assert!(turn(&place, true).left.is_empty());
        let by_hand = dir.join("Mort - Terry Pratchett.pdf");
        fs::write(&by_hand, b"put there by hand").unwrap();
        let turned = turn(&place, false);
        assert_eq!((turned.count, turned.left.iter().map(|l| l.error.code).collect::<Vec<_>>()), (0, vec!["notInBin"]));
        fs::remove_file(by_hand).unwrap();
        for back in [false, true, false] {
            assert_eq!(pdfs(&dir), (vec!["scan0001.pdf".into()], vec!["scan0001.pdf".into()]));
            assert_eq!(fs::read(dir.join("scan0001.pdf")).unwrap(), b"the earlier PDF");
            turn(&place, back);
        }
    }

    /// A card changed from outside names the file that is in the bin by a path: Ctrl+Shift+Z puts
    /// nothing out of the book's folder.
    #[test]
    fn a_file_brought_back_goes_nowhere_its_card_says() {
        for said in ["../../../out.pdf", "../out.pdf"] {
            let (place, id, _) = two_morts("attach-path");
            attached(&place, id, b"the new PDF");
            let dir = place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
            let file = Card::read(&dir).unwrap().files.into_iter().find(|f| f.format == "PDF").unwrap();
            assert!(turn(&place, true).left.is_empty());
            let mut card = Card::read(&dir).unwrap();
            card.files.push(BookFile { name: said.into(), ..file });
            card.write(&dir).unwrap();
            let binned = folder_bytes(&bin::dir(&place.library));
            assert_eq!(turn(&place, false).left.iter().map(|l| l.error.code).collect::<Vec<_>>(), vec!["notInBin"]);
            assert!(!dir.join(said).exists());
            assert_eq!(folder_bytes(&bin::dir(&place.library)), binned);
        }
    }

    /// The PDF its card names is missing from the folder: another attached in its place takes its name,
    /// and stays.
    #[test]
    fn a_file_attached_in_place_of_a_missing_one_stays() {
        for earlier in ["scan0001.pdf", "Mort - Terry Pratchett.pdf"] {
            let (place, id, _) = two_morts("replace-missing");
            let dir = with_a_pdf_named(&place, id, earlier);
            fs::remove_file(dir.join(earlier)).unwrap();
            attached(&place, id, b"the new PDF");
            let own = vec!["Mort - Terry Pratchett.pdf".to_string()];
            for _ in 0..2 {
                assert_eq!(pdfs(&dir), (own.clone(), own.clone()));
                assert_eq!(fs::read(dir.join(&own[0])).unwrap(), b"the new PDF");
                // taken back: the card as it was, which names a file that is not there
                assert!(turn(&place, true).left.is_empty());
                assert_eq!(pdfs(&dir), (vec![earlier.to_string()], vec![]));
                assert!(turn(&place, false).left.is_empty());
            }
        }
    }

    /// The PDF replaced was missing, or was deleted since, and the new one, which has its name, is open
    /// in another program at Ctrl+Z: it stays, and does not leave at the next Ctrl+Shift+Z for the one
    /// that is not there.
    #[cfg(windows)]
    #[test]
    fn a_file_held_does_not_leave_for_one_that_is_missing() {
        for missing in [true, false] {
            let (place, id, _) = two_morts("missing-held");
            let own = vec!["Mort - Terry Pratchett.pdf".to_string()];
            let dir = with_a_pdf_named(&place, id, &own[0]);
            if missing {
                fs::remove_file(dir.join(&own[0])).unwrap();
            }
            attached(&place, id, b"the new PDF");
            if !missing {
                assert!(turn(&place, true).left.is_empty());
                fs::remove_file(dir.join(&own[0])).unwrap();
                assert!(turn(&place, false).left.is_empty());
            }
            let held = held_open(&dir.join(&own[0]));
            assert_eq!(turn(&place, true).left[0].error.code, "trashFailed");
            drop(held);
            for back in [false, true, false] {
                assert_eq!(pdfs(&dir), (own.clone(), own.clone()));
                assert_eq!(fs::read(dir.join(&own[0])).unwrap(), b"the new PDF");
                turn(&place, back);
            }
        }
    }

    /// The missing PDF's name is the book's own but for the case of an accented letter, which is one
    /// name on Windows: the PDF attached in its place stays.
    #[test]
    fn a_missing_file_named_in_another_case_does_not_take_the_new_one_away() {
        let (place, id, _) = two_morts("missing-accent");
        let folder = index::by_id(&place.data, id).unwrap().unwrap().folder;
        let dir = place.library.join(&folder);
        let mut card = Card::read(&dir).unwrap();
        card.title = "\u{c9}mile".into();
        let missing = BookFile { name: "\u{e9}mile - Terry Pratchett.pdf".into(), format: "PDF".into(), size: 15, sha256: None, converted: None };
        card.files.push(missing.clone());
        card.write(&dir).unwrap();
        index::refresh(&place.library, &place.data, id, &folder).unwrap();
        attached(&place, id, b"the new PDF");
        let own = vec!["\u{c9}mile - Terry Pratchett.pdf".to_string()];
        for _ in 0..2 {
            assert_eq!(pdfs(&dir), (own.clone(), own.clone()));
            assert!(turn(&place, true).left.is_empty());
            assert_eq!(pdfs(&dir), (vec![missing.name.clone()], vec![]));
            assert!(turn(&place, false).left.is_empty());
        }
    }

    /// The card names two PDFs, the second missing and of the book's own name: the one attached in
    /// place of the first does not take that name.
    #[test]
    fn a_file_attached_takes_no_name_the_card_gives_to_another() {
        let (place, id, _) = two_morts("two-named");
        with_a_pdf_named(&place, id, "scan0001.pdf");
        let dir = with_a_pdf_named(&place, id, "Mort - Terry Pratchett.pdf");
        fs::remove_file(dir.join("Mort - Terry Pratchett.pdf")).unwrap();
        attached(&place, id, b"the new PDF");
        let new = "Mort - Terry Pratchett (2).pdf".to_string();
        for _ in 0..2 {
            assert_eq!(pdfs(&dir), (vec!["Mort - Terry Pratchett.pdf".into(), new.clone()], vec![new.clone()]));
            assert_eq!(fs::read(dir.join(&new)).unwrap(), b"the new PDF");
            assert!(turn(&place, true).left.is_empty());
            assert_eq!(pdfs(&dir), (vec!["scan0001.pdf".into(), "Mort - Terry Pratchett.pdf".into()], vec!["scan0001.pdf".into()]));
            assert!(turn(&place, false).left.is_empty());
        }
    }

    /// Killed once the new PDF is off the card, then held by another program at the next Ctrl+Z: it is
    /// back on the card.
    #[cfg(windows)]
    #[test]
    fn a_file_held_after_a_kill_is_on_its_card_again() {
        let (place, id, _) = two_morts("killed-held");
        let own = vec!["Mort - Terry Pratchett.pdf".to_string()];
        let dir = with_a_pdf_named(&place, id, &own[0]);
        attached(&place, id, b"the new PDF");
        assert!(killed_at(&place, true, 1));
        assert_eq!(pdfs(&dir), (vec![], own.clone()));
        let held = held_open(&dir.join(&own[0]));
        turn(&place, true);
        drop(held);
        assert_eq!(pdfs(&dir), (own.clone(), own.clone()));
        assert_eq!(fs::read(dir.join(&own[0])).unwrap(), b"the new PDF");
    }

    /// Set for the process that is killed: the test's folder, and "back" or "again".
    const KILLED: &str = "ARMARIUS_KILLED_TURN";

    /// Not a test of its own: the process `killed_at` starts, which turns the last gesture and is cut.
    #[test]
    fn a_turn_to_be_killed() {
        let Ok(asked) = std::env::var(KILLED) else { return };
        let (tmp, way) = asked.split_once('|').unwrap();
        let tmp = PathBuf::from(tmp);
        undo::turn(&tmp.join("library"), &tmp.join("data"), None, way == "back", 2_000_000_000, &AtomicBool::new(false), &|_, _| {}, &refusing()).unwrap();
    }

    /// Turns the last gesture in another process, which ends at the `at`-th step of its writing, then
    /// opens the library as the next start does. False when it had fewer steps, and went to its end.
    fn killed_at(place: &Place, back: bool, at: usize) -> bool {
        index::close(&place.data);
        let mut program = std::process::Command::new(std::env::current_exe().unwrap());
        program.args(["--exact", "folder::merge::tests::a_turn_to_be_killed"]).env(KILLED, format!("{}|{}", place.tmp.display(), if back { "back" } else { "again" }));
        let ended = program.env("ARMARIUS_CUT_AT", at.to_string()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().unwrap();
        folder::open(&place.data, &place.library, 0).unwrap();
        // (a cover being read for its thumbnail keeps Windows from giving its folder another name)
        index::wait_for_thumbs(&place.data);
        !ended.success()
    }

    /// Found by the reader of this change: a replacement taken back, or done again, by a program
    /// killed at each step of it, then turned once more. The book always has one of the two PDFs, the
    /// one its card describes, and the other is in the bin.
    #[test]
    fn a_replacement_killed_at_each_step_leaves_one_file() {
        let earlier = "Mort - Terry Pratchett.pdf";
        let cut_at_each_step = |turns_before: usize, back: bool| {
            for at in 1.. {
                let (place, id, _) = two_morts(&format!("replaced-cut-{turns_before}-{back}"));
                let dir = with_a_pdf_named(&place, id, earlier);
                attached(&place, id, b"the new PDF");
                for n in 0..turns_before + usize::from(!back) {
                    assert!(turn(&place, n % 2 == 0).left.is_empty());
                }
                if !killed_at(&place, back, at) {
                    assert_eq!(at, 11, "the steps of a replacement");
                    break;
                }
                for (n, back) in [back, !back, back, !back].into_iter().enumerate() {
                    turn(&place, back);
                    let said = format!("{turns_before} turns before, cut at {at}, then turn {n} (back: {back})");
                    let (named, there) = pdfs(&dir);
                    assert_eq!((named.len(), &named), (1, &there), "{said}");
                    let card = Card::read(&dir).unwrap();
                    let pdf = card.files.iter().find(|f| f.format == "PDF").unwrap();
                    let bytes = fs::read(dir.join(&pdf.name)).unwrap();
                    assert_eq!((bytes.len() as u64, pdf.sha256.is_some()), (pdf.size, bytes == b"the new PDF"), "{said}");
                    assert_eq!(bin::list(&place.library).unwrap().len(), 1, "{said}");
                    if n == 0 {
                        assert_eq!(bytes == b"the new PDF", !back, "{said}");
                    }
                }
            }
        };
        std::thread::scope(|all| {
            for turns_before in [0, 2] {
                for back in [true, false] {
                    all.spawn(move || cut_at_each_step(turns_before, back));
                }
            }
        });
    }

    /// Changes the publisher of the book `id`, as a gesture of its own.
    fn edited(place: &Place, id: i64, publisher: &str) {
        let now = edit::details(&place.library, &place.data, id).unwrap();
        let form = edit::Edit {
            title: now.book.title.clone(),
            authors: now.book.authors.clone(),
            tags: now.book.tags.clone(),
            languages: now.book.languages.clone(),
            published: now.book.pubdate.clone(),
            publisher: Some(publisher.into()),
            ..Default::default()
        };
        let mut ways = Vec::new();
        edit::update_noted(&place.library, &place.data, id, &form, 1_795_500_000, &mut ways).unwrap();
        undo::record(&place.data, &place.library, What { kind: Kind::Edit, count: 1, name: "Mort".into() }, ways, 1_795_500_000).unwrap();
    }

    /// Found by the reader of #332: once the replacement of a file was taken back, an edit made before
    /// it could not be. Each turn leaves the card as it was then, to the letter: the edits before and
    /// after the replacement are turned too, wherever the file replaced was on the card.
    #[test]
    fn edits_before_and_after_a_replacement_are_taken_back_and_done_again() {
        let mut wrong = Vec::new();
        for (place_on_card, changed) in [(0, None), (0, Some("2026-10-01T00:00:00Z")), (1, None), (2, None), (2, Some("2026-10-01T00:00:00Z"))] {
            let (place, _, id) = two_morts("edits-around");
            let dir = with_a_pdf_named(&place, id, "scan0001.pdf");
            let mut card = Card::read(&dir).unwrap();
            assert_eq!(card.files.len(), 3);
            let pdf = card.files.pop().unwrap();
            card.files.insert(place_on_card, pdf);
            card.changed.extend(changed.map(|when| ("files".to_string(), when.to_string())));
            card.write(&dir).unwrap();
            index::refresh(&place.library, &place.data, id, &index::by_id(&place.data, id).unwrap().unwrap().folder).unwrap();
            let read = || serde_json::to_value(Card::read(&dir).unwrap()).unwrap();
            // (an edit first, for the names it gives the files stay)
            edited(&place, id, "None");
            let mut was = vec![read()];
            edited(&place, id, "One");
            was.push(read());
            attached(&place, id, b"the new PDF");
            was.push(read());
            edited(&place, id, "Two");
            was.push(read());
            for round in 0..2 {
                for (back, then) in [(true, 2), (true, 1), (true, 0), (false, 1), (false, 2), (false, 3)] {
                    let left: Vec<_> = turn(&place, back).left.iter().map(|l| l.error.code).collect();
                    let (now, then_was) = (read(), &was[then]);
                    let differ: Vec<&str> = ["files", "changed", "publisher"].into_iter().filter(|key| now[key] != then_was[key]).collect();
                    if !left.is_empty() || now != *then_was {
                        wrong.push(format!("the PDF at {place_on_card}, files changed {changed:?}, round {round}, back: {back}, to {then}: {left:?} {differ:?}"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    }

    /// The same for a book with two PDFs, each there or missing: once turned again, and at each turn
    /// after, all is as if the program had not been killed.
    #[test]
    fn a_replacement_killed_at_each_step_on_a_book_with_two_pdfs_is_made_good() {
        let (earlier, second) = ("Mort - Terry Pratchett (2).pdf", "Mort - Terry Pratchett.pdf");
        let made = |back: bool, there: [bool; 2]| {
            let (place, id, _) = two_morts(&format!("two-pdfs-cut-{back}-{}-{}", there[0], there[1]));
            with_a_pdf_named(&place, id, earlier);
            let dir = with_a_pdf_named(&place, id, second);
            fs::write(dir.join(second), b"the second PDF.").unwrap();
            for (name, _) in [earlier, second].into_iter().zip(there).filter(|(_, there)| !there) {
                fs::remove_file(dir.join(name)).unwrap();
            }
            attached(&place, id, b"the new PDF");
            if !back {
                assert!(turn(&place, true).left.is_empty());
            }
            (place, dir)
        };
        // each turn: what was left alone, the card's PDFs, the folder's, the bin's
        let turns = |place: &Place, dir: &Path, back: bool| {
            let four = [back, !back, back, !back].into_iter().map(|back| {
                let left: Vec<_> = turn(place, back).left.iter().map(|l| l.error.code).collect();
                let mut card: Vec<_> = Card::read(dir).unwrap().files.into_iter().filter(|f| f.format == "PDF").map(|f| (f.name, f.size, f.sha256)).collect();
                card.sort();
                let folder: Vec<_> = pdfs(dir).1.into_iter().map(|name| (String::from_utf8(fs::read(dir.join(&name)).unwrap()).unwrap(), name)).collect();
                let mut binned: Vec<_> = bin::list(&place.library).unwrap().into_iter().map(|b| (b.from, b.size)).collect();
                binned.sort();
                (left, card, folder, binned)
            });
            four.collect::<Vec<_>>()
        };
        let cut_at_each_step = |back: bool, there: [bool; 2]| {
            let (place, dir) = made(back, there);
            let whole = turns(&place, &dir, back);
            assert!(whole.iter().all(|(left, ..)| left.is_empty()), "{whole:?}");
            drop(place);
            let mut wrong = Vec::new();
            for at in 1.. {
                let (place, dir) = made(back, there);
                if !killed_at(&place, back, at) {
                    assert!(at > 2, "a replacement has steps");
                    break;
                }
                for (n, (cut, whole)) in turns(&place, &dir, back).iter().zip(&whole).enumerate() {
                    if cut != whole {
                        wrong.push(format!("back: {back}, there: {there:?}, cut at {at}, turn {n}:\n  {cut:?}\n  {whole:?}"));
                    }
                }
            }
            wrong
        };
        let wrong: Vec<String> = std::thread::scope(|all| {
            let each: Vec<_> = [true, false].into_iter().flat_map(|back| [[true, true], [true, false], [false, true], [false, false]].map(|there| (back, there))).collect();
            let running: Vec<_> = each.into_iter().map(|(back, there)| all.spawn(move || cut_at_each_step(back, there))).collect();
            running.into_iter().flat_map(|one| one.join().unwrap()).collect()
        });
        assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    }

    /// The PDF replaced was changed by another program since its card was written, so that the bin's
    /// is not known for it: said, not taken for one that was missing. No file is lost.
    #[test]
    fn a_replaced_file_changed_on_the_disk_is_not_said_missing_after_a_kill() {
        let own = "Mort - Terry Pratchett.pdf";
        for at in 1..=6 {
            let (place, id, _) = two_morts("changed-then-cut");
            let dir = with_a_pdf_named(&place, id, own);
            fs::write(dir.join(own), b"the earlier PDF, and notes").unwrap();
            attached(&place, id, b"the new PDF");
            assert!(turn(&place, true).left.is_empty());
            assert_eq!(fs::read(dir.join(own)).unwrap(), b"the earlier PDF, and notes");
            assert!(killed_at(&place, false, at));
            // (from the fourth on, the journal says it is in the bin)
            assert_eq!(turn(&place, false).left.first().map(|left| left.error.code), (at < 4).then_some("notInBin"), "cut at {at}");
            for back in [true, false] {
                let mut sizes: Vec<u64> = bin::list(&place.library).unwrap().iter().map(|b| b.size).collect();
                sizes.extend(pdfs(&dir).1.iter().map(|name| fs::metadata(dir.join(name)).unwrap().len()));
                sizes.sort_unstable();
                assert_eq!(sizes, [11, 26], "cut at {at}");
                turn(&place, back);
            }
        }
    }

    /// The same when another gesture was made since the kill, and "Undo" asked on this one before its
    /// turn: refused, nothing moved, it is still made good in its turn.
    #[test]
    fn a_replacement_killed_then_refused_before_its_turn_is_made_good_in_its_turn() {
        let (place, id, other) = two_morts("cut-then-another");
        let names = ["Mort - Terry Pratchett (2).pdf", "Mort - Terry Pratchett.pdf"].map(String::from);
        with_a_pdf_named(&place, id, &names[0]);
        let dir = with_a_pdf_named(&place, id, &names[1]);
        let number = attached(&place, id, b"the new PDF");
        assert!(killed_at(&place, true, 1));
        attached(&place, other, b"another PDF");
        for _ in 0..2 {
            assert_eq!(turn_with(&place, Some(number), true, &refusing()).left[0].error.code, "changedSince");
            assert_eq!(fs::read(dir.join(&names[0])).unwrap(), b"the new PDF");
        }
        for _ in 0..2 {
            assert!(turn(&place, true).left.is_empty());
        }
        assert_eq!(fs::read(dir.join(&names[0])).unwrap(), b"the earlier PDF");
        let (mut card, there) = pdfs(&dir);
        card.sort();
        assert_eq!((card, there), (names.to_vec(), names.to_vec()));
    }

    /// The same for a merge that brought two formats: each format is on a book that has the file, and
    /// no folder has a book file its card does not name.
    #[test]
    fn a_merge_killed_at_each_step_loses_no_format() {
        for back in [true, false] {
            for at in 1.. {
                let (place, _) = two_formats_in_the_bin("merge-cut");
                if back {
                    assert!(turn(&place, false).left.is_empty());
                }
                if !killed_at(&place, back, at) {
                    assert!(at > 3, "the steps of a merge");
                    break;
                }
                for (n, back) in [back, !back, back].into_iter().enumerate() {
                    turn(&place, back);
                    let said = format!("cut at {at}, then turn {n} (back: {back})");
                    let mut all = Vec::new();
                    for book in index::load(&place.data).unwrap() {
                        let (mut named, there) = book_files(&place.library.join(&book.path));
                        named.sort();
                        assert_eq!(named, there, "{said}");
                        all.extend(book.formats);
                    }
                    assert!(["EPUB", "AZW3", "MOBI"].iter().all(|format| all.iter().any(|f| f == format)), "{said}: {all:?}");
                }
            }
        }
    }

    /// What a turn left: what was left alone; each book's folder, card and notes (but the ids, which
    /// differ from one library to the next), the names of its files (but one whose writing was cut,
    /// which the next opening takes away), the size of its cover; the bin; what the others than the
    /// library's first person say of the books.
    fn all_of(place: &Place, turned: &undo::Turned) -> Value {
        let without_ids = |mut value: Value| {
            fn strip(value: &mut Value) {
                match value {
                    Value::Object(fields) => {
                        fields.remove("id");
                        // (a note's date: later when it was turned more times)
                        if fields.get("changed").is_some_and(Value::is_string) {
                            fields.remove("changed");
                        }
                        fields.values_mut().for_each(strip);
                    }
                    // (the notes are in the order of their ids)
                    Value::Array(all) => {
                        all.iter_mut().for_each(strip);
                        if all.iter().any(Value::is_object) {
                            all.sort_by_key(|one| one["text"].to_string());
                        }
                    }
                    _ => {}
                }
            }
            strip(&mut value);
            value
        };
        let mut books: Vec<Value> = index::load(&place.data)
            .unwrap()
            .into_iter()
            .map(|book| {
                let dir = place.library.join(&book.path);
                let mut names: Vec<String> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n != "history" && !n.ends_with(crate::durable::PART)).collect();
                names.sort();
                let json = |name: &str| fs::read(dir.join(name)).ok().map(|bytes| without_ids(serde_json::from_slice(&bytes).unwrap()));
                serde_json::json!({ "at": book.path, "names": names, "card": json(card::CARD_FILE), "notes": json(notes::NOTES_FILE), "cover": fs::metadata(dir.join(COVER_FILE)).map(|m| m.len()).ok() })
            })
            .collect();
        books.sort_by_key(|book| book["at"].to_string());
        let mut binned: Vec<String> = bin::list(&place.library).unwrap().into_iter().map(|b| format!("{:?} {}", b.kind, b.from)).collect();
        binned.sort();
        let people = fs::read_dir(place.library.join(people::PEOPLE_DIR)).into_iter().flatten().flatten();
        let marks = people.map(|person| serde_json::from_slice::<Value>(&fs::read(person.path().join("marks.json")).unwrap()).unwrap());
        let mut theirs: Vec<Value> = marks.flat_map(|marks| marks["marks"].as_object().unwrap().values().cloned().collect::<Vec<_>>()).map(without_ids).collect();
        theirs.sort_by_key(Value::to_string);
        serde_json::json!({ "left": turned.left.iter().map(|l| l.error.code).collect::<Vec<_>>(), "books": books, "bin": binned, "theirs": theirs })
    }

    /// A merge taken back, or done again, by a program killed at each step of it, then turned once
    /// more: that turn, and the one after, leave all as if the program had not been killed. Of two
    /// books, whose title, cover and notes come from the one that goes; of the same, turned first the
    /// other way (`other_way`); and of three. The gestures made before and after the merge wait.
    #[test]
    fn a_merge_killed_at_each_step_is_made_good() {
        let made = |three: bool, other_way: bool, back: bool| {
            let name = format!("merge-good-{three}-{other_way}-{back}");
            let place = if three {
                three_made_one(&name, true)
            } else {
                let (place, first, second) = with_a_note(&name);
                notes::put(&place.library, &place.data, first, &notes::tests::highlight("the first's", 0.1), 1_795_500_000).unwrap();
                if !back {
                    edited(&place, first, "Gollancz");
                }
                read_by_zoe(&place, &[first, second]);
                let picks = Picks { fields: [("title".to_string(), Pick::Other)].into(), cover: Some(Pick::Other) };
                let mut ways = Vec::new();
                merge_noted(&place.library, &place.data, first, second, &picks, 1_795_500_000, &|_| Err("no bin here".into()), &mut ways).unwrap();
                undo::record(&place.data, &place.library, What { kind: Kind::Merge, count: 2, name: "Mort".into() }, ways, 1_795_500_000).unwrap();
                if back {
                    edited(&place, first, "Gollancz");
                    assert!(turn(&place, true).left.is_empty());
                }
                place
            };
            if !back {
                assert!(turn(&place, true).left.is_empty());
            }
            place
        };
        let turns = |place: &Place, back: bool| [back, !back, back].map(|back| all_of(place, &turn(place, back)));
        let cut_at_each_step = |three: bool, other_way: bool, back: bool| {
            let whole = turns(&made(three, other_way, back), back);
            assert!(whole.iter().all(|turn| turn["left"].as_array().unwrap().is_empty()), "{whole:#?}");
            let mut wrong = Vec::new();
            for at in 1.. {
                let place = made(three, other_way, back);
                if !killed_at(&place, back, at) {
                    assert!(at > 6, "the steps of a merge");
                    break;
                }
                // (the key pressed first leaves all as it does when nothing was killed)
                let (first, whole) = if other_way { (!back, &whole[1..]) } else { (back, &whole[..2]) };
                for (n, (cut, whole)) in turns(&place, first).iter().zip(whole).enumerate() {
                    if cut != whole {
                        let differ: Vec<&str> = ["left", "books", "bin", "theirs"].into_iter().filter(|key| cut[key] != whole[key]).collect();
                        wrong.push(format!(
                            "of three: {three}, other way: {other_way}, back: {back}, cut at {at}, turn {n}: {differ:?}, left {}\n  {}\n  {}\n  {}\n  {}",
                            cut["left"], cut["books"], whole["books"], cut["theirs"], whole["theirs"]
                        ));
                    }
                }
            }
            wrong
        };
        let wrong: Vec<String> = std::thread::scope(|all| {
            let running: Vec<_> = [(false, false), (false, true), (true, false)]
                .into_iter()
                .flat_map(|(three, other_way)| [true, false].map(|back| all.spawn(move || cut_at_each_step(three, other_way, back))))
                .collect();
            running.into_iter().flat_map(|one| one.join().unwrap()).collect()
        });
        assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Writes this title and this publisher on the card of the book, for a gesture noted in `ways`.
    fn titled(place: &Place, id: i64, title: &str, publisher: &str, ways: &mut Vec<Way>) {
        let now = edit::details(&place.library, &place.data, id).unwrap();
        let form = edit::Edit { title: title.into(), authors: now.book.authors.clone(), publisher: Some(publisher.into()), ..Default::default() };
        edit::update_noted(&place.library, &place.data, id, &form, 1_795_500_000, ways).unwrap();
    }

    fn noted(place: &Place, kind: Kind, ways: Vec<Way>) {
        undo::record(&place.data, &place.library, What { kind, count: 1, name: "Mort".into() }, ways, 1_795_500_000).unwrap();
    }

    /// Found by the reader of #341: a gesture other than a merge killed at any step while it is done
    /// again, or taken back, then the other key. That gesture is the one turned, not the edit made
    /// before it, nor the one made after and taken back; and the same key makes it good as before.
    #[test]
    fn a_gesture_killed_is_the_one_either_key_turns() {
        const KINDS: [Kind; 5] = [Kind::Edit, Kind::EditMany, Kind::Attach, Kind::Remove, Kind::Rename];
        let made = |kind: Kind, back: bool| {
            let (place, first, second) = two_morts(&format!("either-key-{kind:?}-{back}"));
            for name in ["scan0001.pdf", "scan0002.pdf"] {
                with_a_pdf_named(&place, first, name);
            }
            for id in [first, second] {
                edited(&place, id, "Before");
            }
            if kind == Kind::Rename {
                for id in [first, second] {
                    let from = index::by_id(&place.data, id).unwrap().unwrap().folder;
                    let uuid = Card::read(&place.library.join(&from)).unwrap().id;
                    names::move_book(&place.library, &place.data, id, &uuid, &from, &format!("{from} ({id})")).unwrap();
                }
            }
            let mut ways = Vec::new();
            match kind {
                Kind::Edit => titled(&place, first, "Another title", "Gollancz", &mut ways),
                Kind::EditMany => [first, second].into_iter().for_each(|id| titled(&place, id, &format!("Title {}", id == first), "Gollancz", &mut ways)),
                Kind::Attach => drop(attached(&place, first, b"the new PDF")),
                Kind::Remove => [first, second].into_iter().for_each(|id| assert!(edit::remove_noted(&place.library, &place.data, id, &|_| Err("no bin here".into()), &mut ways).is_ok())),
                _ => assert_eq!(names::rename_all(&place.library, &place.data, &AtomicBool::new(false), &|_, _| {}, &mut ways).unwrap().renamed, 2),
            }
            if !ways.is_empty() {
                noted(&place, kind, ways);
            }
            // (the title, for the names it gives the files: the PDF replaced finds its own taken)
            if kind != Kind::Remove {
                let mut ways = Vec::new();
                titled(&place, first, "After", "Gollancz", &mut ways);
                noted(&place, Kind::Edit, ways);
                assert!(turn(&place, true).left.is_empty());
            }
            if !back {
                assert!(turn(&place, true).left.is_empty());
            }
            place
        };
        let turns = |place: &Place, back: bool| [back, !back, back].map(|back| all_of(place, &turn(place, back)));
        let cut_at_each_step = |kind: Kind, back: bool| {
            let whole = turns(&made(kind, back), back);
            assert!(whole.iter().all(|turn| turn["left"].as_array().unwrap().is_empty()), "{whole:#?}");
            let mut wrong = Vec::new();
            for at in 1.. {
                let mut ended = false;
                for other_key in [false, true] {
                    let place = made(kind, back);
                    let next = |back: bool| undo::last(&place.data, &place.library, back).unwrap().map(|last| last.number);
                    let asked = next(back);
                    if !killed_at(&place, back, at) {
                        ended = true;
                        break;
                    }
                    assert_eq!(next(!back), asked, "{kind:?}, back: {back}, cut at {at}: the other key finds it");
                    // (killed once the journal had all of it, it is turned: the same key goes to the next gesture)
                    if !other_key && next(back) != asked {
                        continue;
                    }
                    let (first, whole) = if other_key { (!back, &whole[1..]) } else { (back, &whole[..2]) };
                    for (n, (cut, whole)) in turns(&place, first).iter().zip(whole).enumerate().filter(|(_, (cut, whole))| cut != whole) {
                        wrong.push(format!("{kind:?}, back: {back}, other key: {other_key}, cut at {at}, turn {n}: left {}\n  {}\n  {}", cut["left"], cut["books"], whole["books"]));
                    }
                }
                if ended {
                    assert!(at > 2, "{kind:?} has steps to be cut at");
                    break;
                }
            }
            wrong
        };
        let wrong: Vec<String> = std::thread::scope(|all| {
            let running: Vec<_> = KINDS.into_iter().flat_map(|kind| [true, false].map(|back| all.spawn(move || cut_at_each_step(kind, back)))).collect();
            running.into_iter().flat_map(|one| one.join().unwrap()).collect()
        });
        assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Marks of reading (their days, their stars, the shelf "To read") and a field with its values,
    /// on two books, taken back or done again by a program killed at any step; then either key. All is
    /// as if it had not been killed: the marks and the shelf, the first person's or another's. `history/` has none less, and one more at
    /// most (killed just after the card was kept there, that entry stays, for nothing).
    #[test]
    fn a_mark_killed_is_made_good_by_either_key() {
        const NOW: i64 = 1_795_500_000;
        let made = |kind: Kind, zoe: bool, back: bool| {
            let (place, first, second) = two_morts(&format!("mark-killed-{kind:?}-{zoe}-{back}"));
            for id in [first, second] {
                edited(&place, id, "Before");
            }
            let mut ways = Vec::new();
            let (library, data) = (&place.library, &place.data);
            // (a library made again where another was)
            people::opened_again(library);
            if zoe {
                let person = people::add(library, "Zoé", 0).unwrap()[1].id.clone();
                card::write_json(&data.join("settings.json"), &crate::settings::Settings { person: Some(person), ..Default::default() }).unwrap();
                people::follow(library, data).unwrap();
                assert!(people::at_window(library, data).unwrap().is_some());
            }
            let to_read = shelves::at_window(library, data, shelves::TO_READ).unwrap();
            match kind {
                // (the second is read already: that is once more)
                Kind::Read => {
                    shelves::put(library, data, &to_read, &[first, second], true, NOW).unwrap();
                    [first, second].into_iter().for_each(|id| drop(marks::set_read(library, data, id, true, Some("2026-10-03"), NOW, &mut ways).unwrap()));
                }
                Kind::Unread => {
                    for id in [first, second] {
                        marks::set_read(library, data, id, true, Some("2026-10-03"), NOW, &mut Vec::new()).unwrap();
                    }
                    [first, second].into_iter().for_each(|id| drop(marks::set_read(library, data, id, false, None, NOW, &mut ways).unwrap()));
                }
                // (and put on a shelf, as readings brought in are)
                Kind::Rated => {
                    [first, second].into_iter().for_each(|id| drop(marks::rate(library, data, id, Some(4.5), NOW, &mut ways).unwrap()));
                    shelves::put(library, data, &to_read, &[first, second], true, NOW).unwrap();
                    ways.push(undo::Way::Shelf { shelf: to_read.clone(), name: "To read".into(), books: shelves::hand_books(library, &to_read).unwrap(), on: true });
                }
                // (calibre's column, made a field first: the gesture's first step)
                _ => {
                    let column = fields::Column { label: "#bought".into(), name: "Bought".into(), kind: fields::Kind::Text, choices: vec![], stars: false };
                    let field = fields::of_columns(library, &[column], NOW).unwrap().1[0].0.clone();
                    ways.push(undo::Way::Field { field: field.clone(), name: "Bought".into(), on: true });
                    let books: Vec<_> = index::load(data)
                        .unwrap()
                        .into_iter()
                        .map(|b| (edit::Chosen { id: b.id, uuid: b.uuid.unwrap() }, edit::FromColumns { values: vec![(field.clone(), "#bought".into(), "Paris".into())] }))
                        .collect();
                    ways.extend(edit::give_each(library, data, &books, None, NOW, &AtomicBool::new(false), &|_, _| {}).ways);
                }
            }
            assert_eq!(undo::Way::books_of(&ways), 2, "{kind:?}");
            noted(&place, kind, ways);
            // (another gesture on the first book, taken back: neither key goes to it)
            edited(&place, first, "After");
            for _ in 0..if back { 1 } else { 2 } {
                assert!(turn(&place, true).left.is_empty());
            }
            place
        };
        let state = |place: &Place, turned: &undo::Turned| {
            let to_read = shelves::at_window(&place.library, &place.data, shelves::TO_READ).unwrap();
            let kept = |book: &crate::calibre::Book| card::history(&place.library.join(&book.path)).len();
            let entries: BTreeMap<String, usize> = index::load(&place.data).unwrap().iter().map(|book| (book.path.clone(), kept(book))).collect();
            // (a field's identity is another in each library made; one taken away is in the file still)
            let kept: Value = fs::read(place.library.join(".armarius").join(fields::FIELDS_FILE)).map_or(Value::Null, |bytes| serde_json::from_slice(&bytes).unwrap());
            let ids = kept["fields"].as_array().into_iter().flatten().map(|field| field["id"].as_str().unwrap());
            let all: Value = serde_json::from_str(&ids.fold(all_of(place, turned).to_string(), |all, id| all.replace(id, "field"))).unwrap();
            let there = fields::list(&place.library).unwrap().len();
            serde_json::json!({ "all": all, "history": entries, "fields": there, "toRead": shelves::hand_books(&place.library, &to_read).unwrap().len() })
        };
        let turns = |place: &Place, back: bool| [back, !back, back].map(|back| state(place, &turn(place, back)));
        let cut_at_each_step = |kind: Kind, zoe: bool, back: bool| {
            let (mut wrong, whole) = (Vec::new(), turns(&made(kind, zoe, back), back));
            for at in 1.. {
                let mut ended = false;
                for other_key in [false, true] {
                    let place = made(kind, zoe, back);
                    let next = |back: bool| undo::last(&place.data, &place.library, back).unwrap().map(|last| last.number);
                    let asked = next(back);
                    if !killed_at(&place, back, at) {
                        ended = true;
                        break;
                    }
                    assert_eq!((next(back), next(!back)), (asked, asked), "{kind:?}, back: {back}, cut at {at}");
                    let (first, whole) = if other_key { (!back, &whole[1..]) } else { (back, &whole[..2]) };
                    let kept = |state: &Value| -> Vec<u64> { state["history"].as_object().unwrap().values().map(|count| count.as_u64().unwrap()).collect() };
                    let more = |cut: &Value, whole: &Value| kept(cut).iter().zip(kept(whole)).map(|(cut, whole)| cut.checked_sub(whole)).sum::<Option<u64>>();
                    let same = |cut: &Value, whole: &Value| ["all", "fields", "toRead"].iter().all(|part| cut[part] == whole[part]) && more(cut, whole).is_some_and(|more| more <= 1);
                    for (n, (cut, whole)) in turns(&place, first).iter().zip(whole).enumerate().filter(|(_, (cut, whole))| !same(cut, whole)) {
                        wrong.push(format!("{kind:?}, Zoé: {zoe}, back: {back}, other key: {other_key}, cut at {at}, turn {n}: left {}\n  {cut}\n  {whole}", cut["all"]["left"]));
                    }
                }
                if ended {
                    assert!(at > 4, "{kind:?} has steps to be cut at");
                    break;
                }
            }
            wrong
        };
        let wrong: Vec<String> = std::thread::scope(|all| {
            let kinds = [(Kind::Read, false), (Kind::Unread, false), (Kind::Rated, false), (Kind::ColumnsBrought, false), (Kind::Read, true), (Kind::Unread, true), (Kind::Rated, true)];
            let running: Vec<_> = kinds.into_iter().flat_map(|(kind, zoe)| [true, false].map(|back| all.spawn(move || cut_at_each_step(kind, zoe, back)))).collect();
            running.into_iter().flat_map(|one| one.join().unwrap()).collect()
        });
        assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Found by the reader of #351: a cover deleted, and another of its name in the reserve since. That
    /// one is never taken for it: not after a kill, when an earlier version did not say which picture
    /// went, nor when the deletion is done again.
    #[test]
    fn another_cover_of_the_same_name_is_not_taken_for_the_one_deleted() {
        for said in [true, false] {
            let (place, id, _) = two_morts(&format!("spare-other-{said}"));
            let dir = place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
            let [other, spare] = [60, 70].map(|width| bookfile::to_jpeg(&png(width, 100)).unwrap());
            let elsewhere = place.tmp.join("system-bin");
            let take = |path: &Path| fs::rename(path, &elsewhere).map_err(|e| e.to_string());
            let restore = |path: &Path| if path.exists() { Err("taken".to_string()) } else { fs::rename(&elsewhere, path).map_err(|e| e.to_string()) };
            let bins = Bins { take: &take, restore: &restore };
            folder::apply::save_spare(&dir, &spare).unwrap();
            let name = edit::spares(&place.library, &place.data, id).unwrap()[0].name.clone();
            let mut ways = Vec::new();
            edit::delete_cover_noted(&place.library, &place.data, id, Some(&name), 1_795_500_000, &take, &mut ways).unwrap();
            if !said {
                let undo::Way::Spare { seen, .. } = &mut ways[0] else { panic!("{ways:?}") };
                *seen = None;
            }
            noted(&place, Kind::CoverDeleted, ways);
            // killed before it asked the bin; the other picture has its name
            folder::apply::save_spare(&dir, &other).unwrap();
            assert_eq!(edit::spares(&place.library, &place.data, id).unwrap()[0].name, name);
            assert!(killed_at(&place, true, 1));
            assert_eq!(turn_with(&place, None, true, &bins).left.len(), 1);
            assert_eq!((fs::read(dir.join(&name)).unwrap(), fs::read(&elsewhere).unwrap()), (other.clone(), spare.clone()));
            // back at last, then another in its place once more: it does not go to the bin
            fs::remove_file(dir.join(&name)).unwrap();
            folder::apply::save_spare(&dir, &spare).unwrap();
            fs::remove_file(&elsewhere).unwrap();
            let mut ways = Vec::new();
            edit::delete_cover_noted(&place.library, &place.data, id, Some(&name), 1_795_500_000, &take, &mut ways).unwrap();
            noted(&place, Kind::CoverDeleted, ways);
            assert!(turn_with(&place, None, true, &bins).left.is_empty());
            fs::write(dir.join(&name), &other).unwrap();
            assert_eq!(turn_with(&place, None, false, &bins).left[0].error.code, "changedSince");
            assert_eq!(fs::read(dir.join(&name)).unwrap(), other);
        }
    }

    /// Found by the reader of #351: a cover the killed turn moved, and that cannot be known for it, is
    /// said by the other key, and nothing is moved. `said`: whether the gesture says which picture went.
    #[test]
    fn a_cover_the_killed_turn_moved_and_not_known_is_said() {
        for said in [true, false] {
            let (place, id, _) = two_morts(&format!("spare-not-known-{said}"));
            let dir = place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
            let [other, spare] = [60, 70].map(|width| bookfile::to_jpeg(&png(width, 100)).unwrap());
            let elsewhere = place.tmp.join("system-bin");
            let take = |path: &Path| fs::rename(path, &elsewhere).map_err(|e| e.to_string());
            let restore = |path: &Path| if path.exists() { Err("taken".to_string()) } else { fs::rename(&elsewhere, path).map_err(|e| e.to_string()) };
            let bins = Bins { take: &take, restore: &restore };
            folder::apply::save_spare(&dir, &spare).unwrap();
            let name = edit::spares(&place.library, &place.data, id).unwrap()[0].name.clone();
            let delete = || {
                let mut ways = Vec::new();
                edit::delete_cover_noted(&place.library, &place.data, id, Some(&name), 1_795_500_000, &take, &mut ways).unwrap();
                if !said {
                    let undo::Way::Spare { seen, .. } = &mut ways[0] else { panic!("{ways:?}") };
                    *seen = None;
                }
                noted(&place, Kind::CoverDeleted, ways);
            };
            // Ctrl+Z killed just after the bin gave it back, then the other key: as asked, or said
            delete();
            assert!(killed_at(&place, true, 1));
            restore(&dir.join(&name)).unwrap();
            let left = turn_with(&place, None, false, &bins).left;
            assert_eq!((left.len(), dir.join(&name).exists()), if said { (0, false) } else { (1, true) });
            // Ctrl+Z, then Ctrl+Shift+Z killed just after the bin took it; another picture has its name since
            if !said {
                delete();
            }
            assert!(turn_with(&place, None, true, &bins).left.is_empty());
            assert!(killed_at(&place, false, 1));
            take(&dir.join(&name)).unwrap();
            fs::write(dir.join(&name), &other).unwrap();
            assert_eq!(turn_with(&place, None, true, &bins).left.len(), 1);
            assert_eq!((fs::read(dir.join(&name)).unwrap(), fs::read(&elsewhere).unwrap()), (other.clone(), spare.clone()));
            // brought back, then another picture in its place: it does not go to the bin
            fs::remove_file(dir.join(&name)).unwrap();
            restore(&dir.join(&name)).unwrap();
            delete();
            assert!(turn_with(&place, None, true, &bins).left.is_empty());
            fs::write(dir.join(&name), &other).unwrap();
            assert_eq!(turn_with(&place, None, false, &bins).left[0].error.code, "changedSince");
            assert_eq!(fs::read(dir.join(&name)).unwrap(), other);
        }
    }

    /// Found by the reader of #347: what the killed turn wrote beside the journal is not there (an
    /// earlier version, a cut of the power). With the other key, a mark that turn had changed cannot be
    /// known: it is said, not passed over; one it had not come to is as the journal says.
    #[test]
    fn a_mark_killed_and_not_written_down_is_said() {
        for back in [true, false] {
            for at in 1.. {
                let (place, first, second) = two_morts(&format!("mark-not-said-{back}"));
                let mut ways = Vec::new();
                for id in [first, second] {
                    marks::rate(&place.library, &place.data, id, Some(4.5), 1_795_500_000, &mut ways).unwrap();
                }
                noted(&place, Kind::Rated, ways);
                if !back {
                    assert!(turn(&place, true).left.is_empty());
                }
                if !killed_at(&place, back, at) {
                    assert!(at > 6, "{at} steps to be cut at");
                    break;
                }
                for found in walk(&place.data).into_iter().filter(|path| path.extension().is_some_and(|extension| extension == "doing")) {
                    fs::remove_file(found).unwrap();
                }
                let left = turn(&place, !back).left;
                let rating = |id: i64| Card::read(&place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder)).unwrap().rating;
                let wrong = [first, second].into_iter().filter(|id| rating(*id) != back.then_some(4.5)).count();
                assert_eq!((left.len(), left.iter().all(|left| left.error.code == "changedSince")), (wrong, true), "back: {back}, cut at {at}");
            }
        }
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let found = fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path());
        found.flat_map(|path| if path.is_dir() { walk(&path) } else { vec![path] }).collect()
    }

    /// A cover of the reserve deleted, then taken back or done again by a program killed at any step;
    /// then either key. It is in the reserve or in the bin, once, as the last key asked. The system's
    /// bin as well: a kill just after it took the picture, or gave it back.
    #[test]
    fn a_cover_of_the_reserve_killed_is_known_by_either_key() {
        let mut wrong = Vec::new();
        for (system, back) in [(false, true), (false, false), (true, true), (true, false)] {
            for at in 1.. {
                let mut ended = false;
                for other_key in [false, true] {
                    let (place, id, _) = two_morts(&format!("spare-killed-{system}-{back}"));
                    let dir = place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
                    // (one deleted before it, of the same name: it stays in the library's bin)
                    let [older, spare] = [60, 70].map(|width| bookfile::to_jpeg(&png(width, 100)).unwrap());
                    let elsewhere = place.tmp.join("system-bin");
                    let take = |path: &Path| if system { fs::rename(path, &elsewhere).map_err(|e| e.to_string()) } else { Err("no bin here".into()) };
                    let restore = |path: &Path| fs::rename(&elsewhere, path).map_err(|e| e.to_string());
                    let bins = Bins { take: &take, restore: &restore };
                    let mut ways = Vec::new();
                    let mut names = Vec::new();
                    for (picture, take) in [(&older, refusing().take), (&spare, bins.take)] {
                        folder::apply::save_spare(&dir, picture).unwrap();
                        names.push(edit::spares(&place.library, &place.data, id).unwrap()[0].name.clone());
                        ways.clear();
                        edit::delete_cover_noted(&place.library, &place.data, id, names.last().map(String::as_str), 1_795_500_000, take, &mut ways).unwrap();
                    }
                    assert_eq!(names[0], names[1]);
                    noted(&place, Kind::CoverDeleted, ways);
                    let there = dir.join(&names[1]);
                    if !back {
                        assert!(turn_with(&place, None, true, &bins).left.is_empty());
                    }
                    if !killed_at(&place, back, at) {
                        ended = true;
                        break;
                    }
                    if system {
                        // (the process killed has no such bin: what it was about to do is done here)
                        if back {
                            restore(&there).unwrap()
                        } else {
                            take(&there).unwrap()
                        };
                    }
                    let first = if other_key { !back } else { back };
                    for (n, key) in [first, !first, first].into_iter().enumerate() {
                        let left: Vec<&str> = turn_with(&place, None, key, &bins).left.iter().map(|left| left.error.code).collect();
                        let in_bins = bin::list(&place.library).unwrap().len() + usize::from(elsewhere.exists());
                        let here = fs::read(&there).ok();
                        if !left.is_empty() || here != key.then(|| spare.clone()) || in_bins != if key { 1 } else { 2 } {
                            wrong.push(format!("system: {system}, back: {back}, other key: {other_key}, cut at {at}, turn {n}: there {}, in the bins {in_bins}, left {left:?}", here.is_some()));
                        }
                    }
                }
                // (with the system's bin, one moment alone: just before it is asked)
                if ended || system {
                    assert!(system || at > 2, "{at} steps to be cut at");
                    break;
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Found by the reader of this change: two books' removal killed halfway through, then the other
    /// key. The book the killed turn had not moved stays where it is: ended first, the removal sent it
    /// to a system's bin that gives nothing back.
    #[test]
    fn a_removal_killed_moves_no_other_book_with_the_other_key() {
        for back in [false, true] {
            for at in 1.. {
                let (place, first, second) = two_morts(&format!("removal-other-key-{back}"));
                let mut ways = Vec::new();
                for id in [first, second] {
                    edit::remove_noted(&place.library, &place.data, id, &|_| Err("no bin here".into()), &mut ways).unwrap();
                }
                noted(&place, Kind::Remove, ways);
                if !back {
                    assert!(turn(&place, true).left.is_empty());
                }
                if !killed_at(&place, back, at) {
                    assert!(at > 2, "a removal has steps to be cut at");
                    break;
                }
                let here = || index::load(&place.data).unwrap().len();
                let (before, taken) = (here(), std::cell::Cell::new(0));
                let away = place.tmp.join("the system's bin");
                fs::create_dir_all(&away).unwrap();
                let take = |path: &Path| {
                    taken.set(taken.get() + 1);
                    fs::rename(path, away.join(taken.get().to_string())).map_err(|e| e.to_string())
                };
                let turned = turn_with(&place, None, !back, &Bins { take: &take, restore: &|_| Err(undo::SYSTEM_BIN_CLOSED.into()) });
                let said = format!("back: {back}, cut at {at}: {before} here before, {:?}", turned.left);
                assert!(turned.left.is_empty(), "{said}");
                // (asked for back: both here, none sent away; asked for again: those that were here go)
                assert_eq!((here(), taken.get()), if back { (0, before) } else { (2, 0) }, "{said}");
            }
        }
    }

    /// Found by the reader of #339: of a book with several PDFs, one replaced, then the title edited.
    /// The title taken back gives the replaced one's name to another: it comes back all the same, and
    /// each file has the name it had, whether the card gives the files' content or not.
    #[test]
    fn a_pdf_replaced_among_several_comes_back_after_the_title_was_edited() {
        let mut wrong = Vec::new();
        for (known, pdfs) in [(true, 2), (false, 2), (true, 3), (false, 3)] {
            let (place, _, id) = two_morts("several-pdfs");
            let dir = |place: &Place| place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
            let mut card = Card::read(&dir(&place)).unwrap();
            for n in 1..=pdfs {
                let (name, bytes) = (format!("scan{n}.pdf"), format!("the PDF {}", "x".repeat(n)));
                fs::write(dir(&place).join(&name), &bytes).unwrap();
                card.files.push(BookFile { name, format: "PDF".into(), size: bytes.len() as u64, sha256: None, converted: None });
            }
            for file in card.files.iter_mut().filter(|_| known) {
                file.sha256 = Some(hash_file(&dir(&place).join(&file.name)).unwrap().0);
            }
            card.write(&dir(&place)).unwrap();
            index::refresh(&place.library, &place.data, id, &index::by_id(&place.data, id).unwrap().unwrap().folder).unwrap();
            let edited = |title: &str| {
                let mut ways = Vec::new();
                titled(&place, id, title, "Corgi", &mut ways);
                noted(&place, Kind::Edit, ways);
            };
            // each file of the card, by its bytes; and none in the folder that the card does not name
            let state = || {
                let card = Card::read(&dir(&place)).unwrap();
                let mut files: Vec<(String, String)> =
                    card.files.iter().map(|f| (f.name.clone(), fs::read(dir(&place).join(&f.name)).map_or("missing".into(), |b| format!("{} bytes", b.len())))).collect();
                let there = fs::read_dir(dir(&place)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned());
                files.extend(there.filter(|name| name.ends_with(".pdf") && !card.files.iter().any(|f| f.name == *name)).map(|name| (name, "not on the card".into())));
                (card.title, files)
            };
            edited("First");
            let mut was = vec![state()];
            edited("Second");
            was.push(state());
            attached(&place, id, b"the new PDF, longer than the others");
            was.push(state());
            edited("Third");
            was.push(state());
            for round in 0..3 {
                for (back, then) in [(true, 2), (true, 1), (true, 0), (false, 1), (false, 2), (false, 3)] {
                    let left: Vec<_> = turn(&place, back).left.iter().map(|l| l.error.code).collect();
                    let (now, then_was) = (state(), was[then].clone());
                    if !left.is_empty() || now != then_was {
                        wrong.push(format!("content known: {known}, {pdfs} PDFs, round {round}, back: {back}, to {then}: {left:?}\n  {now:?}\n  {then_was:?}"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Found by the reader of #344: of a book with several PDFs, one replaced, the publisher edited,
    /// then the title. The title taken back gives each file the name it had: the card is the one the
    /// publisher's edit left, and that one is taken back too.
    #[test]
    fn an_edit_between_a_pdf_replaced_and_a_title_is_taken_back() {
        let mut wrong = Vec::new();
        for (known, pdfs) in [(true, 1), (false, 1), (true, 2), (false, 2), (true, 3), (false, 3)] {
            let (place, _, id) = two_morts("between");
            let dir = || place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
            let mut card = Card::read(&dir()).unwrap();
            for n in 1..=pdfs {
                let (name, bytes) = (format!("scan{n}.pdf"), format!("the PDF {}", "x".repeat(n)));
                fs::write(dir().join(&name), &bytes).unwrap();
                let sha256 = known.then(|| hash_file(&dir().join(&name)).unwrap().0);
                card.files.push(BookFile { name, format: "PDF".into(), size: bytes.len() as u64, sha256, converted: None });
            }
            card.write(&dir()).unwrap();
            index::refresh(&place.library, &place.data, id, &index::by_id(&place.data, id).unwrap().unwrap().folder).unwrap();
            let edited = |title: &str, publisher: &str| {
                let mut ways = Vec::new();
                titled(&place, id, title, publisher, &mut ways);
                noted(&place, Kind::Edit, ways);
            };
            // each file of the card with its name and its bytes, in order
            let state = || {
                let card = Card::read(&dir()).unwrap();
                let files: Vec<_> = card.files.iter().map(|f| (f.name.clone(), fs::read(dir().join(&f.name)).map_or(0, |bytes| bytes.len()))).collect();
                (card.title, card.publisher, files)
            };
            edited("First", "Corgi");
            let mut was = vec![state()];
            attached(&place, id, b"the new PDF, longer than the others");
            was.push(state());
            edited("First", "Gollancz");
            was.push(state());
            edited("Second", "Gollancz");
            was.push(state());
            for round in 0..2 {
                for (back, then) in [(true, 2), (true, 1), (true, 0), (false, 1), (false, 2), (false, 3)] {
                    let left: Vec<_> = turn(&place, back).left.iter().map(|l| l.error.code).collect();
                    let now = state();
                    if !left.is_empty() || now != was[then] {
                        wrong.push(format!("content known: {known}, {pdfs} PDFs, round {round}, back: {back}, to {then}: {left:?}\n  {now:?}\n  {:?}", was[then]));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Found by the reader of #341: a merge killed while it was taken back, then a book edited. The
    /// merge is not done again on top of that edit; the edit taken back, it is, and so is the merge.
    #[test]
    fn a_gesture_made_after_a_kill_is_not_covered_by_the_merge_done_again() {
        let made = |back: bool| {
            let (place, first, second) = two_morts(&format!("edit-after-merge-{back}"));
            // (an edit names a book's files anew: done here, the one made after the kill does not)
            for id in [first, second] {
                edited(&place, id, "Old");
            }
            merge_recorded(&place, first, second, &|_| Err("no bin here".into()));
            if !back {
                assert!(turn(&place, true).left.is_empty());
            }
            (place, first)
        };
        let next = |place: &Place, back: bool| undo::last(&place.data, &place.library, back).unwrap().map(|last| last.what.kind);
        let whole = {
            let (place, _) = made(true);
            all_of(&place, &turn(&place, true))
        };
        let mut still = 0;
        for at in 1.. {
            let (place, first) = made(true);
            if !killed_at(&place, true, at) {
                assert!(at > 6 && still + 4 > at, "the steps of a merge: {still} of {at} left some of it to turn");
                break;
            }
            // the book that had gone, when it is back; else the one kept
            let edits = index::load(&place.data).unwrap().into_iter().map(|book| book.id).max_by_key(|id| *id != first).unwrap();
            edited(&place, edits, "New");
            assert_eq!(next(&place, false), None, "cut at {at}");
            let edit_back = turn(&place, true);
            assert!(edit_back.left.is_empty(), "cut at {at}");
            assert_eq!(next(&place, false), Some(Kind::Edit), "cut at {at}");
            // (killed once all of it was back, the merge is a gesture taken back: the edit dropped it)
            let turned = if next(&place, true) == Some(Kind::Merge) {
                still += 1;
                let merge_back = turn(&place, true);
                assert_eq!(next(&place, false), Some(Kind::Merge), "cut at {at}");
                merge_back
            } else {
                edit_back
            };
            assert_eq!(all_of(&place, &turned), whole, "cut at {at}");
        }
        // killed at the first step of its doing again: given up whole, it keeps no place in the journal
        let (place, first) = made(false);
        assert!(killed_at(&place, false, 1));
        edited(&place, first, "New");
        assert_eq!(fs::read_dir(place.data.join("gestures")).unwrap().count(), 3, "the three edits");
    }

    /// Found by the reader of #339: a replacement whose turn was killed at any step, then made good,
    /// gives back the card as it was to the letter; the edit made after it is done again, as the one
    /// made before it is taken back.
    #[test]
    fn an_edit_after_a_replacement_is_done_again_once_a_kill_is_made_good() {
        for back in [true, false] {
            for at in 1.. {
                let (place, id, _) = two_morts(&format!("edit-after-kill-{back}"));
                with_a_pdf_named(&place, id, "scan0001.pdf");
                for publisher in ["None", "One"] {
                    edited(&place, id, publisher);
                }
                attached(&place, id, b"the new PDF");
                edited(&place, id, "Two");
                for _ in 0..if back { 1 } else { 2 } {
                    assert!(turn(&place, true).left.is_empty());
                }
                let next = |back: bool| undo::last(&place.data, &place.library, back).unwrap().map(|last| last.number);
                let asked = next(back);
                if !killed_at(&place, back, at) {
                    assert!(at > 3, "the steps of a replacement");
                    break;
                }
                // (killed once the journal had all of it, it is turned: the key goes to the next gesture)
                let turned = usize::from(next(back) != asked);
                let turns: &[(bool, &str)] = if back {
                    &[(true, "One"), (true, "None"), (false, "One"), (false, "One"), (false, "Two")]
                } else {
                    &[(false, "One"), (false, "Two"), (true, "One"), (true, "One"), (true, "None")]
                };
                for (n, (back_now, publisher)) in turns.iter().enumerate().skip(turned) {
                    let left = turn(&place, *back_now).left;
                    let now = edit::details(&place.library, &place.data, id).unwrap();
                    assert!(left.is_empty() && now.publisher.as_deref() == Some(*publisher), "back: {back}, cut at {at}, turn {n}: {left:?}, {:?}", now.publisher);
                }
            }
        }
    }

    /// The entry of the library's bin that holds a file called `name`.
    fn binned_file(place: &Place, name: &str) -> String {
        bin::list(&place.library).unwrap().into_iter().find(|b| bin::dir(&place.library).join(&b.entry).join(name).is_file()).unwrap().entry
    }

    /// The new PDF cannot leave, held by another program: the earlier one has no other way back, and
    /// comes back beside it. (Windows alone holds a file so.)
    #[cfg(windows)]
    #[test]
    fn the_file_replaced_comes_back_though_the_new_one_cannot_leave() {
        let (place, id, _) = two_morts("replaced-held");
        let dir = with_a_pdf_named(&place, id, "scan0001.pdf");
        attached(&place, id, b"the new PDF");
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(fs::OpenOptions::new().read(true), 1).open(dir.join("Mort - Terry Pratchett.pdf")).unwrap();
        let turned = turn(&place, true);
        drop(held);
        assert_eq!(turned.left.len(), 1);
        assert_eq!(pdfs(&dir).0.len(), 2);
        assert_eq!(fs::read(dir.join("scan0001.pdf")).unwrap(), b"the earlier PDF");
    }

    /// The formats of each book of the library, by its title.
    fn formats(place: &Place) -> BTreeMap<String, Vec<String>> {
        index::load(&place.data).unwrap().into_iter().map(|b| (b.title, b.formats)).collect()
    }

    /// Two Morts made one as a gesture, the second (which has an AZW3) taken by this system's bin.
    fn made_one(place: &Place, first: i64, second: i64, take: &dyn Fn(&Path) -> Result<(), String>) -> u64 {
        let mut ways = Vec::new();
        merge_noted(&place.library, &place.data, first, second, &Picks::default(), 1_795_500_000, take, &mut ways).unwrap();
        undo::record(&place.data, &place.library, What { kind: Kind::Merge, count: 2, name: "Mort".into() }, ways, 1_795_500_000).unwrap().unwrap()
    }

    /// Found by the reader of #308: a merge taken back but for the other book, which the system's bin
    /// did not give back at first, then done again after another gesture, sent that book to the bin
    /// without bringing its formats. They stay in the book kept until the other is back.
    #[test]
    fn a_merge_half_taken_back_keeps_the_formats_until_the_other_book_is_back() {
        let (place, first, second) = two_morts("merge-half");
        let system = place.tmp.join("system bin");
        fs::create_dir_all(&system).unwrap();
        let in_it = |path: &Path| system.join(path.file_name().unwrap());
        let take = |path: &Path| fs::rename(path, in_it(path)).map_err(|e| e.to_string());
        let closed = std::cell::Cell::new(true);
        let restore = |path: &Path| if closed.replace(false) { Err("busy".to_string()) } else { fs::rename(in_it(path), path).map_err(|e| e.to_string()) };
        let bins = Bins { take: &take, restore: &restore };
        let sent = || _ = undo::record(&place.data, &place.library, What { kind: Kind::Sent, count: 1, name: String::new() }, vec![], 1_795_500_000).unwrap();
        let one: BTreeMap<_, _> = [("Mort".to_string(), vec!["AZW3".to_string(), "EPUB".to_string()])].into();

        let merge = made_one(&place, first, second, &take);
        assert_eq!(formats(&place), one);
        sent();
        // "Undo" on the message of the merge: the other book does not come back, and its AZW3 stays;
        // both keep their turn
        let turned = turn_with(&place, Some(merge), true, &bins);
        assert_eq!((turned.count, turned.left.len()), (2, 2));
        assert_eq!(formats(&place), one);
        assert!(bin::list(&place.library).unwrap().is_empty());
        // another gesture ends the "do again" of what is back; Ctrl+Z until the other book is back
        sent();
        while turn_with(&place, None, true, &bins).what.unwrap().kind != Kind::Merge {}
        assert_eq!(formats(&place), [("Mort".to_string(), vec!["EPUB".to_string()]), ("Mort (a novel)".to_string(), vec!["AZW3".to_string(), "EPUB".to_string()])].into());

        // Ctrl+Shift+Z: its AZW3 is brought, and it goes
        assert!(turn_with(&place, None, false, &bins).left.is_empty());
        assert_eq!(formats(&place), one);
    }

    /// The other book gone for good (its bin emptied): the format it brought has no other place.
    #[test]
    fn a_merge_taken_back_without_its_other_book_leaves_the_formats_where_they_are() {
        let (place, first, second) = two_morts("merge-gone");
        made_one(&place, first, second, &|dir| fs::remove_dir_all(dir).map_err(|e| e.to_string()));
        let dir = place.library.join(index::by_id(&place.data, first).unwrap().unwrap().folder);
        turn(&place, true);
        assert_eq!(formats(&place), [("Mort".to_string(), vec!["AZW3".to_string(), "EPUB".to_string()])].into());
        assert_eq!(fs::read(dir.join("Mort - Terry Pratchett.azw3")).unwrap(), b"not a real book");
        assert!(bin::list(&place.library).unwrap().is_empty());
    }

    /// The same with no other gesture, when the formats brought are no longer in the library's bin.
    #[test]
    fn a_merge_done_again_without_its_formats_leaves_the_other_book() {
        let (place, first, second) = two_morts("merge-emptied");
        made_one(&place, first, second, &|_| Err("no bin here".into()));
        assert!(turn(&place, true).left.is_empty());
        let both = formats(&place);
        assert_eq!(both.len(), 2);
        let entries: Vec<String> = bin::list(&place.library).unwrap().into_iter().map(|b| b.entry).collect();
        assert_eq!(bin::empty(&place.library, &entries).unwrap(), 1);
        let turned = turn(&place, false);
        assert_eq!(formats(&place), both);
        // the formats, the card (which would name them), and so the other book
        assert_eq!(turned.left.iter().map(|l| l.error.code).collect::<Vec<_>>(), vec!["notInBin", "changedSince", "changedSince"]);
    }

    /// Three Morts made one as a gesture: "Mort (kept)" takes in "Mort (a novel)", which has an AZW3,
    /// then "Mort", which has one of its own when `both`.
    fn three_made_one(name: &str, both: bool) -> Place {
        let (place, second, first) = two_morts(name);
        if both {
            let folder = index::by_id(&place.data, second).unwrap().unwrap().folder;
            let dir = place.library.join(&folder);
            fs::write(dir.join("Mort, other.azw3"), b"another edition").unwrap();
            let mut card = Card::read(&dir).unwrap();
            card.files.push(BookFile { name: "Mort, other.azw3".into(), format: "AZW3".into(), size: 15, sha256: None, converted: None });
            card.write(&dir).unwrap();
            index::refresh(&place.library, &place.data, second, &folder).unwrap();
        }
        let inbox = place.tmp.join("inbox3");
        fs::create_dir_all(&inbox).unwrap();
        write_epub(&inbox.join("Mort.epub"), &MORT_OPF.replace("<dc:title>Mort</dc:title>", "<dc:title>Mort (kept)</dc:title>"), Some(("images/the cover.png", &png(40, 60))));
        let keep = add::add(&place.library, &place.data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap().added[0];
        read_by_zoe(&place, &[keep, first, second]);
        let others = [first, second].map(|id| crate::folder::duplicates::Other { id, picks: Picks::default() });
        let mut ways = Vec::new();
        crate::folder::duplicates::merge_noted(&place.library, &place.data, keep, &others, 1_795_500_000, &|_| Err("no bin here".into()), &mut ways).unwrap();
        undo::record(&place.data, &place.library, What { kind: Kind::Merge, count: 3, name: "Mort".into() }, ways, 1_795_500_000).unwrap();
        assert_eq!(formats(&place).into_values().collect::<Vec<_>>(), [["AZW3", "EPUB"]]);
        place
    }

    /// Two books made one with a third by one gesture: the first of them did not come back, which does
    /// not hold the second when the merge is done again; and the format it brought stays, so that the
    /// second, which has that format too, leaves nothing behind.
    #[test]
    fn a_book_given_up_does_not_hold_the_next_one_of_its_merge() {
        for both in [false, true] {
            let place = three_made_one("merge-three", both);
            // the first is no longer in the library's bin when the merge is taken back
            let gone = bin::list(&place.library).unwrap().into_iter().find(|b| b.name.contains("a novel")).unwrap().entry;
            assert_eq!(bin::empty(&place.library, &[gone]).unwrap(), 1);
            // (that book, and the format it brought)
            assert_eq!(turn(&place, true).left.len(), 2);
            assert_eq!(formats(&place).len(), 2);
            turn(&place, false);
            assert_eq!(formats(&place).into_values().collect::<Vec<_>>(), [["AZW3", "EPUB"]]);
        }
    }

    /// Found by the second reader of #317: of two books with an AZW3, the first one's alone is brought.
    /// When it cannot come back, the second does not go to the bin with the other.
    #[test]
    fn a_book_whose_format_came_from_another_stays_when_that_format_does_not_come() {
        let place = three_made_one("merge-same-format", true);
        assert!(turn(&place, true).left.is_empty());
        let all = formats(&place);
        assert_eq!((all.len(), all["Mort"].len(), all["Mort (a novel)"].len()), (3, 2, 2));
        let brought = bin::list(&place.library).unwrap().into_iter().find(|b| b.kind == bin::Kind::File).unwrap().entry;
        assert_eq!(bin::empty(&place.library, &[brought]).unwrap(), 1);
        turn(&place, false);
        assert_eq!(formats(&place), all);
    }

    /// A merge taken back whose two formats are in the library's bin, the AZW3 first; the folder of
    /// the book kept.
    fn two_formats_in_the_bin(name: &str) -> (Place, PathBuf) {
        let (place, first, second) = two_morts(name);
        let other = place.library.join(index::by_id(&place.data, second).unwrap().unwrap().folder);
        fs::write(other.join("Mort.mobi"), b"another").unwrap();
        let mut card = Card::read(&other).unwrap();
        card.files.push(BookFile { name: "Mort.mobi".into(), format: "MOBI".into(), size: 7, sha256: None, converted: None });
        card.write(&other).unwrap();
        made_one(&place, first, second, &|_| Err("no bin here".into()));
        assert!(turn(&place, true).left.is_empty());
        let dir = place.library.join(index::by_id(&place.data, first).unwrap().unwrap().folder);
        (place, dir)
    }

    /// Of two files brought back, one cannot come out of the bin: neither does, and the folder has no
    /// file its card does not name.
    #[test]
    fn files_done_again_all_or_none() {
        for taken in [true, false] {
            let (place, dir) = two_formats_in_the_bin("again-half");
            let mobi = binned_file(&place, "Mort - Terry Pratchett.mobi");
            let azw3 = binned_file(&place, "Mort - Terry Pratchett.azw3");
            if taken {
                fs::write(dir.join("Mort - Terry Pratchett.mobi"), b"put there by hand").unwrap();
            } else {
                assert_eq!(bin::empty(&place.library, &[mobi]).unwrap(), 1);
            }
            let before = book_files(&dir);
            let turned = turn(&place, false);
            assert_eq!(turned.left[0].error.code, "notInBin");
            assert_eq!(book_files(&dir), before);
            assert_eq!(binned_file(&place, "Mort - Terry Pratchett.azw3"), azw3, "still in the bin, under its entry");
            assert_eq!(formats(&place).len(), 2);
        }
    }

    /// The same when the second is held by another program once the first is out.
    #[cfg(windows)]
    #[test]
    fn files_done_again_go_back_when_the_next_one_is_held() {
        let (place, dir) = two_formats_in_the_bin("again-held");
        let bin_dir = bin::dir(&place.library);
        let (before, binned) = (book_files(&dir), folder_bytes(&bin_dir));
        let held = held_open(&bin_dir.join(binned_file(&place, "Mort - Terry Pratchett.mobi")).join("Mort - Terry Pratchett.mobi"));
        let turned = turn(&place, false);
        drop(held);
        assert_eq!(turned.left[0].error.code, "notInBin");
        assert_eq!(book_files(&dir), before);
        assert_eq!(folder_bytes(&bin_dir), binned);
    }

    /// The names of the files a book's folder holds that are book files, and of those its card names.
    fn book_files(dir: &Path) -> (Vec<String>, Vec<String>) {
        let there = |name: &String| [".epub", ".azw3", ".mobi"].iter().any(|end| name.ends_with(end));
        let mut files: Vec<String> = fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(there).collect();
        files.sort();
        (Card::read(dir).unwrap().files.iter().map(|f| f.name.clone()).collect(), files)
    }

    /// The names of the book's PDFs, on its card and in its folder.
    fn pdfs(dir: &Path) -> (Vec<String>, Vec<String>) {
        let mut there: Vec<String> = fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".pdf")).collect();
        there.sort();
        (Card::read(dir).unwrap().files.iter().filter(|f| f.format == "PDF").map(|f| f.name.clone()).collect(), there)
    }

    /// Gives the book `id` a PDF called `name`, as a file named by another program is. Its folder.
    fn with_a_pdf_named(place: &Place, id: i64, name: &str) -> PathBuf {
        let folder = index::by_id(&place.data, id).unwrap().unwrap().folder;
        let dir = place.library.join(&folder);
        fs::write(dir.join(name), b"the earlier PDF").unwrap();
        let mut card = Card::read(&dir).unwrap();
        card.files.push(BookFile { name: name.into(), format: "PDF".into(), size: 15, sha256: None, converted: None });
        card.write(&dir).unwrap();
        index::refresh(&place.library, &place.data, id, &folder).unwrap();
        dir
    }

    #[test]
    fn a_format_replaced_takes_the_books_own_name_whatever_the_earlier_was_called() {
        // (the second is what versions up to 0.9.3 left: the next replacing puts it right)
        for (n, earlier) in ["scan0001.pdf", "Mort - Terry Pratchett (2).pdf", "Mort - Terry Pratchett.pdf"].into_iter().enumerate() {
            let (place, first, _) = two_morts(&format!("named{n}"));
            let dir = with_a_pdf_named(&place, first, earlier);
            let given = place.tmp.join("given.pdf");
            fs::write(&given, b"the new PDF").unwrap();
            let mut ways = Vec::new();
            assert!(attach_noted(&place.library, &place.data, first, &given, true, 1_795_500_000, &mut ways).unwrap().replaced);
            let own = vec!["Mort - Terry Pratchett.pdf".to_string()];
            assert_eq!(pdfs(&dir), (own.clone(), own.clone()), "{earlier}");
            assert_eq!(fs::read(dir.join(&own[0])).unwrap(), b"the new PDF");
            assert!(Card::read(&dir).unwrap().renaming.is_empty());
            undo::record(&place.data, &place.library, What { kind: Kind::Attach, count: 1, name: "Mort".into() }, ways, 1_795_500_000).unwrap();

            // Ctrl+Z: the earlier is back under its name; Ctrl+Shift+Z: the new one is there again
            assert!(turn(&place, true).left.is_empty());
            assert_eq!(pdfs(&dir), (vec![earlier.to_string()], vec![earlier.to_string()]));
            assert_eq!(fs::read(dir.join(earlier)).unwrap(), b"the earlier PDF");
            assert!(turn(&place, false).left.is_empty());
            assert_eq!(pdfs(&dir), (own.clone(), own.clone()), "{earlier}");
            assert_eq!(fs::read(dir.join(&own[0])).unwrap(), b"the new PDF");
        }
    }

    #[test]
    fn a_format_replaced_leaves_alone_a_file_its_card_does_not_name() {
        let (place, first, _) = two_morts("beside");
        let dir = with_a_pdf_named(&place, first, "scan0001.pdf");
        // a file put there by hand under the book's own name
        fs::write(dir.join("Mort - Terry Pratchett.pdf"), b"put there by hand").unwrap();
        let given = place.tmp.join("given.pdf");
        fs::write(&given, b"the new PDF").unwrap();
        attach_noted(&place.library, &place.data, first, &given, true, 1_795_500_000, &mut Vec::new()).unwrap();
        // the new one goes beside it, under the first name free, not the one after
        assert_eq!(pdfs(&dir), (vec!["Mort - Terry Pratchett (2).pdf".into()], vec!["Mort - Terry Pratchett (2).pdf".into(), "Mort - Terry Pratchett.pdf".into()]));
        assert_eq!(fs::read(dir.join("Mort - Terry Pratchett.pdf")).unwrap(), b"put there by hand");
    }

    /// The mark the merge itself brought is taken back with it by "Undo the last change"; one set
    /// after it is the user's (`apply.rs` has the same for a batch).
    #[test]
    fn a_mark_brought_by_a_merge_goes_with_it_and_one_set_since_stays() {
        for since in [false, true] {
            let (place, first, second) = two_morts(&format!("mark-{since}"));
            let system = |_: &Path| Err("no bin".to_string());
            let merged = merge_noted(&place.library, &place.data, first, second, &Picks::default(), 1_795_500_000, &system, &mut Vec::new()).unwrap();
            assert_eq!(merged.book.read.as_deref(), Some("read"));
            if since {
                edit::set_read(&place.library, &place.data, first, true, 1_795_600_000).unwrap();
            }
            let back = edit::undo(&place.library, &place.data, first).unwrap();
            assert_eq!(back.read.as_deref(), since.then_some("read"), "set since: {since}");
        }
    }

    /// Two copies read at two times are one book read twice; what is set aside goes with the reading.
    #[test]
    fn two_books_made_one_keep_the_days_of_both() {
        let (place, first, second) = two_morts("days");
        let (library, data) = (&place.library, &place.data);
        for (id, days) in [(first, ["2024-08-02", "2026-03-14"]), (second, ["2020-01-01", "2026-03-14"])] {
            marks::set_finished(library, data, id, &days.map(str::to_string), 1_795_430_000, &mut Vec::new()).unwrap();
        }
        // (the second is read: the reading further on is taken, and the book is not set aside)
        marks::set_aside(library, data, first, true, 1_795_430_000, &mut Vec::new()).unwrap();
        let compared = compare(library, data, first, second).unwrap();
        assert!(compared.fields.iter().all(|f| !["aside", "finished"].contains(&f.name.as_str())), "no choice offered");
        merge_noted(library, data, first, second, &Picks::default(), 1_795_500_000, &|_: &Path| Err("no bin".to_string()), &mut Vec::new()).unwrap();
        let details = edit::details(library, data, first).unwrap();
        assert_eq!((details.finished, details.book.read.as_deref()), (vec!["2020-01-01".into(), "2024-08-02".into(), "2026-03-14".to_string()], Some("read")));
        edit::undo(library, data, first).unwrap();
        let details = edit::details(library, data, first).unwrap();
        assert_eq!((details.finished.len(), details.book.read.as_deref()), (2, Some("aside")));
    }

    /// Left by #346: a file of the book open in a program that lets nobody rename it, while the title is
    /// edited, taken back or done again. The card is right all the while, and no key says "changed
    /// since"; let go of, the file and the folder have their names at the next key, or at the next
    /// start, as if nothing had held them.
    #[cfg(windows)]
    #[test]
    fn a_file_held_open_gets_its_name_once_let_go_of() {
        const TITLES: [&str; 3] = ["Mort", "Second", "Third"];
        const KEYS: [bool; 6] = [true, true, false, false, true, false];
        let mut wrong = Vec::new();
        // (held while the last title is given as well, or from one of the keys on)
        for (from, to) in [(0, 0), (0, 1), (0, 2), (0, 4), (1, 2), (1, 3), (1, 5), (2, 3), (3, 4), (3, 5)] {
            for by_a_start in [false, true] {
                let (place, id, _) = two_morts("held-names");
                with_a_pdf_named(&place, id, "scan0001.pdf");
                let folder = || index::by_id(&place.data, id).unwrap().unwrap().folder;
                let state = || {
                    let card = Card::read(&place.library.join(folder())).unwrap();
                    let files: Vec<_> = card.files.iter().map(|f| (f.name.clone(), fs::read(place.library.join(folder()).join(&f.name)).map_or(0, |bytes| bytes.len()))).collect();
                    (card.title, folder(), files)
                };
                let given = |title: &str| {
                    let mut ways = Vec::new();
                    titled(&place, id, title, "Corgi", &mut ways);
                    noted(&place, Kind::Edit, ways);
                    index::wait_for_thumbs(&place.data);
                };
                let hold = || held_open(&place.library.join(folder()).join(&Card::read(&place.library.join(folder())).unwrap().files.last().unwrap().name));
                // what each title gives when nothing is held
                let mut was = vec![state()];
                given(TITLES[1]);
                was.push(state());
                let mut held = (from == 0).then(&hold);
                given(TITLES[2]);
                if from > 0 {
                    was.push(state());
                } else {
                    let (_, of, files) = &was[1];
                    let named = |text: &String| text.replace("Second", "Third");
                    was.push(("Third".into(), named(of), files.iter().map(|(name, size)| (named(name), *size)).collect()));
                }
                let mut at = 2;
                for (n, back) in KEYS.into_iter().enumerate() {
                    if n + 1 == from {
                        held = Some(hold());
                    }
                    if n == to {
                        held = None;
                        if by_a_start {
                            crate::library::load(&place.data).unwrap();
                            index::wait_for_thumbs(&place.data);
                            if state() != was[at] {
                                wrong.push(format!("held {from} to {to}, at the start: {:?}\n  {:?}", state(), was[at]));
                            }
                        }
                    }
                    at = if back { at - 1 } else { at + 1 };
                    let left: Vec<_> = turn(&place, back).left.iter().map(|l| l.error.code).collect();
                    index::wait_for_thumbs(&place.data);
                    let now = state();
                    if !left.is_empty() || now.0 != was[at].0 || (held.is_none() && now != was[at]) {
                        wrong.push(format!("held {from} to {to}, a start: {by_a_start}, key {n}: {left:?} {now:?}\n  {:?}", was[at]));
                    }
                    if at == 0 && held.is_none() && n >= 5 {
                        break;
                    }
                }
            }
        }
        // let go of in a moment: its name at once
        let (place, id, _) = two_morts("held-a-moment");
        let folder = || place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
        let held = held_open(&folder().join(&Card::read(&folder()).unwrap().files[0].name));
        let reading = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            drop(held);
        });
        titled(&place, id, "Second", "Corgi", &mut Vec::new());
        reading.join().unwrap();
        let names: Vec<String> = Card::read(&folder()).unwrap().files.into_iter().map(|f| f.name).collect();
        if !names.iter().all(|name| name.starts_with("Second - ")) || !folder().ends_with("Second") {
            wrong.push(format!("a moment: {names:?} in {}", folder().display()));
        }
        assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Found by the reader of #357: a name kept for a file held open is given for the title it was made
    /// for alone, and a gesture on the cover, or a turn killed, does not take it for another.
    #[cfg(windows)]
    #[test]
    fn a_name_that_waits_is_given_for_its_title_alone() {
        let state = |place: &Place, id: i64| {
            let folder = index::by_id(&place.data, id).unwrap().unwrap().folder;
            let card = Card::read(&place.library.join(&folder)).unwrap();
            assert!(card.files.iter().all(|file| place.library.join(&folder).join(&file.name).is_file()), "{:?}", card.files);
            (card.title, folder.rsplit('/').next().unwrap().to_string(), card.files.into_iter().map(|file| file.name).collect::<Vec<_>>())
        };
        let named = |title: &str| (title.to_string(), title.to_string(), vec![format!("{title} - Terry Pratchett.epub")]);
        let start = |place: &Place| {
            crate::library::load(&place.data).unwrap();
            index::wait_for_thumbs(&place.data);
        };
        // "Second" is given while the file is held: its name and its folder's wait
        let waiting = |name: &str| {
            let (place, id, _) = two_morts(name);
            let folder = place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
            let held = held_open(&folder.join(&Card::read(&folder).unwrap().files[0].name));
            let mut ways = Vec::new();
            titled(&place, id, "Second", "Corgi", &mut ways);
            noted(&place, Kind::Edit, ways);
            index::wait_for_thumbs(&place.data);
            (place, id, held)
        };
        let mut wrong = Vec::new();

        // the card written since as it was before, by another computer or from a backup
        let (place, id, held) = waiting("wait-elsewhere");
        drop(held);
        let folder = place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
        fs::write(folder.join("book.json"), fs::read(&card::history(&folder)[0].card).unwrap()).unwrap();
        for n in 0..2 {
            start(&place);
            if state(&place, id) != named("Mort") {
                wrong.push(format!("another title since, start {n}: {:?}", state(&place, id)));
            }
        }

        // a cover given meanwhile, taken back once the names are right
        let (place, id, held) = waiting("wait-cover");
        let picture = place.tmp.join("new.png");
        fs::write(&picture, png(80, 120)).unwrap();
        let mut ways = Vec::new();
        edit::set_cover_noted(&place.library, &place.data, id, &picture, 1_795_500_000, &mut ways).unwrap();
        noted(&place, Kind::Cover, ways);
        index::wait_for_thumbs(&place.data);
        drop(held);
        start(&place);
        for (n, (back, title)) in [(true, "Second"), (true, "Mort"), (false, "Second"), (false, "Second")].into_iter().enumerate() {
            let left = turn(&place, back).left.len();
            index::wait_for_thumbs(&place.data);
            if left > 0 || state(&place, id) != named(title) {
                wrong.push(format!("a cover, key {n}: {left} left, {:?}", state(&place, id)));
            }
        }

        // Ctrl+Z (then Ctrl+Shift+Z) killed at each step, the file still held; let go of, a start, either key
        for back in [true, false] {
            for at in 1.. {
                let mut ended = false;
                for other_key in [false, true] {
                    let (place, id, held) = waiting(&format!("wait-killed-{back}-{other_key}"));
                    if !back {
                        assert!(turn(&place, true).left.is_empty());
                    }
                    if !killed_at(&place, back, at) {
                        ended = true;
                        break;
                    }
                    drop(held);
                    start(&place);
                    let first = back != other_key;
                    for (n, key) in [first, !first, first].into_iter().enumerate() {
                        let left = turn(&place, key).left.len();
                        index::wait_for_thumbs(&place.data);
                        if left > 0 || state(&place, id) != named(if key { "Mort" } else { "Second" }) {
                            wrong.push(format!("back: {back}, other key: {other_key}, killed at {at}, key {n}: {left} left, {:?}", state(&place, id)));
                        }
                    }
                }
                if ended {
                    assert!(at > 5, "{at} steps to be cut at");
                    break;
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    }

    /// A file another program lets be read, and neither moved nor deleted (a reader on Windows).
    #[cfg(windows)]
    fn held_open(path: &Path) -> fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new().read(true).share_mode(1).open(path).unwrap()
    }

    /// The review of 2026-12-28: "Replace" while the earlier file is open left the new file on the
    /// card and the earlier one off it, beside it; the window said it failed, Ctrl+Z had nothing,
    /// and trying again answered that the book has this file.
    #[cfg(windows)]
    #[test]
    fn a_format_whose_file_is_open_is_not_replaced_and_is_once_closed() {
        let (place, first, _) = two_morts("replace-open");
        let at = place.library.join(index::by_id(&place.data, first).unwrap().unwrap().folder);
        let before = Card::read(&at).unwrap();
        let had = before.files.iter().find(|f| f.format == "EPUB").unwrap().clone();
        let given = place.tmp.join("other.epub");
        write_epub(&given, &MORT_OPF.replace("<dc:title>Mort</dc:title>", "<dc:title>Mort, other</dc:title>"), None);
        let whole = folder_bytes(&at);

        let held = held_open(&at.join(&had.name));
        let mut ways = Vec::new();
        let error = attach_noted(&place.library, &place.data, first, &given, true, 1_795_500_000, &mut ways).unwrap_err();
        assert_eq!(error.code, "trashFailed");
        drop(held);
        assert_eq!(Card::read(&at).unwrap(), before);
        assert_eq!(folder_bytes(&at), whole);
        assert!(ways.is_empty());

        // closed, the same gesture works, and is taken back
        let done = attach_noted(&place.library, &place.data, first, &given, true, 1_795_500_100, &mut ways).unwrap();
        assert!(done.replaced);
        let named = |card: &Card| card.files.iter().map(|f| (f.name.clone(), f.sha256.clone())).collect::<Vec<_>>();
        let files = named(&Card::read(&at).unwrap());
        assert!(files.len() == 1 && files[0].0 == had.name && files[0].1 != had.sha256, "{files:?}");
        undo::record(&place.data, &place.library, What { kind: Kind::Attach, count: 1, name: String::new() }, ways, 1_795_500_100).unwrap();

        // Ctrl+Z while the file brought in is open: the card names it still, and it is there
        let held = held_open(&at.join(&had.name));
        let turned = turn(&place, true);
        drop(held);
        assert_eq!((turned.count, turned.left.len()), (0, 2));
        let card = Card::read(&at).unwrap();
        assert_eq!(named(&card), files);
        assert_eq!(hash_file(&at.join(&card.files[0].name)).unwrap().0, files[0].1.clone().unwrap());
    }

    /// The same when one of several files is open: those already in the bin come out of it.
    #[cfg(windows)]
    #[test]
    fn files_taken_back_all_or_none() {
        let (place, first, second) = two_morts("back-open");
        let mut ways = Vec::new();
        let other = place.library.join(index::by_id(&place.data, second).unwrap().unwrap().folder);
        fs::write(other.join("Mort.mobi"), b"another").unwrap();
        let mut card = Card::read(&other).unwrap();
        card.files.push(BookFile { name: "Mort.mobi".into(), format: "MOBI".into(), size: 7, sha256: None, converted: None });
        card.write(&other).unwrap();
        merge_noted(&place.library, &place.data, first, second, &Picks::default(), 1_795_500_000, &|_| Err("no bin".into()), &mut ways).unwrap();
        ways.retain(|way| matches!(way, Way::Files { .. }));
        undo::record(&place.data, &place.library, What { kind: Kind::Merge, count: 2, name: String::new() }, ways, 1_795_500_000).unwrap();
        let at = place.library.join(index::by_id(&place.data, first).unwrap().unwrap().folder);
        let card = Card::read(&at).unwrap();
        assert_eq!(card.files.iter().map(|f| f.format.as_str()).collect::<Vec<_>>(), ["EPUB", "AZW3", "MOBI"]);
        let whole = folder_bytes(&at);
        let held = held_open(&at.join(&card.files[2].name));
        let turned = turn(&place, true);
        drop(held);
        assert_eq!((turned.count, turned.left.len()), (0, 1));
        assert_eq!(Card::read(&at).unwrap(), card);
        assert_eq!(folder_bytes(&at), whole);
    }
}
