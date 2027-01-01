//! The connector for an assistant (docs/CONNECTOR.md): an assistant the user already has starts
//! `Armarius --mcp`, a relay (`relay`, `carry`) that carries its words to the Armarius that is open,
//! or opens it at the first call of a tool, through a door of the system's own (`door`), where a server of the Model Context Protocol
//! (`server`) answers with a few tools (`tools`, `library`, `organize`, `themes`).
//!
//! Off until the user turns it on: with it off nothing listens. No tool writes the library.
//!
//! Nothing here knows of the window: what it has to be told goes through `Told`, which `lib.rs`
//! turns into events, and what only the window can do is asked of it by `Shared::ask_window`.

mod asked;
pub mod bundle;
mod caller;
mod carry;
mod discover;
pub mod door;
mod evidence;
pub mod hosts;
mod layout;
mod library;
mod organize;
pub mod picture;
pub mod presence;
pub mod relay;
mod series;
mod server;
#[cfg(any(target_os = "linux", test))]
mod session;
#[cfg(test)]
mod tests;
mod themes;
mod tools;
mod trial;
mod written;

use crate::error::{AppError, AppResult};
use crate::faults;
use crate::settings::ConnectorSettings;
use caller::Caller;
pub use discover::Discovered;
pub(crate) use library::of_the_index;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, Weak, mpsc};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// The threads for what waits (a file, the index, the window): with two at most for an assistant
/// (`caller`), one that takes its two leaves the others theirs.
const THREADS_THAT_WAIT: usize = 8;
/// How long the window has to answer what is asked of it.
const WINDOW_ANSWERS: Duration = Duration::from_secs(10);
/// How long a question waits for a page that listens, before that: the first call of a tool opens
/// Armarius, and comes before its page does. (Most come within a second or two. On a computer that
/// Windows' own services keep busy, WebView2 was seen to take 13 to 21 seconds to begin its page.)
const PAGE_COMES: Duration = Duration::from_secs(22);
/// The most the two take together, under what a call may last (`server::LONGEST_CALL`): a page that
/// comes at the last moment has two seconds left, and answers in some hundredths of one.
const ASKED_IN_ALL: Duration = Duration::from_secs(24);
/// How often a question no page was told yet looks whether its call is still waited for.
const LOOKS_AGAIN: Duration = Duration::from_millis(100);
/// How long the door may take to close: it does in a few milliseconds.
const DOOR_CLOSES: Duration = Duration::from_secs(3);
/// The calls are kept for a day, in memory only, and no more than so many.
const KEPT_FOR: i64 = 24 * 3600;
const KEPT: usize = 500;

/// What an assistant may do, each its own switch in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Library,
    FirstLines,
    /// What the user's own fields hold. No tool stands behind it: `book_get` gives them when it is on.
    Fields,
    Organize,
    Themes,
    Layout,
    Discover,
}

impl Area {
    /// The name of its switch, as the window and the errors say it.
    pub fn name(self) -> &'static str {
        match self {
            Area::Library => "library",
            Area::FirstLines => "firstLines",
            Area::Fields => "fields",
            Area::Organize => "organize",
            Area::Themes => "themes",
            Area::Layout => "layout",
            Area::Discover => "discover",
        }
    }

    fn is_on(self, settings: &ConnectorSettings) -> bool {
        match self {
            Area::Library => settings.areas.library,
            Area::FirstLines => settings.areas.first_lines,
            Area::Fields => settings.areas.fields,
            Area::Organize => settings.areas.organize,
            Area::Themes => settings.areas.themes,
            Area::Layout => settings.areas.layout,
            Area::Discover => settings.areas.discover,
        }
    }
}

/// An assistant connected now.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Host {
    pub name: String,
    pub version: String,
    /// Seconds since 1970.
    pub since: i64,
}

/// One call of a tool, as Settings lists it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Call {
    /// Seconds since 1970.
    pub at: i64,
    pub tool: String,
    /// What it was about, in the library's own words (what was searched, a book's title); empty
    /// when there is nothing to say.
    pub summary: String,
    /// How many books were read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub books: Option<usize>,
    /// The code of the error it was answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorState {
    pub listening: bool,
    /// Nothing listens because the door's name is held by another program: another user's, or
    /// another Armarius.
    pub taken: bool,
    pub hosts: Vec<Host>,
    /// The day's, the oldest first.
    pub calls: Vec<Call>,
}

/// What the window is told.
#[derive(Clone, Debug)]
pub enum Told {
    /// An assistant came or went, the door opened or closed.
    State(ConnectorState),
    Call(Call),
    /// Something only the window can do, to be answered by `Connector::answer` under this number.
    Ask {
        id: u64,
        kind: String,
        payload: Value,
    },
    /// Where the sources' asking an assistant started is, as the window's own says it.
    Asking {
        done: usize,
        total: usize,
        title: String,
    },
    /// A batch of "To organize" an assistant made, or a book of one its words changed.
    BatchChanged {
        batch: String,
        book: i64,
    },
    /// The list of "You might like" is another, or what is being checked for it.
    DiscoverChanged,
}

/// What a tool answers.
pub struct Answer {
    pub value: Value,
    /// See `Call`.
    pub summary: String,
    pub books: Option<usize>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the window is asked, kept for as long as a thread waits for its answer, and no longer: there
/// are never more of them than `THREADS_THAT_WAIT`.
struct Question {
    kind: String,
    payload: Value,
    /// When the page that listens was told of it; None while there is no such page.
    told: Option<Instant>,
    /// Cancelled when nobody waits for the call any more.
    over: Option<CancellationToken>,
    answer: mpsc::Sender<Value>,
}

/// One, as a page that begins to listen is given it: what the event `Told::Ask` holds.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Asked {
    pub id: u64,
    pub kind: String,
    pub payload: Value,
}

/// What the server and its tools share.
pub struct Shared {
    /// Itself, for what a tool starts and does not wait for.
    me: Weak<Shared>,
    pub data: PathBuf,
    /// The turn the sources are asked in, the window's too.
    collect: crate::CollectState,
    searches: organize::Searches,
    /// Held from the look at whether a saga's lists are asked until they are (`series`).
    lists_begin: Mutex<()>,
    /// What the sources were asked in the assistants' words.
    words_asked: asked::Asked,
    /// The suggestions being checked.
    discover: discover::Discover,
    settings: RwLock<ConnectorSettings>,
    listening: AtomicBool,
    taken: AtomicBool,
    /// The assistants connected, by the number of their connection.
    hosts: Mutex<Vec<(u64, Host)>>,
    calls: Mutex<VecDeque<Call>>,
    /// What the window was asked and has not answered.
    asked: Mutex<HashMap<u64, Question>>,
    /// The page that listens, by the name it gave itself: another one is another page, which was told
    /// nothing. None until the first says so, an event being lost until then.
    page: Mutex<Option<String>>,
    numbers: AtomicU64,
    /// Held from what happened until the window is told of it: told in another order, the window
    /// would lose a call or show one twice (a state takes the place of all it knew).
    telling: Mutex<()>,
    tell: Box<dyn Fn(Told) + Send + Sync>,
    /// What an assistant is trying on the window, and whose it is (`trial`).
    trying: Mutex<trial::Owned>,
    /// The turn to try something: when the window has rested from the last.
    turn_to_try: Arc<tokio::sync::Mutex<Option<Instant>>>,
    /// What takes the window's picture, where something does (`picture`).
    takes: OnceLock<picture::Takes>,
    /// What was pictured last, its picture, and when (`trial`).
    pictured: Mutex<Option<(Value, Value, Instant)>>,
}

impl Shared {
    fn next_number(&self) -> u64 {
        self.numbers.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Whether this area may be used now: `connectorOff`, `connectorAreaOff` (its name).
    fn allowed(&self, area: Area) -> AppResult<()> {
        let settings = self.settings.read().unwrap_or_else(PoisonError::into_inner);
        if !settings.on {
            return Err(AppError::new("connectorOff", ""));
        }
        if !area.is_on(&settings) {
            return Err(AppError::new("connectorAreaOff", area.name()));
        }
        Ok(())
    }

    /// Runs a tool, when its area is on; what it read is not given when the area was turned off
    /// meanwhile.
    fn run(caller: &Caller, tool: &tools::Tool, arguments: Map<String, Value>) -> AppResult<Answer> {
        caller.allowed(tool.area)?;
        let answer = (tool.run)(caller, &tool.arguments(arguments)?)?;
        caller.allowed(tool.area)?;
        Ok(answer)
    }

    /// Keeps the call for Settings, and says it. One refused because its assistant has too many under
    /// way did nothing, and a thousand of them would push out all the others: it is left out.
    fn note(&self, tool: &str, answer: Result<&Answer, &AppError>) {
        if answer.is_err_and(|error| error.code == "connectorBusy") {
            return;
        }
        let (summary, books, error) = match answer {
            Ok(answer) => (answer.summary.clone(), answer.books, None),
            Err(error) => (String::new(), None, Some(error.code.to_string())),
        };
        let _in_order = lock(&self.telling);
        let call = Call { at: crate::now_secs(), tool: tool.to_string(), summary, books, error };
        {
            let mut calls = lock(&self.calls);
            calls.push_back(call.clone());
            forget_old(&mut calls, call.at);
        }
        (self.tell)(Told::Call(call));
    }

    /// The assistant at the other end of a connection, once it said who it is.
    fn seen(&self, connection: u64, name: &str, version: &str) {
        {
            let mut hosts = lock(&self.hosts);
            match hosts.iter_mut().find(|(number, _)| *number == connection) {
                Some((_, host)) if host.name == name && host.version == version => return,
                Some((_, host)) => (host.name, host.version) = (name.into(), version.into()),
                None => hosts.push((connection, Host { name: name.into(), version: version.into(), since: crate::now_secs() })),
            }
        }
        self.tell_state();
    }

    fn gone(&self, connection: u64) {
        self.trials_left(connection);
        let left = {
            let mut hosts = lock(&self.hosts);
            let before = hosts.len();
            hosts.retain(|(number, _)| *number != connection);
            hosts.len() != before
        };
        if left {
            self.tell_state();
        }
    }

    fn state(&self) -> ConnectorState {
        let mut calls = lock(&self.calls);
        forget_old(&mut calls, crate::now_secs());
        let calls = calls.iter().cloned().collect();
        ConnectorState { listening: self.listening.load(Ordering::SeqCst), taken: self.taken.load(Ordering::SeqCst), hosts: lock(&self.hosts).iter().map(|(_, host)| host.clone()).collect(), calls }
    }

    fn tell_in_order(&self, what: Told) {
        let _in_order = lock(&self.telling);
        (self.tell)(what);
    }

    fn tell_state(&self) {
        let _in_order = lock(&self.telling);
        (self.tell)(Told::State(self.state()));
    }

    /// Asks the window for what only it can do, and waits for its answer: `connectorNoWindow` when
    /// it gives none in ten seconds, or when no page listens in twenty-two. Called by a tool, on the
    /// thread it runs on. `over`: cancelled when the call is.
    pub fn ask_window(&self, kind: &str, payload: Value, over: Option<&CancellationToken>) -> AppResult<Value> {
        self.ask_window_for(kind, payload, over, PAGE_COMES, WINDOW_ANSWERS)
    }

    fn ask_window_for(&self, kind: &str, payload: Value, over: Option<&CancellationToken>, comes: Duration, answers: Duration) -> AppResult<Value> {
        let (answer, answered) = mpsc::channel();
        let (id, begun) = (self.next_number(), Instant::now());
        {
            // (kept and told at once: a page that begins to listen meanwhile is given it once)
            let _in_order = lock(&self.telling);
            let there = lock(&self.page).is_some();
            let question = Question { kind: kind.to_string(), payload: payload.clone(), told: there.then_some(begun), over: over.cloned(), answer };
            lock(&self.asked).insert(id, question);
            if there {
                (self.tell)(Told::Ask { id, kind: kind.to_string(), payload });
            }
        }
        let result = loop {
            let wait = {
                // (given up under the lock a page is given it under: a page that has it is waited for,
                // or it would wear for nobody what a call tried)
                let mut asked = lock(&self.asked);
                // (taken out by its answer, which is on its way)
                let Some(question) = asked.get(&id) else { break answered.recv().ok() };
                let told = question.told;
                // (told again to another page, it has the time anew, and no more than so long in all)
                let until = told.map_or(begun + comes, |told| (told + answers).min(begun + (comes + answers).min(ASKED_IN_ALL)));
                let left = until.saturating_duration_since(Instant::now());
                let over = told.is_none() && over.is_some_and(CancellationToken::is_cancelled);
                if over || left.is_zero() {
                    asked.remove(&id);
                    if over {
                        return Err(AppError::new("cancelled", "nobody waits for this call any more"));
                    }
                    // (the assistant is told the same of both; the journal keeps which it was)
                    faults::note("connector", &no_answer(kind, told, begun));
                    break None;
                }
                if told.is_some() { left } else { left.min(LOOKS_AGAIN) }
            };
            if let Ok(result) = answered.recv_timeout(wait) {
                break Some(result);
            }
        };
        let mut result = result.ok_or_else(|| AppError::new("connectorNoWindow", kind))?;
        if let Some(value) = result.get_mut("ok") {
            return Ok(value.take());
        }
        let text = |key: &str| result["error"][key].as_str().unwrap_or_default().to_string();
        let (code, detail) = (text("code"), text("detail"));
        // (the codes of an error are the Rust's own: one it does not know is said in the detail)
        Err(match code.as_str() {
            "connectorNotYet" => AppError::new("connectorNotYet", detail),
            "connectorUnknownKind" => AppError::new("connectorUnknownKind", detail),
            "connectorNoTrial" => AppError::new("connectorNoTrial", detail),
            "connectorBadArgument" => AppError::new("connectorBadArgument", detail),
            _ => AppError::new("internal", format!("the window: {code} {detail}")),
        })
    }
}

/// Why the window gave no answer: no page listened, or the one that did said nothing.
fn no_answer(kind: &str, told: Option<Instant>, begun: Instant) -> String {
    let after = begun.elapsed().as_millis();
    match told {
        None => format!("connectorNoWindow: {kind}: no page of the window listened, {after} ms after it was asked"),
        Some(told) => format!("connectorNoWindow: {kind}: the page was told after {} ms and gave no answer, {after} ms after it was asked", (told - begun).as_millis()),
    }
}

fn forget_old(calls: &mut VecDeque<Call>, now: i64) {
    while calls.len() > KEPT || calls.front().is_some_and(|call| call.at < now - KEPT_FOR) {
        calls.pop_front();
    }
}

/// The door while it is open. Its own few threads, so that closing it leaves nothing behind and a
/// long call takes none of the application's.
struct Open {
    runtime: tokio::runtime::Runtime,
    closing: CancellationToken,
    /// Answers once nobody can knock any more.
    closed: mpsc::Receiver<()>,
}

impl Open {
    /// Closes the door at once; the calls under way are given up (what a tool is reading is read
    /// to its end, and answered to nobody).
    fn close(self) {
        self.closing.cancel();
        if self.closed.recv_timeout(DOOR_CLOSES).is_err() {
            faults::note("connector", "the door was slow to close");
        }
        self.runtime.shutdown_background();
    }
}

/// The connector of one data folder. `lib.rs` keeps one for the application.
pub struct Connector {
    shared: Arc<Shared>,
    open: Mutex<Option<Open>>,
}

impl Connector {
    /// One with a turn of its own to ask the sources in, whose window listens already.
    #[cfg(test)]
    fn new(data: &Path, tell: impl Fn(Told) + Send + Sync + 'static) -> Connector {
        let made = Connector::beside(data, Default::default(), tell);
        made.page_listens("the tests'");
        made
    }

    /// A connector turned off, that tells `tell` what the window has to know, and asks the sources
    /// in the same turn as the window (`collect`).
    pub(crate) fn beside(data: &Path, collect: crate::CollectState, tell: impl Fn(Told) + Send + Sync + 'static) -> Connector {
        let shared = Arc::new_cyclic(|me| Shared {
            me: me.clone(),
            data: data.to_path_buf(),
            collect,
            searches: Default::default(),
            lists_begin: Mutex::default(),
            words_asked: Default::default(),
            discover: Default::default(),
            settings: RwLock::default(),
            listening: AtomicBool::new(false),
            taken: AtomicBool::new(false),
            hosts: Mutex::default(),
            calls: Mutex::default(),
            asked: Mutex::default(),
            page: Mutex::default(),
            numbers: AtomicU64::new(0),
            telling: Mutex::default(),
            tell: Box::new(tell),
            trying: Mutex::default(),
            turn_to_try: Default::default(),
            takes: OnceLock::new(),
            pictured: Mutex::default(),
        });
        Connector { shared, open: Mutex::new(None) }
    }

    /// Gives it what takes the window's picture (`picture`): `takes` is called off the window's thread.
    pub fn pictured_by(&self, takes: impl Fn(f64) -> AppResult<Vec<u8>> + Send + Sync + 'static) {
        let _ = self.shared.takes.set(Box::new(takes));
    }

    /// `follow`, for the settings the user chose: as Armarius opens, and when they change. Where
    /// Armarius is is said for as long as the connector is left on (`hosts::WHERE`), for what has
    /// to start it without having been told. Not for the door closed as Armarius ends: what was
    /// said stays, and the next question opens Armarius again.
    pub fn follow_chosen(&self, settings: &ConnectorSettings) {
        if let Err(error) = hosts::tell_where(&self.shared.data, settings.on) {
            faults::note("connector", &format!("where Armarius is could not be said: {error}"));
        }
        self.follow(settings);
    }

    /// Takes the settings as they now are: opens the door, or closes it. An area turned on or off
    /// counts from the next call. A door that cannot be opened is written in the journal of
    /// faults, and the state says that nothing listens.
    pub fn follow(&self, settings: &ConnectorSettings) {
        *self.shared.settings.write().unwrap_or_else(PoisonError::into_inner) = settings.clone();
        self.shared.trials_allowed();
        self.shared.discover_allowed();
        let mut open = lock(&self.open);
        if settings.on == open.is_some() {
            // (turned off after a door that could not be opened: nothing holds it any more)
            if !settings.on && self.shared.taken.swap(false, Ordering::SeqCst) {
                self.shared.tell_state();
            }
            return;
        }
        if let Some(open) = open.take() {
            open.close();
            self.shared.listening.store(false, Ordering::SeqCst);
            lock(&self.shared.hosts).clear();
        } else {
            match self.listen() {
                Ok(opened) => {
                    *open = Some(opened);
                    self.shared.listening.store(true, Ordering::SeqCst);
                    self.shared.taken.store(false, Ordering::SeqCst);
                }
                Err(error) => {
                    let taken = matches!(error.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::AddrInUse);
                    self.shared.taken.store(taken, Ordering::SeqCst);
                    faults::note("connector", &format!("the door could not be opened: {error}"));
                }
            }
        }
        drop(open);
        self.shared.tell_state();
    }

    fn listen(&self) -> std::io::Result<Open> {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).max_blocking_threads(THREADS_THAT_WAIT).thread_name("connector").enable_all().build()?;
        let name = door::Name::of(&self.shared.data);
        let mut listener = {
            let _within = runtime.enter();
            door::Listener::open(&name)?
        };
        let closing = CancellationToken::new();
        let (says_closed, closed) = mpsc::channel();
        let (shared, stop) = (self.shared.clone(), closing.clone());
        runtime.spawn(async move {
            loop {
                let visitor = tokio::select! {
                    _ = stop.cancelled() => break,
                    visitor = listener.accept() => visitor,
                };
                match visitor {
                    Ok(visitor) => drop(tokio::spawn(server::serve(shared.clone(), visitor, stop.child_token()))),
                    Err(error) => {
                        faults::note("connector", &format!("the door: {error}"));
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                }
            }
            drop(listener);
            while door::is_there(&name) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let _ = says_closed.send(());
        });
        Ok(Open { runtime, closing, closed })
    }

    pub fn state(&self) -> ConnectorState {
        self.shared.state()
    }

    /// A page of the window listens from now on: what it has to answer and was not told, the oldest
    /// first. A page of another name takes the place of the one before, which will answer nothing
    /// more: all that has no answer yet is for it.
    pub fn page_listens(&self, name: &str) -> Vec<Asked> {
        let _in_order = lock(&self.shared.telling);
        let mut page = lock(&self.shared.page);
        let another = page.as_deref() != Some(name);
        *page = Some(name.to_string());
        let mut asked = lock(&self.shared.asked);
        let mut given: Vec<Asked> = Vec::new();
        for (id, question) in asked.iter_mut() {
            // (what a call given up asked is not done: its assistant may be gone)
            if (another || question.told.is_none()) && !question.over.as_ref().is_some_and(CancellationToken::is_cancelled) {
                question.told = Some(Instant::now());
                given.push(Asked { id: *id, kind: question.kind.clone(), payload: question.payload.clone() });
            }
        }
        given.sort_unstable_by_key(|question| question.id);
        given
    }

    /// The window's answer to what it was asked (`Told::Ask`): `{ "ok": … }`, or
    /// `{ "error": { "code", "detail" } }`. One that comes too late is dropped.
    pub fn answer(&self, id: u64, result: Value) {
        if let Some(question) = lock(&self.shared.asked).remove(&id) {
            let _ = question.answer.send(result);
        }
    }
}

impl Drop for Connector {
    fn drop(&mut self) {
        if let Some(open) = lock(&self.open).take() {
            open.close();
        }
    }
}
