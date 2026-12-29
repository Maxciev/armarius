//! What the relay carries, and what it answers by itself (`relay` finds Armarius, or opens it).
//!
//! An assistant starts the relay with itself, says hello and asks for the list of tools long before
//! anybody asks it anything. No Armarius is opened for that: while none is joined the relay is
//! asleep, and a server of its own answers (`server::serve_asleep`: Armarius's own words, by the
//! same code, with no tool to run). The first call of a tool has Armarius found, or opened; what the
//! assistant said to open the conversation is said to it again, its answer kept from the assistant,
//! who had one; and the call goes through. From then on every line is carried as it came, both ways.
//! When Armarius closes its door, the calls it did not answer itself are answered here
//! (`connectorClosed`, as its own answer is), and the relay is asleep again: it ends with the assistant alone.
//!
//! A message is a line. Of a line the relay reads what it is (its method, its number, the call it
//! gives up), and changes nothing. What it holds at a time: a line of `LONGEST_LINE` each way, the
//! calls that wait for Armarius (as much again, and no more of them than Armarius would take), the
//! two lines the conversation opened with, `MOST_ASKED` of what has no answer yet, and the last list
//! of tools the assistant was given. A longer line
//! is carried by pieces to an Armarius that is open, which has its own bound, and is refused while
//! none is.

use super::{caller, server};
use rmcp::model::{ClientJsonRpcMessage, ClientRequest, GetMeta, ProtocolVersion, RequestId};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{self, Write};
use std::pin::Pin;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::time::Instant;
use tokio_util::bytes::BytesMut;

/// The longest line held whole: the longest answer, with its picture, is under a megabyte.
const LONGEST_LINE: usize = 2 << 20;
/// How much is read at once.
const AT_ONCE: usize = 64 << 10;
/// How much is kept of what was asked and has no answer; beyond it the oldest is forgotten, and is
/// not answered if Armarius closes.
const MOST_ASKED: usize = 1 << 20;
/// Once the assistant has said its last word, the answers still coming are carried until none
/// has come for so long, and no longer than so long in all.
const QUIET: Duration = Duration::from_secs(1);
const LAST_ANSWERS: Duration = Duration::from_secs(5);
/// How long an Armarius whose door is open has to answer what it is told again.
const GREETED_IN: Duration = Duration::from_secs(10);
/// The number the relay itself asks the list of tools under.
const LIST: &str = "armarius-relay-list";

/// Why Armarius could not be reached: a code of docs/CONNECTOR.md, then a few words.
pub(super) type Refusal = (&'static str, String);

pub(super) trait Both: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Both for T {}
/// The way to an Armarius, or to the relay's own server.
pub(super) type Door = Box<dyn Both>;

// ---------------------------------------------------------------- Lines

#[derive(Debug, PartialEq)]
enum Piece {
    /// A whole line, its end included.
    Line(Vec<u8>),
    /// A piece of one that is too long to be held.
    Part { bytes: Vec<u8>, first: bool, last: bool },
    /// Nothing more comes. (A line cut short is no message: neither side reads one.)
    End,
}

#[derive(Default)]
struct Lines {
    held: BytesMut,
    /// How much of `held` has no end of line.
    looked: usize,
    /// In the middle of a line that is too long.
    long: bool,
}

impl Lines {
    /// The next piece. Left off half way, nothing is lost.
    async fn next(&mut self, from: &mut (impl AsyncRead + Unpin)) -> Piece {
        loop {
            if let Some(end) = self.held[self.looked..].iter().position(|byte| *byte == b'\n') {
                // (a copy: a short line that is kept would hold all that was read with it)
                let bytes = self.held.split_to(self.looked + end + 1).to_vec();
                self.looked = 0;
                return if std::mem::take(&mut self.long) { Piece::Part { bytes, first: false, last: true } } else { Piece::Line(bytes) };
            }
            self.looked = self.held.len();
            if self.looked > if self.long { 0 } else { LONGEST_LINE } {
                self.looked = 0;
                let bytes = std::mem::take(&mut self.held).to_vec();
                return Piece::Part { bytes, first: !std::mem::replace(&mut self.long, true), last: false };
            }
            self.held.reserve(AT_ONCE);
            if !matches!((&mut *from).take(AT_ONCE as u64).read_buf(&mut self.held).await, Ok(1..)) {
                return Piece::End;
            }
        }
    }
}

/// What the relay reads of a line; nothing of one it does not understand.
#[derive(Deserialize, Default)]
struct Said {
    jsonrpc: Option<String>,
    id: Option<RequestId>,
    method: Option<String>,
    params: Option<Value>,
}

/// A line without the mark some programs begin with.
fn bare(line: &[u8]) -> &[u8] {
    line.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(line)
}

/// A request, as Armarius would read it; None when it would not take it for one.
fn request(line: &[u8]) -> Option<ClientRequest> {
    match serde_json::from_slice(bare(line)) {
        Ok(ClientJsonRpcMessage::Request(request)) => Some(request.request),
        _ => None,
    }
}

impl Said {
    fn of(line: &[u8]) -> Said {
        let line = bare(line).trim_ascii_start();
        // (a list would be read as the fields in their order)
        let said: Said = if line.starts_with(b"{") { serde_json::from_slice(line).unwrap_or_default() } else { Said::default() };
        if said.jsonrpc.as_deref() == Some("2.0") { said } else { Said::default() }
    }

    fn is(&self, method: &str) -> bool {
        self.method.as_deref() == Some(method)
    }

    /// The request this answers.
    fn answers(&self) -> Option<&RequestId> {
        self.id.as_ref().filter(|_| self.method.is_none())
    }

    /// Whether a request says its revision: only those of 2026-07-28 do.
    fn of_today(&self) -> bool {
        self.params.as_ref().is_some_and(|params| params["_meta"]["io.modelcontextprotocol/protocolVersion"].is_string())
    }

    /// Whether it is a call that Armarius would run a tool for: well formed, from an assistant that
    /// said hello (`greeted`), or that says in it all that its revision asks.
    fn needs_armarius(&self, line: &[u8], greeted: bool) -> bool {
        if !self.is("tools/call") {
            return false;
        }
        let Some(call @ ClientRequest::CallToolRequest(_)) = request(line) else { return false };
        let (meta, today) = (call.get_meta(), ProtocolVersion::V_2026_07_28);
        match meta.protocol_version() {
            Some(revision) => ProtocolVersion::KNOWN_VERSIONS.contains(&revision) && (meta.missing_required_keys(&today).is_empty() || (greeted && revision.as_str() < today.as_str())),
            None => greeted,
        }
    }

    /// The request it says it no longer waits for.
    fn gives_up(&self) -> Option<RequestId> {
        self.is("notifications/cancelled").then(|| serde_json::from_value(self.params.as_ref()?.get("requestId")?.clone()).ok()).flatten()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Call,
    /// A well-formed `initialize`.
    Hello,
    List,
    Other,
}

/// A request that has no answer yet.
struct Request {
    id: RequestId,
    kind: Kind,
    of_today: bool,
    /// The line itself, of what the relay can answer in Armarius's place.
    line: Vec<u8>,
}

impl Request {
    fn size(&self) -> usize {
        let id = if let RequestId::String(id) = &self.id { id.len() } else { 0 };
        size_of::<Request>() + id + self.line.len()
    }
}

/// The requests one side was given and has not answered, the oldest first, and what they weigh.
#[derive(Default)]
struct Asked(VecDeque<Request>, usize);

impl Asked {
    fn note(&mut self, said: &Said, line: &[u8]) {
        let (Some(id), Some(_)) = (&said.id, &said.method) else { return };
        let kind = match said.method.as_deref() {
            Some("tools/call") => Kind::Call,
            Some("tools/list") => Kind::List,
            Some("initialize") if matches!(request(line), Some(ClientRequest::InitializeRequest(_))) => Kind::Hello,
            _ => Kind::Other,
        };
        let request = Request { id: id.clone(), kind, of_today: said.of_today(), line: if kind == Kind::Call { Vec::new() } else { line.to_vec() } };
        self.1 += request.size();
        self.0.push_back(request);
        while self.1 > MOST_ASKED {
            self.1 -= self.0.pop_front().map_or(self.1, |oldest| oldest.size());
        }
    }

    /// Answered, or given up.
    fn settled(&mut self, id: &RequestId) -> Option<Request> {
        let settled = self.0.iter().position(|one| one.id == *id).and_then(|at| self.0.remove(at))?;
        self.1 -= settled.size();
        Some(settled)
    }

    fn has(&self, kind: Kind) -> bool {
        self.0.iter().any(|one| one.kind == kind)
    }
}

// ---------------------------------------------------------------- Who answers

/// An Armarius, or the relay's own server.
struct Side {
    read: ReadHalf<Door>,
    write: WriteHalf<Door>,
    lines: Lines,
    asked: Asked,
}

impl Side {
    fn of(door: Door) -> Side {
        let (read, write) = tokio::io::split(door);
        Side { read, write, lines: Lines::default(), asked: Asked::default() }
    }

    /// The relay's own.
    fn asleep() -> Side {
        let (ours, theirs) = tokio::io::duplex(AT_ONCE);
        tokio::spawn(server::serve_asleep(theirs));
        Side::of(Box::new(ours))
    }

    /// The answer to this request, which the assistant is not given; None when the door closes.
    async fn answer(&mut self, id: &RequestId) -> Option<Vec<u8>> {
        loop {
            match self.lines.next(&mut self.read).await {
                Piece::Line(line) if Said::of(&line).answers() == Some(id) => return Some(line),
                Piece::End => return None,
                _ => {}
            }
        }
    }

    /// Says to it what the assistant had said to open the conversation. None when it does not answer.
    async fn greet(&mut self, hello: &Hello) -> Option<()> {
        let Some((id, line)) = &hello.initialize else { return Some(()) };
        self.write.write_all(line).await.ok()?;
        self.answer(id).await?;
        if let Some(line) = &hello.initialized {
            self.write.write_all(line).await.ok()?;
        }
        Some(())
    }

    /// Its list of tools. None when it does not answer.
    async fn tools(&mut self) -> Option<Value> {
        let request = json!({ "jsonrpc": "2.0", "id": LIST, "method": "tools/list" });
        self.write.write_all(format!("{request}\n").as_bytes()).await.ok()?;
        let mut answer: Value = serde_json::from_slice(&self.answer(&RequestId::String(LIST.into())).await?).ok()?;
        Some(answer["result"]["tools"].take())
    }
}

/// What the assistant said to open the conversation, as it said it: the last of each. An
/// `initialize` counts once it was answered: one that was refused opened nothing, and would be
/// refused again.
#[derive(Clone, Default)]
struct Hello {
    initialize: Option<(RequestId, Vec<u8>)>,
    initialized: Option<Vec<u8>>,
    /// How many times something of it was said.
    times: usize,
}

/// An Armarius found, on the way to be joined.
struct Found {
    side: Side,
    /// How much of `Hello` it was told (`Hello::times`).
    told: usize,
    /// Its tools, when they were asked for.
    tools: Option<Value>,
}

async fn greeted(mut side: Side, hello: Hello) -> Result<Found, Refusal> {
    let telling = async {
        side.greet(&hello).await?;
        // (without `initialize`, the assistant is of the revision that cannot be told of a change)
        if hello.initialize.is_some() { side.tools().await.map(Some) } else { Some(None) }
    };
    match tokio::time::timeout(GREETED_IN, telling).await {
        Ok(Some(tools)) => Ok(Found { side, told: hello.times, tools }),
        _ => Err(("connectorNoDoor", "Armarius accepted the connection, but did not answer".into())),
    }
}

// ---------------------------------------------------------------- The carrying

/// What is being written, and to whom: nothing more is read of the assistant until it is.
struct Writing {
    to_armarius: bool,
    bytes: Vec<u8>,
    done: usize,
}

/// Where a line that is too long goes.
#[derive(Clone, Copy, PartialEq)]
enum Long {
    ToArmarius,
    Nowhere,
}

type Waking = Pin<Box<dyn Future<Output = Result<Found, Refusal>> + Send>>;

/// The assistant reads no more.
struct Gone;

enum Event {
    Assistant(Piece),
    Asleep(Piece),
    Armarius(Piece),
    Wrote(io::Result<usize>),
    Found(Result<Found, Refusal>),
    Quiet,
}

struct Carrier<O, F> {
    output: O,
    find: F,
    hello: Hello,
    /// The relay's own server.
    asleep: Side,
    armarius: Option<Side>,
    /// Armarius on its way, and the calls that wait for it.
    waking: Option<Waking>,
    waiting: VecDeque<(Said, Vec<u8>)>,
    writing: Option<Writing>,
    /// The tools the assistant was last told of, by whoever answered it.
    listed: Option<Value>,
    long: Option<Long>,
    /// Whether the assistant was given a piece of a line, and not its end.
    cut: bool,
}

/// Carries until the assistant goes. `door`: an Armarius that was open already; `find` finds one, or
/// opens it.
pub(super) async fn carry<W>(mut input: impl AsyncRead + Unpin, output: impl AsyncWrite + Unpin, door: Option<Door>, find: impl Fn() -> W)
where
    W: Future<Output = Result<Door, Refusal>> + Send + 'static,
{
    let mut carrier = Carrier {
        output,
        find,
        hello: Hello::default(),
        asleep: Side::asleep(),
        armarius: door.map(Side::of),
        waking: None,
        waiting: VecDeque::new(),
        writing: None,
        listed: None,
        long: None,
        cut: false,
    };
    let mut lines = Lines::default();
    let mut said_all: Option<Instant> = None;
    loop {
        let settled = carrier.waking.is_none() && carrier.writing.is_none();
        if said_all.is_some() && settled && carrier.armarius.is_none() && carrier.asleep.asked.0.is_empty() {
            return;
        }
        let wait = said_all.map_or(Duration::MAX, |since| QUIET.min(LAST_ANSWERS.saturating_sub(since.elapsed())));
        let Carrier { asleep, armarius, waking, writing, .. } = &mut carrier;
        let (from_armarius, to_armarius) = armarius.as_mut().map(|side| ((&mut side.lines, &mut side.read), &mut side.write)).unzip();
        let to_asleep = &mut asleep.write;
        let written = writing.is_none();
        // (what comes next depends on whether it is accepted, which the relay's own server says at once)
        let greeting = from_armarius.is_none() && asleep.asked.has(Kind::Hello);
        let listing = asleep.asked.has(Kind::List);
        let event = tokio::select! {
            piece = lines.next(&mut input), if written && !greeting && said_all.is_none() => Event::Assistant(piece),
            piece = asleep.lines.next(&mut asleep.read) => Event::Asleep(piece),
            piece = async {
                match from_armarius {
                    Some((lines, read)) => lines.next(read).await,
                    None => std::future::pending().await,
                }
            } => Event::Armarius(piece),
            wrote = async {
                match (writing, to_armarius) {
                    (Some(writing), Some(armarius)) if writing.to_armarius => armarius.write(&writing.bytes[writing.done..]).await,
                    (Some(writing), _) => to_asleep.write(&writing.bytes[writing.done..]).await,
                    _ => std::future::pending().await,
                }
            } => Event::Wrote(wrote),
            // (once the relay's own server has all it was being given, and has told the tools it was asked for)
            found = async {
                match waking {
                    Some(waking) => waking.await,
                    None => std::future::pending().await,
                }
            }, if written && !listing => Event::Found(found),
            () = tokio::time::sleep(wait), if said_all.is_some() && settled => Event::Quiet,
        };
        let handled = match event {
            Event::Assistant(Piece::End) => {
                said_all = Some(Instant::now());
                Ok(())
            }
            Event::Assistant(piece) => carrier.heard(piece).await,
            Event::Asleep(piece) => carrier.answered_here(piece).await,
            Event::Armarius(piece) => carrier.answered(piece).await,
            Event::Wrote(wrote) => {
                carrier.wrote(wrote);
                Ok(())
            }
            Event::Found(found) => {
                // (the time its answers have begins now)
                said_all = said_all.map(|_| Instant::now());
                carrier.found(found).await
            }
            Event::Quiet => return,
        };
        if handled.is_err() {
            return;
        }
    }
}

impl<O, F, W> Carrier<O, F>
where
    O: AsyncWrite + Unpin,
    F: Fn() -> W,
    W: Future<Output = Result<Door, Refusal>> + Send + 'static,
{
    async fn give(&mut self, bytes: &[u8]) -> Result<(), Gone> {
        self.output.write_all(bytes).await.map_err(|_| Gone)?;
        self.output.flush().await.map_err(|_| Gone)
    }

    async fn say(&mut self, message: Value) -> Result<(), Gone> {
        self.give(format!("{message}\n").as_bytes()).await
    }

    /// Answers a call in Armarius's place.
    async fn refuse(&mut self, id: &RequestId, of_today: bool, code: &'static str, why: &str) -> Result<(), Gone> {
        self.say(json!({ "jsonrpc": "2.0", "id": id, "result": server::not_answered(code, why, of_today) })).await
    }

    /// Something of the assistant's.
    async fn heard(&mut self, piece: Piece) -> Result<(), Gone> {
        let line = match piece {
            Piece::Line(line) => line,
            Piece::Part { bytes, first, last } => return self.heard_part(bytes, first, last).await,
            Piece::End => return Ok(()),
        };
        let said = Said::of(&line);
        if said.is("notifications/initialized") && line.len() <= MOST_ASKED {
            (self.hello.initialized, self.hello.times) = (Some(line.clone()), self.hello.times + 1);
        }
        if self.armarius.is_none() {
            // (one that Armarius would refuse opens nothing: it is told what is wrong, as Armarius would)
            if said.needs_armarius(&line, self.hello.initialize.is_some()) {
                return self.wait(said, line).await;
            }
            let given_up = said.gives_up().and_then(|id| self.waiting.iter().position(|(call, _)| call.id.as_ref() == Some(&id)));
            if let Some(at) = given_up {
                self.waiting.remove(at);
                return Ok(());
            }
        }
        self.send([(said, line)]);
        Ok(())
    }

    /// A piece of a line that is too long: to Armarius when it is open, refused once when it is not.
    async fn heard_part(&mut self, bytes: Vec<u8>, first: bool, last: bool) -> Result<(), Gone> {
        if first {
            self.long = Some(if self.armarius.is_some() { Long::ToArmarius } else { Long::Nowhere });
        }
        let to = if last { self.long.take() } else { self.long };
        if to == Some(Long::ToArmarius) {
            self.writing = Some(Writing { to_armarius: true, bytes, done: 0 });
        } else if first {
            let why = format!("Invalid request: a message can hold {LONGEST_LINE} bytes at most");
            return self.say(json!({ "jsonrpc": "2.0", "error": { "code": -32600, "message": why } })).await;
        }
        Ok(())
    }

    /// Lines to whoever answers now.
    fn send(&mut self, lines: impl IntoIterator<Item = (Said, Vec<u8>)>) {
        let to_armarius = self.armarius.is_some();
        let side = self.armarius.as_mut().unwrap_or(&mut self.asleep);
        let mut bytes = Vec::new();
        for (said, line) in lines {
            if let Some(id) = said.gives_up() {
                side.asked.settled(&id);
            }
            side.asked.note(&said, &line);
            bytes.extend(line);
        }
        if !bytes.is_empty() {
            self.writing = Some(Writing { to_armarius, bytes, done: 0 });
        }
    }

    /// A call that needs Armarius: it waits, and Armarius is looked for.
    async fn wait(&mut self, said: Said, line: Vec<u8>) -> Result<(), Gone> {
        let held: usize = self.waiting.iter().map(|(_, line)| line.len()).sum();
        if let Some(id) = &said.id
            && (self.waiting.len() >= caller::UNDER_WAY || (held > 0 && held + line.len() > LONGEST_LINE))
        {
            return self.refuse(id, said.of_today(), "connectorBusy", &format!("{} calls at a time", caller::UNDER_WAY)).await;
        }
        self.waiting.push_back((said, line));
        if self.waking.is_none() {
            let finding = (self.find)();
            self.waking = Some(Box::pin(async { Ok(Found { side: Side::of(finding.await?), told: 0, tools: None }) }));
        }
        Ok(())
    }

    /// An Armarius was found, or was told what the assistant had said to open the conversation; or
    /// neither, and the calls that waited are told why.
    async fn found(&mut self, found: Result<Found, Refusal>) -> Result<(), Gone> {
        self.waking = None;
        match found {
            Err((code, why)) => {
                let _ = writeln!(io::stderr(), "{code}: {why}");
                for (call, _) in std::mem::take(&mut self.waiting) {
                    if let Some(id) = &call.id {
                        self.refuse(id, call.of_today(), code, &why).await?;
                    }
                }
            }
            // (nothing of it yet; or it was said again meanwhile)
            Ok(found) if found.told < self.hello.times => self.waking = Some(Box::pin(greeted(found.side, self.hello.clone()))),
            Ok(found) => {
                self.armarius = Some(found.side);
                if let Some(tools) = found.tools.filter(Value::is_array)
                    && self.listed.as_ref().is_some_and(|listed| *listed != tools)
                {
                    self.listed = Some(tools);
                    self.say(json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" })).await?;
                }
                let waiting = std::mem::take(&mut self.waiting);
                self.send(waiting);
            }
        }
        Ok(())
    }

    fn wrote(&mut self, wrote: io::Result<usize>) {
        let Some(writing) = &mut self.writing else { return };
        match wrote {
            Ok(length) if length > 0 && writing.done + length < writing.bytes.len() => writing.done += length,
            // (all of it; or the door closed, which its other half sees too)
            _ => self.writing = None,
        }
    }

    /// What an answer teaches: the hello that was accepted, the tools the assistant knows of.
    fn learn(&mut self, asked: Option<Request>, answer: &[u8]) {
        let Some(asked) = asked.filter(|asked| matches!(asked.kind, Kind::Hello | Kind::List)) else { return };
        let mut result = serde_json::from_slice::<Value>(answer).map(|mut answer| answer["result"].take()).unwrap_or_default();
        if asked.kind == Kind::Hello && result.is_object() {
            (self.hello.initialize, self.hello.times) = (Some((asked.id, asked.line)), self.hello.times + 1);
        } else if asked.kind == Kind::List && result["tools"].is_array() {
            self.listed = Some(result["tools"].take());
        }
    }

    /// Something of Armarius's.
    async fn answered(&mut self, piece: Piece) -> Result<(), Gone> {
        match piece {
            Piece::Line(line) => {
                if let (Some(armarius), Some(id)) = (&mut self.armarius, Said::of(&line).answers()) {
                    let asked = armarius.asked.settled(id);
                    self.learn(asked, &line);
                }
                self.give(&line).await
            }
            Piece::Part { bytes, last, .. } => {
                self.cut = !last;
                self.give(&bytes).await
            }
            Piece::End => self.fall_asleep().await,
        }
    }

    /// Something of the relay's own server's.
    async fn answered_here(&mut self, piece: Piece) -> Result<(), Gone> {
        match piece {
            Piece::Line(line) => {
                if let Some(id) = Said::of(&line).answers() {
                    let asked = self.asleep.asked.settled(id);
                    self.learn(asked, &line);
                }
                self.give(&line).await
            }
            Piece::Part { bytes, .. } => self.give(&bytes).await,
            // (nothing known ends it; another takes its place, and what it had not answered is said)
            Piece::End => {
                let left = std::mem::replace(&mut self.asleep, Side::asleep()).asked.0;
                self.writing.take_if(|writing| !writing.to_armarius);
                self.greet_here().await;
                for one in left {
                    self.say(json!({ "jsonrpc": "2.0", "id": one.id, "error": { "code": -32603, "message": "Not answered: ask again" } })).await?;
                }
                Ok(())
            }
        }
    }

    async fn greet_here(&mut self) {
        let _ = tokio::time::timeout(GREETED_IN, self.asleep.greet(&self.hello)).await;
    }

    /// Armarius closed its door: the calls it had not answered are answered, and what the relay can
    /// answer by itself is asked of its own server.
    async fn fall_asleep(&mut self) -> Result<(), Gone> {
        let Some(armarius) = self.armarius.take() else { return Ok(()) };
        let _ = writeln!(io::stderr(), "Armarius closed the connection: it was closed, or its connector was turned off. The next tool call looks for it again.");
        self.writing = None;
        self.long = self.long.map(|_| Long::Nowhere);
        if std::mem::take(&mut self.cut) {
            self.give(b"\n").await?;
        }
        // (a new one: what the assistant said meanwhile, to open the conversation, was said to Armarius)
        let before = std::mem::replace(&mut self.asleep, Side::asleep());
        let (calls, others): (Vec<_>, Vec<_>) = before.asked.0.into_iter().chain(armarius.asked.0).partition(|one| one.kind == Kind::Call);
        for call in calls {
            self.refuse(&call.id, call.of_today, "connectorClosed", server::CLOSED).await?;
        }
        let others: Vec<_> = others.into_iter().map(|one| (Said::of(&one.line), one.line)).collect();
        self.greet_here().await;
        self.send(others);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncBufReadExt, BufReader, DuplexStream};
    use tokio::sync::Semaphore;

    /// What the Armarius of these tests was told, each time it was opened.
    type Heard = Arc<Mutex<Vec<Vec<Value>>>>;

    /// An assistant of the tests', the relay in the middle, and an Armarius that is not one: it
    /// answers a call by its number, but for the tools `hold` (never), `cut` (half an answer, then
    /// it closes) and `close`. The clock is the tests' own (`start_paused`): it goes on only when
    /// nobody has anything to do, however slow the computer is.
    struct Talk {
        write: WriteHalf<DuplexStream>,
        read: tokio::io::Lines<BufReader<ReadHalf<DuplexStream>>>,
        heard: Heard,
        relay: tokio::task::JoinHandle<()>,
    }

    /// What the Armarius of a test does.
    #[derive(Clone)]
    struct Plan {
        /// Open before the relay.
        open: bool,
        /// Why it cannot be opened, the first times.
        refused: Vec<&'static str>,
        /// Its tools, each time it is opened, the last for all that follow. `MUTE`: it answers
        /// nothing; `LEAVES`: it closes at the first word.
        tools: Vec<Value>,
        /// It is opened, and answers a hello, by one of these each time.
        may_open: Arc<Semaphore>,
        may_greet: Arc<Semaphore>,
    }

    const MUTE: &str = "mute";
    const LEAVES: &str = "leaves";

    impl Default for Plan {
        fn default() -> Plan {
            let freely = || Arc::new(Semaphore::new(1000));
            Plan { open: false, refused: Vec::new(), tools: vec![server::tools_listed()], may_open: freely(), may_greet: freely() }
        }
    }

    fn not_yet() -> Arc<Semaphore> {
        Arc::new(Semaphore::new(0))
    }

    async fn one_of(these: &Semaphore) {
        these.acquire().await.unwrap().forget();
    }

    async fn armarius(door: DuplexStream, heard: Heard, at: usize, plan: Plan) {
        let tools = plan.tools.get(at).or(plan.tools.last()).unwrap();
        let (read, mut write) = tokio::io::split(door);
        let mut lines = BufReader::new(read).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                heard.lock().unwrap()[at].push(json!(line.len()));
                continue;
            };
            heard.lock().unwrap()[at].push(message.clone());
            if *tools == MUTE {
                continue;
            }
            let result = match (message["method"].as_str(), message["params"]["name"].as_str()) {
                _ if *tools == LEAVES => return,
                (_, Some("hold")) => continue,
                (_, Some("close")) => return,
                (_, Some("cut")) => {
                    let _ = write.write_all(br#"{"jsonrpc":"2.0","id":"#).await;
                    return;
                }
                (Some("tools/list"), _) => json!({ "tools": tools }),
                (Some("initialize"), _) => {
                    one_of(&plan.may_greet).await;
                    json!({ "from": "Armarius" })
                }
                _ if message.get("id").is_none() => continue,
                (method, _) => json!({ "did": method }),
            };
            let _ = write.write_all(format!("{}\n", json!({ "jsonrpc": "2.0", "id": message["id"], "result": result })).as_bytes()).await;
        }
    }

    impl Talk {
        fn with(plan: Plan) -> Talk {
            let (ours, theirs) = tokio::io::duplex(1 << 16);
            let (heard, tries) = (Heard::default(), Arc::new(Mutex::new(plan.refused.clone().into_iter())));
            let opens = {
                let (heard, plan) = (heard.clone(), plan.clone());
                move || {
                    let (door, inside) = tokio::io::duplex(1 << 16);
                    heard.lock().unwrap().push(Vec::new());
                    let at = heard.lock().unwrap().len() - 1;
                    tokio::spawn(armarius(inside, heard.clone(), at, plan.clone()));
                    Box::new(door) as Door
                }
            };
            let door = plan.open.then(&opens);
            let find = move || {
                let (refused, opens, may_open) = (tries.lock().unwrap().next(), opens.clone(), plan.may_open.clone());
                async move {
                    one_of(&may_open).await;
                    refused.map_or_else(|| Ok(opens()), |code| Err((code, "not today".to_string())))
                }
            };
            let (input, output) = tokio::io::split(theirs);
            let relay = tokio::spawn(carry(input, output, door, find));
            let (read, write) = tokio::io::split(ours);
            Talk { write, read: BufReader::new(read).lines(), heard, relay }
        }

        fn new() -> Talk {
            Talk::with(Plan::default())
        }

        async fn say(&mut self, message: &Value) {
            self.write.write_all(format!("{message}\n").as_bytes()).await.unwrap();
        }

        async fn next(&mut self) -> Value {
            let line = tokio::time::timeout(Duration::from_secs(20), self.read.next_line()).await.expect("an answer in time");
            serde_json::from_str(&line.unwrap().expect("the relay is there")).unwrap()
        }

        async fn ask(&mut self, message: Value) -> Value {
            self.say(&message).await;
            self.next().await
        }

        /// Opens the conversation, as the revisions before the last do.
        async fn hello(&mut self) {
            let answer = self.ask(hello()).await;
            assert_eq!(answer["result"]["serverInfo"]["name"], "armarius", "{answer}");
            self.say(&initialized()).await;
        }

        /// What each Armarius heard, by its methods.
        fn heard(&self) -> Vec<Vec<String>> {
            let name = |message: &Value| message["params"]["name"].as_str().or(message["method"].as_str()).map_or_else(|| message.to_string(), String::from);
            self.heard.lock().unwrap().iter().map(|heard| heard.iter().map(name).collect()).collect()
        }

        /// The assistant goes: the relay ends.
        async fn leave(self) {
            drop((self.write, self.read));
            tokio::time::timeout(Duration::from_secs(10), self.relay).await.expect("the relay ends with its assistant").unwrap();
        }
    }

    fn hello() -> Value {
        json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "tester", "version": "1" } } })
    }

    fn initialized() -> Value {
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
    }

    fn call(id: impl Into<Value>, tool: &str) -> Value {
        json!({ "jsonrpc": "2.0", "id": id.into(), "method": "tools/call", "params": { "name": tool, "arguments": {} } })
    }

    fn request(id: u64, method: &str) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "method": method })
    }

    fn code(answer: &Value) -> &str {
        assert_eq!(answer["result"]["isError"], true, "{answer}");
        answer["result"]["structuredContent"]["code"].as_str().unwrap()
    }

    const GREETING: [&str; 3] = ["initialize", "notifications/initialized", "tools/list"];

    fn greeted_then(more: &[&str]) -> Vec<String> {
        GREETING.iter().chain(more).map(|word| word.to_string()).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn armarius_is_opened_by_a_call_and_told_what_was_said_before_it() {
        let mut talk = Talk::new();
        talk.hello().await;
        assert_eq!(talk.ask(request(1, "tools/list")).await["result"]["tools"], server::tools_listed());
        assert_eq!(talk.ask(request(2, "ping")).await["result"], json!({}));
        assert!(talk.heard().is_empty(), "opened for nothing");
        // (no answer but the call's: the greeting's stay with the relay)
        assert_eq!(talk.ask(call(3, "one")).await, json!({ "jsonrpc": "2.0", "id": 3, "result": { "did": "tools/call" } }));
        assert_eq!(talk.heard(), [greeted_then(&["one"])]);
        assert_eq!(talk.heard.lock().unwrap()[0][0], hello());
        // open, everything is Armarius's: what the relay does not know too
        assert_eq!(talk.ask(request(4, "tomorrow/invents")).await["result"]["did"], "tomorrow/invents");
        talk.say(&json!({ "neither": "this" })).await;
        talk.write.write_all(b"nor this\n").await.unwrap();
        assert_eq!(talk.ask(request(5, "ping")).await["result"]["did"], "ping");
        assert_eq!(talk.heard()[0][4..], ["tomorrow/invents", r#"{"neither":"this"}"#, "8", "ping"]);
        talk.leave().await;
    }

    #[tokio::test(start_paused = true)]
    async fn an_armarius_that_was_open_answers_from_the_first_word() {
        let mut talk = Talk::with(Plan { open: true, tools: vec![json!([])], ..Plan::default() });
        assert_eq!(talk.ask(hello()).await["result"]["from"], "Armarius");
        talk.say(&initialized()).await;
        assert_eq!(talk.ask(request(1, "tools/list")).await["result"]["tools"], json!([]));
        assert_eq!(talk.ask(call(2, "one")).await["id"], 2);
        // it closes: the relay's own server has never been spoken to, and answers
        assert_eq!(code(&talk.ask(call(3, "close")).await), "connectorClosed");
        assert_eq!(talk.ask(request(4, "tools/list")).await["result"]["tools"], server::tools_listed());
        talk.leave().await;
    }

    #[tokio::test(start_paused = true)]
    async fn armarius_closed_the_calls_are_answered_and_the_next_opens_it_again() {
        let mut talk = Talk::new();
        talk.hello().await;
        talk.say(&call("a", "hold")).await;
        talk.say(&call(7, "hold")).await;
        talk.say(&call(7, "hold")).await;
        let mut answers = vec![talk.ask(call("b", "close")).await];
        for _ in 0..3 {
            answers.push(talk.next().await);
        }
        assert!(answers.iter().all(|answer| code(answer) == "connectorClosed" && answer["result"].get("resultType").is_none()), "{answers:?}");
        assert_eq!(answers.iter().map(|answer| answer["id"].clone()).collect::<Vec<_>>(), [json!("a"), json!(7), json!(7), json!("b")]);
        assert_eq!(talk.ask(request(8, "tools/list")).await["id"], 8);
        assert_eq!(talk.heard().len(), 1, "opened again for nothing");
        assert_eq!(talk.ask(call(9, "one")).await["result"]["did"], "tools/call");
        assert_eq!(talk.heard()[1], greeted_then(&["one"]));
        // in the middle of an answer: the piece is not given, the call is answered whole
        assert_eq!(code(&talk.ask(call(10, "cut")).await), "connectorClosed");
        talk.leave().await;
    }

    /// What Armarius answered before it closed is given, and is not said to be lost: one answer each.
    #[tokio::test(start_paused = true)]
    async fn each_call_has_one_answer_when_armarius_closes() {
        let mut talk = Talk::new();
        talk.hello().await;
        let together: String = (1..=30).map(|id| format!("{}\n", call(id, if id == 30 { "close" } else { ["one", "hold"][id % 2] }))).collect();
        talk.write.write_all(together.as_bytes()).await.unwrap();
        let mut answered = Vec::new();
        for _ in 0..30 {
            let answer = talk.next().await;
            let id = answer["id"].as_u64().unwrap();
            assert_eq!(answer["result"]["did"] == "tools/call", id % 2 == 0 && id != 30, "{answer}");
            answered.push(id);
        }
        answered.sort_unstable();
        assert_eq!(answered, (1..=30).collect::<Vec<_>>());
        assert_eq!(talk.ask(request(31, "ping")).await["id"], 31, "nothing more");
        talk.leave().await;
    }

    #[tokio::test(start_paused = true)]
    async fn what_the_relay_can_answer_is_answered_when_armarius_closes_before() {
        let mut talk = Talk::with(Plan { open: true, tools: vec![json!([])], ..Plan::default() });
        // written at once, behind a call that closes it
        let together = [call(1, "close"), hello(), request(2, "tools/list")].map(|message| format!("{message}\n")).concat();
        talk.write.write_all(together.as_bytes()).await.unwrap();
        assert_eq!(code(&talk.next().await), "connectorClosed");
        assert_eq!(talk.next().await["result"]["serverInfo"]["name"], "armarius");
        assert_eq!(talk.next().await["result"]["tools"], server::tools_listed());
        talk.leave().await;
    }

    #[tokio::test(start_paused = true)]
    async fn an_armarius_that_cannot_be_opened_is_said_and_tried_again() {
        let may_open = not_yet();
        let mut talk = Talk::with(Plan { refused: vec!["connectorNoDoor", "connectorNotYours"], may_open: may_open.clone(), ..Plan::default() });
        talk.hello().await;
        talk.say(&call(1, "one")).await;
        talk.say(&call(2, "two")).await;
        // (the relay answers what it can meanwhile, and one that is given up is not told)
        talk.say(&json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 2 } })).await;
        assert_eq!(talk.ask(request(3, "ping")).await["id"], 3);
        may_open.add_permits(3);
        let answer = talk.next().await;
        assert_eq!((code(&answer), &answer["id"], &answer["result"]["structuredContent"]["detail"]), ("connectorNoDoor", &json!(1), &json!("not today")));
        // another user's took its place meanwhile
        assert_eq!(code(&talk.ask(call(4, "one")).await), "connectorNotYours");
        assert_eq!(talk.ask(call(5, "one")).await["id"], 5);
        assert_eq!(talk.heard(), [greeted_then(&["one"])]);
        talk.leave().await;
    }

    #[tokio::test(start_paused = true)]
    async fn no_more_calls_wait_than_armarius_would_take() {
        let may_open = not_yet();
        let mut talk = Talk::with(Plan { may_open: may_open.clone(), ..Plan::default() });
        talk.hello().await;
        for id in 0..caller::UNDER_WAY {
            talk.say(&call(id, "one")).await;
        }
        let answer = talk.ask(call("over", "one")).await;
        assert_eq!((code(&answer), &answer["id"]), ("connectorBusy", &json!("over")));
        may_open.add_permits(1);
        for id in 0..caller::UNDER_WAY {
            assert_eq!(talk.next().await["id"], id);
        }
        talk.leave().await;
    }

    #[tokio::test(start_paused = true)]
    async fn other_tools_than_were_told_are_said_once() {
        let mut talk = Talk::with(Plan { tools: vec![json!([{ "name": "of tomorrow" }])], ..Plan::default() });
        talk.hello().await;
        // not to one that never asked for the list
        assert_eq!(talk.ask(call(1, "close")).await["id"], 1);
        talk.ask(request(2, "tools/list")).await;
        assert_eq!(talk.ask(call(3, "one")).await["method"], "notifications/tools/list_changed");
        assert_eq!(talk.next().await["id"], 3);
        assert_eq!(talk.ask(request(4, "tools/list")).await["result"]["tools"][0]["name"], "of tomorrow");
        assert_eq!(talk.ask(call(5, "close")).await["id"], 5);
        assert_eq!(talk.ask(call(6, "one")).await["id"], 6);
        talk.leave().await;
    }

    /// Armarius replaced while the relay stays: the first told its tools itself.
    #[tokio::test(start_paused = true)]
    async fn the_tools_of_an_armarius_that_took_anothers_place_are_said() {
        let of = |name: &str| json!([{ "name": name }]);
        let mut talk = Talk::with(Plan { open: true, tools: vec![of("one"), of("two"), of("two"), of("three")], ..Plan::default() });
        talk.ask(hello()).await;
        talk.say(&initialized()).await;
        assert_eq!(talk.ask(request(1, "tools/list")).await["result"]["tools"], of("one"));
        assert_eq!(code(&talk.ask(call(2, "close")).await), "connectorClosed");
        assert_eq!(talk.ask(call(3, "one")).await["method"], "notifications/tools/list_changed");
        assert_eq!(talk.next().await["id"], 3);
        // the same again: said once; and another: said
        talk.ask(call(4, "close")).await;
        assert_eq!(talk.ask(call(5, "one")).await["id"], 5);
        talk.ask(call(6, "close")).await;
        assert_eq!(talk.ask(call(7, "one")).await["method"], "notifications/tools/list_changed");
        assert_eq!(talk.next().await["id"], 7);
        talk.leave().await;
    }

    #[tokio::test(start_paused = true)]
    async fn an_armarius_that_opens_and_does_not_answer_is_said() {
        let mut talk = Talk::with(Plan { tools: vec![json!(MUTE), json!(LEAVES), json!([])], ..Plan::default() });
        talk.hello().await;
        for (id, waited) in [(1, GREETED_IN), (2, Duration::ZERO)] {
            let from = Instant::now();
            let answer = talk.ask(call(id, "one")).await;
            assert_eq!((code(&answer), &answer["result"]["structuredContent"]["detail"]), ("connectorNoDoor", &json!("Armarius accepted the connection, but did not answer")));
            assert!(from.elapsed() >= waited && from.elapsed() < waited + Duration::from_secs(1), "{:?}", from.elapsed());
        }
        assert_eq!(talk.ask(call(3, "one")).await["id"], 3);
        talk.leave().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_hello_said_while_another_is_given_to_armarius_is_given_too() {
        let may_greet = not_yet();
        let mut talk = Talk::with(Plan { may_greet: may_greet.clone(), ..Plan::default() });
        talk.hello().await;
        talk.say(&call(1, "one")).await;
        // (the clock goes on once Armarius has the first, and waits)
        tokio::time::sleep(Duration::from_millis(1)).await;
        assert_eq!(talk.heard(), [["initialize"]]);
        let mut second = hello();
        (second["id"], second["params"]["clientInfo"]["name"]) = (json!("again"), json!("another"));
        assert_eq!(talk.ask(second.clone()).await["id"], "again");
        may_greet.add_permits(2);
        assert_eq!(talk.next().await["id"], 1);
        assert_eq!(talk.heard(), [[GREETING.to_vec(), GREETING.to_vec(), vec!["one"]].concat()]);
        assert_eq!(talk.heard.lock().unwrap()[0][3], second);
        talk.leave().await;
    }

    /// What is written at once, the hello and a call behind it, is as said one after the other.
    #[tokio::test(start_paused = true)]
    async fn a_call_written_behind_its_hello_opens_armarius() {
        let mut talk = Talk::new();
        let together = [hello(), initialized(), request(1, "tools/list"), call(2, "one")].map(|message| format!("{message}\n")).concat();
        talk.write.write_all(together.as_bytes()).await.unwrap();
        for id in 0..3 {
            assert_eq!(talk.next().await["id"], id);
        }
        assert_eq!(talk.heard(), [greeted_then(&["one"])]);
        talk.leave().await;
    }

    /// What Armarius would not take for a call opens nothing, before a hello and after.
    #[tokio::test(start_paused = true)]
    async fn what_is_no_call_opens_nothing() {
        let mut talk = Talk::new();
        let version = |more: Value| {
            let mut meta = json!({ "io.modelcontextprotocol/protocolVersion": "2026-07-28" });
            meta.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            let mut call = call(9, "one");
            call["params"]["_meta"] = meta;
            call
        };
        // a hello that is none, then a call
        let mut hollow = hello();
        hollow["params"] = json!({});
        assert!(talk.ask(hollow).await["error"].is_object());
        assert_eq!(talk.ask(call(1, "one")).await["error"]["code"], -32602);
        for greeted in [false, true] {
            if greeted {
                talk.hello().await;
            }
            // the revision of today, and not all it asks for; one nobody knows
            assert_eq!(talk.ask(version(json!({}))).await["error"]["code"], -32602);
            let unknown = version(json!({ "io.modelcontextprotocol/protocolVersion": "2199-01-01", "io.modelcontextprotocol/clientCapabilities": {} }));
            assert!(talk.ask(unknown).await["error"].is_object());
            // no message of the protocol's: a list of its fields, one that does not say what it is
            if greeted {
                let mut unsaid = call(2, "one");
                unsaid.as_object_mut().unwrap().remove("jsonrpc");
                for odd in [json!([1, "tools/call", { "name": "one" }]), json!(["2.0", 1, "tools/call", { "name": "one" }]), unsaid] {
                    let answer = talk.ask(odd).await;
                    assert_eq!((&answer["error"]["code"], answer.get("id")), (&json!(-32600), None), "{answer}");
                }
            }
        }
        // a hello refused after one that was not: the first still holds
        let mut hollow = hello();
        hollow["params"] = json!({ "protocolVersion": 5 });
        assert!(talk.ask(hollow).await["error"].is_object());
        assert!(talk.heard().is_empty(), "{:?}", talk.heard());
        assert_eq!(talk.ask(call(3, "one")).await["id"], 3);
        assert_eq!(talk.heard.lock().unwrap()[0][0], hello());
        // all that today's revision asks for, and no hello
        let mut other = Talk::new();
        assert_eq!(other.ask(version(json!({ "io.modelcontextprotocol/clientCapabilities": {} }))).await["id"], 9);
        assert_eq!(other.heard(), [["one"]]);
        other.leave().await;
        talk.leave().await;
    }

    #[tokio::test(start_paused = true)]
    async fn odd_words_open_nothing() {
        let mut talk = Talk::new();
        // a call before anybody said who they are, nor of which revision
        assert_eq!(talk.ask(call(1, "one")).await["error"]["code"], -32602);
        talk.hello().await;
        // not JSON: no answer, as Armarius gives none. A call that waits for no answer; one with no name
        talk.write.write_all(b"\n\r\nnot JSON\n{\"jsonrpc\":\n\xff\xfe\n").await.unwrap();
        talk.say(&json!({ "jsonrpc": "2.0", "method": "tools/call", "params": { "name": "one" } })).await;
        assert_eq!(talk.ask(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call" })).await["error"]["code"], -32602);
        // several messages in one
        assert_eq!(talk.ask(json!([call(3, "one"), call(4, "one")])).await, json!({ "jsonrpc": "2.0", "error": { "code": -32600, "message": "Invalid request" } }));
        // hello twice, and a number used twice
        assert_eq!(talk.ask(hello()).await["result"]["serverInfo"]["name"], "armarius");
        for _ in 0..2 {
            assert_eq!(talk.ask(request(5, "ping")).await["id"], 5);
        }
        assert!(talk.heard().is_empty(), "{:?}", talk.heard());
        assert_eq!(talk.ask(call(6, "one")).await["id"], 6);
        assert_eq!(talk.heard(), [greeted_then(&["one"])]);
        talk.leave().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_line_without_an_end_is_not_held() {
        // asleep: refused once, and what follows it is read
        let mut talk = Talk::new();
        talk.hello().await;
        let piece = vec![b'x'; 1 << 20];
        for _ in 0..8 {
            talk.write.write_all(&piece).await.unwrap();
        }
        talk.write.write_all(b"\n").await.unwrap();
        assert_eq!(talk.next().await["error"]["code"], -32600);
        assert_eq!(talk.ask(request(1, "ping")).await["id"], 1);
        // open: carried to its end, whole
        assert_eq!(talk.ask(call(2, "one")).await["id"], 2);
        for _ in 0..8 {
            talk.write.write_all(&piece).await.unwrap();
        }
        talk.write.write_all(b"\n").await.unwrap();
        assert_eq!(talk.ask(request(3, "ping")).await["id"], 3);
        assert_eq!(talk.heard()[0][4..], [(8 << 20).to_string(), "ping".to_string()]);
        talk.leave().await;
        // and what is held of it is bounded
        let (mut lines, endless) = (Lines::default(), vec![b'x'; 5 << 20]);
        let mut from = endless.as_slice();
        let (mut longest, mut all) = (0, 0);
        while let Piece::Part { bytes, first, last } = lines.next(&mut from).await {
            assert!(!last && first == (all == 0));
            (longest, all) = (longest.max(bytes.len()), all + bytes.len());
        }
        assert_eq!(all, 5 << 20);
        assert!(longest <= LONGEST_LINE + AT_ONCE, "{longest}");
    }

    #[test]
    fn what_has_no_answer_is_kept_within_a_bound() {
        let mut asked = Asked::default();
        for id in 0..100_000 {
            asked.note(&Said::of(call(id, "one").to_string().as_bytes()), b"");
        }
        assert!(asked.1 <= MOST_ASKED && asked.0.len() > 1_000);
        assert_eq!(asked.0.back().unwrap().id, RequestId::Number(99_999));
        for one in asked.0.iter().map(|one| one.id.clone()).collect::<Vec<_>>() {
            asked.settled(&one);
        }
        assert_eq!((asked.0.len(), asked.1), (0, 0));
        // a number longer than all that is kept
        asked.note(&Said::of(call("x".repeat(2 << 20), "one").to_string().as_bytes()), b"");
        assert_eq!((asked.0.len(), asked.1), (0, 0));
    }

    #[tokio::test(start_paused = true)]
    async fn an_assistant_that_goes_ends_the_relay() {
        // asleep: at once
        let mut talk = Talk::new();
        talk.hello().await;
        let from = Instant::now();
        talk.leave().await;
        assert_eq!(from.elapsed(), Duration::ZERO);
        // in the middle of an opening, gone for good
        let may_open = not_yet();
        let mut talk = Talk::with(Plan { may_open: may_open.clone(), ..Plan::default() });
        talk.hello().await;
        talk.say(&call(1, "one")).await;
        drop((talk.write, talk.read));
        may_open.add_permits(1);
        tokio::time::timeout(Duration::from_secs(10), talk.relay).await.expect("the relay ends").unwrap();
        // in the middle of an opening, still reading: its last call is answered
        let may_open = not_yet();
        let mut talk = Talk::with(Plan { may_open: may_open.clone(), ..Plan::default() });
        talk.hello().await;
        talk.say(&call(2, "one")).await;
        talk.write.shutdown().await.unwrap();
        may_open.add_permits(1);
        assert_eq!(talk.next().await["id"], 2);
        talk.leave().await;
    }
}
