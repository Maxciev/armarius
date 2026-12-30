//! A library taken from another Armarius, over the house's network: what a phone does, which opens no
//! folder of its own (docs/EVERYWHERE.md, decision 13; docs/NETWORK.md, "Another Armarius"). It asks
//! the computer that shares its library (`served/sync.rs`) which books there are, all of them or those
//! of the shelves chosen, and brings each into the application's own folder. Asked again, it brings
//! what came and what changed.
//!
//! ```text
//! <data>/library/              the library made here: folders and cards like any other's
//! <data>/taking.json           the computer, the shelves chosen (`Kept`), never the password
//! <data>/taken/<print>.json    each book as it was last given (`Record`): what tells, the next time,
//!                              the computer's changes from this device's
//! <data>/taking/<print>/       a book on its way: what came of a file is kept when the network goes
//! ```
//!
//! - It writes in no library but the one it makes: with another one open, it refuses.
//! - A new book comes whole: its folder is made apart, and takes its place once its files, its cover
//!   and its card are in it. A book changed gets its files, then its cover, then its card.
//! - What was changed here stays: a card changed on both sides takes each field from the side that
//!   changed it, and this device's where both did; a file, or a cover, changed here is not replaced.
//!   What is on the disk says it, by its print: only the bytes the computer gave last are replaced or
//!   taken away.
//! - A file is known by its bytes before its name (`pairing`): a title changed renames a book's files,
//!   here as there. One renamed is still the one it was, and keeps the name it has here.
//! - What is there and cannot be read is not taken for nothing: the book waits for the next time.
//! - A file the computer's card names and its disk has not is not one its user removed: nothing here
//!   follows it, and the book is asked again the next time.
//! - Nothing leaves this device but the questions, and no book leaves it: one the computer no longer
//!   gives is counted, and stays until the user removes it.
//! - What is answered is another's word: a name is a plain name or is refused, a file is no longer than
//!   it was said to be, and the address is one of the house (the password crosses it as it is).

use crate::error::{AppError, AppResult};
use crate::folder::card::{self, COVER_FILE, Card, Open, own_file, plain_name};
use crate::folder::{self, bin, create, index, lock, names};
use crate::library::{self, LibraryView};
use crate::oauth::percent_encode;
use crate::{durable, net};
use base64::Engine;
use pairing::Does;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- What crosses

/// The layout of what is asked and answered; one this version does not know is refused.
pub const FORMAT: u32 = 1;

/// `/sync`
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryGiven {
    pub format: u32,
    /// The library's identity.
    pub library: String,
    /// The computer's name, empty when it has none.
    #[serde(default)]
    pub name: String,
    pub books: usize,
    #[serde(default)]
    pub shelves: Vec<ShelfGiven>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShelfGiven {
    pub id: String,
    pub name: String,
    /// "toRead" for the shelf of the books to read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub books: usize,
}

/// `/sync/books`, `/sync/books/<shelf>`: a book, and what changes when its card or its cover does.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Listed {
    pub id: String,
    pub stamp: String,
}

/// `/sync/card/<card>`
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CardGiven {
    pub stamp: String,
    pub card: Value,
    /// Those that are there.
    pub files: Vec<FileGiven>,
    /// Those the card names and the disk has not, as the card remembers them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<FileGiven>,
    /// Whether the cover is there; the card says whether the book has one.
    pub cover: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FileGiven {
    pub name: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

// ---------------------------------------------------------------- What is kept here

const LIBRARY_DIR: &str = "library";
const KEPT_FILE: &str = "taking.json";
const RECORDS_DIR: &str = "taken";
const COMING_DIR: &str = "taking";

/// The computer the books come from.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub address: String,
    pub name: String,
    /// Its library's identity.
    pub library: String,
    /// The shelves chosen; absent for the whole library.
    #[serde(default)]
    pub shelves: Option<Vec<String>>,
    /// When the books were last taken to the end (ISO).
    #[serde(default)]
    pub last: Option<String>,
}

pub fn kept(data: &Path) -> Option<Kept> {
    serde_json::from_slice(&fs::read(data.join(KEPT_FILE)).ok()?).ok()
}

/// Forgets the computer; the books stay. (Its password is the settings' to remove.)
pub fn forget(data: &Path) -> AppResult<()> {
    match fs::remove_file(data.join(KEPT_FILE)) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// A book as it was last given.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Record {
    id: String,
    /// The library it came from.
    library: String,
    /// Empty when something of the book was missing on the computer: it is asked again.
    stamp: String,
    /// The files as they were given.
    given: Vec<FileGiven>,
    /// The card as it was given, each file with the print it came with: by it a file is known here
    /// under whatever name (`pairing`).
    card: Card,
    /// The print of the cover as it was last given: with none here and none on the card here, it was
    /// deleted here.
    #[serde(default)]
    cover: Option<String>,
    /// The prints of what was about to take its place, each with the name the computer gives it, files
    /// and cover, written before it does and gone once all is in place: what a cut left is known by
    /// them as the computer's. With what was
    /// last given, they are all that is: bytes given once, and put back here by the user since (from
    /// the bin, from the covers in reserve), are this device's own.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    placing: BTreeMap<String, String>,
    /// What takes the place of this record once the card here is written: every file is in its place
    /// when it is kept (`pairing::after_a_cut`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next: Option<Box<Record>>,
}

/// A name made of an identity, which may be no name of a file.
fn print_of(id: &str) -> String {
    Sha256::digest(id.as_bytes()).iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

fn record_path(data: &Path, id: &str) -> PathBuf {
    data.join(RECORDS_DIR).join(format!("{}.json", print_of(id)))
}

/// None for a book never taken. A record that cannot be read now is an error: without it, what was
/// removed here would come back.
fn record_of(data: &Path, id: &str) -> AppResult<Option<Record>> {
    match fs::read(record_path(data, id)) {
        Ok(bytes) => Ok(serde_json::from_slice::<Record>(&bytes).ok().filter(|record| record.id == id)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

// ---------------------------------------------------------------- The computer asked

/// How long the computer has to be reached, then to begin its answer (a shelf that is a search is
/// asked of its index); how long one piece of an answer goes on before the rest is asked apart.
const REACHED: Duration = Duration::from_secs(5);
const ANSWERS: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 30 });
const PIECE_LASTS: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 30 });
/// The waits between the tries that brought nothing; after the last one, the computer is gone.
const WAITS: [Duration; 3] = if cfg!(test) { [Duration::from_millis(20); 3] } else { [Duration::from_secs(1), Duration::from_secs(3), Duration::from_secs(8)] };
/// The most a list holds, a card, a cover.
const LIST: u64 = 64 << 20;
const CARD: u64 = 8 << 20;
const COVER: u64 = 40 << 20;
const PORT: u16 = 8380;

/// `host:port` of an address as it is typed or copied: "192.168.1.20", "http://192.168.1.20:8380/opds".
fn tidied(typed: &str) -> AppResult<(String, u16)> {
    let wrong = || AppError::new("takingBadAddress", typed.trim());
    let bare = typed.trim();
    let bare = match bare.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => rest,
        Some(_) => return Err(wrong()),
        None => bare,
    };
    let at = bare.split(['/', '?', '#']).next().unwrap_or_default();
    let (host, port) = match at.rsplit_once(':') {
        Some((host, port)) => (host, port.parse().ok().filter(|port| *port != 0).ok_or_else(wrong)?),
        None => (at, PORT),
    };
    let named = !host.is_empty() && host.len() <= 253 && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'));
    if named { Ok((host.to_ascii_lowercase(), port)) } else { Err(wrong()) }
}

/// Whether two addresses typed are of one computer.
pub fn same_address(one: &str, other: &str) -> bool {
    matches!((tidied(one), tidied(other)), (Ok(one), Ok(other)) if one == other)
}

/// The computer that shares its library.
struct Computer<'a> {
    agent: ureq::Agent,
    /// "http://192.168.1.20:8380": an address of the house, and never a name, which could lead
    /// elsewhere the next time it is asked.
    at: String,
    password: String,
    cancel: &'a AtomicBool,
}

type Answer = ureq::http::Response<ureq::Body>;

/// Whether nothing more can be taken: another book would fail the same.
fn ends_all(error: &AppError) -> bool {
    matches!(
        error.code,
        "cancelled" | "takingLost" | "takingPassword" | "takingWait" | "takingNotGiven" | "takingNoLibrary" | "takingFull" | "takingNewer" | "database" | "indexRemade" | "notALibrary"
    )
}

fn cancelled() -> AppError {
    AppError::new("cancelled", "")
}

/// A failure to write here: a disk that is full is said as such.
fn unwritten(error: std::io::Error) -> AppError {
    if error.kind() == ErrorKind::StorageFull || error.kind() == ErrorKind::QuotaExceeded { AppError::new("takingFull", error) } else { error.into() }
}

impl<'a> Computer<'a> {
    fn at(address: &str, password: &str, cancel: &'a AtomicBool) -> AppResult<Computer<'a>> {
        let (host, port) = tidied(address)?;
        let all: Vec<IpAddr> = (host.as_str(), port).to_socket_addrs().map_err(|error| AppError::new("takingNotFound", format!("{host}: {error}")))?.map(|at| at.ip()).collect();
        let Some(ip) = all.into_iter().find(|ip| ip.is_ipv4() && net::of_the_house(*ip)) else { return Err(AppError::new("takingNotHouse", host)) };
        // (straight to the computer: neither a proxy nor another address it would send to is given the password)
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .proxy(None)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .timeout_connect(Some(REACHED))
            .timeout_recv_response(Some(ANSWERS))
            .timeout_recv_body(Some(PIECE_LASTS))
            .build()
            .into();
        Ok(Computer { agent, at: format!("http://{ip}:{port}"), password: password.to_string(), cancel })
    }

    fn go_on(&self) -> AppResult<()> {
        if self.cancel.load(Ordering::Relaxed) { Err(cancelled()) } else { Ok(()) }
    }

    /// One question; a status that is no answer to it is an error. None: there is no such thing (404).
    fn once(&self, path: &str, headers: &[(&str, String)]) -> AppResult<Option<Answer>> {
        let signed = base64::engine::general_purpose::STANDARD.encode(format!("armarius:{}", self.password));
        let mut asked = self.agent.get(format!("{}{path}", self.at)).header("User-Agent", net::USER_AGENT).header("Authorization", format!("Basic {signed}"));
        for (name, value) in headers {
            asked = asked.header(*name, value);
        }
        let answer = asked.call().map_err(|error| AppError::new("takingLost", error))?;
        match answer.status().as_u16() {
            200 | 206 | 416 => Ok(Some(answer)),
            404 => Ok(None),
            401 => Err(AppError::new("takingPassword", "")),
            429 => Err(AppError::new("takingWait", "")),
            503 => Err(AppError::new("takingNoLibrary", "")),
            status => Err(AppError::new("takingRefused", status)),
        }
    }

    /// `ask`, tried again while the computer cannot be reached, or has its library not ready yet:
    /// `WAITS`, begun anew each time `came` says that something was brought meanwhile.
    fn patiently<T>(&self, came: impl Fn() -> u64, mut ask: impl FnMut() -> AppResult<T>) -> AppResult<T> {
        let mut tries = 0;
        let mut had = came();
        loop {
            self.go_on()?;
            let error = match ask() {
                Err(error) if matches!(error.code, "takingLost" | "takingNoLibrary") => error,
                other => return other,
            };
            let has = came();
            if has > had {
                (had, tries) = (has, 0);
            }
            let Some(wait) = WAITS.get(tries) else { return Err(error) };
            tries += 1;
            let until = Instant::now() + *wait;
            while Instant::now() < until {
                self.go_on()?;
                std::thread::sleep(Duration::from_millis(50).min(*wait));
            }
        }
    }

    fn bytes(&self, path: &str, most: u64) -> AppResult<Option<Vec<u8>>> {
        self.patiently(
            || 0,
            || {
                let Some(mut answer) = self.once(path, &[])? else { return Ok(None) };
                net::read_body(&mut answer, most).map(Some).map_err(|error| AppError::new(if matches!(error, net::Unread::TooLarge(_)) { "takingRefused" } else { "takingLost" }, error))
            },
        )
    }

    fn json<T: DeserializeOwned>(&self, path: &str, most: u64) -> AppResult<Option<T>> {
        self.bytes(path, most)?.map(|bytes| serde_json::from_slice(&bytes).map_err(|error| AppError::new("takingNotArmarius", error))).transpose()
    }

    /// Whose library it is.
    fn library(&self) -> AppResult<LibraryGiven> {
        // (asked once: someone looks at the screen, and the address may be wrong)
        let answer = self.once("/sync", &[]).map_err(|error| if error.code == "takingLost" { AppError::new("takingNotFound", error.detail) } else { error })?;
        let mut answer = answer.ok_or_else(|| AppError::new("takingNotGiven", ""))?;
        let bytes = net::read_body(&mut answer, CARD).map_err(|error| AppError::new("takingNotArmarius", error))?;
        let format = serde_json::from_slice::<Value>(&bytes).ok().and_then(|said| said.get("format")?.as_u64()).ok_or_else(|| AppError::new("takingNotArmarius", ""))?;
        if format > u64::from(FORMAT) {
            return Err(AppError::new("takingNewer", format));
        }
        serde_json::from_slice(&bytes).map_err(|error| AppError::new("takingNotArmarius", error))
    }

    /// The books of these shelves, each once, or all of them. A shelf that is there no more gives none.
    fn books(&self, shelves: Option<&[String]>) -> AppResult<Vec<Listed>> {
        let Some(shelves) = shelves else {
            return self.json("/sync/books", LIST)?.ok_or_else(|| AppError::new("takingNotGiven", ""));
        };
        let (mut books, mut seen) = (Vec::new(), HashSet::new());
        for shelf in shelves {
            let on: Vec<Listed> = self.json(&format!("/sync/books/{}", percent_encode(shelf)), LIST)?.unwrap_or_default();
            books.extend(on.into_iter().filter(|book| seen.insert(book.id.clone())));
        }
        Ok(books)
    }

    /// Brings a file of a book to `to`, of `size` bytes. What had come of it is gone on with, when the
    /// computer says that its file is still the same (its tag, kept beside).
    fn file(&self, path: &str, size: u64, to: &Path, moved: &dyn Fn(u64)) -> AppResult<()> {
        let tag_file = to.with_extension("tag");
        let here = || fs::metadata(to).map_or(0, |about| about.len());
        self.patiently(here, || {
            let tag = fs::read_to_string(&tag_file).ok().filter(|tag| !tag.is_empty());
            let had = if tag.is_some() { here() } else { 0 };
            if had == size && tag.is_some() {
                return Ok(());
            }
            let from = tag.filter(|_| had > 0 && had < size).map(|tag| vec![("Range", format!("bytes={had}-")), ("If-Range", tag)]).unwrap_or_default();
            let changed = || AppError::new("takingChanged", path);
            let mut answer = self.once(path, &from)?.ok_or_else(changed)?;
            let said = |name: &str| answer.headers().get(name).and_then(|value| value.to_str().ok()).map(str::to_string);
            let goes_on = answer.status().as_u16() == 206;
            let new_tag = said("etag").unwrap_or_default();
            let whole = if goes_on { said("content-range").and_then(|range| range.rsplit_once('/')?.1.parse().ok()) } else { said("content-length").and_then(|length| length.parse().ok()) };
            // (416, or a file of another size: it is no longer the one the card was given with)
            if answer.status().as_u16() == 416 || whole != Some(size) || (goes_on && said("content-range").is_none_or(|range| !range.starts_with(&format!("bytes {had}-")))) {
                let _ = fs::remove_file(&tag_file);
                return Err(changed());
            }
            let mut out = if goes_on {
                File::options().append(true).open(to).map_err(unwritten)?
            } else {
                // (without a tag, what comes now is not gone on with: the file is begun again)
                let _ = fs::remove_file(&tag_file);
                let out = File::create(to).map_err(unwritten)?;
                fs::write(&tag_file, &new_tag).map_err(unwritten)?;
                out
            };
            let mut at = if goes_on { had } else { 0 };
            let mut piece = vec![0u8; 64 * 1024];
            let mut body = net::body_reader(&mut answer, size - at);
            while at < size {
                self.go_on()?;
                let read = body.read(&mut piece).map_err(|error| AppError::new("takingLost", error))?;
                if read == 0 {
                    return Err(AppError::new("takingLost", "the file was cut short"));
                }
                out.write_all(&piece[..read]).map_err(unwritten)?;
                at += read as u64;
                moved(at);
            }
            durable::sync(&out).map_err(unwritten)?;
            // (whole: known as such even where the computer gave no tag)
            if new_tag.is_empty() {
                fs::write(&tag_file, "-").map_err(unwritten)?;
            }
            Ok(())
        })
    }
}

// ---------------------------------------------------------------- What the window is told

/// What a computer has to give, before anything is taken.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    /// The address, as it is kept.
    pub address: String,
    pub name: String,
    pub books: usize,
    pub shelves: Vec<ShelfGiven>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// The books gone through, of those there are to look at.
    pub done: usize,
    pub total: usize,
    /// The book on its way, how much of its files came, and how much they are.
    pub title: String,
    pub came: u64,
    pub size: u64,
}

pub enum Came {
    /// The library is open, and its books are about to come.
    Library(LibraryView),
    Books(index::Changed),
    Progress(Progress),
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Failed {
    pub title: String,
    pub code: &'static str,
    pub detail: String,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Books that came, and books brought up to date.
    pub taken: usize,
    pub changed: usize,
    /// Those there were to look at.
    pub total: usize,
    /// Books here that this library no longer gives, by the choice made now: they stay.
    pub left: usize,
    pub failed: Vec<Failed>,
    /// Why it stopped before the end: asked to (`cancelled`), the network gone, the disk full. What
    /// came is there; the next time goes on from it.
    pub stopped: Option<Stopped>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Stopped {
    pub code: &'static str,
    pub detail: String,
}

impl From<AppError> for Stopped {
    fn from(error: AppError) -> Stopped {
        Stopped { code: error.code, detail: error.detail }
    }
}

/// What this computer has to give.
pub fn look(address: &str, password: &str) -> AppResult<Offer> {
    let never = AtomicBool::new(false);
    let given = Computer::at(address, password, &never)?.library()?;
    let (host, port) = tidied(address)?;
    Ok(Offer { address: format!("http://{host}:{port}"), name: given.name, books: given.books, shelves: given.shelves })
}

// ---------------------------------------------------------------- Taking

/// The library books are taken into, open: the one of this folder's application, made if it is not
/// there. `takingOther` when the library open here is another, which is not written in.
fn own_library(data: &Path, now: i64) -> AppResult<PathBuf> {
    let own = data.join(LIBRARY_DIR);
    match library::read_config(data).and_then(|config| config.library_folder) {
        Some(open) if Path::new(&open) != own => return Err(AppError::new("takingOther", "")),
        Some(_) if folder::read_marker(&own).is_some() => {}
        _ => {
            fs::create_dir_all(&own).map_err(unwritten)?;
            folder::open(data, &own, now)?;
        }
    }
    // (what a cut left is read: a book in its place and not in the index would come twice)
    index::scan(&own, data, |_, _| {})?;
    Ok(own)
}

/// Whether books can be taken here: no library is open, or the one made by taking.
pub fn possible(data: &Path) -> bool {
    library::read_config(data).and_then(|config| config.library_folder).is_none_or(|open| Path::new(&open) == data.join(LIBRARY_DIR))
}

/// Takes the books of this computer's shelves (None: its whole library). An error when nothing was
/// begun; what stops it later is in the report (`Report::stopped`).
pub fn take(data: &Path, address: &str, password: &str, shelves: Option<&[String]>, now: i64, cancel: &AtomicBool, tell: &dyn Fn(Came)) -> AppResult<Report> {
    if !possible(data) {
        return Err(AppError::new("takingOther", ""));
    }
    let computer = Computer::at(address, password, cancel)?;
    let given = computer.library()?;
    let books = computer.books(shelves)?;
    let own = own_library(data, now)?;
    let (host, port) = tidied(address)?;
    let earlier = kept(data).filter(|kept| kept.library == given.library).and_then(|kept| kept.last);
    let mut kept = Kept { address: format!("http://{host}:{port}"), name: given.name, library: given.library, shelves: shelves.map(<[_]>::to_vec), last: earlier };
    card::write_json(&data.join(KEPT_FILE), &kept)?;
    if let Some(view) = library::load(data)? {
        tell(Came::Library(view));
    }

    let mut taking = Taking { data, library: &own, source: &kept.library, computer: &computer, now, tell, waiting: Vec::new(), on_disk: None, told: Instant::now() };
    let mut report = Report { total: books.len(), ..Default::default() };
    for (done, book) in books.iter().enumerate() {
        let outcome = computer.go_on().map_err(Into::into).and_then(|()| taking.book(book, done, books.len()));
        // (a book in its place is in the library, whatever follows)
        let outcome = taking.show(false).and(outcome);
        match outcome {
            Ok(Took::Came) => report.taken += 1,
            Ok(Took::Changed) => report.changed += 1,
            Ok(Took::Same) => {}
            Err((_, error)) if ends_all(&error) => {
                report.stopped = Some(error.into());
                break;
            }
            Err((title, error)) => {
                crate::faults::note_error("taking", &error);
                report.failed.push(Failed { title, code: error.code, detail: error.detail });
            }
        }
    }
    if let Err((_, error)) = taking.show(true) {
        report.stopped.get_or_insert(error.into());
    }
    report.left = no_longer(data, &kept.library, &books)?;
    if report.stopped.is_none() {
        kept.last = Some(card::iso(now));
        card::write_json(&data.join(KEPT_FILE), &kept)?;
        if report.failed.is_empty() {
            let _ = fs::remove_dir_all(data.join(COMING_DIR));
        }
    }
    Ok(report)
}

/// How many books taken from this library are here, and not among those it gives now.
fn no_longer(data: &Path, source: &str, books: &[Listed]) -> AppResult<usize> {
    let given: HashSet<&str> = books.iter().map(|book| book.id.as_str()).collect();
    let here = index::ids_by_uuid(data)?;
    Ok(here.keys().filter(|id| !given.contains(id.as_str()) && record_of(data, id).ok().flatten().is_some_and(|record| record.library == source)).count())
}

enum Took {
    Came,
    Changed,
    Same,
}

/// An error, with the title of the book it is of.
type OfABook<T> = Result<T, (String, AppError)>;

impl From<AppError> for (String, AppError) {
    fn from(error: AppError) -> Self {
        (String::new(), error)
    }
}

struct Taking<'a> {
    data: &'a Path,
    library: &'a Path,
    source: &'a str,
    computer: &'a Computer<'a>,
    now: i64,
    tell: &'a dyn Fn(Came),
    /// The folders of books that came and that the window was not told of.
    waiting: Vec<String>,
    /// The folder of each book, by its card, as the disk had them; None until one is looked for there.
    on_disk: Option<HashMap<String, String>>,
    told: Instant,
}

/// The files of a book on their way, where they came.
struct Coming {
    dir: PathBuf,
    /// Those that came: the file as given, and as the card is to have it.
    files: Vec<(usize, card::BookFile)>,
    cover: Option<Vec<u8>>,
}

impl Coming {
    fn file(&self, n: usize) -> PathBuf {
        self.dir.join(format!("{n}.part"))
    }

    fn prints(&self) -> BTreeMap<String, String> {
        let files = self.files.iter().filter_map(|(_, file)| Some((file.sha256.clone()?, file.name.clone())));
        files.chain(self.cover.as_deref().map(|cover| (print_of_bytes(cover), COVER_FILE.to_string()))).collect()
    }
}

impl Taking<'_> {
    /// Reads the books that came into the index, and tells the window: once a second, or `now`.
    fn show(&mut self, now: bool) -> OfABook<()> {
        if self.waiting.is_empty() || (!now && self.told.elapsed() < Duration::from_secs(1)) {
            return Ok(());
        }
        let changed = index::read_places(self.library, self.data, &std::mem::take(&mut self.waiting), &[])?;
        self.told = Instant::now();
        (self.tell)(Came::Books(changed));
        Ok(())
    }

    /// Where a book is here. The index may have missed it, or say where it was: a title changed while
    /// the library is read renames the folder that is being read. One taken before (`known`) is then
    /// looked for on the disk; a second copy would hide the one here.
    fn place(&mut self, id: &str, known: bool) -> AppResult<Option<PathBuf>> {
        // (nobody renames its folder meanwhile, nor puts it back from the bin)
        let _held = lock::hold([lock::book(id)]);
        let place = index::by_card_id(self.data, id)?.map(|place| self.library.join(place.folder));
        if place.as_ref().is_some_and(|dir| dir.join(card::CARD_FILE).try_exists().unwrap_or(true)) {
            return Ok(place);
        }
        if place.is_none() && !known {
            return Ok(None);
        }
        if place.is_some() {
            // (it was here since the disk was read, and has another name by now)
            self.on_disk = None;
        }
        let Some(folder) = self.on_disk(id)? else { return Ok(None) };
        self.show_one(&folder)?;
        Ok(Some(self.library.join(folder)))
    }

    /// Reads this folder into the index and tells the window, at once.
    fn show_one(&self, folder: &str) -> AppResult<()> {
        let changed = index::read_places(self.library, self.data, &[folder.to_string()], &[])?;
        (self.tell)(Came::Books(changed));
        Ok(())
    }

    /// The folder whose card is that of this book. An error when it is not found and something could
    /// not be read: it may be there. The cards of the library are read once, for all the books looked
    /// for; and again when one is no longer where it was then.
    fn on_disk(&mut self, id: &str) -> AppResult<Option<String>> {
        if let Some(on_disk) = &self.on_disk {
            match on_disk.get(id) {
                None => return Ok(None),
                Some(folder) if index::card_id_in(&self.library.join(folder)).is_ok_and(|there| there.as_deref() == Some(id)) => return Ok(Some(folder.clone())),
                Some(_) => self.on_disk = None,
            }
        }
        let (on_disk, unread) = index::books_on_disk(self.library)?;
        let folder = on_disk.get(id).cloned();
        match unread {
            // (not kept: what could not be read now may be a moment later)
            Some(unread) if folder.is_none() => return Err(AppError::new("badCard", unread)),
            Some(_) => {}
            None => self.on_disk = Some(on_disk),
        }
        Ok(folder)
    }

    fn book(&mut self, listed: &Listed, done: usize, total: usize) -> OfABook<Took> {
        // (a file that changed on the computer between its card and itself, a folder that changed its name
        // here: looked at again, once)
        let mut again = true;
        loop {
            let record = record_of(self.data, &listed.id)?;
            let place = self.place(&listed.id, record.is_some()).map_err(|error| (record.as_ref().map(|record| record.card.title.clone()).unwrap_or_default(), error))?;
            if place.is_some() && record.as_ref().is_some_and(|record| record.stamp == listed.stamp) {
                (self.tell)(Came::Progress(Progress { done: done + 1, total, ..Default::default() }));
                return Ok(Took::Same);
            }
            let Some(given) = self.computer.json::<CardGiven>(&format!("/sync/card/{}", percent_encode(&listed.id)), CARD)? else {
                // (it left the library since the list was made)
                return Ok(Took::Same);
            };
            let card = self.card_of(listed, &given)?;
            let title = card.title.clone();
            let outcome = match &place {
                Some(dir) => self.change(dir, &given, card, record.clone(), (done, total)).map(|changed| if changed { Took::Changed } else { Took::Same }),
                None => self.come(&given, card, record.is_some(), (done, total)).map(|()| Took::Came),
            };
            let moved = || place.as_ref().is_some_and(|dir| !dir.join(card::CARD_FILE).exists());
            match outcome {
                Err(error) if again && (error.code == "takingChanged" || moved()) => again = false,
                outcome => return outcome.map_err(|error| (title, error)),
            }
        }
    }

    /// The card given, held to what was asked: this book, in a layout this version knows, whose files
    /// have names of files.
    fn card_of(&self, listed: &Listed, given: &CardGiven) -> OfABook<Card> {
        let refused = |why: String| (given.card.get("title").and_then(Value::as_str).unwrap_or_default().to_string(), AppError::new("takingRefused", why));
        let mut card: Card = serde_json::from_value(given.card.clone()).map_err(|error| refused(error.to_string()))?;
        if card.format > card::CARD_FORMAT {
            return Err((card.title, AppError::new("takingNewer", card.format)));
        }
        if card.id != listed.id || card.id.is_empty() {
            return Err(refused("the card of another book".into()));
        }
        let mut names = HashSet::new();
        if let Some(file) = given.files.iter().find(|file| !plain_name(&file.name) || !names.insert(names::key(&file.name))) {
            return Err(refused(format!("a file it cannot have: {}", file.name)));
        }
        card.renaming.clear();
        card.origin = None;
        card.files.retain(|file| given.files.iter().any(|other| other.name == file.name));
        Ok(card)
    }

    /// Brings the cover and these files (by their place in `given.files`) beside the library.
    fn bring(&self, given: &CardGiven, card: &Card, wanted: &[usize], (done, total): (usize, usize)) -> AppResult<Coming> {
        let of_the_book = self.data.join(COMING_DIR).join(print_of(&card.id));
        let dir = of_the_book.join(print_of(&given.stamp));
        // (what came of an earlier state of the book is of no use)
        for old in fs::read_dir(&of_the_book).into_iter().flatten().flatten().filter(|old| old.path() != dir) {
            let _ = fs::remove_dir_all(old.path());
        }
        fs::create_dir_all(&dir).map_err(unwritten)?;
        let id = percent_encode(&card.id);
        let mut coming = Coming { dir, files: Vec::new(), cover: None };
        let size = wanted.iter().fold(0u64, |sum, n| sum.saturating_add(given.files[*n].size));
        let told = std::cell::Cell::new(Instant::now());
        let say = |came: u64| (self.tell)(Came::Progress(Progress { done, total, title: card.title.clone(), came, size }));
        say(0);
        if given.cover {
            coming.cover = self.computer.bytes(&format!("/sync/cover/{id}"), COVER)?;
        }
        let mut before = 0;
        for &n in wanted {
            let file = &given.files[n];
            let path = format!("/sync/file/{id}/{}", percent_encode(&file.name));
            let to = coming.file(n);
            let moved = |at: u64| {
                if told.get().elapsed() > Duration::from_millis(250) {
                    told.set(Instant::now());
                    say(before + at);
                }
            };
            let had = to.exists();
            self.computer.file(&path, file.size, &to, &moved)?;
            let mut print = create::hash_file(&to)?.0;
            // (pieces that came apart and do not make the file: it is asked whole, once. One that came
            // whole is the computer's file as it is now, whatever its card remembers of it.)
            if had && file.sha256.as_ref().is_some_and(|said| *said != print) {
                fs::remove_file(&to)?;
                self.computer.file(&path, file.size, &to, &moved)?;
                print = create::hash_file(&to)?.0;
            }
            before = before.saturating_add(file.size);
            let said = card.files.iter().find(|other| other.name == file.name).cloned().unwrap_or_default();
            coming.files.push((n, card::BookFile { name: file.name.clone(), size: file.size, sha256: Some(print), ..said }));
        }
        Ok(coming)
    }

    fn keep(&self, record: &Record) -> AppResult<()> {
        fs::create_dir_all(self.data.join(RECORDS_DIR)).map_err(unwritten)?;
        card::write_json(&record_path(self.data, &record.id), record)
    }

    /// The book as given now, to be kept: with nothing of it missing, its stamp says so. `card` has
    /// its files with the prints they came with.
    fn as_given(&self, given: &CardGiven, card: Card, cover: Option<String>) -> Record {
        let whole = given.missing.is_empty() && (cover.is_some() || !(given.cover || card.cover.is_some()));
        let stamp = if whole { given.stamp.clone() } else { String::new() };
        Record { id: card.id.clone(), library: self.source.to_string(), stamp, given: given.files.clone(), card, cover, placing: BTreeMap::new(), next: None }
    }

    /// A book that is not here: its folder is made whole apart, then takes its place. One that was here
    /// before (`known`) may be put back from the bin while it comes: it is then looked at again.
    fn come(&mut self, given: &CardGiven, mut card: Card, known: bool, at: (usize, usize)) -> AppResult<()> {
        let wanted: Vec<usize> = (0..given.files.len()).collect();
        let coming = self.bring(given, &card, &wanted, at)?;
        let made = coming.dir.join("book");
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(&made).map_err(unwritten)?;
        for (n, file) in &coming.files {
            fs::rename(coming.file(*n), made.join(&file.name))?;
        }
        card.files = coming.files.iter().map(|(_, file)| file.clone()).collect();
        // (before the cover is said to be the one that came: a cover said and not given is missing)
        let record = self.as_given(given, card.clone(), coming.cover.as_deref().map(print_of_bytes));
        card.cover = coming.cover.as_ref().map(|_| COVER_FILE.to_string());
        if let Some(cover) = &coming.cover {
            durable::write(&made.join(COVER_FILE), cover).map_err(unwritten)?;
        }
        card.write(&made)?;

        let _held = lock::hold([lock::book(&card.id)]);
        // (who puts it back holds it until the index has it)
        if known && index::still_there(self.library, self.data, &card.id)?.is_some() {
            return Err(AppError::new("takingChanged", ""));
        }
        let author = names::author_dir(&card.authors);
        let mut taken: HashSet<String> = index::folder_keys_under(self.data, &author)?.into_iter().collect();
        let folder = loop {
            let folder = names::book_dir(&card.authors, &card.title, &taken);
            if !self.library.join(&folder).exists() {
                break folder;
            }
            taken.insert(names::key(&folder));
        };
        fs::create_dir_all(self.library.join(&author)).map_err(unwritten)?;
        // (before it is in its place: a book here without what it was given as would be one of this device's)
        self.keep(&record)?;
        cut()?;
        fs::rename(&made, self.library.join(&folder))?;
        if known {
            // (in the index before anyone else has the book: one put back from the bin asks there)
            self.show_one(&folder)?;
        } else {
            self.waiting.push(folder);
        }
        let _ = fs::remove_dir_all(coming.dir.parent().unwrap_or(&coming.dir));
        Ok(())
    }

    /// A book that is here, and changed on the computer: whether anything changed here.
    fn change(&mut self, dir: &Path, given: &CardGiven, theirs: Card, record: Option<Record>, at: (usize, usize)) -> AppResult<bool> {
        let mut mine = Card::read(dir)?;
        // (without what it was given as, everything that differs is taken as changed here)
        let mut kept = record.unwrap_or_else(|| Record { id: theirs.id.clone(), library: self.source.to_string(), card: Card { id: theirs.id.clone(), ..Default::default() }, ..Default::default() });
        // The files to bring: read before anything is held, since they may be long to come.
        let record = pairing::after_a_cut(dir, &mut mine, &kept)?;
        let looked = pairing::plan(dir, &mine, given, &record)?;
        let wanted: Vec<usize> = (0..given.files.len()).filter(|n| matches!(looked.does[*n].0, Does::Comes { .. })).collect();
        let coming = self.bring(given, &theirs, &wanted, at)?;

        let mut open = Open::at(dir)?;
        if open.card.id != theirs.id {
            return Err(AppError::new("cardChanged", ""));
        }
        let mut mine = open.card.clone();
        // (what a cut left is found out from what the disk keeps, and not written in it: a second cut
        // would take that for what was given, and named here)
        let mut record = pairing::after_a_cut(dir, &mut mine, &kept)?;
        let mut changed = false;
        // (looked at again, the book held: it may have been renamed or changed while the files came.
        // The cover before anything is written: one that cannot be read now is not one that is not there.)
        let plan = pairing::plan(dir, &mine, given, &record)?;
        let cover_here = cover_print(dir)?;
        // (first what is about to come: stopped in the middle, it is still known as the computer's)
        if !coming.files.is_empty() || coming.cover.is_some() {
            record.placing.extend(coming.prints());
            kept.placing.extend(coming.prints());
            if let Some(next) = &mut kept.next {
                next.placing.extend(coming.prints());
            }
            self.keep(&kept)?;
        }
        cut()?;

        // The files as the card here is to have them, and as they were given: with the print each came with.
        let mut files: Vec<card::BookFile> = Vec::new();
        let mut as_given: Vec<card::BookFile> = Vec::new();
        // (one to bring that was not known to be when the files were asked: the next time)
        let mut late: HashSet<&str> = HashSet::new();
        for (n, (does, last)) in plan.does.iter().enumerate() {
            let file = &given.files[n];
            let said = theirs.files.iter().find(|said| said.name == file.name).cloned().unwrap_or_else(|| card::BookFile { name: file.name.clone(), size: file.size, ..Default::default() });
            let mut print = file.sha256.clone();
            match does {
                Does::Stays { mine: at } => {
                    files.push(mine.files[*at].clone());
                    print = if record.given.contains(file) { last.clone() } else { print };
                }
                Does::Removed => print = if record.given.contains(file) { last.clone() } else { print },
                Does::IsHere { name, print } => files.push(card::BookFile { name: name.clone(), size: file.size, sha256: Some(print.clone()), ..said.clone() }),
                Does::Comes { name, mine: at } => {
                    // (or whose name was free, and is not any more)
                    let taken = at.is_none() && fs::symlink_metadata(dir.join(name)).is_ok();
                    let Some((_, came)) = coming.files.iter().find(|(of, _)| *of == n && !taken) else {
                        late.insert(&file.name);
                        files.extend(at.map(|at| mine.files[at].clone()));
                        continue;
                    };
                    // (what it replaces goes to the library's bin: lost from the computer's disk before it
                    // was replaced there, it is the last one there is, and nothing here can tell. A copy
                    // goes: the book has the one until the other takes its name.)
                    if let Some(old) = at.map(|at| &mine.files[at])
                        && let Some(path) = own_file(dir, &old.name)
                    {
                        let (print, size) = create::hash_file(&path)?;
                        if Some(&print) != came.sha256.as_ref() {
                            let old = card::BookFile { size, sha256: Some(print), ..old.clone() };
                            bin::copy_away(self.library, dir, &old, &mine.title, &coming.dir.join("replaced")).map_err(unwritten)?;
                            cut()?;
                        }
                    }
                    // (the name of the same file, by other capitals)
                    if let Some(old) = at.map(|at| &mine.files[at].name).filter(|old| *old != name)
                        && let Some(old) = own_file(dir, old)
                    {
                        fs::remove_file(old)?;
                    }
                    durable::rename(&coming.file(n), &dir.join(name)).map_err(unwritten)?;
                    cut()?;
                    files.push(card::BookFile { name: name.clone(), ..came.clone() });
                    print = came.sha256.clone();
                    changed = true;
                }
            }
            as_given.push(card::BookFile { sha256: print, ..said });
        }
        files.extend(plan.stays.iter().map(|at| mine.files[*at].clone()));
        // What the computer gives no more goes, unless it is this device's, or only missing there. (To
        // the library's bin: it may be the last one there is. Not what is on the disk under its name if
        // the card gives that name to a file that stays: all of those are known first.)
        let staying = Card { files: files.clone(), ..mine.clone() };
        for at in &plan.leaves {
            bin::file_away(self.library, dir, &staying, &mine.files[*at], &mine.title)?;
            cut()?;
            changed = true;
        }

        let cover_given = coming.cover.as_deref().map(print_of_bytes);
        // (deleted here, and still the one that was given: another one comes)
        let deleted = cover_here.is_none() && mine.cover.is_none() && record.cover.is_some() && record.cover == cover_given;
        let theirs_still = |print: &String| record.cover.as_ref() == Some(print) || record.placing.contains_key(print);
        if !deleted && cover_here.as_ref().is_none_or(theirs_still) {
            match &coming.cover {
                Some(bytes) if cover_given != cover_here => {
                    durable::write(&dir.join(COVER_FILE), bytes).map_err(unwritten)?;
                    changed = true;
                }
                // (a book whose card says no cover has none; one that is missing there stays here)
                None if cover_here.is_some() && !given.cover && theirs.cover.is_none() => {
                    fs::remove_file(dir.join(COVER_FILE))?;
                    changed = true;
                }
                _ => {}
            }
        }
        cut()?;
        let has_cover = dir.join(COVER_FILE).is_file();

        let written = |card: &Card| -> AppResult<Card> {
            let mut out = folder::found::brought_up(card, &theirs, &record.card)?;
            out.files = files.clone();
            out.cover = has_cover.then(|| COVER_FILE.to_string());
            Ok(out)
        };
        // (a file missing there is still one that was given: removed here meanwhile, it does not come
        // back. One that is late is still what it was the last time.)
        let unsaid = |name: &str| as_given.iter().all(|file| names::key(&file.name) != names::key(name));
        let still: Vec<card::BookFile> = record.card.files.iter().filter(|file| unsaid(&file.name) && (late.contains(&*file.name) || pairing::missing_there(given, file))).cloned().collect();
        let as_given: Vec<card::BookFile> = as_given.into_iter().chain(still.iter().cloned()).collect();
        // (looked at once before the writing, which cannot fail in the middle)
        let next = written(&mine)?;
        let mut now = self.as_given(given, theirs.clone(), cover_given);
        now.given.retain(|file| !late.contains(&*file.name));
        now.given.extend(record.given.iter().filter(|file| still.iter().any(|still| still.name == file.name)).cloned());
        now.card.files = as_given;
        if !late.is_empty() {
            now.stamp.clear();
        }
        if now.cover.is_none() && (given.cover || theirs.cover.is_some()) {
            now.cover.clone_from(&record.cover);
        }
        if next != open.card {
            kept.card = Card { files: kept.card.files, ..record.card.clone() };
            kept.next = Some(Box::new(now.clone()));
            self.keep(&kept)?;
            open.keep(self.now, false)?;
            open.write(|card| *card = written(card).unwrap_or_else(|_| next.clone()))?;
            changed = true;
        }
        cut()?;
        self.keep(&now)?;
        drop(open);
        if let Ok(folder) = dir.strip_prefix(self.library) {
            self.waiting.push(folder.to_string_lossy().replace('\\', "/"));
        }
        let _ = fs::remove_dir_all(coming.dir.parent().unwrap_or(&coming.dir));
        Ok(changed)
    }
}

/// The print of a book's cover; None when it has none. One that cannot be read is an error.
fn cover_print(dir: &Path) -> AppResult<Option<String>> {
    match fs::read(dir.join(COVER_FILE)) {
        Ok(bytes) => Ok(Some(print_of_bytes(&bytes))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn print_of_bytes(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
thread_local! {
    /// At which of its steps a test ends the taking of a book; 0 for none.
    static CUT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Where a program may be ended while a book is brought up to date.
fn cut() -> AppResult<()> {
    #[cfg(test)]
    if CUT.with(|cut| cut.replace(cut.get().saturating_sub(1))) == 1 {
        return Err(AppError::new("cancelled", "CUT"));
    }
    Ok(())
}

mod pairing;

#[cfg(test)]
mod tests;
