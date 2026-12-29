//! KOReader's progress, between its devices: the calls of its own sync server
//! (`koreader-sync-server`), read in its source and in KOReader's (docs/NETWORK.md, "What is known of
//! each caller"). KOReader says where a book was left; it is told where another device left it.
//!
//! What is said is kept in the data folder, a place for a document and a user name, the last one
//! said. When the document is a file this server gave, the part read is written on the book's card
//! too, by the road an e-reader's takes (`device::shelf`): nothing else of the library is written.
//!
//! A caller is known by the password's MD5, which is what KOReader sends (`guard`), in place of the
//! password itself.

use super::http::{Request, Response};
use super::{Shared, Told, lock};
use crate::device::shelf::{self, ReadState, Taken};
use crate::error::AppResult;
use crate::folder::card::iso;
use crate::folder::index;
use crate::folder::people::{self, Whose};
use crate::{durable, faults};
use md5::{Digest, Md5};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

/// The places and the prints kept at most; past that, the oldest goes.
const PLACES: usize = 5_000;
/// The places one name keeps: past that, its own oldest goes, and nobody else's.
const OF_A_NAME: usize = 1_000;
const BOOKS: usize = 20_000;
/// The longest a name, a document and a place may be. KOReader's are 32 letters and some hundred.
const NAME: usize = 200;
const WHERE: usize = 1_024;
/// The books one file is remembered for at most.
const TWINS: usize = 8;

const PLACES_FILE: &str = "kosync-places.json";
const BOOKS_FILE: &str = "kosync-books.json";

/// Where a document was left, as the device said it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Place {
    /// The part of the book, 0 to 1.
    percentage: f64,
    /// In KOReader's own words: a path in the page, or a page's number.
    progress: String,
    device: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device_id: Option<String>,
    /// When it was said, in seconds: this computer's clock, never the device's.
    timestamp: i64,
}

/// A file this server gave: the books it is the file of, the first taken first. (The same file may
/// be in two books.)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Book {
    cards: Vec<String>,
    at: i64,
}

/// User name → document → its place.
type Places = BTreeMap<String, BTreeMap<String, Place>>;
/// KOReader's print of a file → its book.
type Books = BTreeMap<String, Book>;

/// What is kept, read from the data folder the first time it is needed.
#[derive(Default)]
pub struct Kept {
    places: Option<Places>,
    books: Option<Books>,
}

/// What a file of the data folder holds: nothing when it is not there or is damaged. One that cannot
/// be read just now is an error: it would be written over.
fn read<'a, T: Default + DeserializeOwned>(held: &'a mut Option<T>, path: &Path) -> AppResult<&'a mut T> {
    if held.is_none() {
        *held = Some(match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(error) if error.kind() == ErrorKind::NotFound => T::default(),
            Err(error) => return Err(error.into()),
        });
    }
    Ok(held.as_mut().expect("just read"))
}

/// Writes what is held. When it cannot, it is let go of: what is on the disk is read again.
fn write<T: Serialize>(held: &mut Option<T>, path: &Path) -> AppResult<()> {
    let written = serde_json::to_vec(held).map_err(std::io::Error::from).and_then(|bytes| durable::write(path, &bytes));
    if written.is_err() {
        *held = None;
    }
    Ok(written?)
}

impl Kept {
    fn place(&mut self, data: &Path, user: &str, document: &str) -> AppResult<Option<Place>> {
        Ok(read(&mut self.places, &data.join(PLACES_FILE))?.get(user).and_then(|documents| documents.get(document)).cloned())
    }

    fn keep_place(&mut self, data: &Path, user: &str, document: &str, place: Place) -> AppResult<()> {
        let path = data.join(PLACES_FILE);
        let places = read(&mut self.places, &path)?;
        let own = places.entry(user.into()).or_default();
        own.insert(document.into(), place);
        while own.len() > OF_A_NAME {
            let Some(oldest) = own.iter().min_by_key(|(_, place)| place.timestamp).map(|(document, _)| document.clone()) else { break };
            own.remove(&oldest);
        }
        while places.values().map(BTreeMap::len).sum::<usize>() > PLACES {
            let oldest = places.iter().flat_map(|(user, documents)| documents.iter().map(move |(document, place)| (place.timestamp, user.clone(), document.clone()))).min();
            let Some((_, user, document)) = oldest else { break };
            if let Some(documents) = places.get_mut(&user) {
                documents.remove(&document);
            }
            places.retain(|_, documents| !documents.is_empty());
        }
        write(&mut self.places, &path)
    }

    fn cards_of(&mut self, data: &Path, print: &str) -> AppResult<Vec<String>> {
        Ok(read(&mut self.books, &data.join(BOOKS_FILE))?.get(print).map(|book| book.cards.clone()).unwrap_or_default())
    }

    fn keep_book(&mut self, data: &Path, print: String, card: &str, at: i64) -> AppResult<()> {
        let path = data.join(BOOKS_FILE);
        let books = read(&mut self.books, &path)?;
        let book = books.entry(print).or_insert(Book { cards: Vec::new(), at });
        if book.cards.len() >= TWINS || book.cards.iter().any(|known| known == card) {
            return Ok(());
        }
        book.cards.push(card.into());
        while books.len() > BOOKS {
            let Some(oldest) = books.iter().min_by_key(|(_, book)| book.at).map(|(print, _)| print.clone()) else { break };
            books.remove(&oldest);
        }
        write(&mut self.books, &path)
    }
}

// ---------------------------------------------------------------- The print of a file

/// KOReader's print of a file (`util.partialMD5`): the MD5 of 1,024 bytes taken at twelve places, 0
/// then 1,024 × 4ⁿ, as far as the file goes. The device makes it of the file it took from here, and
/// names the book by it. (One told to name its books by their file's name sends another: its place
/// is kept, and is on no card, since two books can have one name.)
fn print_of(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    let mut md5 = Md5::new();
    for at in std::iter::once(0).chain((0..=10).map(|n| 1024u64 << (2 * n))).take_while(|at| *at < size) {
        file.seek(SeekFrom::Start(at))?;
        let mut sample = Vec::with_capacity(1024);
        file.by_ref().take(1024).read_to_end(&mut sample)?;
        md5.update(&sample);
    }
    Ok(hex(&md5.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Remembers that this file of this book was given: a KOReader may say how far it was read. The file
/// is given whatever becomes of it.
pub fn note_given(shared: &Shared, path: &Path, card: &str) {
    let on = shared.settings.read().is_ok_and(|settings| settings.koreader);
    if !on {
        return;
    }
    let kept = print_of(path).map_err(Into::into).and_then(|print| lock(&shared.kosync).keep_book(&shared.data, print, card, crate::now_secs()));
    if let Err(error) = kept {
        faults::note_error("served", &error);
    }
}

// ---------------------------------------------------------------- Who calls

/// Whether this is one of KOReader's calls.
pub fn asked(request: &Request) -> bool {
    request.parts().first() == Some(&"kosync")
}

/// The one call that gives its password in what it sends, not in its head: "Register".
pub fn registers(request: &Request) -> bool {
    request.method == "POST" && request.parts() == ["kosync", "users", "create"]
}

/// What stands for the password in this call: its MD5, as KOReader makes it.
pub fn key_of(request: &Request) -> Option<String> {
    let key = if registers(request) { sent(request).ok()?.get("password")?.as_str()?.to_string() } else { request.header("x-auth-key")?.to_string() };
    Some(key.trim().to_ascii_lowercase()).filter(|key| !key.is_empty())
}

/// The keys this password gives: its accents written together, or apart.
pub fn keys(password: &str) -> [String; 2] {
    use unicode_normalization::UnicodeNormalization;
    let of = |password: String| hex(&Md5::digest(password.as_bytes()));
    [of(password.trim().nfc().collect()), of(password.trim().nfd().collect())]
}

/// The name this device was given. There is one password for the house, and any name does; two
/// persons who read the same book under two names keep a place each, as on KOReader's own server.
/// The name of a person of the library says that what it read is theirs (`people::named`).
fn user(said: Option<&str>) -> Option<String> {
    let name = said?.trim().to_lowercase();
    (!name.is_empty() && name.len() <= NAME && !name.contains(':')).then_some(name)
}

/// What is sent, a JSON object whatever kind it says it is.
fn sent(request: &Request) -> Result<Map<String, Value>, Response> {
    match serde_json::from_slice(&request.body) {
        Ok(Value::Object(said)) => Ok(said),
        Ok(_) => Err(says(400, 104, "Body should be a JSON hash.")),
        Err(_) => Err(says(400, 103, "Could not parse JSON in body.")),
    }
}

// ---------------------------------------------------------------- The answers

fn gives(status: u16, value: &Value) -> Response {
    let mut answer = Response::new("application/json", value.to_string().into_bytes()).with("Cache-Control", "no-store");
    answer.status = status;
    answer
}

/// A refusal, with the number KOReader's server gives it. KOReader shows the sentence.
fn says(status: u16, code: u32, sentence: &str) -> Response {
    gives(status, &json!({ "code": code, "message": sentence }))
}

const WRONG: &str = "Wrong password: use the one chosen in Armarius, in Settings › Sharing.";

/// What `guard` refused with this status, said to a KOReader. (It shows what "Register" is refused
/// for a 402 only. After a 401 it gives up; after a 429 it keeps what it had to say and tries later.)
pub fn refused(request: &Request, status: u16) -> Response {
    match status {
        429 => says(429, 2000, "Too many wrong passwords: wait a minute.").with("Retry-After", "60"),
        _ if registers(request) => says(402, 2005, WRONG),
        _ => says(401, 2001, WRONG),
    }
}

/// Turned off, or an address of none of its calls.
pub fn not_there() -> Response {
    says(404, 2000, "There is nothing here. KOReader’s progress is turned on in Armarius, in Settings › Sharing.")
}

/// `/kosync/…`, the password being right.
pub fn answer(shared: &Shared, request: &Request) -> Response {
    if registers(request) {
        // (there is nothing to create: the name is taken as it is)
        let said = sent(request);
        return match said.as_ref().ok().and_then(|said| said.get("username")).and_then(Value::as_str).filter(|name| user(Some(name)).is_some()) {
            Some(name) => gives(201, &json!({ "username": name })),
            None => says(403, 2003, "Invalid request"),
        };
    }
    let Some(user) = user(request.header("x-auth-user")) else { return says(401, 2001, "Unauthorized") };
    let answered = match (request.method.as_str(), request.parts().as_slice()) {
        ("GET" | "HEAD", ["kosync", "users", "auth"]) => Ok(gives(200, &json!({ "authorized": "OK" }))),
        ("GET" | "HEAD", ["kosync", "syncs", "progress", document]) => told(shared, &user, document),
        ("PUT", ["kosync", "syncs", "progress"]) => take(shared, &user, request),
        _ => return not_there(),
    };
    answered.unwrap_or_else(|error| {
        faults::note_error("served", &error);
        says(500, 2000, "Armarius could not keep this.")
    })
}

/// Letters and digits: what a document's address can hold, on KOReader's server as here.
fn is_document(name: &str) -> bool {
    !name.is_empty() && name.len() <= NAME && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Where a document was left; an empty object when nobody said (KOReader looks for that, and takes a
/// 404 for a fault).
fn told(shared: &Shared, user: &str, document: &str) -> AppResult<Response> {
    if !is_document(document) {
        return Ok(not_there());
    }
    Ok(match lock(&shared.kosync).place(&shared.data, user, document)? {
        Some(place) => {
            let mut said = serde_json::to_value(place).map_err(std::io::Error::from)?;
            said["document"] = document.into();
            gives(200, &said)
        }
        None => gives(200, &json!({})),
    })
}

/// Keeps what a device says of a document, the last one said, then writes the part read on the card
/// of the book it is, when it is known.
fn take(shared: &Shared, user: &str, request: &Request) -> AppResult<Response> {
    let said = match sent(request) {
        Ok(said) => said,
        Err(refused) => return Ok(refused),
    };
    let document = said.get("document").and_then(Value::as_str).unwrap_or_default();
    if document.is_empty() || document.contains(':') {
        return Ok(says(403, 2004, "Field 'document' not provided."));
    }
    if !is_document(document) {
        return Ok(says(403, 2007, "Field 'document' contains characters the read route cannot serve."));
    }
    let of = |name: &str, longest: usize| {
        match said.get(name) {
            Some(Value::String(said)) => Some(said.clone()),
            Some(Value::Number(said)) => Some(said.to_string()),
            _ => None,
        }
        .filter(|said| said.len() <= longest)
    };
    let percentage = of("percentage", NAME).and_then(|said| said.trim().parse::<f64>().ok()).filter(|part| part.is_finite());
    let (Some(percentage), Some(progress), Some(device)) = (percentage, of("progress", WHERE), of("device", NAME)) else {
        return Ok(says(403, 2003, "Invalid request"));
    };
    let now = crate::now_secs();
    let place = Place { percentage, progress, device: device.clone(), device_id: of("device_id", NAME), timestamp: now };
    lock(&shared.kosync).keep_place(&shared.data, user, document, place)?;
    let mut answer = gives(200, &json!({ "document": document, "timestamp": now }));
    // (the place is kept whatever becomes of the card: the devices agree all the same)
    // (a person of the library is known by the name they gave KOReader; a name nobody there has is its
    // first person's, as every name was)
    let taken = shared.library().and_then(|library| read_by(shared, &people::named(&library, user), document, percentage, &device, now));
    match taken {
        Ok(wrote) => answer.wrote = wrote,
        Err(error) => faults::note_error("served", &error),
    }
    Ok(answer)
}

/// `read_by`, by the library's first person.
#[cfg(test)]
pub(super) fn on_the_card(shared: &Shared, document: &str, percentage: f64, device: &str, now: i64) -> AppResult<Option<i64>> {
    read_by(shared, &Whose::First, document, percentage, device, now)
}

/// Writes the part read on the card of the book this document is (in this person's file, when they
/// are not the library's first): of two that hold this same file, the one taken first, as long as it
/// is in the library. A book is never marked read from here: KOReader says a part only, and the last
/// page is also where one looks at the index. The number of the book whose card (or whose file) was
/// written, if one was.
fn read_by(shared: &Shared, whose: &Whose, document: &str, percentage: f64, device: &str, now: i64) -> AppResult<Option<i64>> {
    let percent = (percentage * 100.0).round().clamp(0.0, 100.0) as u8;
    let cards = lock(&shared.kosync).cards_of(&shared.data, document)?;
    if percent == 0 || cards.is_empty() {
        return Ok(None);
    }
    let library = shared.library()?;
    let mut place = None;
    for card in &cards {
        place = shared.of_the_index(|| index::by_card_id(&shared.data, card))?;
        if place.is_some() {
            break;
        }
    }
    let Some(place) = place else { return Ok(None) };
    let name: String = device.chars().filter(|c| !c.is_control()).take(60).collect();
    let name = if name.trim().is_empty() { "KOReader" } else { name.trim() };
    let read = ReadState { status: "reading", percent: Some(percent), date: Some(iso(now)) };
    match shelf::take_reading_from_afar(&library, &shared.data, whose, name, place.id, &read, now)? {
        Taken::Nothing => Ok(None),
        Taken::Written { .. } => {
            (shared.tell)(Told::Books(vec![place.id]));
            Ok(Some(place.id))
        }
        Taken::Refused(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("armarius-kosync-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    /// The prints published with the protocol's description (pid1/kosync-conformance,
    /// `vectors.json`), made with KOReader's own code.
    #[test]
    fn a_print_is_the_one_koreader_makes() {
        let root = folder("print");
        let path = root.join("book");
        for (size, print) in [
            (500usize, "21f0df72cce9bc7da8dae2512ee5feed"),
            (1024, "f4cd1641040a17288bb6104d9e66bdb5"),
            (1025, "170a888db01c00d8fc3e5d8d84de5838"),
            (2048, "d0e59a0c7b893c3b8d6a9bddbd64e631"),
            (3000, "d0e59a0c7b893c3b8d6a9bddbd64e631"),
            (200_000, "1784b150454ef4cf6780ceb94af0386f"),
            (1_050_000, "0fca5c751677ecbc2dcfe80ea75ace32"),
        ] {
            std::fs::write(&path, (0..size).map(|i| ((i * 31 + (i >> 8)) % 256) as u8).collect::<Vec<_>>()).unwrap();
            assert_eq!(print_of(&path).unwrap(), print, "{size} bytes");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_key_is_the_md5_of_the_password() {
        assert_eq!(keys(" password "), ["5f4dcc3b5aa765d61d8327deb882cf99"; 2].map(String::from));
        let [together, apart] = keys("été");
        assert_ne!(together, apart);
        assert_eq!(keys("e\u{301}te\u{301}"), [together, apart]);
    }

    fn place(at: i64) -> Place {
        Place { percentage: 0.5, progress: "/body".into(), device: "Kobo".into(), device_id: None, timestamp: at }
    }

    #[test]
    fn what_is_kept_is_bounded_and_the_oldest_goes() {
        let data = folder("bounded");
        let mut places = Places::from([("bob".to_string(), BTreeMap::from([("old".to_string(), place(1))]))]);
        for n in 0..PLACES {
            places.entry(format!("ann{}", n / OF_A_NAME)).or_default().insert(format!("d{n}"), place(n as i64 + 10));
        }
        let mut kept = Kept { places: Some(places), books: None };
        kept.keep_place(&data, "eve", "new", place(9_000_000)).unwrap();
        // (two too many: the oldest two)
        assert_eq!(kept.places.as_ref().unwrap().values().map(BTreeMap::len).sum::<usize>(), PLACES);
        assert_eq!((kept.place(&data, "bob", "old").unwrap(), kept.place(&data, "ann0", "d0").unwrap()), (None, None));
        assert!(kept.place(&data, "ann0", "d1").unwrap().is_some() && !kept.places.as_ref().unwrap().contains_key("bob"));

        kept.books = Some((0..BOOKS).map(|n| (format!("p{n}"), Book { cards: vec!["c".into()], at: n as i64 })).collect());
        kept.keep_book(&data, "new".into(), "c", 9_000_000).unwrap();
        assert_eq!((kept.books.as_ref().unwrap().len(), kept.cards_of(&data, "p0").unwrap(), kept.cards_of(&data, "new").unwrap()), (BOOKS, vec![], vec!["c".to_string()]));
        // the books of one file, each once, and no more than so many
        for n in 0..TWINS * 2 {
            kept.keep_book(&data, "new".into(), &format!("c{}", n / 2), 9_000_001).unwrap();
        }
        assert_eq!(kept.cards_of(&data, "new").unwrap(), ["c", "c0", "c1", "c2", "c3", "c4", "c5", "c6"]);
        let _ = std::fs::remove_dir_all(&data);
    }

    /// One name does not push the places of another out (the review of 2026-12-29, finding 13).
    #[test]
    fn a_name_lets_go_of_its_own_places_first() {
        let data = folder("names");
        let many = |n: usize| (0..n).map(|n| (format!("d{n}"), place(n as i64 + 10))).collect::<BTreeMap<_, _>>();
        let mut kept = Kept { places: Some(BTreeMap::from([("ann".to_string(), many(1_000)), ("bob".to_string(), BTreeMap::from([("old".to_string(), place(1))]))])), books: None };
        kept.keep_place(&data, "ann", "new", place(9_000_000)).unwrap();
        assert_eq!(kept.places.as_ref().unwrap()["ann"].len(), 1_000);
        assert!(kept.place(&data, "ann", "d0").unwrap().is_none() && kept.place(&data, "bob", "old").unwrap().is_some());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_damaged_file_is_begun_again_and_one_that_cannot_be_read_is_left() {
        let data = folder("damaged");
        std::fs::write(data.join(PLACES_FILE), "{ \"ann\": ").unwrap();
        let mut kept = Kept::default();
        assert_eq!(kept.place(&data, "ann", "d").unwrap(), None);
        kept.keep_place(&data, "ann", "d", place(1)).unwrap();
        assert_eq!(Kept::default().place(&data, "ann", "d").unwrap(), Some(place(1)));
        // (a folder in its place: neither read nor written over)
        std::fs::create_dir(data.join(BOOKS_FILE)).unwrap();
        assert!(Kept::default().cards_of(&data, "p").is_err() && Kept::default().keep_book(&data, "p".into(), "c", 0).is_err());
        assert!(data.join(BOOKS_FILE).is_dir());
        let _ = std::fs::remove_dir_all(&data);
    }
}
