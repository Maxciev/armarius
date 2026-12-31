//! A Kobo's own sync: the calls it makes to its maker's shop, answered with the books of one shelf, or
//! of the whole library (docs/NETWORK.md, decision 12, and "What is known of each caller" for where
//! each call was read). It asks what is new since the last time, takes the files and the covers, and
//! says how far each book was read.
//!
//! What a Kobo was given is kept in the data folder, a file for a reader: which books it has, as they
//! were then, so that it is told only of what changed. The part read goes on the book's card, by the
//! road an e-reader's takes (`device::shelf`): nothing else of the library is written. A book taken
//! off the Kobo there leaves the library as it is.

use super::http::{Request, Response};
use super::{Shared, Told, failed, files, lock};
use crate::convert::{self, plan};
use crate::device::kobo_sync::{self, Synced};
use crate::device::shelf::{self, ReadState, Taken};
use crate::error::{AppError, AppResult};
use crate::folder::card::{CARD_FILE, COVER_FILE, Card, Reading, iso, secs_of};
use crate::folder::index::{self, Seen};
use crate::folder::people::{self, Whose};
use crate::folder::{marks, read_marker, shelves};
use crate::{bookfile, durable, faults};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::ErrorKind;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The books said in one answer at most (as the shop does), and the time taken to find them: past
/// either, the Kobo is told to ask again.
const PIECE: usize = 100;
const LOOKS: Duration = Duration::from_secs(5);
/// The largest cover made, and the height of the thumbnails there are already.
const TALLEST: u32 = 2_000;
const THUMB: u32 = 360;
/// A place in a book, in the Kobo's words, is some two hundred letters.
const PLACE: usize = 1_024;
/// How long before a book was in the library a Kobo may say it was read: its clock is some hours off.
/// Further than that it is wrong, as one is once the battery went flat. And the year of the first
/// Kobo, for a card that does not say when the book came.
const OFF: i64 = 24 * 3600;
const FIRST_KOBO: &str = "2010-01-01T00:00:00Z";
/// The files made for the Kobos, kept so many and so much together.
const MADE: usize = 50;
const MADE_BYTES: u64 = 500 << 20;

/// How long a Kobo has to ask for its books once it began: it does within some seconds. And the
/// letters of what it asked that are kept, the last ones: a line of the journal is cut at 500
/// (`faults::DETAIL`), and the call it stopped at is the one to read.
const BEGINS: Duration = Duration::from_secs(120);
const REMEMBERED: usize = 380;

const GIVEN_DIR: &str = "kobo-given";
const FILES_DIR: &str = "kobo-files";
/// The part every one of Kobo's own addresses begins with, in `kobo-addresses.json`. (That list is
/// Calibre-Web's, `cps/kobo.py`: Copyright 2018-2019 shavitmichael, OzzieIsaacs, GPL-3.0-or-later.)
const SHOP: &str = "https://storeapi.kobo.com";
/// The subject every book is given: the shop's own for none.
const NO_SUBJECT: &str = "00000000-0000-0000-0000-000000000001";

/// Who calls, and by which address of this computer.
pub struct Caller<'a> {
    pub key: &'a str,
    pub synced: &'a Synced,
    /// "http://192.168.1.20:8380". (A Kobo leaves the port out of the `Host` it says: no address is
    /// made from that.)
    pub at: String,
}

impl Caller<'_> {
    fn address(&self, rest: &str) -> String {
        format!("{}/kobo/{}{rest}", self.at, self.synced.token)
    }
}

/// Whether this is a Kobo's call.
pub fn asked(request: &Request) -> bool {
    request.parts().first() == Some(&"kobo")
}

/// Whether what comes with this call is looked at. (The rest is left unread: what the reader did all
/// day, for its maker.)
pub fn brings(request: &Request) -> bool {
    matches!((request.method.as_str(), request.parts().as_slice()), ("PUT", [_, _, "v1", "library", _, "state"]) | ("POST", [_, _, "v1", "auth", _] | [_, _, "v1", "user", "add-device"]))
}

// ---------------------------------------------------------------- What a Kobo was given

/// A book a Kobo has.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
struct Held {
    /// When its card and its cover were written, the last time they were looked at.
    times: (i64, Option<i64>),
    /// Its folder in the library, then.
    folder: String,
    /// A print of the details it was given.
    mark: String,
    /// What its owner said of the book then, when that is not on the card (`people::Marks::print`);
    /// "first" for the first of several people, whose word is on the card: what it was told of another
    /// is not theirs.
    #[serde(skip_serializing_if = "String::is_empty")]
    said: String,
    /// It knows the book is read.
    read: bool,
    /// It said it has this. (Otherwise it may: it is told all of it again.)
    sure: bool,
}

/// What a Kobo was given.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
struct Given {
    /// The token of the sync this is of: turned off and on again, it has another, and all is said anew.
    token: String,
    /// What its answers are counted under: two of these never have the same.
    run: String,
    answers: u64,
    /// The last of them it showed it has, whose books these are.
    had: u64,
    books: BTreeMap<String, Held>,
    /// What the answers since said, until the Kobo shows it has them: a book, or None for one gone.
    said: Vec<(String, Option<Held>)>,
    /// The books taken off there, not given again.
    refused: BTreeSet<String>,
    /// Where each book was left, in the Kobo's words.
    places: BTreeMap<String, Value>,
}

impl Given {
    /// The mark the next answer is known by, which the Kobo gives back when it asks again.
    fn mark(&self, answer: u64) -> String {
        format!("ARMARIUS-{}-{answer}", self.run)
    }

    /// Takes what the Kobo says it has: the last answer; the same as the last time, what was said since
    /// having been lost; or none known here (it begins, or began again, or has the shop's own).
    fn heard(&mut self, mark: Option<&str>) {
        let is = |answer: u64| answer > 0 && mark.is_some_and(|mark| mark == self.mark(answer));
        let has_it = is(self.answers);
        let begins = !has_it && !is(self.had);
        if has_it {
            self.had = self.answers;
        }
        for (card, book) in std::mem::take(&mut self.said) {
            match book {
                Some(book) if has_it => {
                    self.books.insert(card, Held { sure: true, ..book });
                }
                // (it may have come all the same)
                Some(book) => {
                    self.books.entry(card).or_insert(Held { sure: false, ..book });
                }
                None if has_it => {
                    self.books.remove(&card);
                }
                None => {}
            }
        }
        if begins {
            self.begin();
        }
    }

    /// All is said again: what it holds is kept, to say what is gone.
    fn begin(&mut self) {
        self.run = uuid::Uuid::new_v4().simple().to_string()[..8].into();
        (self.answers, self.had) = (0, 0);
        for book in self.books.values_mut() {
            book.sure = false;
        }
    }

    fn has(&self, card: &str) -> bool {
        self.books.contains_key(card) || self.said.iter().any(|(said, book)| said == card && book.is_some())
    }
}

/// What the Kobos were given, read from the data folder the first time it is needed.
#[derive(Default)]
pub struct Kept(HashMap<String, Given>);

impl Kept {
    fn path(data: &Path, key: &str) -> PathBuf {
        data.join(GIVEN_DIR).join(format!("{}.json", print_of(&[key])))
    }

    /// What this Kobo was given. A damaged file is begun again; one that cannot be read just now is an
    /// error: it would be written over.
    fn of(&mut self, data: &Path, key: &str, token: &str) -> AppResult<&mut Given> {
        if !self.0.contains_key(key) {
            let given = match fs::read(Kept::path(data, key)) {
                Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
                Err(error) if error.kind() == ErrorKind::NotFound => Given::default(),
                Err(error) => return Err(error.into()),
            };
            self.0.insert(key.into(), given);
        }
        let given = self.0.get_mut(key).expect("just read");
        if given.token != token {
            given.heard(None);
            given.token = token.into();
            given.refused.clear();
        }
        Ok(given)
    }

    /// Writes it. When it cannot be, it is let go of: what is on the disk is read again.
    fn write(&mut self, data: &Path, key: &str) -> AppResult<()> {
        let written = serde_json::to_vec(&self.0.get(key)).map_err(std::io::Error::from).and_then(|bytes| {
            fs::create_dir_all(data.join(GIVEN_DIR))?;
            durable::write(&Kept::path(data, key), &bytes)
        });
        if written.is_err() {
            self.0.remove(key);
        }
        Ok(written?)
    }
}

fn print_of(parts: &[&str]) -> String {
    let mut print = Sha256::new();
    for part in parts {
        print.update((part.len() as u64).to_le_bytes());
        print.update(part.as_bytes());
    }
    print.finalize().iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

// ---------------------------------------------------------------- A sync that stops before the books

/// What a Kobo asked since it began, until it has its books. It asks some ten things of its maker's
/// first, and gives all up at one it does not like: it says "failed" and not why, and nothing here
/// would say it either. So a sync that never reached the books is written in the journal, with what
/// it asked and what it was answered.
pub struct Trails {
    of: HashMap<String, Trail>,
    pub begins: Duration,
    /// One of them brought its maker's word, and the journal says so.
    account: bool,
}

impl Default for Trails {
    fn default() -> Trails {
        Trails { of: HashMap::new(), begins: BEGINS, account: false }
    }
}

#[derive(Default)]
struct Trail {
    asked: VecDeque<String>,
    /// How many calls came before those kept.
    before: usize,
    /// When it began; None once it has its books, or once it was written.
    since: Option<Instant>,
    /// Somebody waits to see whether it gets there.
    watched: bool,
    /// What was written last: the same is not written again.
    written: String,
}

impl Trails {
    /// Whether this call is the first to bring the word of the account at its maker's: it goes over
    /// the house's network in clear. (Those of `signed_in` are 32 letters without a dot.)
    pub fn brings_an_account(&mut self, request: &Request) -> bool {
        let theirs = request.header("authorization").and_then(|said| said.split_once(' ')).is_some_and(|(_, word)| word.len() != 32 || word.contains('.'));
        theirs && !std::mem::replace(&mut self.account, true)
    }

    /// A call of this Kobo's was answered, or refused.
    pub fn heard(&mut self, key: &str, request: &Request, status: u16) {
        let parts = request.parts();
        let trail = self.of.entry(key.into()).or_default();
        let what = parts.get(2..).unwrap_or_default();
        if matches!(what, ["v1", "affiliate" | "initialization"]) {
            // (one that begins again before it was written goes on: both times are read)
            if trail.since.is_none() {
                (trail.asked, trail.before) = (VecDeque::new(), 0);
            }
            trail.since = Some(Instant::now());
        }
        if trail.since.is_none() {
            return;
        }
        if what == ["v1", "library", "sync"] && status == 200 {
            trail.since = None;
            return;
        }
        trail.asked.push_back(format!("{}{} {status}", if request.method == "GET" { String::new() } else { format!("{} ", request.method) }, sort_of(what)));
        while trail.asked.len() > 1 && trail.asked.iter().map(|call| call.chars().count() + 2).sum::<usize>() > REMEMBERED {
            trail.asked.pop_front();
            trail.before += 1;
        }
    }

    /// A Kobo that began and that nobody waits for yet: whoever asks this does.
    fn unwatched(&mut self) -> Option<String> {
        let (key, trail) = self.of.iter_mut().find(|(_, trail)| trail.since.is_some() && !trail.watched)?;
        trail.watched = true;
        Some(key.clone())
    }

    /// How long this one still has; None when there is nothing more to wait for: it has its books, or
    /// it stopped, and the line to be written of it is given.
    fn left(&mut self, key: &str) -> (Option<Duration>, Option<String>) {
        let Some(trail) = self.of.get_mut(key) else { return (None, None) };
        let left = trail.since.map(|since| self.begins.saturating_sub(since.elapsed()));
        if let Some(left) = left.filter(|left| !left.is_zero()) {
            return (Some(left), None);
        }
        (trail.watched, trail.since) = (false, None);
        let before = if trail.before > 0 { format!("{} calls, then ", trail.before) } else { String::new() };
        let asked = format!("{before}{}", trail.asked.make_contiguous().join(", "));
        if left.is_none() || trail.written == asked {
            return (None, None);
        }
        trail.written.clone_from(&asked);
        // (what is seen, no more: whether it said "failed" is on its screen alone)
        (None, Some(format!("a Kobo called and got no list of books in the two minutes after. It asked: {asked}")))
    }

    /// The line written of the only Kobo there is, were its time over now.
    #[cfg(test)]
    pub fn over(&mut self) -> Option<String> {
        let begins = std::mem::replace(&mut self.begins, Duration::ZERO);
        let key = self.of.keys().next().cloned()?;
        let line = self.left(&key).1;
        self.begins = begins;
        line
    }

    #[cfg(test)]
    pub fn was_written(&self) -> bool {
        self.of.values().any(|trail| !trail.written.is_empty())
    }
}

/// What was asked, without what tells one book or one person from another.
fn sort_of(parts: &[&str]) -> String {
    let plain = |part: &&str| part.len() <= 24 && (matches!(*part, "v1" | "v2" | "v3") || part.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-'));
    parts.iter().take(6).map(|part| if plain(part) { *part } else { "…" }).collect::<Vec<_>>().join("/")
}

/// Waits for the Kobo that just began, if one did, and writes in the journal that it stopped.
pub fn watch(shared: &Arc<Shared>) {
    let Some(key) = lock(&shared.kobo_trails).unwatched() else { return };
    let (shared, watched) = (Arc::downgrade(shared), key.clone());
    let begun = std::thread::Builder::new().name("served-kobo".into()).spawn(move || {
        loop {
            let Some(shared) = shared.upgrade() else { return };
            let (left, stopped) = lock(&shared.kobo_trails).left(&watched);
            drop(shared);
            if let Some(line) = stopped {
                faults::note("served", &line);
            }
            let Some(left) = left else { return };
            std::thread::sleep(left);
        }
    });
    if let Err(error) = begun {
        faults::note("served", &format!("nobody waits for a Kobo, for want of a thread: {error}"));
    }
}

// ---------------------------------------------------------------- The answers

fn gives(value: &Value) -> Response {
    Response::new("application/json; charset=utf-8", value.to_string().into_bytes()).with("Cache-Control", "no-store")
}

fn with_status(status: u16, mut answer: Response) -> Response {
    answer.status = status;
    answer
}

/// Nothing: what a Kobo is told of all that Armarius has no answer to. (A refusal ends its sync.)
fn nothing() -> Response {
    gives(&json!({}))
}

/// `/kobo/<token>/…`, the token being this reader's.
pub fn answer(shared: &Shared, request: &Request, caller: &Caller) -> Response {
    let parts = request.parts();
    let method = if request.method == "HEAD" { "GET" } else { request.method.as_str() };
    let answered = match (method, &parts[2..]) {
        ("GET", ["v1", "initialization"]) => Ok(gives(&json!({ "Resources": addresses(caller) })).with("x-kobo-apitoken", "e30=")),
        // (one never paired, or put back to its first state, asks to be before it asks for its books)
        ("POST", ["v1", "auth", "device" | "refresh"] | ["v1", "user", "add-device"]) => Ok(signed_in(request)),
        ("GET", ["v1", "library", "sync"]) => what_is_new(shared, request, caller),
        ("GET", ["v1", "library", "tags"]) => Ok(gives(&json!([]))),
        // (the collections made on the Kobo stay there: their identity is all it waits for)
        ("POST", ["v1", "library", "tags"]) => Ok(with_status(201, gives(&json!(uuid::Uuid::new_v4().to_string())))),
        (_, ["v1", "library", "tags", ..]) => Ok(nothing()),
        ("GET", ["v1", "library", card, "metadata"]) => of_a_book(shared, caller, card, |book, _| gives(&json!([details(caller, book)]))),
        ("GET", ["v1", "library", card, "state"]) => of_a_book(shared, caller, card, |book, place| gives(&json!([state(&book.card, place)]))),
        ("PUT", ["v1", "library", card, "state"]) => take_state(shared, request, caller, card),
        ("DELETE", ["v1", "library", card]) => take_off(shared, caller, card),
        ("GET", ["v1", "user", "loyalty", "benefits"]) => Ok(gives(&json!({ "Benefits": {} }))),
        (_, ["v1", "analytics", "gettests"]) => Ok(gives(&json!({ "Result": "Success", "TestKey": request.header("x-kobo-userkey").unwrap_or_default(), "Tests": {} }))),
        ("GET", ["file", card]) => file(shared, request, caller, card),
        ("GET", ["cover", image, width, height, ..]) => cover(shared, request, caller, image, (width, height)),
        _ => Ok(nothing()),
    };
    answered.unwrap_or_else(|error| failed(&error))
}

/// The addresses and the settings the Kobo asks for first: the shop's own names for them, those of the
/// shop leading here. Its pages, its dictionaries and its updates are still its maker's.
fn addresses(caller: &Caller) -> Map<String, Value> {
    let known: Map<String, Value> = serde_json::from_str(include_str!("kobo-addresses.json")).expect("a list of addresses");
    let ours = caller.address("");
    let mut all: Map<String, Value> = known
        .into_iter()
        .map(|(name, value)| {
            let value = value.as_str().and_then(|value| value.strip_prefix(SHOP)).map(|rest| Value::from(format!("{ours}{rest}"))).unwrap_or(value);
            (name, value)
        })
        .collect();
    let picture = format!("{ours}/cover/{{ImageId}}/{{Width}}/{{Height}}");
    all.insert("library_sync".into(), format!("{ours}/v1/library/sync").into());
    all.insert("image_host".into(), caller.at.clone().into());
    all.insert("image_url_template".into(), format!("{picture}/image.jpg").into());
    all.insert("image_url_quality_template".into(), format!("{picture}/{{Quality}}/{{IsGreyscale}}/image.jpg").into());
    // (see `of_highlights`)
    all.insert("reading_services_host".into(), caller.at.clone().into());
    all
}

/// The Kobo's account is its maker's: Armarius knows none, and gives back words that open nothing.
fn signed_in(request: &Request) -> Response {
    let said: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    let word = || uuid::Uuid::new_v4().simple().to_string();
    gives(&json!({ "AccessToken": word(), "RefreshToken": word(), "TokenType": "Bearer", "TrackingId": uuid::Uuid::new_v4().to_string(), "UserKey": said["UserKey"].as_str().unwrap_or_default() }))
}

/// The calls a Kobo makes for its highlights: at an address of their own, without its token. An answer
/// of "none" would erase those it holds, so it is told that nothing changed since the last time, and
/// what it sends is left unread. Only while a Kobo syncs. Whether a book is in the library is said
/// only where a Kobo called from in the last day; anybody else is told what a Kobo is told of a book
/// that is not here. (They are not asked the password: a Kobo that opens a book before its first
/// sync of the day would be refused, and nobody knows what it then does with its highlights.)
pub fn of_highlights(shared: &Shared, request: &Request, from: IpAddr) -> Option<Response> {
    let parts = request.parts();
    let is_one = matches!(parts.as_slice(), ["api", "v3", "content", ..] | ["api", "UserStorage", ..]);
    if !is_one || !kobo_sync::any(&shared.data) {
        return None;
    }
    Some(match (request.method.as_str(), parts.as_slice()) {
        ("GET" | "HEAD", ["api", "v3", "content", _, "annotations"]) => with_status(304, Response::new("application/json; charset=utf-8", Vec::new()).with("ETag", "W/\"0\"")),
        ("POST", ["api", "v3", "content", "checkforchanges"]) => gives(&json!([])),
        ("PATCH", ["api", "v3", "content", card, "annotations"]) => {
            // (those of a book of its maker's are kept by the Kobo until they can go to its maker)
            let ours = shared.a_kobo_called(from) && shared.of_the_index(|| index::by_card_id(&shared.data, card)).is_ok_and(|found| found.is_some());
            if ours { with_status(204, Response::new("application/json; charset=utf-8", Vec::new())) } else { Response::says(503, "Armarius keeps no highlights.") }
        }
        ("GET" | "HEAD", ["api", "UserStorage", "Metadata"]) => gives(&json!({ "continuationToken": null, "metadata": [] })),
        _ => nothing(),
    })
}

// ---------------------------------------------------------------- The books

/// The open library: the one this Kobo's sync was turned on for, or none.
fn library_of(shared: &Shared, caller: &Caller) -> AppResult<PathBuf> {
    let library = shared.library()?;
    match read_marker(&library) {
        Some(marker) if marker.id == caller.synced.library => Ok(library),
        _ => Err(AppError::new("noLibrary", "")),
    }
}

/// Whether this name can be a part of the addresses a Kobo is given.
fn can_be_said(card: &str) -> bool {
    (1..=64).contains(&card.len()) && card.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The formats a KEPUB is made from, the KEPUB itself first. (A PDF's pages, which would have to be
/// made into text, are the user's to choose; a comic's have no text.)
fn sources() -> impl Iterator<Item = &'static str> {
    std::iter::once("KEPUB").chain(plan::SOURCES).filter(|format| *format != "PDF")
}

/// Asks the index, as long as it is of this Kobo's library: when another one was open, the folder is
/// chosen before it is read, and the index is the other's until then.
fn of_its_index<T>(shared: &Shared, caller: &Caller, ask: impl Fn() -> AppResult<T>) -> AppResult<T> {
    let is_its = || if index::holds(&shared.data, &caller.synced.library) { Ok(()) } else { Err(AppError::new("searchNotReady", "")) };
    shared.of_the_index(|| {
        is_its()?;
        let answer = ask()?;
        // (another library may have been read meanwhile)
        is_its()?;
        Ok(answer)
    })
}

/// Whether the library may still have this book, which its index does not list: a card that could not
/// be read leaves the index until the next reading. It is gone once its folder has no card, or another
/// book's.
fn may_be_there(library: &Path, folder: &str, card: &str) -> bool {
    let dir = library.join(folder);
    match fs::symlink_metadata(dir.join(CARD_FILE)) {
        Err(error) => error.kind() != ErrorKind::NotFound,
        Ok(_) => Card::read(&dir).map_or(true, |found| found.id == card),
    }
}

/// Whose this Kobo is; an error when that cannot be known now: it asks again.
fn whose(library: &Path, caller: &Caller) -> AppResult<Whose> {
    Ok(shelf::owner_now(library, caller.key)?.unwrap_or(Whose::Nobody))
}

/// The books this Kobo is to have, those it took off among them; and the cards of all the library's.
fn wanted(shared: &Shared, library: &Path, caller: &Caller, whose: &Whose, given: &Given, now: i64) -> AppResult<(Vec<Seen>, HashSet<String>)> {
    let (all, on_shelf) = of_its_index(shared, caller, || {
        let on_shelf = caller.synced.shelf.as_deref().map(|shelf| shelves::books_on(library, &shared.data, whose, shelf, now)).transpose()?;
        Ok((index::seen(&shared.data, None)?, on_shelf))
    })?;
    let on_shelf: Option<Option<HashSet<i64>>> = on_shelf.map(|books| books.map(|books| books.into_iter().collect()));
    let is_wanted = |book: &Seen| match &on_shelf {
        None => true,
        Some(Some(books)) => books.contains(&book.id),
        // (a shelf that is no more takes nothing away: the user chooses another)
        Some(None) => given.books.contains_key(&book.card),
    };
    let listed = all.iter().map(|book| book.card.clone()).collect();
    let wanted = all.into_iter().filter(|book| can_be_said(&book.card) && is_wanted(book) && sources().any(|format| book.formats.iter().any(|has| has == format))).collect();
    Ok((wanted, listed))
}

/// A book as it is told of.
struct Book {
    card: Card,
    dir: PathBuf,
    /// The format and the file its KEPUB is, or is made from.
    from: &'static str,
    file: files::Given,
    /// When its cover was written.
    cover: Option<i64>,
}

/// The book, with the reading of whose the Kobo is.
fn read_book(library: &Path, whose: &Whose, seen: &Seen) -> AppResult<Option<Book>> {
    let dir = library.join(&seen.folder);
    let card = people::said_by(library, whose, Card::read(&dir)?)?;
    let mut there = files::of_the_book(&dir, &card);
    let best = sources().find_map(|format| there.iter().position(|file| file.format == format).map(|at| (format, at)));
    let Some((from, at)) = best.filter(|_| card.id == seen.card) else { return Ok(None) };
    let file = there.swap_remove(at);
    Ok(Some(Book { cover: seen.times.1.filter(|_| files::has_cover(&dir)), card, dir, from, file }))
}

impl Book {
    /// The name its cover is asked by: the Kobo keeps a cover by it, and never asks for that one again.
    fn picture(&self) -> String {
        format!("{}-{:x}", self.card.id, self.cover.unwrap_or_default())
    }
}

/// `GET v1/library/sync`: what is new, changed and gone since the answer whose mark the Kobo gives.
fn what_is_new(shared: &Shared, request: &Request, caller: &Caller) -> AppResult<Response> {
    let now = crate::now_secs();
    let library = library_of(shared, caller)?;
    match kobo_sync::note_asked(&shared.data, caller.key, &caller.at, now) {
        Ok(()) => (shared.tell)(Told::Readers),
        Err(error) => faults::note_error("served", &error),
    }
    let mut kept = lock(&shared.kobo);
    let given = kept.of(&shared.data, caller.key, &caller.synced.token)?;
    given.heard(request.header("x-kobo-synctoken"));
    let whose = whose(&library, caller)?;
    let (wanted, listed) = wanted(shared, &library, caller, &whose, given, now)?;
    let names: HashSet<&str> = wanted.iter().map(|book| book.card.as_str()).collect();
    // (off the shelf, a book may be put on it again: it is given again)
    given.refused.retain(|card| names.contains(card.as_str()) || !listed.contains(card));

    // (one whose marks are in a file of theirs: a book they read has a card that did not change)
    let theirs = if let Whose::Other(person) = &whose { Some(people::marks_of(&library, person)?) } else { None };
    // (nobody's: nothing is known of what was read, and what it was told stays told. Else it would be told all of it again, over what it says itself since)
    let nobodys = whose == Whose::Nobody;
    let first = if whose == Whose::First && people::were_any(&library)? { people::FIRST } else { "" };
    let print = |card: &str, held: Option<&Held>| match (&theirs, held) {
        (Some(marks), _) => marks.print(card),
        (None, Some(held)) if nobodys => held.said.clone(),
        (None, _) => first.to_string(),
    };
    let (mut entries, mut said, mut more) = (Vec::new(), Vec::new(), false);
    let until = Instant::now() + LOOKS;
    // (a card that could not be read, in a folder renamed since, may be of any book not listed)
    let unread = !index::strays_found(&shared.data)?.unreadable.is_empty();
    let left = given.books.iter().filter(|(card, _)| !names.contains(card.as_str()));
    for (card, _) in left.filter(|(card, held)| listed.contains(*card) || !(unread || may_be_there(&library, &held.folder, card))) {
        if said.len() == PIECE {
            more = true;
            break;
        }
        entries.push(gone(card, now));
        said.push((card.clone(), None));
    }
    if !said.is_empty() {
        // (its disk unplugged meanwhile, every folder would look gone)
        library_of(shared, caller)?;
    }
    for seen in wanted.iter().filter(|book| !given.refused.contains(&book.card)) {
        let held = given.books.get(&seen.card).filter(|held| held.sure);
        if held.is_some_and(|held| held.times == seen.times && held.said == print(&seen.card, Some(held))) {
            if let Some(held) = given.books.get_mut(&seen.card).filter(|held| held.folder != seen.folder) {
                held.folder.clone_from(&seen.folder);
            }
            continue;
        }
        if said.len() == PIECE || Instant::now() >= until {
            more = true;
            break;
        }
        // (a card that cannot be read now, a sync tool holding it, is for the next time)
        let Ok(Some(book)) = read_book(&library, &whose, seen) else { continue };
        let details = details(caller, &book);
        let read = marks::is_read(&book.card) || (nobodys && held.is_some_and(|held| held.read));
        let is = Held { times: seen.times, folder: seen.folder.clone(), mark: mark_of(&book), said: print(&seen.card, held), read, sure: true };
        let place = given.places.get(&seen.card);
        match held {
            None => entries.push(json!({ "NewEntitlement": { "BookEntitlement": entitlement(&book.card, now, false), "BookMetadata": details, "ReadingState": state(&book.card, place) } })),
            Some(held) => {
                let (other, read) = (held.mark != is.mark, is.read && !held.read);
                if other {
                    entries.push(json!({ "ChangedProductMetadata": { "BookMetadata": details } }));
                }
                if read {
                    entries.push(json!({ "ChangedReadingState": { "ReadingState": state(&book.card, place) } }));
                }
                if !other && !read {
                    // (its card was written for something a Kobo is not told)
                    given.books.insert(seen.card.clone(), is);
                    continue;
                }
            }
        }
        said.push((seen.card.clone(), Some(is)));
    }
    given.answers += 1;
    given.said = said;
    let mark = given.mark(given.answers);
    kept.write(&shared.data, caller.key)?;
    let answer = gives(&Value::Array(entries)).with("x-kobo-synctoken", mark);
    Ok(if more { answer.with("x-kobo-sync", "continue") } else { answer })
}

/// The book of this card, given to this Kobo or to be: nothing else is said of the library.
fn found(shared: &Shared, caller: &Caller, card: &str) -> AppResult<Option<(PathBuf, Seen, Option<Value>)>> {
    let library = library_of(shared, caller)?;
    let mut kept = lock(&shared.kobo);
    let given = kept.of(&shared.data, caller.key, &caller.synced.token)?;
    let place = given.places.get(card).cloned();
    let seen = if given.has(card) {
        of_its_index(shared, caller, || index::seen(&shared.data, Some(card)))?.pop()
    } else {
        wanted(shared, &library, caller, &whose(&library, caller)?, given, crate::now_secs())?.0.into_iter().find(|book| book.card == card)
    };
    Ok(seen.map(|seen| (library, seen, place)))
}

fn of_a_book(shared: &Shared, caller: &Caller, card: &str, say: impl Fn(&Book, Option<&Value>) -> Response) -> AppResult<Response> {
    let Some((library, seen, place)) = found(shared, caller, card)? else { return Ok(nothing()) };
    Ok(read_book(&library, &whose(&library, caller)?, &seen)?.map_or_else(nothing, |book| say(&book, place.as_ref())))
}

/// `DELETE v1/library/<book>`: it is not given again, until it leaves the shelf and comes back. The
/// library keeps it.
fn take_off(shared: &Shared, caller: &Caller, card: &str) -> AppResult<Response> {
    let mut kept = lock(&shared.kobo);
    let given = kept.of(&shared.data, caller.key, &caller.synced.token)?;
    if given.has(card) {
        given.books.remove(card);
        given.said.retain(|(said, _)| said != card);
        given.refused.insert(card.into());
        kept.write(&shared.data, caller.key)?;
    }
    Ok(with_status(204, Response::new("application/json; charset=utf-8", Vec::new())))
}

// ---------------------------------------------------------------- What is said of a book

/// When the book entered the library.
fn added(card: &Card) -> String {
    moment(card.added.as_deref()).unwrap_or_else(|| iso(0))
}

/// A date as a Kobo writes it, in whole seconds of the world's time.
fn moment(date: Option<&str>) -> Option<String> {
    let date = date?;
    secs_of(date).or_else(|| secs_of(&format!("{date}T00:00:00Z"))).map(iso)
}

fn entitlement(card: &Card, now: i64, gone: bool) -> Value {
    json!({
        "Accessibility": "Full", "ActivePeriod": { "From": iso(now) }, "Created": added(card), "CrossRevisionId": card.id, "Id": card.id,
        "IsHiddenFromArchive": false, "IsLocked": false, "IsRemoved": gone, "LastModified": iso(now), "OriginCategory": "Imported",
        "RevisionId": card.id, "Status": if gone { "Deleted" } else { "Active" },
    })
}

/// A book that is no longer for this Kobo.
fn gone(id: &str, now: i64) -> Value {
    let card = Card { id: id.into(), ..Default::default() };
    let names = json!({ "CoverImageId": id, "CrossRevisionId": id, "EntitlementId": id, "RevisionId": id, "Title": "", "WorkId": id });
    json!({ "ChangedEntitlement": { "BookEntitlement": entitlement(&card, now, true), "BookMetadata": names } })
}

fn details(caller: &Caller, book: &Book) -> Value {
    let card = &book.card;
    let mut said = json!({
        "Categories": [NO_SUBJECT],
        "ContributorRoles": card.authors.iter().map(|name| json!({ "Name": name })).collect::<Vec<_>>(),
        "Contributors": card.authors,
        "CoverImageId": book.picture(),
        "CrossRevisionId": card.id,
        "CurrentDisplayPrice": { "CurrencyCode": "USD", "TotalAmount": 0 },
        "CurrentLoveDisplayPrice": { "TotalAmount": 0 },
        "Description": summary(card),
        "DownloadUrls": [{ "DrmType": "None", "Format": "KEPUB", "Platform": "Generic", "Size": book.file.size, "Url": caller.address(&format!("/file/{}", card.id)) }],
        "EntitlementId": card.id,
        "ExternalIds": [],
        "Genre": NO_SUBJECT,
        "IsEligibleForKoboLove": false,
        "IsInternetArchive": false,
        "IsPreOrder": false,
        "IsSocialEnabled": true,
        "Language": bookfile::language_short(card.language()).unwrap_or_else(|| "en".into()),
        "PhoneticPronunciations": {},
        "Publisher": { "Imprint": "", "Name": card.publisher.as_deref().unwrap_or_default() },
        "RevisionId": card.id,
        "Title": card.title,
        "WorkId": card.id,
    });
    if let Some(published) = moment(card.published.as_deref()) {
        said["PublicationDate"] = published.into();
    }
    if let Some(isbn) = card.identifiers.get("isbn") {
        said["Isbn"] = isbn.as_str().into();
    }
    if let Some(series) = card.series.as_ref().filter(|series| !series.name.is_empty()) {
        // (the shop has an identity for each series: here, one its name gives)
        let mut print = [0u8; 16];
        print.copy_from_slice(&Sha256::digest(series.name.as_bytes())[..16]);
        said["Series"] = json!({ "Id": uuid::Builder::from_random_bytes(print).into_uuid().to_string(), "Name": series.name });
        if let Some(number) = series.index {
            said["Series"]["Number"] = number.to_string().into();
            said["Series"]["NumberFloat"] = number.into();
        }
    }
    said
}

/// The summary, its paragraphs kept and nothing else of its page.
fn summary(card: &Card) -> String {
    let text = card.description.as_deref().map(bookfile::plain).unwrap_or_default();
    let lines: Vec<String> = text.lines().map(str::trim).filter(|line| !line.is_empty()).map(|line| html_escape::encode_text(line).into_owned()).collect();
    if lines.is_empty() { " ".into() } else { lines.join("<br/>") }
}

/// A print of what a Kobo is told of a book: another one, and it is told again.
fn mark_of(book: &Book) -> String {
    // (its addresses are left out: this computer may have another tomorrow)
    let nobody = Synced::default();
    let mut said = details(&Caller { key: "", synced: &nobody, at: String::new() }, book);
    said["DownloadUrls"] = Value::Null;
    print_of(&[&said.to_string()])
}

/// How far a book was read. A Kobo keeps the later of what it knows and what it is told, block by
/// block: each says the day it is truly of.
fn state(card: &Card, place: Option<&Value>) -> Value {
    let reading = card.reading.as_ref();
    let changed = card.changed.get("reading").map(String::as_str);
    let read_on = |reading: &Reading| moment(reading.date.as_deref()).or_else(|| moment(changed));
    let (status, when) = match reading {
        // (marked in Armarius for a day gone by, it is news of today)
        Some(reading) if marks::is_read(card) => ("Finished", read_on(reading).max(moment(changed))),
        Some(reading) if reading.status == "reading" => ("Reading", read_on(reading)),
        _ => ("ReadyToRead", None),
    };
    let when = when.unwrap_or_else(|| added(card));
    let begun = u8::from(status != "ReadyToRead");
    let mut mark = json!({ "LastModified": when });
    if let Some(percent) = reading.filter(|_| status == "Reading").and_then(|reading| reading.percent) {
        mark["ProgressPercent"] = percent.into();
    }
    // (the place the Kobo said, as long as nobody read further elsewhere since)
    if let Some(place) = place.filter(|place| status == "Finished" || place["ProgressPercent"].as_f64().map(|percent| percent.round()) == mark["ProgressPercent"].as_f64()) {
        mark = place.clone();
    }
    json!({
        "Created": added(card), "CurrentBookmark": mark, "EntitlementId": card.id, "LastModified": when, "PriorityTimestamp": when,
        "Statistics": { "LastModified": when }, "StatusInfo": { "LastModified": when, "Status": status, "TimesStartedReading": begun },
    })
}

// ---------------------------------------------------------------- What a Kobo says was read

/// `PUT v1/library/<book>/state`
fn take_state(shared: &Shared, request: &Request, caller: &Caller, card: &str) -> AppResult<Response> {
    let sent: Value = serde_json::from_slice(&request.body).unwrap_or_default();
    let done = json!({ "Result": "Success" });
    let mut taken = gives(&json!({
        "RequestResult": "Success",
        "UpdateResults": [{ "CurrentBookmarkResult": done, "EntitlementId": card, "StatisticsResult": done, "StatusInfoResult": done }],
    }));
    let Some(said) = sent["ReadingStates"].as_array().and_then(|all| all.first()) else { return Ok(Response::says(400, "This is not what was read of a book.")) };
    // (a book of its maker's, say)
    let Some((library, seen, _)) = found(shared, caller, card)? else { return Ok(taken) };
    let now = crate::now_secs();
    let place = said["CurrentBookmark"].as_object().map(|said| place_of(said, now));
    let percent = place.as_ref().and_then(|place| place["ProgressPercent"].as_f64()).map(|percent| percent.round() as u8);
    let said_of = shelf::owner_now(&library, caller.key)?;
    let whose = said_of.clone().unwrap_or(Whose::Nobody);
    let known = Card::read(&library.join(&seen.folder)).and_then(|card| people::said_by(&library, &whose, card)).ok();
    let reading = known.as_ref().and_then(|card| card.reading.as_ref());
    // (none said, the one known stays)
    let percent = percent.or_else(|| reading?.percent);
    // (a Kobo's clock that is ahead does not date it after today)
    let when = said["StatusInfo"]["LastModified"]
        .as_str()
        .and_then(secs_of)
        .into_iter()
        .chain(place.as_ref().and_then(|place| place["LastModified"].as_str()).and_then(secs_of))
        .max()
        .unwrap_or(now)
        .min(now);
    let first = earliest(known.as_ref());
    let read = match said["StatusInfo"]["Status"].as_str() {
        // (its place is then the first page's again)
        Some("Finished") => Some(ReadState { status: "read", percent: None, date: Some(iso(when)) }),
        Some("Reading") => Some(ReadState { status: "reading", percent, date: Some(iso(when)) }),
        // (said of every book not opened)
        _ => None,
    }
    // (finished is news of a book being read, whatever its day; not of one marked not read since)
    .filter(|read| (read.status == "read" && reading.is_some()) || !is_behind(known.as_ref(), read.percent, when))
    // (a day that cannot be is not written: it was read, and today is when that was said. A part read
    // of such a day does not take up again a book set aside: nothing says it came after)
    .filter(|read| when >= first || read.status == "read" || known.as_ref().is_none_or(|card| card.aside.is_none()))
    .map(|read| if when < first { ReadState { date: Some(iso(now)), ..read } } else { read });
    if said_of.is_none() && read.as_ref().is_some_and(|read| read.status == "read") {
        // (it says so once: refused, it says it again, by when the user may have said whose it is. For
        // someone who was removed it is taken, and written nowhere)
        return Err(AppError::new("personMissing", caller.key));
    }
    if let Some(read) = &read {
        match shelf::take_reading_from_afar(&library, &shared.data, &whose, &caller.synced.name, seen.id, read, now)? {
            Taken::Nothing => {}
            Taken::Written { .. } => {
                taken.wrote = Some(seen.id);
                (shared.tell)(Told::Books(vec![seen.id]));
            }
            Taken::Refused(error) => return Err(error),
        }
    }
    let mut kept = lock(&shared.kobo);
    let given = kept.of(&shared.data, caller.key, &caller.synced.token)?;
    let mut changed = false;
    if let Some(place) = place.filter(|place| place.to_string().len() <= PLACE) {
        changed = given.places.get(card) != Some(&place);
        given.places.insert(card.into(), place);
    }
    if read.is_some_and(|read| read.status == "read") {
        // (told by the Kobo itself: it is not told of it again, nor by the answer it has not confirmed)
        let said = given.said.iter_mut().filter(|(name, _)| name == card).filter_map(|(_, held)| held.as_mut());
        for book in said.chain(given.books.get_mut(card)).filter(|book| !book.read) {
            (book.read, changed) = (true, true);
        }
    }
    if changed {
        kept.write(&shared.data, caller.key)?;
    }
    Ok(taken)
}

/// The first moment a Kobo's word on this book can be of: the book came from here.
fn earliest(card: Option<&Card>) -> i64 {
    moment(card.and_then(|card| card.added.as_deref())).as_deref().and_then(secs_of).map_or_else(|| secs_of(FIRST_KOBO).unwrap_or_default(), |added| added - OFF)
}

/// Whether the card knows better than this part read: it was read elsewhere since, or marked not read;
/// or the Kobo has only opened it at its first page.
fn is_behind(card: Option<&Card>, percent: Option<u8>, when: i64) -> bool {
    let Some(card) = card else { return false };
    let known = match &card.reading {
        Some(reading) if percent == Some(0) && reading.percent.is_some_and(|known| known > 0) => return true,
        Some(reading) => reading.date.as_ref(),
        None => card.changed.get("reading"),
    };
    moment(known.map(String::as_str)).and_then(|known| secs_of(&known)).is_some_and(|known| when < known)
}

/// The place in a book, what is known of it and nothing else, as it is given back.
fn place_of(said: &Map<String, Value>, now: i64) -> Value {
    let when = said.get("LastModified").and_then(Value::as_str).and_then(secs_of).unwrap_or(now).min(now);
    let mut place = json!({ "LastModified": iso(when) });
    for name in ["ProgressPercent", "ContentSourceProgressPercent"] {
        if let Some(percent) = said.get(name).filter(|percent| percent.as_f64().is_some_and(|percent| (0.0..=100.0).contains(&percent))) {
            place[name] = percent.clone();
        }
    }
    if let Some(at) = said.get("Location").and_then(Value::as_object) {
        place["Location"] = ["Source", "Type", "Value"].into_iter().filter_map(|name| Some((name.to_string(), Value::from(at.get(name)?.as_str()?)))).collect::<Map<_, _>>().into();
    }
    place
}

// ---------------------------------------------------------------- The files and the covers

/// `/kobo/<token>/file/<book>`: its KEPUB, made when it has none.
fn file(shared: &Shared, request: &Request, caller: &Caller, card: &str) -> AppResult<Response> {
    let Some((library, seen, _)) = found(shared, caller, card)? else { return Ok(super::not_there()) };
    let Some(book) = read_book(&library, &Whose::First, &seen)? else { return Ok(super::not_there()) };
    let path = if book.from == "KEPUB" { book.file.path.clone() } else { made(&shared.data, &book)? };
    Ok(Response::file(File::open(path)?, "application/epub+zip", request)?.with("Cache-Control", "private, no-cache"))
}

/// The KEPUB made of this book, in the data folder: the library is not written. It is kept a while: a
/// Kobo that lost the network asks for the rest of it.
fn made(data: &Path, book: &Book) -> AppResult<PathBuf> {
    /// One at a time: a large book takes memory.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = lock(&ONE);
    let about = fs::metadata(&book.file.path)?;
    let time = about.modified().ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |since| since.as_nanos());
    let dir = data.join(FILES_DIR);
    let target = dir.join(format!("{}.kepub.epub", print_of(&[&book.card.id, book.from, &book.file.path.to_string_lossy(), &format!("{time}-{}", about.len())])));
    if target.is_file() {
        return Ok(target);
    }
    let work = data.join("convert-work").join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&work)?;
    fs::create_dir_all(&dir)?;
    let part = work.join("made.kepub.epub");
    let done = convert::make_apart(&book.dir, &book.card, &book.file.path, book.from, "KEPUB", &part, &work).and_then(|()| Ok(durable::rename(&part, &target)?));
    let _ = fs::remove_dir_all(&work);
    match done {
        Ok(()) => {
            let_go(&dir, &target);
            Ok(target)
        }
        // (a Kobo reads an EPUB too, its highlights apart)
        Err(error) if book.from == "EPUB" => {
            faults::note_error("served", &error);
            Ok(book.file.path.clone())
        }
        Err(error) => Err(error),
    }
}

/// Lets go of the files made first, past what is kept; never of this one.
fn let_go(dir: &Path, but: &Path) {
    let mut made: Vec<(std::time::SystemTime, u64, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.metadata().ok().filter(fs::Metadata::is_file).and_then(|about| Some((about.modified().ok()?, about.len(), entry.path()))))
        .filter(|(_, _, path)| path != but)
        .collect();
    made.sort_by(|a, b| b.cmp(a));
    let (mut count, mut bytes) = (1, fs::metadata(but).map_or(0, |about| about.len()));
    for (_, size, path) in made {
        count += 1;
        bytes += size;
        if count > MADE || bytes > MADE_BYTES {
            let _ = fs::remove_file(path);
        }
    }
}

/// `/kobo/<token>/cover/<book>-<version>/<width>/<height>/…`: no larger than it is asked, for an
/// e-reader takes its time to bring a picture down.
fn cover(shared: &Shared, request: &Request, caller: &Caller, image: &str, size: (&str, &str)) -> AppResult<Response> {
    let card = image.rsplit_once('-').map_or(image, |(card, _)| card);
    let asked = |said: &str| said.parse::<u32>().ok().filter(|said| *said > 0).map(|said| said.min(TALLEST));
    let (Some(width), Some(height)) = (asked(size.0), asked(size.1)) else { return Ok(super::not_there()) };
    let Some((library, seen, _)) = found(shared, caller, card)? else { return Ok(super::not_there()) };
    let dir = library.join(&seen.folder);
    if !files::has_cover(&dir) {
        return Ok(super::not_there());
    }
    if height <= THUMB {
        return files::thumb(shared, request, card);
    }
    let picture = convert::bounds::cover_file_smaller(&dir.join(COVER_FILE), Some(height))?.image;
    let picture = if picture.width() > width || picture.height() > height { picture.resize(width, height, image::imageops::FilterType::Triangle) } else { picture };
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85).encode_image(&picture.to_rgb8()).map_err(|error| AppError::new("badCover", error))?;
    Ok(Response::new("image/jpeg", bytes).with("Cache-Control", "private, no-cache"))
}

#[cfg(test)]
impl Kept {
    /// As when the application begins.
    pub fn forget(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_made_are_kept_so_many() {
        let dir = std::env::temp_dir().join(format!("armarius-kobo-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for n in 0..MADE + 10 {
            let file = File::create(dir.join(format!("{n}"))).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(n as u64)).unwrap();
        }
        // (the one just given stays, though its date is the oldest)
        let_go(&dir, &dir.join("0"));
        let left = |n: usize| dir.join(format!("{n}")).is_file();
        assert_eq!((fs::read_dir(&dir).unwrap().count(), left(0), left(1), left(MADE + 9)), (MADE, true, false, true));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_book_that_cannot_be_an_address_is_not_said() {
        assert!(can_be_said("00000000-0000-4000-8000-000000000001") && can_be_said("a"));
        assert!(!can_be_said("") && !can_be_said("a/b") && !can_be_said("é") && !can_be_said(&"a".repeat(65)));
    }
}
