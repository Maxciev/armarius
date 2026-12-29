//! A Kobo that syncs with Armarius (docs/NETWORK.md, decision 12): the line of its settings file that
//! says where it syncs, written and put back, and which readers do, kept in the data folder.
//!
//! A Kobo asks its maker's shop at the address of `api_endpoint`, in `[OneStoreServices]` of
//! `.kobo/Kobo/Kobo eReader.conf`. It keeps in the same section other addresses the server gives it
//! (its covers', its highlights'): turning the sync off puts back every one that is Armarius's, not
//! that line alone. The file is copied aside before it is written, and nothing else in it changes:
//! it holds the reader's own settings, some of them not text.
//!
//! What is kept is this computer's alone, never in the library's folder, which other computers may
//! share: the token of a reader opens the books of its shelf to whoever has it.

use super::Device;
use super::store::Store;
use crate::error::{AppError, AppResult};
use crate::folder::card;
use crate::{durable, faults};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

const SECTION: &str = "[OneStoreServices]";
const ENDPOINT: &str = "api_endpoint";
/// The address a Kobo has from its maker.
const SHOP: &str = "https://storeapi.kobo.com";
/// How a token of Armarius's begins: an address of a sync it forgot is known by it. (Other servers
/// have addresses of the same form, whose tokens are 32 hexadecimal characters.)
const OURS: &str = "armarius-";
/// A settings file is some ten kilobytes: one larger than this is not one.
const MOST: u64 = 1 << 20;
/// Copies of the settings file kept for a reader, besides the first one ever made.
const BACKUPS_KEPT: usize = 5;
const FILE: &str = "kobo-sync.json";

/// A reader that syncs.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Synced {
    /// What stands for a password in the addresses this reader calls: 32 hexadecimal characters.
    pub token: String,
    /// The library it was turned on for (its marker's id): another one is never given to it.
    pub library: String,
    /// The shelf whose books it receives; None: the whole library.
    pub shelf: Option<String>,
    /// The reader's name, for the window and the cards.
    pub name: String,
    /// When it last asked what is new (ISO).
    pub asked: Option<String>,
    /// The lines of the section before Armarius wrote there.
    before: Vec<(String, String)>,
    /// The addresses of this computer written there, or given to the reader since.
    ours: Vec<String>,
}

/// How a Kobo's sync is, as the window is told of it.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sync {
    pub on: bool,
    pub shelf: Option<String>,
    pub asked: Option<String>,
}

// ---------------------------------------------------------------- which readers sync

type All = BTreeMap<String, Synced>;

/// Held from the file read to the file written: the window and the server both change it.
fn alone() -> MutexGuard<'static, ()> {
    static HELD: Mutex<()> = Mutex::new(());
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Every reader that syncs. A damaged file is none of them, and said in the journal; one that cannot
/// be read just now is an error, or it would be written over.
fn read_all(data: &Path) -> AppResult<All> {
    match fs::read(data.join(FILE)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            faults::note("kobo-sync", &format!("{FILE} is damaged: {error}"));
            All::new()
        })),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(All::new()),
        Err(error) => Err(error.into()),
    }
}

fn write_all(data: &Path, all: &All) -> AppResult<()> {
    Ok(durable::write(&data.join(FILE), &serde_json::to_vec_pretty(all).map_err(std::io::Error::from)?)?)
}

/// The readers that sync, by their key.
pub fn all(data: &Path) -> AppResult<All> {
    let _alone = alone();
    read_all(data)
}

/// Whether any reader syncs.
pub fn any(data: &Path) -> bool {
    all(data).is_ok_and(|all| !all.is_empty())
}

/// The reader this token is the token of. (Compared by their prints: how long it takes says nothing
/// of the token.)
pub fn by_token(data: &Path, token: &str) -> AppResult<Option<(String, Synced)>> {
    let print = |token: &str| -> [u8; 32] { Sha256::digest(token.as_bytes()).into() };
    let said = print(token);
    Ok(all(data)?.into_iter().find(|(_, synced)| !synced.token.is_empty() && print(&synced.token) == said))
}

/// How this reader's sync is, in this library.
pub fn state_of(all: &All, key: &str, library: &str) -> Sync {
    match all.get(key).filter(|synced| synced.library == library) {
        Some(synced) => Sync { on: true, shelf: synced.shelf.clone(), asked: synced.asked.clone() },
        None => Sync::default(),
    }
}

/// Changes what is kept of a reader that syncs; false when it does not.
fn change(data: &Path, key: &str, change: impl FnOnce(&mut Synced)) -> AppResult<bool> {
    let _alone = alone();
    let mut all = read_all(data)?;
    let Some(synced) = all.get_mut(key) else { return Ok(false) };
    let before = synced.clone();
    change(synced);
    if *synced != before {
        write_all(data, &all)?;
    }
    Ok(true)
}

/// Another shelf for this reader (None: the whole library), which it learns of the next time it asks.
pub fn set_shelf(data: &Path, key: &str, shelf: Option<&str>) -> AppResult<bool> {
    change(data, key, |synced| synced.shelf = shelf.map(String::from))
}

/// The reader asked what is new, at this address of this computer.
pub fn note_asked(data: &Path, key: &str, address: &str, now: i64) -> AppResult<()> {
    change(data, key, |synced| {
        synced.asked = Some(card::iso(now));
        if !synced.ours.iter().any(|known| known == address) {
            synced.ours.push(address.into());
        }
    })
    .map(|_| ())
}

/// Forgets a reader's sync without its settings file: the reader was forgotten, and its token opens
/// nothing any more.
pub fn forget(data: &Path, key: &str) -> AppResult<()> {
    let _alone = alone();
    let mut all = read_all(data)?;
    if all.remove(key).is_some() {
        write_all(data, &all)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- the settings file

fn settings_file(root: &Path) -> PathBuf {
    root.join(".kobo").join("Kobo").join("Kobo eReader.conf")
}

/// The settings file of this reader and what it holds: `readerNotKobo` for a reader that has none.
fn read_settings(device: &Device) -> AppResult<(PathBuf, Vec<u8>)> {
    let not_one = || AppError::new("readerNotKobo", &device.name);
    let store = Store::of(device)?;
    let path = settings_file(store.disk().filter(|_| device.profile == "kobo").ok_or_else(not_one)?);
    let about = fs::symlink_metadata(&path).map_err(|_| not_one())?;
    if !about.is_file() || about.len() > MOST {
        return Err(not_one());
    }
    let bytes = fs::read(&path)?;
    Ok((path, bytes))
}

/// The lines of the file, each with its end, and whether it is in the section.
fn lines(bytes: &[u8]) -> Vec<(bool, &[u8])> {
    let mut within = false;
    bytes
        .split_inclusive(|byte| *byte == b'\n')
        .map(|line| {
            let text = line.trim_ascii();
            if text.first() == Some(&b'[') {
                within = text.eq_ignore_ascii_case(SECTION.as_bytes());
                return (false, line);
            }
            (within, line)
        })
        .collect()
}

/// A line's name and value; None when it is neither.
fn said(line: &[u8]) -> Option<(&str, &str)> {
    let (name, value) = std::str::from_utf8(line).ok()?.split_once('=')?;
    let name = name.trim();
    (!name.is_empty() && !name.starts_with(';')).then_some((name, value.trim()))
}

fn is_endpoint(line: &[u8]) -> bool {
    said(line).is_some_and(|(name, _)| name.eq_ignore_ascii_case(ENDPOINT))
}

/// How the file ends its lines.
fn end_of(bytes: &[u8]) -> &'static str {
    if bytes.windows(2).any(|two| two == b"\r\n") { "\r\n" } else { "\n" }
}

/// `name=value` in place of this line, its end kept.
fn put(out: &mut Vec<u8>, line: &[u8], name: &str, value: &str) {
    out.extend_from_slice(format!("{name}={value}").as_bytes());
    let end = line.iter().rposition(|byte| !matches!(byte, b'\r' | b'\n')).map_or(0, |last| last + 1);
    out.extend_from_slice(&line[end..]);
}

/// The file with this address as the one the Kobo syncs at.
fn with_ours(bytes: &[u8], address: &str) -> Vec<u8> {
    let end = end_of(bytes);
    let mut out = Vec::with_capacity(bytes.len() + address.len() + 40);
    let lines = lines(bytes);
    let has_one = lines.iter().any(|(within, line)| *within && is_endpoint(line));
    let mut written = false;
    for (within, line) in lines {
        if within && is_endpoint(line) {
            // (of two such lines the Kobo reads one: only ours is left)
            if !written {
                put(&mut out, line, ENDPOINT, address);
                written = true;
            }
            continue;
        }
        out.extend_from_slice(line);
        if !has_one && !written && line.trim_ascii().eq_ignore_ascii_case(SECTION.as_bytes()) {
            if !line.ends_with(b"\n") {
                out.extend_from_slice(end.as_bytes());
            }
            out.extend_from_slice(format!("{ENDPOINT}={address}{end}").as_bytes());
            written = true;
        }
    }
    if !written {
        if !out.is_empty() && !out.ends_with(b"\n") {
            out.extend_from_slice(end.as_bytes());
        }
        out.extend_from_slice(format!("{SECTION}{end}{ENDPOINT}={address}{end}").as_bytes());
    }
    out
}

/// The file with every address of ours in the section as it was before, or without it when it was
/// not there. A line someone else wrote since is theirs, and stays.
fn without_ours(bytes: &[u8], ours: impl Fn(&str) -> bool, before: &[(String, String)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (within, line) in lines(bytes) {
        match said(line).filter(|(_, value)| within && ours(value)) {
            None => out.extend_from_slice(line),
            Some((name, _)) => {
                if let Some((_, was)) = before.iter().rev().find(|(known, _)| known.eq_ignore_ascii_case(name)) {
                    put(&mut out, line, name, was);
                }
            }
        }
    }
    out
}

/// What an address begins with: "http://192.168.1.20:8380".
fn origin(value: &str) -> &str {
    let value = value.trim_matches('"');
    let after = value.find("://").map_or(0, |at| at + 3);
    value[after..].find('/').map_or(value, |at| &value[..after + at])
}

impl Synced {
    /// Whether this value of the settings file is an address of Armarius's: the reader's token is in
    /// it, or it is of a place of this computer the reader was given.
    fn is_ours(&self, value: &str) -> bool {
        value.contains(&format!("/kobo/{}", self.token)) || self.ours.iter().any(|known| known == origin(value))
    }
}

fn safe(key: &str) -> String {
    key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// Copies the settings file into the data folder before it is written. The first copy ever made of a
/// reader's is kept whatever comes after: it is the one from before Armarius.
fn copy_aside(data: &Path, key: &str, bytes: &[u8], now: i64) -> AppResult<()> {
    const NAME: &str = "Kobo eReader-";
    let dir = data.join("reader-backups").join(safe(key));
    fs::create_dir_all(&dir)?;
    let stamp = card::stamp(now);
    let target = (0..).map(|n| dir.join(if n == 0 { format!("{NAME}{stamp}.conf") } else { format!("{NAME}{stamp}-{n}.conf") })).find(|path| !path.exists()).expect("a free name");
    durable::write(&target, bytes)?;
    if fs::read(&target)? != bytes {
        return Err(AppError::new("computerWrite", target.display()));
    }
    let is_one = |path: &PathBuf| path.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with(NAME) && name.ends_with(".conf"));
    let mut kept: Vec<PathBuf> = fs::read_dir(&dir)?.flatten().map(|entry| entry.path()).filter(is_one).collect();
    kept.sort();
    for old in kept.iter().skip(1).rev().skip(BACKUPS_KEPT) {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

/// Writes the settings file, unless it changed since it was read, and reads it again.
fn write_settings(path: &Path, was: &[u8], made: &[u8]) -> AppResult<()> {
    let failed = |what: &dyn std::fmt::Display| AppError::new("readerWrite", format!("Kobo eReader.conf: {what}"));
    let still = || fs::read(path).is_ok_and(|now| now == was);
    if !durable::write_unless_changed(path, made, still).map_err(|error| failed(&error))? {
        return Err(failed(&"it changed meanwhile"));
    }
    if fs::read(path).map_err(|error| failed(&error))? != made {
        return Err(failed(&"it is not as it was written; the copy made just before is in Armarius's data folder, under reader-backups"));
    }
    Ok(())
}

/// Makes this Kobo sync with Armarius, at this address of this computer (`http://…:8380`): its token
/// is made the first time, and kept when the address alone changed.
pub fn turn_on(data: &Path, device: &Device, address: &str, library: &str, shelf: Option<&str>, now: i64) -> AppResult<()> {
    let (path, bytes) = read_settings(device)?;
    let _alone = alone();
    let mut all = read_all(data)?;
    let known = all.get(&device.key).cloned();
    let mut synced = known.clone().unwrap_or_else(|| Synced { token: format!("{OURS}{}", uuid::Uuid::new_v4().simple()), ..Default::default() });
    // what is there and is not ours is what will be put back (the Kobo, or its owner, may have
    // written there since the last time)
    let there: Vec<_> = lines(&bytes).into_iter().filter(|(within, _)| *within).filter_map(|(_, line)| said(line)).collect();
    // (an address that is no reader's any more, of this computer today or when it had another: Armarius
    // forgot that sync, and what was there before it is the shop, which every Kobo has from its maker)
    let forgotten = there.iter().find(|(_, value)| value.contains(&format!("/kobo/{OURS}"))).map(|(_, value)| origin(value));
    for (name, value) in there {
        if synced.is_ours(value) {
            continue;
        }
        let left = (known.is_none() && origin(value) == address) || forgotten == Some(origin(value));
        let value = match (left, name.eq_ignore_ascii_case(ENDPOINT)) {
            (true, true) => SHOP,
            (true, false) => continue,
            _ => value,
        };
        match synced.before.iter_mut().find(|(known, _)| known.eq_ignore_ascii_case(name)) {
            Some(known) => known.1 = value.into(),
            None => synced.before.push((name.into(), value.into())),
        }
    }
    // (another library's books are not this one's: the reader's list begins again, and those go)
    synced.library = library.into();
    synced.shelf = shelf.map(String::from);
    synced.name.clone_from(&device.name);
    // (the forgotten one too: the Kobo may have written it on other lines, which go with ours)
    for ours in forgotten.into_iter().chain([address]) {
        if !synced.ours.iter().any(|known| known == ours) {
            synced.ours.push(ours.into());
        }
    }
    let made = with_ours(&bytes, &format!("{address}/kobo/{}", synced.token));
    if made != bytes {
        copy_aside(data, &device.key, &bytes, now)?;
    }
    // what was there is on this computer's disk before anything is on the reader's
    all.insert(device.key.clone(), synced.clone());
    write_all(data, &all)?;
    if made == bytes {
        return Ok(());
    }
    let written = write_settings(&path, &bytes, &made);
    let is_there = || fs::read(&path).is_ok_and(|now| String::from_utf8_lossy(&now).contains(&synced.token));
    if written.is_err() && !is_there() {
        match known {
            Some(known) => all.insert(device.key.clone(), known),
            None => all.remove(&device.key),
        };
        write_all(data, &all)?;
    }
    written
}

/// Puts the Kobo's settings back as they were, then forgets its sync.
pub fn turn_off(data: &Path, device: &Device, now: i64) -> AppResult<()> {
    let _alone = alone();
    let mut all = read_all(data)?;
    let Some(synced) = all.get(&device.key) else { return Ok(()) };
    match read_settings(device) {
        Ok((path, bytes)) => {
            let made = without_ours(&bytes, |value| synced.is_ours(value), &synced.before);
            if made != bytes {
                copy_aside(data, &device.key, &bytes, now)?;
                write_settings(&path, &bytes, &made)?;
            }
        }
        // (a Kobo put back to its first state has none: there is nothing of ours on it)
        Err(error) if error.code == "readerNotKobo" && device.profile == "kobo" => {}
        Err(error) => return Err(error),
    }
    all.remove(&device.key);
    write_all(data, &all)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The section as a Kobo has it, among others, with a value that is not text and Windows' ends of
    /// line nowhere: the file is the reader's own.
    pub const SETTINGS: &[u8] = b"[ApplicationPreferences]\nCurrentLocale=fr\nLastUpdateCheckTime=@Variant(\\0\\0\\0\\x10\xff\xfe)\napi_endpoint=not this one\n\n[OneStoreServices]\nFF_kepub_book=true\napi_endpoint=https://storeapi.kobo.com\nimage_host=//cdn.kobo.com/book-images/\nimage_url_template=\"https://cdn.kobo.com/book-images/{ImageId}/{Width}/{Height}/false/image.jpg\"\n\n[Reading]\nreadingFontSize=22\n";

    pub fn kobo(name: &str) -> (PathBuf, Device) {
        let root = std::env::temp_dir().join(format!("armarius-kobo-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let reader = root.join("KOBOeReader");
        fs::create_dir_all(reader.join(".kobo").join("Kobo")).unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(settings_file(&reader), SETTINGS).unwrap();
        (root, device(&reader))
    }

    pub fn device(reader: &Path) -> Device {
        Device {
            root: reader.to_string_lossy().into_owned(),
            transport: "disk",
            fixed: false,
            key: "folder-KOBOeReader".into(),
            name: "Kobo Clara BW".into(),
            profile: "kobo".into(),
            recognised: "auto",
            formats: vec!["KEPUB", "EPUB"],
            books_folder: String::new(),
            firmware: None,
            free_bytes: None,
            total_bytes: None,
        }
    }

    pub fn settings_of(device: &Device) -> Vec<u8> {
        fs::read(settings_file(Path::new(&device.root))).unwrap()
    }

    const HERE: &str = "http://192.168.1.20:8380";

    fn backups(data: &Path) -> Vec<Vec<u8>> {
        let mut names: Vec<PathBuf> = fs::read_dir(data.join("reader-backups").join("folder-KOBOeReader")).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        names.sort();
        names.iter().map(|path| fs::read(path).unwrap()).collect()
    }

    /// The bytes of the file with one line's worth of text in place of another.
    fn replaced(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
        let at = bytes.windows(from.len()).rposition(|some| some == from.as_bytes()).unwrap();
        [&bytes[..at], to.as_bytes(), &bytes[at + from.len()..]].concat()
    }

    #[test]
    fn the_line_is_written_and_put_back_and_nothing_else_moves() {
        let (root, device) = kobo("line");
        let data = root.join("data");
        turn_on(&data, &device, HERE, "lib", Some("s1"), 1_000).unwrap();
        let synced = all(&data).unwrap()["folder-KOBOeReader"].clone();
        let made = synced.token.strip_prefix(OURS).unwrap();
        assert!(made.len() == 32 && made.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!((synced.shelf.as_deref(), synced.library.as_str(), synced.name.as_str()), (Some("s1"), "lib", "Kobo Clara BW"));
        let ours = format!("{HERE}/kobo/{}", synced.token);
        assert_eq!(settings_of(&device), replaced(SETTINGS, "https://storeapi.kobo.com", &ours));
        assert_eq!(backups(&data), [SETTINGS]);
        // turned on again as it is: nothing is written, the token stays
        turn_on(&data, &device, HERE, "lib", None, 2_000).unwrap();
        assert_eq!((backups(&data).len(), &all(&data).unwrap()["folder-KOBOeReader"].token), (1, &synced.token));

        // the computer has another address: the same token there, and the first line is still known
        let there = "http://192.168.1.33:8380";
        turn_on(&data, &device, there, "lib", None, 3_000).unwrap();
        assert_eq!(settings_of(&device), replaced(SETTINGS, "https://storeapi.kobo.com", &format!("{there}/kobo/{}", synced.token)));

        // what the Kobo keeps of our addresses goes too, a line that was not there with it
        let kept =
            replaced(&settings_of(&device), "image_host=//cdn.kobo.com/book-images/\n", &format!("image_host={there}\nreading_services_host={there}\nlibrary_sync=\"{ours}/v1/library/sync\"\n"));
        let kept = replaced(&kept, "https://cdn.kobo.com/book-images/", &format!("{ours}/v1/books/"));
        fs::write(settings_file(Path::new(&device.root)), &kept).unwrap();
        turn_off(&data, &device, 4_000).unwrap();
        assert_eq!(settings_of(&device), SETTINGS);
        assert!(all(&data).unwrap().is_empty() && !any(&data));
        // turned off again: nothing to do
        turn_off(&data, &device, 5_000).unwrap();
        assert_eq!(settings_of(&device), SETTINGS);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_without_the_line_or_the_section_gets_it_and_loses_it() {
        let ours = |value: &str| value.starts_with(HERE);
        for (was, on, off) in [
            ("[OneStoreServices]\r\nx=1\r\n", "[OneStoreServices]\r\napi_endpoint=http://192.168.1.20:8380/k\r\nx=1\r\n", "[OneStoreServices]\r\nx=1\r\n"),
            ("[A]\nx=1", "[A]\nx=1\n[OneStoreServices]\napi_endpoint=http://192.168.1.20:8380/k\n", "[A]\nx=1\n[OneStoreServices]\n"),
            ("[OneStoreServices]", "[OneStoreServices]\napi_endpoint=http://192.168.1.20:8380/k\n", "[OneStoreServices]\n"),
            ("", "[OneStoreServices]\napi_endpoint=http://192.168.1.20:8380/k\n", "[OneStoreServices]\n"),
        ] {
            let made = with_ours(was.as_bytes(), "http://192.168.1.20:8380/k");
            assert_eq!(String::from_utf8_lossy(&made), on);
            assert_eq!(String::from_utf8_lossy(&without_ours(&made, ours, &[])), off);
        }
        // twice the line: one is left
        assert_eq!(with_ours(b"[OneStoreServices]\napi_endpoint=a\napi_endpoint=b\n", "c"), b"[OneStoreServices]\napi_endpoint=c\n");
    }

    /// An update of the Kobo, or another server, wrote the line since: it is theirs.
    #[test]
    fn a_line_someone_else_wrote_is_left() {
        let (root, device) = kobo("theirs");
        let data = root.join("data");
        turn_on(&data, &device, HERE, "lib", None, 1_000).unwrap();
        let theirs = replaced(SETTINGS, "https://storeapi.kobo.com", "http://192.168.1.50:8083/kobo/theirs");
        fs::write(settings_file(Path::new(&device.root)), &theirs).unwrap();
        turn_off(&data, &device, 2_000).unwrap();
        assert_eq!(settings_of(&device), theirs);

        // and it is what is put back after a sync turned on over it
        turn_on(&data, &device, HERE, "lib", None, 3_000).unwrap();
        turn_off(&data, &device, 4_000).unwrap();
        assert_eq!(settings_of(&device), theirs);

        // a sync Armarius forgot: the shop is put back, not an address that leads nowhere
        turn_on(&data, &device, HERE, "lib", None, 5_000).unwrap();
        forget(&data, &device.key).unwrap();
        turn_on(&data, &device, HERE, "lib", None, 6_000).unwrap();
        turn_off(&data, &device, 7_000).unwrap();
        assert_eq!(settings_of(&device), SETTINGS);

        // so it is when this computer has another address since, or the list of the readers was damaged
        for n in 0..2 {
            turn_on(&data, &device, HERE, "lib", None, 8_000).unwrap();
            if n == 0 {
                forget(&data, &device.key).unwrap()
            } else {
                fs::write(data.join(FILE), "{").unwrap()
            }
            // (what the Kobo wrote itself, from what Armarius answered)
            let path = settings_file(Path::new(&device.root));
            fs::write(&path, replaced(&fs::read(&path).unwrap(), "image_host=//cdn.kobo.com/book-images/", &format!("image_host={HERE}"))).unwrap();
            turn_on(&data, &device, "http://192.168.1.77:8380", "lib", None, 9_000).unwrap();
            turn_off(&data, &device, 10_000).unwrap();
            assert_eq!(settings_of(&device), replaced(SETTINGS, "image_host=//cdn.kobo.com/book-images/\n", ""));
            fs::write(&path, SETTINGS).unwrap();
        }
        // another server's, whose address has the same form, is still what is put back
        let theirs = replaced(SETTINGS, "https://storeapi.kobo.com", "http://192.168.1.50:8083/kobo/0123456789abcdef0123456789abcdef");
        fs::write(settings_file(Path::new(&device.root)), &theirs).unwrap();
        turn_on(&data, &device, HERE, "lib", None, 11_000).unwrap();
        turn_off(&data, &device, 12_000).unwrap();
        assert_eq!(settings_of(&device), theirs);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_reader_that_is_no_kobo_is_refused_and_nothing_is_kept() {
        let (root, device) = kobo("refused");
        let data = root.join("data");
        let code = |device: &Device| turn_on(&data, device, HERE, "lib", None, 0).unwrap_err().code;
        assert_eq!(code(&Device { profile: "kindle".into(), ..device.clone() }), "readerNotKobo");
        let path = settings_file(Path::new(&device.root));
        fs::remove_file(&path).unwrap();
        assert_eq!(code(&device), "readerNotKobo");
        fs::write(&path, vec![b'x'; MOST as usize + 1]).unwrap();
        assert_eq!(code(&device), "readerNotKobo");
        assert!(!any(&data) && backups(&data).is_empty());

        // one whose settings cannot be written (the file's name is taken by a folder of the copy)
        fs::write(&path, SETTINGS).unwrap();
        let changed = write_settings(&path, b"what was read before", b"new").unwrap_err();
        assert_eq!((changed.code, settings_of(&device).as_slice()), ("readerWrite", SETTINGS));

        // a Kobo back to its first state: turned off without it
        turn_on(&data, &device, HERE, "lib", None, 0).unwrap();
        fs::remove_file(&path).unwrap();
        turn_off(&data, &device, 0).unwrap();
        assert!(!any(&data));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_first_copy_is_never_let_go_of() {
        let (root, device) = kobo("copies");
        let data = root.join("data");
        for n in 0..6 {
            turn_on(&data, &device, HERE, "lib", None, n * 100).unwrap();
            turn_off(&data, &device, n * 100 + 50).unwrap();
        }
        let copies = backups(&data);
        assert_eq!((copies.len(), copies[0].as_slice()), (BACKUPS_KEPT + 1, SETTINGS));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_token_is_one_reader_s() {
        let (root, device) = kobo("token");
        let data = root.join("data");
        turn_on(&data, &device, HERE, "lib", Some("s"), 0).unwrap();
        let token = all(&data).unwrap()["folder-KOBOeReader"].token.clone();
        assert_eq!(by_token(&data, &token).unwrap().unwrap().0, "folder-KOBOeReader");
        for wrong in ["", "x", &token[1..], &token.to_uppercase().replace(|c: char| c.is_ascii_digit(), "0")] {
            assert!(by_token(&data, wrong).unwrap().is_none(), "{wrong}");
        }
        note_asked(&data, "folder-KOBOeReader", HERE, 60).unwrap();
        let known = all(&data).unwrap();
        assert_eq!(state_of(&known, "folder-KOBOeReader", "lib"), Sync { on: true, shelf: Some("s".into()), asked: Some("1970-01-01T00:01:00Z".into()) });
        // (in another library, it does not sync)
        assert_eq!(state_of(&known, "folder-KOBOeReader", "other"), Sync::default());
        assert!(!set_shelf(&data, "none", None).unwrap() && set_shelf(&data, "folder-KOBOeReader", None).unwrap());
        assert_eq!(all(&data).unwrap()["folder-KOBOeReader"].shelf, None);

        // a damaged list is nobody's; one that cannot be read is not written over
        fs::write(data.join(FILE), "{").unwrap();
        assert!(!any(&data));
        fs::remove_file(data.join(FILE)).unwrap();
        fs::create_dir(data.join(FILE)).unwrap();
        assert!(turn_on(&data, &device, HERE, "lib", None, 0).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
