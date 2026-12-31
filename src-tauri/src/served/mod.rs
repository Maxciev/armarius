//! The library given to the house (docs/NETWORK.md): a server of Armarius's own, that lives while
//! Armarius is open, off until the user turns it on. A catalogue for reading applications (`opds`),
//! the library in a browser (`pages`), the books' files and covers (`files`), the place reached
//! kept between KOReader's devices (`kosync`), what a Kobo asks its maker's shop (`kobo`), and what
//! another Armarius takes, a phone's (`sync`).
//!
//! Who is answered is `guard`'s to say, and is asked first, whatever is asked for. No call writes in
//! the library, but for the part read that a KOReader or a Kobo says, on its book's card, by the road
//! an e-reader's takes; nor in the data folder, but for what `kosync` and `kobo` keep and a fault in
//! its journal.
//! No answer and no refusal says a path of the disk.
//!
//! Each kind of caller has its file here, and its first part of an address in `Shared::route`. A Kobo
//! cannot give a password: a token of its own stands for it (`Shared::of_a_kobo`).

mod files;
mod guard;
mod house;
mod http;
mod kobo;
mod kosync;
mod opds;
mod pages;
mod sync;
#[cfg(test)]
mod tests;

use crate::device::kobo_sync;
use crate::error::{AppError, AppResult};
use crate::faults;
use crate::folder::card::iso;
use crate::settings::{Reach, Served};
use http::{Request, Response};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, mpsc};
use std::time::{Duration, Instant};

/// The connections open at once, in all and from one address: a thread each. (A reading application
/// asks for a page's fifty covers together.)
const MOST: usize = 128;
const MOST_FROM_ONE: usize = 64;
/// When there is no place left, one that has said nothing for so long gives its own.
const SILENT: Duration = Duration::from_secs(1);
/// How long the port may take to close: it does in a few milliseconds.
const CLOSES: Duration = Duration::from_secs(3);
/// How often it is looked whether this computer changed networks.
const LOOKS: Duration = if cfg!(test) { Duration::from_millis(50) } else { Duration::from_secs(10) };
/// The window is told of the calls no more often than this.
const TELLS: Duration = Duration::from_secs(5);
/// The callers are kept for a day, in memory only, and no more than so many.
const KEPT_FOR: i64 = 24 * 3600;
const KEPT: usize = 100;
/// How long a call waits for an index being made ready.
const INDEX_READY: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 10 });

/// What a caller came for.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum What {
    Catalogue,
    Pages,
    Koreader,
    Kobo,
    Armarius,
}

/// What a caller came for, and its name.
type Came = (What, Option<String>);

/// A caller of the day.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ServedCaller {
    pub address: String,
    pub what: What,
    /// The program's name, when it gives one of its own; a Kobo's, as Armarius knows it.
    pub name: Option<String>,
    pub calls: u64,
    /// On how many books' cards it wrote how far they were read.
    pub books: usize,
    /// When it last called (RFC 3339).
    pub last: String,
    #[serde(skip)]
    at: i64,
    /// Those books, by their numbers in the index.
    #[serde(skip)]
    wrote: BTreeSet<i64>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ServedState {
    pub listening: bool,
    /// Why nothing listens though it is turned on: `servedPortTaken`, `servedNoPassword`,
    /// `servedOtherNetwork` (the user did not say to give the library on this network),
    /// `servedNoNetwork` (none is recognised), `servedFailed`.
    pub failed: Option<&'static str>,
    /// Where it is reached, the one to give first; empty when nothing listens.
    pub addresses: Vec<String>,
    /// The last one first.
    pub today: Vec<ServedCaller>,
    /// The addresses that gave too many wrong passwords and were made to wait, in the last day.
    pub waited: Vec<String>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the window is told.
pub enum Told {
    /// How the server is, and who called.
    State(ServedState),
    /// The part read was written on the cards of these books (their numbers in the index).
    Books(Vec<i64>),
    /// An e-reader asked for what is new: when it last did is part of what the window shows of it.
    Readers,
}

/// What the server knows of the networks. The tests have their own, and listen on none.
struct Around {
    /// Those this computer is on (`house::networks`).
    networks: Box<dyn Fn() -> Vec<house::Network> + Send + Sync>,
    /// Where the port is opened for them: every network card.
    at: Ipv4Addr,
}

#[derive(Default)]
struct Telling {
    last: Option<Instant>,
    /// Something is waiting to be told: a thread will.
    due: bool,
}

/// What the connections share.
struct Shared {
    data: PathBuf,
    settings: RwLock<Served>,
    password: RwLock<Option<String>>,
    /// This computer's name.
    name: Option<String>,
    waits: Mutex<guard::Waits>,
    /// The same for the wrong addresses of a Kobo.
    kobo_waits: Mutex<guard::Waits>,
    callers: Mutex<Vec<ServedCaller>>,
    failed: Mutex<Option<&'static str>>,
    /// Where it listens, when it does.
    listens: Mutex<Option<SocketAddr>>,
    /// Where it listens whatever the settings say (`ARMARIUS_SERVE_AT`).
    only_at: Option<String>,
    /// Held while the port is opened or closed.
    open: Mutex<Option<Listening>>,
    around: Around,
    /// Those the user said, by their prints.
    allowed: RwLock<Vec<String>>,
    /// This computer's addresses on those it is on now: only what reached one of them is answered.
    given_on: RwLock<Vec<Ipv4Addr>>,
    /// A thread looks whether the networks change. Read and written while `open` is held.
    watched: AtomicBool,
    /// What the KOReaders said.
    kosync: Mutex<kosync::Kept>,
    /// What the Kobos were given.
    kobo: Mutex<kobo::Kept>,
    /// What those that sync asked before their books.
    kobo_trails: Mutex<kobo::Trails>,
    /// The refusals of a question that could not be read (too long, malformed) the journal says: each
    /// once, whoever asks. (They come before anybody knows who asks: a Kobo whose maker's mark is too
    /// long looks as one that stopped by itself.)
    unread: Mutex<BTreeSet<u16>>,
    told: Mutex<Telling>,
    /// Held from a state read until the window is told it: told in another order, the window would
    /// keep the older one.
    telling: Mutex<()>,
    tell: Box<dyn Fn(Told) + Send + Sync>,
}

impl Shared {
    fn library(&self) -> AppResult<PathBuf> {
        let library = crate::library_folder(&self.data)?;
        if !library.is_dir() {
            return Err(AppError::new("libraryUnreachable", library.display()));
        }
        Ok(library)
    }

    fn of_the_index<T>(&self, ask: impl Fn() -> AppResult<T>) -> AppResult<T> {
        crate::connector::of_the_index(&self.data, INDEX_READY, ask)
    }

    /// The answer to a question, from this address, that reached that one; and what it came for,
    /// when it was one to answer.
    fn answer(&self, stream: &mut TcpStream, request: &mut Request, from: IpAddr, reached: SocketAddr) -> Result<(Response, Option<Came>), Option<Response>> {
        // 1. by a name of this computer
        if !guard::named(request.header("host").unwrap_or_default(), reached.ip(), self.name.as_deref()) {
            return Err(Some(Response::says(421, "This is not a name of this computer: use the address Armarius shows.")));
        }
        if kobo::asked(request) {
            return self.of_a_kobo(stream, request, from, reached);
        }
        if let Some(answer) = kobo::of_highlights(self, request, from) {
            return Ok((answer, None));
        }
        // (a KOReader that registers gives it in what it sends: a few hundred bytes, read before)
        let koreader = kosync::asked(request);
        if kosync::registers(request) {
            http::read_body(stream, request)?;
        }
        // 2. with the password
        let refused = {
            let password = self.password.read().unwrap_or_else(PoisonError::into_inner).clone();
            lock(&self.waits).refuse(from, request, password.as_deref(), Instant::now())
        };
        if let Some(refused) = refused {
            return Err(Some(if koreader { kosync::refused(request, refused.status) } else { refused }));
        }
        http::read_body(stream, request)?;
        // 3. what is given, and turned on
        let settings = self.settings.read().unwrap_or_else(PoisonError::into_inner).clone();
        let (answer, what) = self.route(request, &settings);
        // (KOReader's calls name the library it calls with, not KOReader)
        Ok((answer, what.map(|what| (what, if what == What::Koreader { None } else { program(request) }))))
    }

    /// The same for a Kobo: its token, in the address, stands for the password, and opens nothing but
    /// what it is for. (The password does not open it either: a token says which reader calls.)
    fn of_a_kobo(&self, stream: &mut TcpStream, request: &mut Request, from: IpAddr, reached: SocketAddr) -> Result<(Response, Option<Came>), Option<Response>> {
        if let Some(waits) = lock(&self.kobo_waits).waits(from, Instant::now()) {
            return Err(Some(waits));
        }
        let known = kobo_sync::by_token(&self.data, request.parts().get(1).copied().unwrap_or_default()).map_err(|error| Some(failed(&error)))?;
        if !lock(&self.kobo_waits).counts(from, known.is_some(), Instant::now()) {
            return Err(Some(Response::says(401, "This e-reader does not sync with Armarius.")));
        }
        let Some((key, synced)) = known else { return Err(None) };
        if lock(&self.kobo_trails).brings_an_account(request) {
            faults::note("served", "a Kobo sends this computer the word of its account at its maker's (Authorization): it is not kept");
        }
        if kobo::brings(request)
            && let Err(refused) = http::read_body(stream, request)
        {
            // (408: it did not say the whole of it, and is hung up on)
            lock(&self.kobo_trails).heard(&key, request, refused.as_ref().map_or(408, |refused| refused.status));
            return Err(refused);
        }
        let caller = kobo::Caller { key: &key, synced: &synced, at: format!("http://{reached}") };
        let answer = kobo::answer(self, request, &caller);
        lock(&self.kobo_trails).heard(&key, request, answer.status);
        Ok((answer, Some((What::Kobo, Some(synced.name.clone())))))
    }

    fn route(&self, request: &Request, settings: &Served) -> (Response, Option<What>) {
        // (the files and the covers are the catalogue's and the pages': given while either is, to a
        // browser for the pages)
        let browser = request.header("user-agent").is_some_and(|said| said.starts_with("Mozilla/"));
        let taken = if settings.pages && (browser || !settings.catalogue) { What::Pages } else { What::Catalogue };
        let either = settings.catalogue || settings.pages;
        if kosync::asked(request) {
            return if settings.koreader { (kosync::answer(self, request), Some(What::Koreader)) } else { (kosync::not_there(), None) };
        }
        let (what, on) = match request.parts().first() {
            Some(&"opds") => (What::Catalogue, settings.catalogue),
            None | Some(&("search" | "book" | "read" | "web")) => (What::Pages, settings.pages),
            Some(&("file" | "cover" | "thumb")) => (taken, either),
            Some(&"sync") => (What::Armarius, settings.armarius),
            _ => return (not_there(), None),
        };
        if !on {
            return (not_there(), None);
        }
        if !matches!(request.method.as_str(), "GET" | "HEAD") {
            return (Response::says(405, "This is only read.").with("Allow", "GET, HEAD"), None);
        }
        let answer = match request.parts().as_slice() {
            ["opds", ..] => opds::answer(self, request),
            ["file", card, format] => files::file(self, request, card, format),
            ["cover", card] => files::cover(self, request, card),
            ["thumb", card] => files::thumb(self, request, card),
            ["sync", ..] => sync::answer(self, request),
            _ if what == What::Pages => Ok(pages::answer(self, request)),
            _ => Ok(not_there()),
        };
        (answer.unwrap_or_else(|error| failed(&error)), Some(what))
    }

    /// Whether a Kobo called from this address in the last day.
    fn a_kobo_called(&self, from: IpAddr) -> bool {
        let (address, since) = (from.to_string(), crate::now_secs() - KEPT_FOR);
        lock(&self.callers).iter().any(|caller| caller.what == What::Kobo && caller.address == address && caller.at >= since)
    }

    /// Keeps the call for the window, with the book whose card it wrote.
    fn note(&self, from: IpAddr, what: What, name: Option<String>, book: Option<i64>) {
        let now = crate::now_secs();
        let address = from.to_string();
        let mut callers = lock(&self.callers);
        forget_old(&mut callers, now);
        let known = callers.iter().position(|caller| caller.address == address && caller.what == what && caller.name == name);
        let (calls, mut wrote) = known.map(|at| callers.remove(at)).map_or_else(Default::default, |caller| (caller.calls, caller.wrote));
        wrote.extend(book);
        callers.insert(0, ServedCaller { address, what, name, calls: calls + 1, books: wrote.len(), last: iso(now), at: now, wrote });
        callers.truncate(KEPT);
    }

    fn state(&self) -> ServedState {
        let (listens, now) = (*lock(&self.listens), crate::now_secs());
        let waited = lock(&self.waits).waited(now);
        let mut callers = lock(&self.callers);
        forget_old(&mut callers, now);
        ServedState { listening: listens.is_some(), failed: *lock(&self.failed), addresses: listens.map(|at| self.addresses(at)).unwrap_or_default(), today: callers.clone(), waited }
    }

    fn addresses(&self, listens: SocketAddr) -> Vec<String> {
        house::addresses(listens, &self.given_on.read().unwrap_or_else(PoisonError::into_inner))
    }

    fn settings(&self) -> Served {
        self.settings.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Whether the networks this computer is on count: a run that chose the place has its own.
    fn asks_networks(&self, settings: &Served) -> bool {
        self.only_at.is_none() && settings.on_a_network()
    }

    /// This computer's addresses on the networks the user said.
    fn on_those_allowed(&self, networks: &[house::Network]) -> Vec<Ipv4Addr> {
        let allowed = self.allowed.read().unwrap_or_else(PoisonError::into_inner);
        networks.iter().filter(|network| allowed.contains(&network.id)).map(|network| network.address).collect()
    }

    /// Whether what reached this address of this computer, by the port open at `at`, may be answered:
    /// a port open on every network card is, and this computer can be on two networks at once.
    fn is_given_at(&self, at: SocketAddr, reached: IpAddr) -> bool {
        !at.ip().is_unspecified() || reached.is_loopback() || self.given_on.read().unwrap_or_else(PoisonError::into_inner).iter().any(|own| IpAddr::V4(*own) == reached)
    }

    /// Opens or closes the port, as the settings, the password and the networks now say; `moved`: it
    /// is to be another one.
    fn settle(self: &Arc<Self>, open: &mut Option<Listening>, moved: bool, networks: &[house::Network]) {
        let settings = self.settings();
        let asks = self.asks_networks(&settings);
        let given = if asks { self.on_those_allowed(networks) } else { Vec::new() };
        let nowhere = asks && given.is_empty();
        *self.given_on.write().unwrap_or_else(PoisonError::into_inner) = given;
        let refused = if !settings.on {
            None
        } else if self.password.read().unwrap_or_else(PoisonError::into_inner).is_none() {
            Some("servedNoPassword")
        } else if nowhere {
            Some(if networks.is_empty() { "servedNoNetwork" } else { "servedOtherNetwork" })
        } else {
            None
        };
        if (moved || !settings.on || refused.is_some())
            && let Some(listening) = open.take()
        {
            *lock(&self.listens) = None;
            listening.close();
        }
        let failed = if !settings.on || refused.is_some() || open.is_some() {
            refused
        } else {
            match self.place(&settings).and_then(|at| listen(self, at)) {
                Ok(listening) => {
                    *lock(&self.listens) = Some(listening.at);
                    *open = Some(listening);
                    None
                }
                Err(error) => {
                    faults::note("served", &format!("the port could not be opened: {error}"));
                    // (Windows refuses so a port it keeps for itself)
                    Some(if matches!(error.kind(), ErrorKind::AddrInUse | ErrorKind::PermissionDenied) { "servedPortTaken" } else { "servedFailed" })
                }
            }
        };
        *lock(&self.failed) = failed;
    }

    /// Where to listen.
    fn place(&self, settings: &Served) -> std::io::Result<SocketAddr> {
        if let Some(only) = &self.only_at {
            let at: Option<SocketAddr> = only.parse().ok();
            return at.filter(|at| at.ip().is_loopback()).ok_or_else(|| std::io::Error::new(ErrorKind::InvalidInput, "ARMARIUS_SERVE_AT is an address of this computer alone and a port"));
        }
        let ip = match settings.reach {
            Reach::Computer => Ipv4Addr::LOCALHOST,
            Reach::Network => self.around.at,
        };
        Ok(SocketAddr::from((ip, settings.port)))
    }

    /// Looks at the networks every `LOOKS` until the library is given to none. False when no thread
    /// can be had for it.
    fn watches(self: &Arc<Self>) -> bool {
        if self.watched.swap(true, Ordering::Relaxed) {
            return true;
        }
        let shared = Arc::downgrade(self);
        let made = std::thread::Builder::new().name("served-networks".into()).spawn(move || {
            loop {
                std::thread::sleep(LOOKS);
                let Some(shared) = shared.upgrade() else { return };
                if !shared.looks() {
                    return;
                }
            }
        });
        if let Err(error) = &made {
            faults::note("served", &format!("the networks cannot be watched: {error}"));
            self.watched.store(false, Ordering::Relaxed);
        }
        made.is_ok()
    }

    /// The networks may have changed: the port is closed when this computer left those the user said,
    /// and opened when it is back. False when there is nothing left to look for.
    fn looks(self: &Arc<Self>) -> bool {
        let networks = (self.around.networks)();
        let mut open = lock(&self.open);
        if !self.asks_networks(&self.settings()) {
            self.watched.store(false, Ordering::Relaxed);
            return false;
        }
        let now = || (*lock(&self.listens), *lock(&self.failed), self.given_on.read().unwrap_or_else(PoisonError::into_inner).clone());
        let before = now();
        // (a port that could not be opened is not tried again every time: only on another network, or
        // when the user asks)
        if matches!(before.1, Some("servedPortTaken" | "servedFailed")) && self.on_those_allowed(&networks) == before.2 {
            return true;
        }
        self.settle(&mut open, false, &networks);
        let changed = now() != before;
        drop(open);
        if changed {
            self.tell_state();
        }
        true
    }

    fn tell_state(&self) {
        let _in_order = lock(&self.telling);
        lock(&self.told).last = Some(Instant::now());
        (self.tell)(Told::State(self.state()));
    }

    /// Tells the window there was a call: at once, or once `TELLS` has gone by since the last time.
    fn tell_soon(self: &Arc<Self>) {
        let wait = {
            let mut told = lock(&self.told);
            if told.due {
                return;
            }
            let wait = told.last.map_or(Duration::ZERO, |last| TELLS.saturating_sub(last.elapsed()));
            told.due = !wait.is_zero();
            wait
        };
        if wait.is_zero() {
            return self.tell_state();
        }
        let shared = Arc::downgrade(self);
        let waiting = std::thread::Builder::new().name("served-tells".into()).spawn(move || {
            std::thread::sleep(wait);
            if let Some(shared) = shared.upgrade() {
                lock(&shared.told).due = false;
                shared.tell_state();
            }
        });
        if waiting.is_err() {
            lock(&self.told).due = false;
        }
    }
}

fn forget_old(callers: &mut Vec<ServedCaller>, now: i64) {
    callers.retain(|caller| caller.at >= now - KEPT_FOR);
}

fn not_there() -> Response {
    Response::says(404, "There is nothing here. The catalogue is at /opds.")
}

/// What a caller is told of a fault: never the fault's own words, which may hold a path. Only what
/// is no passing state of the library is written in the journal.
fn failed(error: &AppError) -> Response {
    match error.code {
        "searchNotReady" => Response::says(503, "Armarius is reading the library: try again in a moment.").with("Retry-After", "10"),
        "noLibrary" | "noLibraryFolder" | "libraryUnreachable" => Response::says(503, "Armarius has no library open."),
        _ => {
            faults::note_error("served", error);
            Response::says(500, "Armarius could not read this.")
        }
    }
}

/// The program's own name in what it says of itself ("KOReader/2026.10 (…)"); None for a browser,
/// which gives everybody's.
fn program(request: &Request) -> Option<String> {
    let first = request.header("user-agent")?.split([' ', '/', '(']).next()?;
    let name: String = first.chars().filter(|c| !c.is_control()).take(40).collect();
    (!name.is_empty() && name != "Mozilla").then_some(name)
}

// ---------------------------------------------------------------- Listening

/// The connections open; none is let in once it closes.
#[derive(Default)]
struct Connections {
    closing: bool,
    open: HashMap<u64, Open>,
}

struct Open {
    from: IpAddr,
    stream: TcpStream,
    /// Since when it is waited for; None once it has said its question.
    silent: Option<Instant>,
}

impl Connections {
    /// Hangs up on the connection, of this address or of any, that has said nothing for the longest,
    /// when that is long enough: whoever opens many and says nothing keeps nobody out. False when
    /// there is none.
    fn makes_room(&mut self, from: Option<IpAddr>) -> bool {
        let of_it = self.open.iter().filter(|(_, open)| from.is_none_or(|from| open.from == from));
        let oldest = of_it.filter_map(|(number, open)| Some((open.silent.filter(|since| since.elapsed() >= SILENT)?, *number))).min();
        let Some(gone) = oldest.and_then(|(_, number)| self.open.remove(&number)) else { return false };
        let _ = gone.stream.shutdown(Shutdown::Both);
        true
    }
}

/// The port while it is open.
struct Listening {
    at: SocketAddr,
    connections: Arc<Mutex<Connections>>,
    /// Answers once the port is closed.
    closed: mpsc::Receiver<()>,
}

/// A connection's place among those open, given back however its thread ends.
struct Place(Arc<Mutex<Connections>>, u64);

impl Place {
    /// Its question is said: the place is its own until it is answered.
    fn has_asked(&self) {
        if let Some(open) = lock(&self.0).open.get_mut(&self.1) {
            open.silent = None;
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        lock(&self.0).open.remove(&self.1);
    }
}

impl Listening {
    /// Closes the port, and every connection: an answer half given stops there.
    fn close(self) {
        {
            let mut connections = lock(&self.connections);
            connections.closing = true;
            for open in connections.open.values() {
                let _ = open.stream.shutdown(Shutdown::Both);
            }
        }
        // (what waits for a caller is woken by one)
        let ip = if self.at.ip().is_unspecified() { IpAddr::V4(Ipv4Addr::LOCALHOST) } else { self.at.ip() };
        let _ = TcpStream::connect_timeout(&SocketAddr::new(ip, self.at.port()), CLOSES);
        if self.closed.recv_timeout(CLOSES).is_err() {
            faults::note("served", "the port was slow to close");
        }
    }
}

fn listen(shared: &Arc<Shared>, at: SocketAddr) -> std::io::Result<Listening> {
    static NUMBERS: AtomicU64 = AtomicU64::new(0);
    let listener = TcpListener::bind(at)?;
    let at = listener.local_addr()?;
    let connections = Arc::new(Mutex::new(Connections::default()));
    let (says_closed, closed) = mpsc::channel();
    let (shared, held) = (shared.clone(), connections.clone());
    std::thread::Builder::new().name("served".into()).spawn(move || {
        loop {
            let accepted = listener.accept();
            if lock(&held).closing {
                break;
            }
            let Ok((stream, from)) = accepted else {
                // (a caller gone before it was let in, or no room for one more: the next may do)
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            if !stream.local_addr().is_ok_and(|reached| shared.is_given_at(at, reached.ip())) {
                continue;
            }
            let number = NUMBERS.fetch_add(1, Ordering::Relaxed);
            if let Some(place) = let_in(&held, &stream, from.ip(), number) {
                let shared = shared.clone();
                // (a thread that cannot be made gives the place back: the caller is hung up on)
                let made = std::thread::Builder::new().name("served-call".into()).spawn(move || {
                    serve(&shared, stream, from.ip(), &place);
                });
                if let Err(error) = made {
                    faults::note("served", &format!("a caller was hung up on, for want of a thread: {error}"));
                }
            }
        }
        drop(listener);
        let _ = says_closed.send(());
    })?;
    Ok(Listening { at, connections, closed })
}

/// A place for this connection; None for a caller that is not of the house, or when there is none.
fn let_in(held: &Arc<Mutex<Connections>>, stream: &TcpStream, from: IpAddr, number: u64) -> Option<Place> {
    if !crate::net::of_the_house(from) {
        return None;
    }
    let mut connections = lock(held);
    if connections.closing {
        return None;
    }
    if connections.open.values().filter(|open| open.from == from).count() >= MOST_FROM_ONE && !connections.makes_room(Some(from)) {
        return None;
    }
    if connections.open.len() >= MOST && !connections.makes_room(None) {
        return None;
    }
    let held_too = stream.try_clone().inspect_err(|error| faults::note("served", &format!("a caller was hung up on: {error}"))).ok()?;
    connections.open.insert(number, Open { from, stream: held_too, silent: Some(Instant::now()) });
    Some(Place(held.clone(), number))
}

/// One connection: a question, its answer.
fn serve(shared: &Arc<Shared>, mut stream: TcpStream, from: IpAddr, place: &Place) {
    let _ = stream.set_nodelay(true);
    let Ok(reached) = stream.local_addr() else { return };
    let read = http::read_head(&mut stream);
    let (request, answered) = match read {
        Ok(mut request) => {
            // (a KOReader that registers still has its password to say)
            if !kosync::registers(&request) {
                place.has_asked();
            }
            let answered = shared.answer(&mut stream, &mut request, from, reached);
            (request, answered)
        }
        Err(refused) => {
            if let Some(status) = refused.as_ref().map(|refused| refused.status)
                && lock(&shared.unread).insert(status)
            {
                faults::note("served", &format!("a question that could not be read was refused: {status}"));
            }
            (Request::default(), Err(refused))
        }
    };
    let whole = request.method != "HEAD";
    match answered {
        Ok((answer, came)) => {
            if let Some((what, name)) = came {
                if what == What::Kobo {
                    kobo::watch(shared);
                }
                shared.note(from, what, name, answer.wrote);
                shared.tell_soon();
            }
            give(answer, &mut stream, whole);
        }
        Err(Some(refused)) => {
            let news = lock(&shared.waits).is_news();
            if news {
                shared.tell_soon();
            }
            give(refused, &mut stream, whole);
        }
        Err(None) => {}
    }
}

/// Gives an answer whole: the connection ends once the caller has it, whatever else it was saying.
fn give(answer: Response, stream: &mut TcpStream, whole: bool) {
    if answer.write(stream, whole).is_ok() {
        http::leave(stream);
    }
}

// ---------------------------------------------------------------- The server

/// The server of one data folder. `lib.rs` keeps one for the application.
pub struct Server {
    shared: Arc<Shared>,
}

impl Server {
    /// A server turned off, that tells `tell` what the window has to know. `only_at`: an address of
    /// this computer alone to listen at instead of the settings' ("127.0.0.1:0": a port the system
    /// gives), for the tests and the runs.
    pub fn new(data: &Path, only_at: Option<String>, tell: impl Fn(Told) + Send + Sync + 'static) -> Server {
        Server::around(data, only_at, Around { networks: Box::new(house::networks), at: Ipv4Addr::UNSPECIFIED }, tell)
    }

    fn around(data: &Path, only_at: Option<String>, around: Around, tell: impl Fn(Told) + Send + Sync + 'static) -> Server {
        let shared = Arc::new(Shared {
            data: data.to_path_buf(),
            settings: RwLock::default(),
            password: RwLock::default(),
            name: guard::computer_name(),
            waits: Mutex::default(),
            kobo_waits: Mutex::default(),
            callers: Mutex::default(),
            failed: Mutex::default(),
            listens: Mutex::default(),
            only_at,
            open: Mutex::default(),
            around,
            allowed: RwLock::default(),
            given_on: RwLock::default(),
            watched: AtomicBool::default(),
            kosync: Mutex::default(),
            kobo: Mutex::default(),
            kobo_trails: Mutex::default(),
            unread: Mutex::default(),
            told: Mutex::default(),
            telling: Mutex::default(),
            tell: Box::new(tell),
        });
        Server { shared }
    }

    /// The networks the user said (`Settings::served_networks`): counted from the next `follow`.
    pub fn allow(&self, networks: &[String]) {
        *self.shared.allowed.write().unwrap_or_else(PoisonError::into_inner) = networks.to_vec();
    }

    /// The network this computer is on, as the settings keep it: the likeliest to be the house's when
    /// there are several. None when none is recognised, or where a run chose the place.
    pub fn network_here(&self) -> Option<String> {
        self.shared.only_at.is_none().then(|| (self.shared.around.networks)())?.into_iter().next().map(|network| network.id)
    }

    /// Takes the settings as they now are: opens the port, closes it, or opens another. What is
    /// given and the password count from the next call. A port that cannot be opened is said by the
    /// state.
    pub fn follow(&self, settings: &Served, password: Option<&str>) {
        let password = password.map(str::trim).filter(|password| !password.is_empty()).map(String::from);
        // (asked before the port is held: a box that does not answer is waited for)
        let networks = if self.shared.asks_networks(settings) { (self.shared.around.networks)() } else { Vec::new() };
        let mut open = lock(&self.shared.open);
        let before = std::mem::replace(&mut *self.shared.settings.write().unwrap_or_else(PoisonError::into_inner), settings.clone());
        {
            let mut held = self.shared.password.write().unwrap_or_else(PoisonError::into_inner);
            if *held != password {
                lock(&self.shared.waits).forget();
            }
            held.clone_from(&password);
        }
        let watched = !self.shared.asks_networks(settings) || self.shared.watches();
        self.shared.settle(&mut open, (before.port, before.reach) != (settings.port, settings.reach), if watched { &networks } else { &[] });
        drop(open);
        self.shared.tell_state();
    }

    /// Closes the port, for good or until the settings are followed again.
    pub fn stop(&self) {
        self.follow(&Served::default(), None);
    }

    pub fn state(&self) -> ServedState {
        self.shared.state()
    }

    /// The address an e-reader of the house reaches this server at, as it is today; None when it is
    /// off, or answers this computer alone. (Where a run chose the place, its address is given.)
    pub fn for_a_reader(&self) -> Option<String> {
        let open = self.shared.only_at.is_some() || self.shared.settings().reach == Reach::Network;
        let listens = (*lock(&self.shared.listens)).filter(|_| open)?;
        self.shared.addresses(listens).into_iter().next()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // (turned off first: a look at the networks under way must not open it again)
        let mut open = lock(&self.shared.open);
        *self.shared.settings.write().unwrap_or_else(PoisonError::into_inner) = Served::default();
        if let Some(listening) = open.take() {
            listening.close();
        }
    }
}
