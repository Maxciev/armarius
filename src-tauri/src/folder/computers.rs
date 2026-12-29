//! The computers that open the library, and the place each reached in its books (READER.md,
//! decision 6; AFTER-1.0.md, "This computer").
//!
//! Each copy of Armarius has an identity, made once and kept in its data folder (`computer.json`),
//! and a name: the system's own for this computer, until the user gives another. In the library it
//! writes in a folder of its own, and no other computer ever writes there:
//!
//! ```text
//! <library>/.armarius/computers/<identity>/computer.json   { id, name, system, seen }
//! <library>/.armarius/computers/<identity>/places.json     { version, places: { <card's id>: Place } }
//! <library>/.armarius/computers/<identity>/journal/        what was read, and when (`journal.rs`)
//! ```
//!
//! so that no sync tool ever meets two versions of one of these files. Nothing is written there
//! until a book was read here, or this computer given a name. What this computer remembers for
//! itself stays in its data folder (`reading.json`): a library that cannot be written takes
//! nothing from the reader.

use super::{card, index, read_marker};
use crate::error::{AppError, AppResult};
use crate::reading::Place;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

pub const COMPUTERS_DIR: &str = ".armarius/computers";
const OWN_FILE: &str = "computer.json";
pub const PLACES_FILE: &str = "places.json";
/// The version of the layout of `places.json`.
const VERSION: u64 = 1;
const NAME_LENGTH: usize = 60;
const DAY: i64 = 86_400;

/// One reader or writer of this computer's own files at a time.
static OWN: Mutex<()> = Mutex::new(());

/// This computer, as the window shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Computer {
    pub id: String,
    pub name: String,
}

/// Sixteen hexadecimal characters.
fn is_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The JSON object in a file; None when there is no such file, or none that reads. A file that is
/// there and cannot be opened is an error.
fn object(path: &Path) -> AppResult<Option<Map<String, Value>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(AppError::io(format!("{}: {e}", path.display()))),
    }
}

fn text<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    object.get(key).and_then(Value::as_str).filter(|text| !text.is_empty())
}

fn clean(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(NAME_LENGTH).collect()
}

/// The identity of this copy of Armarius when it has one, none being made.
pub fn own_id(data: &Path) -> Option<String> {
    let own = object(&data.join(OWN_FILE)).ok()??;
    text(&own, "id").filter(|id| is_id(id)).map(str::to_string)
}

/// This copy's own file, its identity made if it has none (`OWN` held).
fn own(data: &Path) -> AppResult<Map<String, Value>> {
    let path = data.join(OWN_FILE);
    let mut own = object(&path)?.unwrap_or_default();
    if !text(&own, "id").is_some_and(is_id) {
        own.insert("id".into(), uuid::Uuid::new_v4().simple().to_string()[16..].into());
        fs::create_dir_all(data)?;
        card::write_json(&path, &own)?;
    }
    Ok(own)
}

fn shown(own: &Map<String, Value>) -> Computer {
    Computer { id: text(own, "id").unwrap_or_default().to_string(), name: text(own, "name").map_or_else(system_name, str::to_string) }
}

/// This computer: its identity, made the first time it is asked, and its name.
pub fn this(data: &Path) -> AppResult<Computer> {
    let _one = OWN.lock().unwrap_or_else(PoisonError::into_inner);
    own(data).map(|own| shown(&own))
}

/// Names this computer, here and in the library when there is one to write in; an empty name
/// gives it the system's again. (A library that cannot be written has the name with the next
/// place kept there.)
pub fn set_name(data: &Path, library: Option<&Path>, name: &str, now: i64) -> AppResult<Computer> {
    let _one = OWN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut own = own(data)?;
    match clean(name) {
        name if name.is_empty() => own.remove("name"),
        name => own.insert("name".into(), name.into()),
    };
    card::write_json(&data.join(OWN_FILE), &own)?;
    let computer = shown(&own);
    if let Some(library) = library.filter(|library| read_marker(library).is_some()) {
        let _ = say(library, &computer, now);
    }
    Ok(computer)
}

/// This computer's own folder in the library (not made here). A library that is not there (its disk
/// unplugged) is an error: its folder is never made again under its name.
pub fn own_folder(library: &Path, data: &Path) -> AppResult<PathBuf> {
    read_marker(library).ok_or_else(|| AppError::new("libraryUnreachable", library.display()))?;
    Ok(folder(library, &this(data)?.id))
}

fn folder(library: &Path, id: &str) -> PathBuf {
    library.join(COMPUTERS_DIR).join(id)
}

/// Says in the library who this computer is; written when something of it changed, and once a
/// day at most for the date it was last seen.
fn say(library: &Path, computer: &Computer, now: i64) -> AppResult<()> {
    let path = folder(library, &computer.id).join(OWN_FILE);
    let was = object(&path)?.unwrap_or_default();
    let mut file = was.clone();
    for (key, value) in [("id", computer.id.as_str()), ("name", &computer.name), ("system", std::env::consts::OS)] {
        file.insert(key.into(), value.into());
    }
    let seen = text(&was, "seen").and_then(card::secs_of);
    if file == was && seen.is_some_and(|seen| (seen..seen + DAY).contains(&now)) {
        return Ok(());
    }
    file.insert("seen".into(), card::iso(now).into());
    fs::create_dir_all(folder(library, &computer.id))?;
    card::write_json(&path, &file)
}

/// Writes in the library the places reached on this computer that its file there does not have
/// yet, for the books the library has. Whether anything was written.
///
/// Only in the library the index holds: a folder that is not there (a disk unplugged) is not made
/// again under its name, and a place in a book of another library stays on this computer.
pub fn write_places(library: &Path, data: &Path, places: &BTreeMap<String, Place>, now: i64) -> AppResult<bool> {
    let marker = read_marker(library).ok_or_else(|| AppError::new("libraryUnreachable", library.display()))?;
    if !index::holds(data, &marker.id) {
        return Ok(false);
    }
    let _one = OWN.lock().unwrap_or_else(PoisonError::into_inner);
    let computer = shown(&own(data)?);
    let path = folder(library, &computer.id).join(PLACES_FILE);
    // (one that does not read is made again: all it held of this computer is in `reading.json`)
    let mut file = object(&path)?.unwrap_or_default();
    if file.get("version").and_then(Value::as_u64).is_some_and(|version| version > VERSION) {
        return Err(AppError::new("newerLibrary", path.display()));
    }
    let mut kept = match file.remove("places") {
        Some(Value::Object(places)) => places,
        _ => Map::new(),
    };
    let mut wrote = false;
    for (book, place) in places {
        let Some(at) = card::secs_of(&place.at) else { continue };
        let there = kept.get(book).and_then(|kept| kept.get("at")?.as_str()).and_then(card::secs_of);
        // (one dated after now was written while this computer's clock was ahead: any other is better)
        if there.is_some_and(|there| there >= at && there <= now) || index::by_card_id(data, book)?.is_none() {
            continue;
        }
        kept.insert(book.clone(), serde_json::to_value(place).map_err(|e| AppError::new("internal", e))?);
        wrote = true;
    }
    if wrote {
        say(library, &computer, now)?;
        file.insert("version".into(), VERSION.into());
        file.insert("places".into(), Value::Object(kept));
        card::write_json(&path, &file)?;
    }
    Ok(wrote)
}

/// Another computer, by its name, and the places it left in the library's books.
#[derive(Clone, Debug, PartialEq)]
pub struct Other {
    pub name: String,
    pub places: BTreeMap<String, Place>,
}

/// The other computers of the library, but the one of identity `own`. A folder that cannot be read
/// is left out; one with no name yet (its file not brought by the sync tool) goes by its identity.
pub fn others(library: &Path, own: Option<&str>) -> Vec<Other> {
    let mut found: Vec<Other> = Vec::new();
    for entry in fs::read_dir(library.join(COMPUTERS_DIR)).into_iter().flatten().flatten() {
        let id = entry.file_name().to_string_lossy().into_owned();
        if !is_id(&id) || Some(id.as_str()) == own {
            continue;
        }
        let Ok(Some(mut file)) = object(&entry.path().join(PLACES_FILE)) else { continue };
        let Some(Value::Object(places)) = file.remove("places") else { continue };
        let places = places.into_iter().filter_map(|(book, place)| Some((book, Place::deserialize(place).ok()?))).collect();
        let name = object(&entry.path().join(OWN_FILE)).ok().flatten().and_then(|said| text(&said, "name").map(clean)).filter(|name| !name.is_empty());
        found.push(Other { name: name.unwrap_or(id), places });
    }
    found
}

// ---------------------------------------------------------------- The system's name for it

/// The name the system has for this computer; "Armarius" when it has none.
fn system_name() -> String {
    Some(clean(&asked_name())).filter(|name| !name.is_empty()).unwrap_or_else(|| "Armarius".into())
}

#[cfg(windows)]
fn asked_name() -> String {
    use windows_sys::Win32::System::SystemInformation::{ComputerNamePhysicalDnsHostname, GetComputerNameExW};
    let mut name = [0u16; 256];
    let mut length = name.len() as u32;
    // SAFETY: the buffer has the length said, which the call makes that of the name
    let said = unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, name.as_mut_ptr(), &mut length) };
    if said != 0 { String::from_utf16_lossy(&name[..(length as usize).min(name.len())]) } else { std::env::var("COMPUTERNAME").unwrap_or_default() }
}

#[cfg(unix)]
fn asked_name() -> String {
    // (a Mac's own name, "Maxime's Mac", is not its name on the network)
    #[cfg(target_os = "macos")]
    if let Ok(said) = std::process::Command::new("/usr/sbin/scutil").args(["--get", "ComputerName"]).output()
        && said.status.success()
        && !said.stdout.trim_ascii().is_empty()
    {
        return String::from_utf8_lossy(&said.stdout).into_owned();
    }
    let mut name = [0u8; 256];
    // SAFETY: the buffer has the length said, and its last byte stays zero
    let said = unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len() - 1) };
    let name = String::from_utf8_lossy(&name[..name.iter().position(|b| *b == 0).unwrap_or(0)]).into_owned();
    if said == 0 { name.strip_suffix(".local").map(str::to_string).unwrap_or(name) } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::card::Card;
    use crate::reading::{self, Pages};

    const NOW: i64 = 1_795_500_000;

    struct Two {
        tmp: PathBuf,
        library: PathBuf,
        here: PathBuf,
        there: PathBuf,
    }

    impl Drop for Two {
        fn drop(&mut self) {
            index::close(&self.here);
            index::close(&self.there);
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }

    /// A library of two books, open on two computers.
    fn two_computers(name: &str) -> Two {
        let tmp = std::env::temp_dir().join(format!("armarius-computers-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, here, there) = (tmp.join("library"), tmp.join("here"), tmp.join("there"));
        crate::folder::ensure_marker(&library, 0).unwrap();
        for title in ["Mort", "Sourcery"] {
            let dir = library.join("Terry Pratchett").join(title);
            fs::create_dir_all(&dir).unwrap();
            Card { format: card::CARD_FORMAT, id: title.to_lowercase(), title: title.into(), authors: vec!["Terry Pratchett".into()], ..Default::default() }.write(&dir).unwrap();
        }
        for data in [&here, &there] {
            index::scan(&library, data, |_, _| {}).unwrap();
        }
        Two { tmp, library, here, there }
    }

    fn read_to(data: &Path, book: &str, fraction: f64, at: i64) {
        reading::save_place(data, book, Place { format: "EPUB".into(), fraction, ..Default::default() }, at).unwrap();
    }

    fn tell(two: &Two, data: &Path, now: i64) -> AppResult<bool> {
        write_places(&two.library, data, &reading::load(data).places, now)
    }

    fn seen_from(two: &Two, data: &Path, now: i64) -> reading::Everywhere {
        reading::everywhere(reading::load(data), &others(&two.library, own_id(data).as_deref()), now)
    }

    #[test]
    fn a_computer_keeps_its_identity_and_is_named() {
        let two = two_computers("name");
        assert_eq!(own_id(&two.here), None);
        let first = this(&two.here).unwrap();
        assert!(is_id(&first.id) && !first.name.is_empty(), "{first:?}");
        assert_eq!(this(&two.here).unwrap(), first);
        assert_ne!(this(&two.there).unwrap().id, first.id);
        assert!(!two.library.join(COMPUTERS_DIR).exists(), "nothing in the library before a name is given or a book read");

        let named = set_name(&two.here, Some(&two.library), "  The   attic\n", NOW).unwrap();
        assert_eq!((named.name.as_str(), &named.id), ("The attic", &first.id));
        let said: Value = serde_json::from_slice(&fs::read(folder(&two.library, &first.id).join(OWN_FILE)).unwrap()).unwrap();
        assert_eq!(said, serde_json::json!({ "id": first.id, "name": "The attic", "system": std::env::consts::OS, "seen": card::iso(NOW) }));
        assert_eq!(set_name(&two.here, None, &"n".repeat(500), NOW).unwrap().name.len(), NAME_LENGTH);
        // an empty name is the system's again
        assert_eq!(set_name(&two.here, None, " ", NOW).unwrap(), first);
    }

    #[test]
    fn a_computer_keeps_its_folder() {
        let two = two_computers("folder");
        // no library there: nothing is made
        let away = two.tmp.join("away");
        assert_eq!(own_folder(&away, &two.here).unwrap_err().code, "libraryUnreachable");
        assert!(!away.exists());
        let mine = own_folder(&two.library, &two.here).unwrap();
        assert_eq!(own_folder(&two.library, &two.here).unwrap(), mine);
        assert_ne!(own_folder(&two.library, &two.there).unwrap(), mine);
        // what else the file says is kept, and an identity made elsewhere is taken
        fs::write(two.here.join(OWN_FILE), r#"{"id":"0123456789abcdef","name":"The study"}"#).unwrap();
        assert!(own_folder(&two.library, &two.here).unwrap().ends_with("0123456789abcdef"));
        fs::write(two.here.join(OWN_FILE), r#"{"id":"../..","name":"The study"}"#).unwrap();
        assert!(!own_folder(&two.library, &two.here).unwrap().to_string_lossy().contains(".."));
        assert!(fs::read_to_string(two.here.join(OWN_FILE)).unwrap().contains("The study"));
    }

    #[test]
    fn the_latest_place_of_all_computers_is_the_one_answered() {
        let two = two_computers("latest");
        let other = set_name(&two.there, None, "The attic", NOW).unwrap();
        read_to(&two.here, "mort", 0.2, NOW);
        read_to(&two.there, "mort", 0.6, NOW + 100);
        read_to(&two.here, "sourcery", 0.9, NOW + 200);
        read_to(&two.there, "sourcery", 0.1, NOW + 100);
        assert!(tell(&two, &two.here, NOW + 200).unwrap() && tell(&two, &two.there, NOW + 200).unwrap());
        assert!(!tell(&two, &two.there, NOW + 300).unwrap(), "nothing new: nothing written");

        let here = seen_from(&two, &two.here, NOW + 300);
        let mort = &here.places["mort"];
        assert_eq!((mort.place.fraction, mort.from.as_deref()), (0.6, Some("The attic")));
        assert_eq!(mort.here.as_ref().map(|place| place.fraction), Some(0.2));
        let sourcery = &here.places["sourcery"];
        assert_eq!((sourcery.place.fraction, &sourcery.from, &sourcery.here), (0.9, &None, &None));
        assert_eq!(seen_from(&two, &two.there, NOW + 300).places["mort"].from, None);
        // as the window gets it
        let said = serde_json::to_value(mort).unwrap();
        assert_eq!((&said["fraction"], &said["from"], &said["here"]["fraction"]), (&serde_json::json!(0.6), &serde_json::json!("The attic"), &serde_json::json!(0.2)));

        // read on here: this computer's is the latest again
        read_to(&two.here, "mort", 0.7, NOW + 400);
        assert_eq!(seen_from(&two, &two.here, NOW + 400).places["mort"].from, None);

        // a computer whose clock is a year ahead is not the latest for good
        read_to(&two.there, "mort", 0.3, NOW + 365 * DAY);
        tell(&two, &two.there, NOW + 365 * DAY).unwrap();
        assert_eq!(seen_from(&two, &two.here, NOW + 500).places["mort"].place.fraction, 0.7);
        // and once its clock is right, it gives its places again, and is given the others'
        assert_eq!(seen_from(&two, &two.there, NOW + 500).places["mort"].place.fraction, 0.2, "what this one last gave, not its own of next year");
        tell(&two, &two.here, NOW + 500).unwrap();
        assert_eq!(seen_from(&two, &two.there, NOW + 500).places["mort"].place.fraction, 0.7);
        read_to(&two.there, "mort", 0.8, NOW + 600);
        assert!(tell(&two, &two.there, NOW + 600).unwrap());
        assert_eq!(seen_from(&two, &two.here, NOW + 600).places["mort"].place.fraction, 0.8);

        // folders that do not read are skipped, one with no name yet goes by its identity
        fs::write(folder(&two.library, &other.id).join(OWN_FILE), "{ cut").unwrap();
        for (id, bytes) in [("aaaaaaaaaaaaaaaa", "{ cut"), ("not-an-identity!", "{}")] {
            fs::create_dir_all(folder(&two.library, id)).unwrap();
            fs::write(folder(&two.library, id).join(PLACES_FILE), bytes).unwrap();
        }
        let found = others(&two.library, own_id(&two.here).as_deref());
        assert_eq!(found.iter().map(|other| &other.name).collect::<Vec<_>>(), [&other.id]);
    }

    #[test]
    fn only_a_place_changed_in_a_book_of_the_library_is_written_there() {
        let two = two_computers("written");
        let library = || crate::folder::bin::tests::folder_bytes(&two.library);
        let before = library();
        // the tabs, the look, a book's own display
        reading::save_tabs(&two.here, vec!["mort".into()], Some("mort".into())).unwrap();
        reading::save_look(&two.here, serde_json::json!({ "size": 120 })).unwrap();
        reading::save_book(&two.here, "mort", &reading::BookLook { pages: Some(Pages::One), ..Default::default() }).unwrap();
        assert!(!tell(&two, &two.here, NOW).unwrap());
        // a place in a book this library does not have
        read_to(&two.here, "elsewhere", 0.5, NOW);
        read_to(&two.here, "id:12", 0.5, NOW);
        assert!(!tell(&two, &two.here, NOW).unwrap());
        assert!(library() == before, "nothing written in the library");

        read_to(&two.here, "mort", 0.5, NOW);
        assert!(tell(&two, &two.here, NOW).unwrap());
        let own = own_id(&two.here).unwrap();
        let file = folder(&two.library, &own).join(PLACES_FILE);
        let said: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(said, serde_json::json!({ "version": 1, "places": { "mort": { "format": "EPUB", "fraction": 0.5, "at": card::iso(NOW) } } }));
        // a later version's file is left as it is
        fs::write(&file, r#"{ "version": 2 }"#).unwrap();
        assert_eq!(tell(&two, &two.here, NOW).unwrap_err().code, "newerLibrary");
        assert_eq!(fs::read_to_string(&file).unwrap(), r#"{ "version": 2 }"#);
    }

    #[test]
    fn a_library_that_cannot_be_written_leaves_the_place_on_this_computer() {
        let two = two_computers("refused");
        // (a file where the computers' folder would be: no system lets a folder be made there)
        fs::create_dir_all(two.library.join(".armarius")).unwrap();
        fs::write(two.library.join(COMPUTERS_DIR), "in the way").unwrap();
        read_to(&two.here, "mort", 0.5, NOW);
        assert!(tell(&two, &two.here, NOW).is_err());
        assert_eq!(seen_from(&two, &two.here, NOW).places["mort"].place.fraction, 0.5);
        // once it can be written, the place goes there
        fs::remove_file(two.library.join(COMPUTERS_DIR)).unwrap();
        assert!(tell(&two, &two.here, NOW + 60).unwrap());
        assert_eq!(others(&two.library, None)[0].places["mort"].fraction, 0.5);

        // a disk unplugged: its folder is not made again
        let away = two.tmp.join("unplugged");
        assert_eq!(write_places(&away, &two.here, &reading::load(&two.here).places, NOW).unwrap_err().code, "libraryUnreachable");
        assert!(!away.exists());
        // another library than the one the index holds
        crate::folder::ensure_marker(&away, 0).unwrap();
        assert!(!write_places(&away, &two.here, &reading::load(&two.here).places, NOW).unwrap());
        assert!(!away.join(COMPUTERS_DIR).exists());
    }
}
