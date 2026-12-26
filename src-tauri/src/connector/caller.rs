//! One call of an assistant's, and how much of Armarius an assistant takes at a time (session CR5).
//!
//! An assistant is a program: nothing keeps it from writing a thousand calls at once. So each
//! connection has so many calls under way, and no more: one over is refused at once
//! (`connectorBusy`), whatever the others do. Of those under way two run at a time, and the others
//! wait their turn without a thread, as does a call that waits for the sources (`Caller::come_back`).
//! What tries a look takes one turn more, common to every assistant: the window wears one thing at
//! a time, and rests between two, for the user to press a button of its bar.
//!
//! A call nobody waits for any more (given up after its time, cancelled, its assistant gone) is over:
//! it is not run if it was waiting, and changes nothing of the window if it was running.

use super::trial::{Trial, Turn};
use super::{Answer, Shared, lock, tools};
use crate::error::{AppError, AppResult};
use serde_json::{Map, Value};
use std::ops::Deref;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

/// The calls one assistant has under way, at most, and how many of them run at a time.
pub const UNDER_WAY: usize = 32;
const RUNNING: usize = 2;
/// The looks it has tried at once, at most: each takes the window some two seconds, and those of
/// every assistant follow one another.
pub const TRIALS: usize = 4;
/// How long the window is left alone after a look was tried.
pub const RESTS: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(2) };
/// How long a call waits for the end of an asking before it says where it is. The call waits because
/// an assistant cannot: it has nothing to wait with, and asks again at once. Long enough that it does
/// not ask thirty times for fifty books, and short enough to leave the call the time to look for
/// itself before and after (`server::LONGEST_CALL`).
pub const WAITS: Duration = Duration::from_secs(15);
const NEWS: Duration = if cfg!(test) { Duration::from_secs(5) } else { WAITS };

/// What one assistant may take, for as long as it is connected.
pub struct Places {
    under_way: Arc<Semaphore>,
    running: Arc<Semaphore>,
    trials: Arc<Semaphore>,
    /// Cancelled when it goes.
    pub gone: CancellationToken,
}

impl Default for Places {
    fn default() -> Places {
        let of = |places| Arc::new(Semaphore::new(places));
        Places { under_way: of(UNDER_WAY), running: of(RUNNING), trials: of(TRIALS), gone: CancellationToken::new() }
    }
}

/// Who calls a tool: `Shared`, and what is this call's own.
#[derive(Clone)]
pub struct Caller {
    pub(super) shared: Arc<Shared>,
    /// The number of the assistant's connection.
    pub(super) connection: u64,
    gone: CancellationToken,
    over: CancellationToken,
    /// The asking of the sources the answer waits for (see `come_back`).
    awaits: Arc<Mutex<Option<String>>>,
}

impl Deref for Caller {
    type Target = Shared;
    fn deref(&self) -> &Shared {
        &self.shared
    }
}

impl Caller {
    pub(super) fn new(shared: Arc<Shared>, connection: u64, places: &Places) -> Caller {
        Caller { shared, connection, gone: places.gone.clone(), over: places.gone.child_token(), awaits: Arc::default() }
    }

    /// Whether its assistant has left.
    pub(super) fn gone(&self) -> bool {
        self.gone.is_cancelled()
    }

    /// Refused once nobody waits for the answer.
    pub(super) fn awaited(&self) -> AppResult<()> {
        if self.over.is_cancelled() { Err(AppError::new("cancelled", "nobody waits for this call any more")) } else { Ok(()) }
    }

    /// What `Shared::ask_window` does, for a call that is still waited for.
    pub fn ask_window(&self, kind: &str, payload: Value) -> AppResult<Value> {
        self.awaited()?;
        self.shared.ask_window(kind, payload, Some(&self.over))
    }

    /// The tool answers where an asking of the sources is, and there may soon be more to say: it is
    /// run once more when that asking ends, or some seconds later, and that answer is the one given.
    /// (Said rather than waited for on the tool's thread, which the other calls need.)
    pub fn come_back(&self, asking: &str) {
        *lock(&self.awaits) = Some(asking.to_string());
    }

    fn is_under_way(&self, asking: &str) -> bool {
        if asking == super::discover::CHECKS { self.discover.checking() > 0 } else { self.searches.of(asking).is_some_and(|search| !search.finished) }
    }

    /// Runs a tool in its turn, for so long at most.
    pub(super) async fn answered(&self, places: &Places, tool: &'static tools::Tool, arguments: Map<String, Value>, longest: Duration) -> AppResult<Answer> {
        // (whatever ends this function, the call is over with it)
        let _over = self.over.clone().drop_guard();
        let one_of = |places: &Arc<Semaphore>, most: usize, what: &str| places.clone().try_acquire_owned().map_err(|_| AppError::new("connectorBusy", format!("{most} {what} at a time")));
        // (held until the work ends, which may be after the call is given up)
        let tries = Trial::of(tool).is_some();
        let held = Arc::new((one_of(&places.under_way, UNDER_WAY, "calls")?, if tries { Some(one_of(&places.trials, TRIALS, "trials of a look")?) } else { None }));
        let work = async {
            let turn = if tries { Some(self.shared.clone().turn_to_try().await) } else { None };
            let first = self.run(places, tool, arguments.clone(), (held.clone(), turn)).await;
            let Some(asking) = lock(&self.awaits).take() else { return first };
            let until = Instant::now() + NEWS;
            while Instant::now() < until && self.is_under_way(&asking) {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            self.run(places, tool, arguments.clone(), (held.clone(), None::<Turn>)).await
        };
        tokio::select! {
            answer = tokio::time::timeout(longest, work) => answer.unwrap_or_else(|_| Err(AppError::new("connectorTooLong", format!("{} s", longest.as_secs())))),
            () = self.over.cancelled() => Err(AppError::new("cancelled", "")),
        }
    }

    /// Runs a tool on a thread that may wait. Given up meanwhile, the thread reads what it was
    /// reading to its end, and its answer goes to nobody.
    async fn run(&self, places: &Places, tool: &'static tools::Tool, arguments: Map<String, Value>, held: impl Send + 'static) -> AppResult<Answer> {
        let Ok(running) = places.running.clone().acquire_owned().await else { return Err(AppError::new("internal", "no place to run")) };
        let caller = self.clone();
        let work = tokio::task::spawn_blocking(move || {
            let _held = (held, running);
            caller.awaited()?;
            Shared::run(&caller, tool, arguments)
        });
        // (a panic: its own line is in the journal of faults already)
        work.await.unwrap_or_else(|panicked| Err(AppError::new("internal", panicked)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connector::{Area, Connector};
    use crate::settings::ConnectorSettings;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static RAN: AtomicUsize = AtomicUsize::new(0);
    static SLOW: tools::Tool = tools::Tool {
        name: "slow",
        title: "Slow",
        description: "",
        area: Area::Library,
        effect: tools::Effect::READS,
        takes: || json!({}),
        required: &[],
        ours: &[],
        run: |_, _| {
            RAN.fetch_add(1, Ordering::SeqCst);
            // (well over what the calls below are given, for a busy computer)
            std::thread::sleep(Duration::from_millis(4_000));
            Ok(Answer { value: json!({}), summary: String::new(), books: None })
        },
    };

    /// So many calls under way, two of them running; one over is refused at once, and one given up
    /// while it waits is never run.
    #[test]
    fn an_assistant_has_so_many_calls_under_way() {
        let connector = Connector::new(&std::env::temp_dir(), |_| {});
        *connector.shared.settings.write().unwrap() = ConnectorSettings { on: true, ..Default::default() };
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let (one, two) = (Places::default(), Places::default());
            let ask = |places: &'static Places, longest: u64| {
                let caller = Caller::new(connector.shared.clone(), 1, places);
                async move { caller.answered(places, &SLOW, Map::new(), Duration::from_millis(longest)).await.err().map(|error| error.code) }
            };
            let (one, two): (&'static Places, &'static Places) = (Box::leak(Box::new(one)), Box::leak(Box::new(two)));
            let mut calls: Vec<_> = (0..UNDER_WAY).map(|_| tokio::spawn(ask(one, 2_000))).collect();
            tokio::time::sleep(Duration::from_millis(30)).await;
            let from = Instant::now();
            assert_eq!(ask(one, 60_000).await, Some("connectorBusy"));
            assert!(from.elapsed() < Duration::from_millis(1_500));
            // (another assistant's are its own)
            assert_eq!(ask(two, 60_000).await, None);
            for call in calls.drain(..) {
                assert_eq!(call.await.unwrap(), Some("connectorTooLong"));
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert_eq!(RAN.load(Ordering::SeqCst), RUNNING + 1);
            assert_eq!(ask(one, 60_000).await, None);
            // gone: what it asks is over
            one.gone.cancel();
            assert_eq!(ask(one, 60_000).await, Some("cancelled"));
            assert_eq!(RAN.load(Ordering::SeqCst), RUNNING + 2);
        });
    }
}
