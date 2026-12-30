//! The library's own bin, for a disk that has none.
//!
//! A book removed, the books a merge leaves and a shelf removed go to the system's recycle bin.
//! Where the disk has none (a network share, a USB stick) or the bin refuses them, they go to a
//! bin inside the library instead:
//!
//! ```text
//! <library>/.armarius/bin/<entry>/
//!   bin.json          what it is, where it was, when and why it came here
//!   <Title>/          the book's folder, whole, with its card (or the shelf's file)
//! ```
//!
//! The bin is on the same disk as the book, so going there is one rename and nothing is copied.
//! The folder's reading and the watcher pass over it (its name starts with a dot), so a book in
//! it is not a book of the library. Nothing leaves it for good but by `empty`, which the window
//! calls only for what it showed and once the user said yes.
//!
//! On a network share, Windows does not refuse: asked to recycle a file there, it deletes it for
//! good and says it was done (tried on `\\localhost\C$` with the `trash` crate 5.4.0). So the
//! system's bin is asked only on a disk known to have one (`system`).
//!
//! On Linux the desktop's bin is on the same disk as the book, or is not used: the user's own for
//! the books on the disk of their folder, the disk's (`.Trash-1000`) elsewhere. On a disk whose
//! first folder the user may not write to, the `trash` crate would copy the book, whole, into the
//! user's own bin, and could not put it back from there. A folder of another computer has none
//! either: the desktops do not show what is in it.

use super::card::{BookFile, Card, one_file, own_file};
use super::create::hash_file;
use super::{card, index, lock};
use crate::durable;
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

const BIN_DIR: &str = ".armarius/bin";
const NOTE_FILE: &str = "bin.json";
const SHELVES_DIR: &str = ".armarius/shelves";

/// Where something removed went.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Gone {
    /// The system's recycle bin.
    SystemBin,
    /// The library's own bin, `.armarius/bin/` (the disk has no recycle bin, or it refused).
    LibraryBin,
}

/// What a thing in the library's bin is.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Book,
    Shelf,
    /// A file the folder's reading found and the user took away: a sync tool's conflict copy, a
    /// file a cut left half written (see `found`).
    File,
}

/// The note kept beside a thing in the library's bin.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
struct Note {
    kind: Kind,
    /// Where it was, in the library, with `/`: `Author/Title`, `.armarius/shelves/<id>.json`, or
    /// a file's path.
    from: String,
    /// The book's title, or the shelf's name.
    name: String,
    /// When it came here.
    binned: String,
    /// Why the system's bin did not take it, as the system said.
    why: String,
    /// Anything else found in the file (a newer version's): kept as it is.
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

/// One thing in the library's bin, as the window shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Binned {
    /// Its name in the bin: what `put_back` and `empty` are given.
    pub entry: String,
    pub kind: Kind,
    /// The book's title, or the shelf's name.
    pub name: String,
    /// Where it was in the library.
    pub from: String,
    /// When it came to the bin (`YYYY-MM-DDTHH:MM:SSZ`).
    pub binned: String,
    /// Why the system's bin did not take it.
    pub why: String,
    /// Bytes it holds.
    pub size: u64,
}

/// What was put back from the library's bin.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Back {
    pub kind: Kind,
    /// Where it is now in the library (a book's folder takes another name when its own is taken).
    pub place: String,
    /// The books the index has now (the book put back), for the window.
    pub changed: index::Changed,
}

/// The library's bin.
pub fn dir(library: &Path) -> PathBuf {
    library.join(BIN_DIR)
}

/// The system's recycle bin, asked only where the disk has one: elsewhere Windows would delete
/// for good and say it recycled. An error when it does not take `path`; `path` is then untouched.
pub fn system(path: &Path) -> Result<(), String> {
    if !has_system_bin(path) {
        return Err("this disk has no recycle bin".into());
    }
    #[cfg(desktop)]
    trash::delete(path).map_err(|e| e.to_string())?;
    if path.exists() {
        return Err("the recycle bin did not take it".into());
    }
    Ok(())
}

/// Whether the disk holding `path` has a recycle bin: on Windows, a fixed disk of this computer
/// (a drive made with `subst` is the folder it shows, so its disk's). A network share, a drive
/// mapped to one and a removable disk have none.
#[cfg(windows)]
pub fn has_system_bin(path: &Path) -> bool {
    use std::path::Prefix;
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    const FIXED: u32 = 3;
    let Ok(real) = fs::canonicalize(path) else {
        return false;
    };
    let letter = match real.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::VerbatimDisk(letter) | Prefix::Disk(letter) => letter,
            // \\host\share (a mapped drive is one once canonical), a volume named by its GUID
            _ => return false,
        },
        _ => return false,
    };
    let root: Vec<u16> = format!("{}:\\", letter as char).encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: a plain Win32 call on a NUL-terminated UTF-16 string that outlives it.
    unsafe { GetDriveTypeW(root.as_ptr()) == FIXED }
}

/// The same on Linux: the user's own bin when `path` is on its disk, else the disk's own, made as
/// the desktops make it when it is not there yet (an error to make it says there is none).
#[cfg(target_os = "linux")]
pub fn has_system_bin(path: &Path) -> bool {
    use crate::mounts;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let Ok(real) = fs::canonicalize(path) else {
        return false;
    };
    let mounts = mounts::all();
    // (a system that does not say what is mounted: the crate answers itself)
    let Some(disk) = mounts::holding(&mounts, &real) else {
        return true;
    };
    if disk.is_network() {
        return false;
    }
    let on = |path: &Path| fs::metadata(path).map(|m| m.dev()).ok();
    // the user's own bin, or the nearest folder above it that is there
    let data = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map(PathBuf::from);
    let data = data.or_else(|| Some(PathBuf::from(std::env::var_os("HOME").filter(|h| !h.is_empty())?).join(".local").join("share")));
    if let Some(bin) = data.map(|data| data.join("Trash"))
        && let Some(near) = bin.ancestors().find_map(|near| fs::canonicalize(near).ok())
        && mounts::holding(&mounts, &near).is_some_and(|m| m.at == disk.at)
        && on(&near) == on(&real)
    {
        return true;
    }
    // the disk's: one rename away only when the book is not on a disk within it
    if on(&disk.at) != on(&real) {
        return false;
    }
    let Some(user) = fs::metadata("/proc/self").ok().map(|m| m.uid()) else {
        return false;
    };
    if disk.at.join(".Trash").join(user.to_string()).is_dir() {
        return true;
    }
    let own = disk.at.join(format!(".Trash-{user}"));
    let made = |dir: &Path| fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).is_ok();
    made(&own) && made(&own.join("files")) && made(&own.join("info"))
}

/// Elsewhere the `trash` crate answers itself: an error when the disk has no bin it can use. A
/// phone has no bin a program may put a book in: the library's own is the only one there.
#[cfg(not(any(windows, target_os = "linux")))]
pub fn has_system_bin(_path: &Path) -> bool {
    cfg!(desktop)
}

/// Whether the disk holding `path` is seen to have no recycle bin, touching nothing.
#[cfg(not(target_os = "linux"))]
pub fn none_seen(path: &Path) -> bool {
    !has_system_bin(path)
}

/// The same on Linux, where `has_system_bin` may make the disk's bin to answer: a network folder
/// alone is told. Another disk that has none is said once the file could not be taken away.
#[cfg(target_os = "linux")]
pub fn none_seen(path: &Path) -> bool {
    use crate::mounts;
    let Ok(real) = fs::canonicalize(path) else {
        return true;
    };
    mounts::holding(&mounts::all(), &real).is_some_and(|disk| disk.is_network())
}

/// Takes `path` (a book's folder, a shelf's file) out of the library: to the system's bin
/// (`system`, the real one or a test's), else to the library's own. An error only when neither
/// took it; it is then where it was.
pub(crate) fn away(library: &Path, path: &Path, kind: Kind, name: &str, system: &dyn Fn(&Path) -> Result<(), String>) -> Result<Gone, String> {
    away_from(library, path, None, kind, name, system)
}

/// `away`, the note saying it was at `from` (a path in the library, with `/`) rather than where
/// it is now: a folder set aside under another name before it goes.
pub(crate) fn away_from(library: &Path, path: &Path, from: Option<&str>, kind: Kind, name: &str, system: &dyn Fn(&Path) -> Result<(), String>) -> Result<Gone, String> {
    away_noted(library, path, from, kind, name, system).map(|(gone, _)| gone)
}

/// `away_from`, with the name of the entry it made in the library's bin (None: the system's bin
/// took it), for the journal of gestures to put it back (`undo.rs`).
pub(crate) fn away_noted(library: &Path, path: &Path, from: Option<&str>, kind: Kind, name: &str, system: &dyn Fn(&Path) -> Result<(), String>) -> Result<(Gone, Option<String>), String> {
    let why = match system(path) {
        Ok(()) if !path.exists() => return Ok((Gone::SystemBin, None)),
        Ok(()) => "the recycle bin did not take it".to_string(),
        Err(why) => why,
    };
    into_library_bin(library, path, from, kind, name, &why, now()).map(|entry| (Gone::LibraryBin, Some(entry))).map_err(|e| format!("{why}; nor the library's bin: {e}"))
}

/// Takes a file of the book in `dir` to the library's own bin, from which a gesture taken back
/// brings it (`undo::Way::Files`): the entry's name; empty when the file is not there, or is not
/// the book's (`card::own_file`), and nothing moved. `card` no longer names it: what is under its
/// name, if the card gives that name to another file, is that other one.
pub(crate) fn file_away(library: &Path, dir: &Path, card: &Card, file: &BookFile, title: &str) -> AppResult<String> {
    let another = || card.files.iter().any(|f| one_file(dir, &f.name, &file.name));
    let Some(path) = own_file(dir, &file.name).filter(|_| !another()) else { return Ok(String::new()) };
    let keep_here = |_: &Path| Err("kept in the library, to be put back".to_string());
    let (_, entry) = away_noted(library, &path, None, Kind::File, title, &keep_here).map_err(|e| AppError::new("trashFailed", e))?;
    Ok(entry.unwrap_or_default())
}

/// Puts a copy of a file of the book in `dir` in the library's own bin, the file staying where it is
/// until another one takes its name: at no moment is the book without it. `sha256` is what it holds;
/// nothing is done when the bin has it already. The copy is made whole in `beside`, a folder of the
/// same disk, then goes to the bin like anything else.
pub(crate) fn copy_away(library: &Path, dir: &Path, file: &BookFile, title: &str, beside: &Path) -> std::io::Result<()> {
    let Some(path) = own_file(dir, &file.name) else { return Ok(()) };
    if holding(library, dir, file).is_some() {
        return Ok(());
    }
    let from = path.strip_prefix(library).map_err(std::io::Error::other)?;
    let from = from.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
    fs::create_dir_all(beside)?;
    let copy = beside.join(&file.name);
    let mut to = fs::File::create(&copy)?;
    std::io::copy(&mut fs::File::open(&path)?, &mut to)?;
    crate::durable::sync(&to)?;
    drop(to);
    into_library_bin(library, &copy, Some(&from), Kind::File, title, "kept in the library, to be put back", now()).map_err(std::io::Error::other)?;
    Ok(())
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Moves `path` into a new entry of the library's bin, with its note: the note is written first,
/// then the thing is renamed into the entry, a file open in it being given a moment to be let go of
/// (`durable::rename_folder`). The entry's name.
fn into_library_bin(library: &Path, path: &Path, from: Option<&str>, kind: Kind, name: &str, why: &str, now: i64) -> Result<String, String> {
    let from = match from {
        Some(from) => from.to_string(),
        None => {
            let here = path.strip_prefix(library).map_err(|_| format!("{} is not in the library", path.display()))?;
            here.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
        }
    };
    let item = path.file_name().ok_or_else(|| format!("{} has no name", path.display()))?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let entry = format!("{}-{}", card::stamp(now), &id[..8]);
    let at = dir(library).join(&entry);
    fs::create_dir_all(&at).map_err(|e| e.to_string())?;
    let note = Note { kind, from, name: name.to_string(), binned: card::iso(now), why: why.to_string(), extra: Default::default() };
    let moved = card::write_json(&at.join(NOTE_FILE), &note).map_err(|e| e.detail).and_then(|()| durable::rename_folder(path, &at.join(item), true).map_err(|e| e.to_string()));
    if let Err(e) = moved {
        // nothing half done: the entry goes, the thing stays where it was
        let _ = fs::remove_file(at.join(NOTE_FILE));
        let _ = fs::remove_dir(&at);
        return Err(e);
    }
    Ok(entry)
}

/// An entry's folder, from the name the window gives back: never a path outside the bin.
fn entry_dir(library: &Path, entry: &str) -> AppResult<PathBuf> {
    if entry.is_empty() || entry.len() > 64 || !entry.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::new("binMissing", entry));
    }
    let at = dir(library).join(entry);
    if !at.is_dir() {
        return Err(AppError::new("binMissing", entry));
    }
    Ok(at)
}

fn read_note(at: &Path) -> Option<Note> {
    serde_json::from_slice(&fs::read(at.join(NOTE_FILE)).ok()?).ok()
}

/// The thing an entry holds: whatever is in it beside its note (and the note's own file half
/// written, `bin.json.<n>.part`; a file a cut left, which may be the thing, ends the same way).
fn item(at: &Path) -> Option<PathBuf> {
    let note_part = format!("{NOTE_FILE}.");
    fs::read_dir(at).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.file_name().is_some_and(|n| {
            let n = n.to_string_lossy();
            n != NOTE_FILE && !(n.starts_with(&note_part) && n.ends_with(crate::durable::PART))
        })
    })
}

fn size(path: &Path) -> u64 {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::read_dir(path).into_iter().flatten().flatten().map(|e| size(&e.path())).sum(),
        Ok(meta) => meta.len(),
        Err(_) => 0,
    }
}

/// What the library's bin holds, the newest first. An entry left with its note and nothing else
/// (a cut between the two) is not listed.
pub fn list(library: &Path) -> AppResult<Vec<Binned>> {
    let mut out = Vec::new();
    for found in fs::read_dir(dir(library)).into_iter().flatten().flatten() {
        let at = found.path();
        let (Some(note), Some(item)) = (read_note(&at), item(&at)) else {
            continue;
        };
        out.push(Binned { entry: found.file_name().to_string_lossy().into_owned(), kind: note.kind, name: note.name, from: note.from, binned: note.binned, why: note.why, size: size(&item) });
    }
    out.sort_by(|a, b| b.binned.cmp(&a.binned).then_with(|| b.entry.cmp(&a.entry)));
    Ok(out)
}

/// Where the note says the thing was, checked: a book's folder two levels under the library, a
/// shelf's file in the shelves' folder; never a path that leaves the library.
fn checked_from(note: &Note) -> AppResult<Vec<String>> {
    let parts: Vec<String> = Path::new(&note.from)
        .components()
        .map(|c| match c {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Option<_>>()
        .unwrap_or_default();
    let fits = match note.kind {
        Kind::Book => parts.len() == 2 && !parts[0].starts_with('.'),
        Kind::Shelf => parts.len() == 3 && note.from.starts_with(&format!("{SHELVES_DIR}/")),
        // anywhere in the library but the bin itself
        Kind::File => !parts.is_empty() && !note.from.starts_with(&format!("{BIN_DIR}/")),
    };
    if !fits {
        return Err(AppError::new("binMissing", &note.from));
    }
    Ok(parts)
}

/// Refuses to put back a book (its card's id) the library has again: brought by a taking since it
/// was removed. Two folders of one card would hide one of the two, maybe the user's own. To be asked
/// with the book's lock held.
pub(crate) fn not_there_again(library: &Path, data: &Path, book: &str) -> AppResult<()> {
    index::still_there(library, data, book)?.map_or(Ok(()), |folder| Err(AppError::new("binPlaceTaken", folder)))
}

/// Puts a thing of the library's bin back where it was, and the index with it. A book whose
/// folder another book took meanwhile comes back as "Title (2)" beside it; a book the library has
/// again, and a shelf whose file is taken, stay in the bin. A book, or a file of one, waits for who
/// writes in that book: a name seen free there is free for one writer at a time.
pub fn put_back(library: &Path, data: &Path, entry: &str) -> AppResult<Back> {
    let at = entry_dir(library, entry)?;
    let note = read_note(&at).ok_or_else(|| AppError::new("binMissing", entry))?;
    let item = item(&at).ok_or_else(|| AppError::new("binMissing", entry))?;
    let parts = checked_from(&note)?;
    let of_a_book = note.kind == Kind::File && parts.len() >= 3 && !parts[0].starts_with('.');
    let book = match note.kind {
        Kind::Book => Some(item.clone()),
        _ => of_a_book.then(|| library.join(&parts[0]).join(&parts[1])),
    };
    let book = book.and_then(|dir| Card::read(&dir).ok()).map(|card| card.id);
    // (until the index has it: a taking that brings the same book asks there)
    let _held = book.as_ref().map(|book| lock::hold([lock::book(book)]));
    if let (Kind::Book, Some(book)) = (note.kind, &book) {
        not_there_again(library, data, book)?;
    }
    let place = match note.kind {
        Kind::Book => {
            let author = library.join(&parts[0]);
            let free = (1..).map(|n| if n == 1 { parts[1].clone() } else { format!("{} ({n})", parts[1]) }).find(|name| !author.join(name).exists()).expect("a free name");
            format!("{}/{free}", parts[0])
        }
        Kind::Shelf | Kind::File => {
            if library.join(&note.from).exists() {
                return Err(AppError::new("binPlaceTaken", &note.from));
            }
            note.from.clone()
        }
    };
    let target = library.join(&place);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(&item, &target)?;
    super::cut_point();
    let _ = fs::remove_file(at.join(NOTE_FILE));
    let _ = fs::remove_dir(&at);
    let changed = match note.kind {
        Kind::Book => index::read_places(library, data, std::slice::from_ref(&place), &[])?,
        // a file of a book's folder: that book read again
        Kind::File if of_a_book => index::read_places(library, data, &[format!("{}/{}", parts[0], parts[1])], &[])?,
        Kind::Shelf | Kind::File => index::Changed::default(),
    };
    Ok(Back { kind: note.kind, place, changed })
}

/// Takes the thing an entry of the library's bin holds out to `to` (a file of a book brought back
/// by Ctrl+Z, `undo.rs`), whatever its note says it was: the book may have been renamed since.
/// An error, and nothing moved, when `to` is taken.
pub(crate) fn take_out(library: &Path, entry: &str, to: &Path) -> Result<(), String> {
    take_out_all(library, &[(entry, to.to_path_buf())])
}

/// `take_out` for several entries, each to its own place: all of them, or none. What is out goes
/// back into its entry when the next one cannot come (one missing, its place taken, held by another
/// program).
pub(crate) fn take_out_all(library: &Path, out: &[(&str, PathBuf)]) -> Result<(), String> {
    let free = |to: &Path| if to.exists() { Err(format!("{} is taken", to.display())) } else { Ok(()) };
    let mut found = Vec::new();
    for (entry, to) in out {
        let at = entry_dir(library, entry).map_err(|e| e.detail)?;
        let item = item(&at).ok_or_else(|| format!("{entry} holds nothing"))?;
        free(to)?;
        found.push((at, item, to));
    }
    for (done, (_, item, to)) in found.iter().enumerate() {
        if let Err(why) = free(to).and_then(|()| fs::rename(item, to).map_err(|e| e.to_string())) {
            for (_, item, to) in &found[..done] {
                let _ = fs::rename(to, item);
            }
            return Err(why);
        }
        super::cut_point();
    }
    for (at, ..) in &found {
        let _ = fs::remove_file(at.join(NOTE_FILE));
        let _ = fs::remove_dir(at);
    }
    Ok(())
}

/// Whether an entry of the library's bin is there, with the thing it holds.
pub(crate) fn holds(library: &Path, entry: &str) -> bool {
    entry_dir(library, entry).is_ok_and(|at| item(&at).is_some())
}

/// The entry of the library's bin that holds this file of the book in `dir`, the newest: for a file
/// a gesture took there without the journal saying so (the program killed before its end). Known by
/// its content; when the card does not give it, by the place it was at and its size. With the name
/// the file had when it went there.
pub(crate) fn holding(library: &Path, dir: &Path, file: &BookFile) -> Option<(String, String)> {
    let place = dir.join(&file.name).strip_prefix(library).ok()?.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
    let held = |binned: &Binned| item(&self::dir(library).join(&binned.entry));
    let same = |binned: &Binned| match &file.sha256 {
        Some(sha256) => held(binned).and_then(|item| hash_file(&item).ok()).is_some_and(|(hash, _)| hash == *sha256),
        None => binned.from == place,
    };
    list(library)
        .ok()?
        .into_iter()
        .find(|binned| binned.kind == Kind::File && binned.size == file.size && same(binned))
        .and_then(|binned| Some((held(&binned)?.file_name()?.to_string_lossy().into_owned(), binned)))
        .map(|(name, binned)| (binned.entry, name))
}

/// The entry of the library's bin that holds the file that was at `from` (in the library, with `/`)
/// and is the one asked (`is_it`), the newest.
pub(crate) fn holding_file(library: &Path, from: &str, is_it: impl Fn(&Path) -> bool) -> Option<String> {
    let it = |binned: &Binned| binned.kind == Kind::File && binned.from == from && item(&dir(library).join(&binned.entry)).is_some_and(|item| is_it(&item));
    list(library).ok()?.into_iter().find(it).map(|binned| binned.entry)
}

/// The entry of the library's bin that holds the book whose card's id is `book`, the newest, and
/// where it was: for a book a gesture sent there without the journal saying so.
pub(crate) fn holding_book(library: &Path, book: &str) -> Option<(String, String)> {
    let its_card = |binned: &Binned| Card::read(&item(&dir(library).join(&binned.entry))?).ok();
    let found = list(library).ok()?.into_iter().find(|binned| binned.kind == Kind::Book && its_card(binned).is_some_and(|card| card.id == book))?;
    Some((found.entry, found.from))
}

/// Deletes for good the entries named, which the window showed and the user agreed to lose.
/// An entry no longer there is passed over. How many were deleted.
pub fn empty(library: &Path, entries: &[String]) -> AppResult<usize> {
    let mut gone = 0;
    for entry in entries {
        let at = match entry_dir(library, entry) {
            Ok(at) => at,
            Err(e) if e.code == "binMissing" => continue,
            Err(e) => return Err(e),
        };
        fs::remove_dir_all(&at)?;
        gone += 1;
    }
    // (the bin itself goes once empty: nothing is left to say it was used)
    let _ = fs::remove_dir(dir(library));
    Ok(gone)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Every file under a folder, by its path there, with its bytes.
    pub(crate) fn folder_bytes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        fn walk(dir: &Path, under: &str, out: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(dir).unwrap().flatten() {
                let name = format!("{under}{}", entry.file_name().to_string_lossy());
                if entry.file_type().unwrap().is_dir() {
                    walk(&entry.path(), &format!("{name}/"), out);
                } else {
                    out.insert(name, fs::read(entry.path()).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(dir, "", &mut out);
        out
    }

    /// The desktop's bin on several disks, mounted by the workflow (`ci.yml`, "Rust, on a real
    /// Linux"): the user's own disk, another they may write to at its top, another where a folder
    /// alone is theirs, a folder of another computer. A book taken to a bin is put back from it.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs the disks the workflow mounts, named in ARMARIUS_DISKS"]
    fn the_desktops_bin_on_several_disks() {
        let disks = std::env::var("ARMARIUS_DISKS").expect("ARMARIUS_DISKS: own=<folder>:open=…:closed=…:network=…");
        let disks: Vec<(&str, &Path)> = disks.split(':').map(|d| d.split_once('=').unwrap()).map(|(kind, at)| (kind, Path::new(at))).collect();
        assert_eq!(disks.iter().map(|d| d.0).collect::<Vec<_>>(), ["own", "open", "closed", "network"]);
        for (kind, at) in disks {
            let dir = at.join("Ada Quill").join("Lanterns");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("Lanterns.epub"), b"a book").unwrap();
            let has = has_system_bin(&dir);
            assert_eq!(has, matches!(kind, "own" | "open"), "{kind}");
            if has {
                system(&dir).unwrap();
                assert!(!dir.exists(), "{kind}: taken");
                assert_eq!(
                    at.join(format!(".Trash-{}", fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap())).exists(),
                    kind == "open",
                    "{kind}: the bin of its own disk"
                );
                super::super::undo::from_system_bin(&dir).unwrap();
                assert_eq!(fs::read(dir.join("Lanterns.epub")).unwrap(), b"a book", "{kind}: put back");
            } else {
                assert!(system(&dir).is_err() && dir.is_dir(), "{kind}: left to the library's own bin");
            }
            fs::remove_dir_all(at.join("Ada Quill")).unwrap();
        }
    }

    #[test]
    fn keeps_what_the_system_bin_refuses_and_gives_it_back() {
        let tmp = std::env::temp_dir().join(format!("armarius-bin-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let library = tmp.join("library");
        let book = library.join("Author").join("Title");
        fs::create_dir_all(book.join("history")).unwrap();
        fs::write(book.join("book.json"), b"{}").unwrap();
        fs::write(book.join("history/old.json"), b"{}").unwrap();
        let refuses = |_: &Path| Err("no recycle bin on this disk".to_string());

        // the system's bin refuses: the folder is in the library's, whole, with a note
        assert_eq!(away(&library, &book, Kind::Book, "Title", &refuses), Ok(Gone::LibraryBin));
        assert!(!book.exists());
        let listed = list(&library).unwrap();
        assert_eq!(listed.len(), 1);
        let binned = &listed[0];
        assert_eq!((binned.kind, binned.name.as_str(), binned.from.as_str(), binned.why.as_str(), binned.size), (Kind::Book, "Title", "Author/Title", "no recycle bin on this disk", 4));
        assert!(dir(&library).join(&binned.entry).join("Title/history/old.json").is_file());

        // a system's bin that says yes and leaves the thing there is not believed
        let other = library.join("Author").join("Other");
        fs::create_dir_all(&other).unwrap();
        assert_eq!(away(&library, &other, Kind::Book, "Other", &|_| Ok(())), Ok(Gone::LibraryBin));
        // one that takes it: nothing in the library's bin
        let third = library.join("Author").join("Third");
        fs::create_dir_all(&third).unwrap();
        assert_eq!(away(&library, &third, Kind::Book, "Third", &|p| fs::remove_dir_all(p).map_err(|e| e.to_string())), Ok(Gone::SystemBin));
        assert_eq!(list(&library).unwrap().len(), 2);

        // nothing outside the bin is reached by a name the window gives back
        for bad in ["", "..", "../library", "a/b", "nothing-here"] {
            assert_eq!(empty(&library, &[bad.to_string()]).unwrap(), 0, "{bad}");
        }
        assert_eq!(entry_dir(&library, "../x").unwrap_err().code, "binMissing");
        // a note that would put the thing outside the library is refused
        for from in ["../outside/Title", "/Title", "Author", ".armarius/Title", "Author/Title/deeper"] {
            assert!(checked_from(&Note { from: from.into(), ..Default::default() }).is_err(), "{from}");
        }
        assert!(checked_from(&Note { kind: Kind::Shelf, from: "Author/Title/x.json".into(), ..Default::default() }).is_err());

        // a cut between the note and the rename: the entry is not listed
        fs::create_dir_all(dir(&library).join("19700101T000000Z-cut")).unwrap();
        card::write_json(&dir(&library).join("19700101T000000Z-cut").join(NOTE_FILE), &Note::default()).unwrap();
        assert_eq!(list(&library).unwrap().len(), 2);

        // emptied: only what was named goes
        let entries: Vec<String> = list(&library).unwrap().into_iter().map(|b| b.entry).collect();
        assert_eq!(empty(&library, &entries[..1]).unwrap(), 1);
        assert_eq!(list(&library).unwrap().len(), 1);
        assert_eq!(empty(&library, &[entries[1].clone(), "19700101T000000Z-cut".into()]).unwrap(), 2);
        assert!(!dir(&library).exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[cfg(windows)]
    #[test]
    fn asks_the_system_bin_only_on_a_disk_that_has_one() {
        let here = std::env::temp_dir();
        assert!(has_system_bin(&here));
        // the same folder reached as a share of this computer: Windows would delete for good there
        let real = fs::canonicalize(&here).unwrap();
        let text = real.to_string_lossy().into_owned();
        if let Some(rest) = text.strip_prefix(r"\\?\").filter(|rest| rest.as_bytes().get(1) == Some(&b':')) {
            let share = PathBuf::from(format!(r"\\localhost\{}${}", &rest[..1], &rest[2..]));
            if share.exists() {
                assert!(!has_system_bin(&share));
                let file = here.join(format!("armarius-share-{}.txt", std::process::id()));
                fs::write(&file, b"x").unwrap();
                let on_share = share.join(file.file_name().unwrap());
                assert!(system(&on_share).is_err());
                assert!(file.is_file(), "left where it was");
                let _ = fs::remove_file(&file);
            }
        }
    }
}
