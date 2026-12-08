//! Covers enhanced in the background: a line of books waiting, a few of them worked on at the
//! same time, while the user goes on with something else.
//!
//! The engine uses the graphics card, which several covers share well up to a point: on the
//! maintainer's laptop, four covers take 26 seconds one after another, 21 two at a time and 17
//! four at a time. `WORKERS` are run together; should a cover fail while others are running (a
//! graphics card short of memory, say), it is tried again by itself and the rest of the line is
//! then done one cover at a time.

use super::enhance::{Enhanced, Progress};
use crate::error::{AppError, AppResult};
use crate::sorting::Cover;
use crate::sorting::evidence::CoverSize;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Covers worked on at the same time.
pub const WORKERS: usize = 3;

/// One cover to enhance.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Job {
    /// The book's number in the index when it was asked for: the window knows it by that.
    pub book: i64,
    /// The id in the book's card, noted when the job is put in the line (see `named`): the job
    /// finds its book by it, whatever number the index gives the book by the time its turn
    /// comes, and finds none when the library is another one by then.
    #[serde(skip)]
    pub card: Option<String>,
    /// A cover found online that the user chose: it becomes the book's cover first. None for
    /// the cover the book already has.
    pub cover: Option<Cover>,
    /// The batch of "To organize" the book is looked at in: its choice of cover then becomes
    /// "the book's own", so that writing the batch does not put the small cover back.
    pub batch: Option<String>,
    /// The user agreed to the engine being downloaded when it is not on this computer.
    pub download: bool,
    #[serde(skip)]
    retried: bool,
}

impl Job {
    /// The cover a book already has.
    pub fn own(book: i64, download: bool) -> Job {
        Job { book, download, ..Default::default() }
    }
}

struct Running {
    book: i64,
    cancel: Arc<AtomicBool>,
    progress: Option<Progress>,
    /// Another cover was worked on at some time while this one was: a failure may come from
    /// sharing the graphics card, even if the others are over when it comes.
    company: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunningView {
    pub book: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Done {
    pub book: i64,
    pub before: CoverSize,
    pub after: CoverSize,
    /// The batch of "To organize" whose choice of cover was changed, when there was one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Failed {
    pub book: i64,
    #[serde(serialize_with = "crate::error::as_said")]
    pub error: AppError,
}

/// The line as the interface shows it.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub running: Vec<RunningView>,
    pub waiting: Vec<i64>,
    /// Covers done, and those that could not be, since the line last started from nothing.
    pub done: Vec<Done>,
    pub failed: Vec<Failed>,
    /// Covers asked for since the line last started from nothing, and how many are over with.
    pub asked: usize,
    pub finished: usize,
}

#[derive(Default)]
struct Inner {
    waiting: VecDeque<Job>,
    running: Vec<Running>,
    done: Vec<Done>,
    failed: Vec<Failed>,
    asked: usize,
    finished: usize,
    workers: usize,
    /// How many covers may be worked on together; 0 until the first cover is asked for.
    limit: usize,
}

#[derive(Default)]
pub struct Queue {
    inner: Mutex<Inner>,
}

/// The jobs with the id of their book's card noted (see `Job::card`). A book the index does not
/// have keeps none, and its job will say the book is not in the library.
pub fn named(data: &std::path::Path, jobs: Vec<Job>) -> Vec<Job> {
    let cards: std::collections::HashMap<i64, String> = crate::folder::index::ids_by_uuid(data).unwrap_or_default().into_iter().map(|(card, number)| (number, card)).collect();
    jobs.into_iter().map(|job| Job { card: cards.get(&job.book).cloned().or(job.card.clone()), ..job }).collect()
}

/// What does one job: the book's cover enhanced, or why not.
pub type Work<'a> = &'a dyn Fn(&Job, &AtomicBool, &dyn Fn(Progress)) -> AppResult<Enhanced>;

/// Errors that say the cover itself cannot be done: trying again alone would change nothing.
const FINAL: [&str; 10] = [
    "cancelled",
    "enhanceNotNeeded",
    "enhanceEngineMissing",
    "enhanceUnsupported",
    "enhanceDownloadFailed",
    "enhanceDownloadCorrupt",
    "badImage",
    "bookNotInLibrary",
    "coverUnavailable",
    "coverChanged",
];

impl Queue {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn view(&self) -> View {
        let q = self.lock();
        View {
            running: q.running.iter().map(|r| RunningView { book: r.book, progress: r.progress.clone() }).collect(),
            waiting: q.waiting.iter().map(|j| j.book).collect(),
            done: q.done.clone(),
            failed: q.failed.clone(),
            asked: q.asked,
            finished: q.finished,
        }
    }

    /// Puts covers in the line (a book already in it is not added twice) and says how many more
    /// workers are to be started: each of them calls `work`.
    pub fn add(&self, jobs: Vec<Job>) -> usize {
        let mut q = self.lock();
        if q.running.is_empty() && q.waiting.is_empty() {
            // a new line: what the last one did is no longer shown
            q.done.clear();
            q.failed.clear();
            q.asked = 0;
            q.finished = 0;
            q.limit = WORKERS;
        }
        for job in jobs {
            let here = q.running.iter().any(|r| r.book == job.book) || q.waiting.iter().any(|j| j.book == job.book);
            if !here {
                q.done.retain(|d| d.book != job.book);
                q.failed.retain(|f| f.book != job.book);
                q.waiting.push_back(job);
                q.asked += 1;
            }
        }
        let wanted = q.limit.min(q.waiting.len() + q.running.len());
        let more = wanted.saturating_sub(q.workers);
        q.workers += more;
        more
    }

    /// Stops one book's cover (waiting or being done), or the whole line.
    pub fn cancel(&self, book: Option<i64>) {
        let mut q = self.lock();
        let before = q.waiting.len();
        q.waiting.retain(|j| book.is_some_and(|b| j.book != b));
        q.asked = q.asked.saturating_sub(before - q.waiting.len());
        for running in q.running.iter().filter(|r| book.is_none_or(|b| r.book == b)) {
            running.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Forgets what was done, once the line is empty.
    pub fn clear(&self) {
        let mut q = self.lock();
        if q.running.is_empty() && q.waiting.is_empty() {
            q.done.clear();
            q.failed.clear();
            q.asked = 0;
            q.finished = 0;
        }
    }

    /// One worker: takes covers from the line until none is left. `changed` is told the state of
    /// the line each time it changes.
    pub fn work(&self, run: Work, changed: &dyn Fn(View)) {
        loop {
            let (job, cancel) = {
                let mut q = self.lock();
                // one cover at a time: a worker leaves while another is at work (that one comes
                // back here when it is done, and takes what is left)
                if q.limit <= 1 && !q.running.is_empty() {
                    q.workers -= 1;
                    return;
                }
                let Some(job) = q.waiting.pop_front() else {
                    q.workers -= 1;
                    return;
                };
                let cancel = Arc::new(AtomicBool::new(false));
                let company = !q.running.is_empty();
                for other in q.running.iter_mut() {
                    other.company = true;
                }
                q.running.push(Running { book: job.book, cancel: cancel.clone(), progress: None, company });
                (job, cancel)
            };
            changed(self.view());
            let result = run(&job, &cancel, &|progress| {
                // (told about whole percents only: the engine speaks a hundred times as often)
                let step = |p: &Progress| match p {
                    Progress::Download { done, total } => (0, (done * 100).checked_div(*total).unwrap_or(0)),
                    Progress::Enhance { percent } => (1, *percent as u64),
                };
                let moved = {
                    let mut q = self.lock();
                    let Some(running) = q.running.iter_mut().find(|r| r.book == job.book) else { return };
                    let moved = running.progress.as_ref().map(step) != Some(step(&progress));
                    running.progress = Some(progress);
                    moved
                };
                if moved {
                    changed(self.view());
                }
            });
            {
                let mut q = self.lock();
                let alone = !q.running.iter().any(|r| r.book == job.book && r.company);
                q.running.retain(|r| r.book != job.book);
                match result {
                    Ok(done) => {
                        // (the batch is named only when its choice of cover was changed)
                        let batch = job.cover.as_ref().and(job.batch.clone());
                        q.done.push(Done { book: job.book, before: done.before, after: done.after, batch });
                        q.finished += 1;
                    }
                    Err(e) if e.code == "cancelled" => q.asked = q.asked.saturating_sub(1),
                    Err(e) if !alone && !job.retried && !FINAL.contains(&e.code) => {
                        // perhaps too many at once for this graphics card: again, by itself
                        q.limit = 1;
                        q.waiting.push_front(Job { retried: true, ..job });
                    }
                    Err(error) => {
                        q.failed.push(Failed { book: job.book, error });
                        q.finished += 1;
                    }
                }
            }
            changed(self.view());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibre::Book;
    use std::sync::Barrier;
    use std::sync::atomic::AtomicUsize;

    fn job(book: i64) -> Job {
        Job { book, ..Default::default() }
    }

    fn enhanced() -> Enhanced {
        Enhanced { book: Book::default(), before: CoverSize { w: 300, h: 450, bytes: None }, after: CoverSize { w: 1200, h: 1800, bytes: None } }
    }

    type Runner = Arc<dyn Fn(&Job, &AtomicBool, &dyn Fn(Progress)) -> AppResult<Enhanced> + Send + Sync>;

    /// Starts the workers `add` asked for and waits until the line is empty.
    fn drain(queue: &Arc<Queue>, workers: usize, run: Runner) {
        let threads: Vec<_> = (0..workers)
            .map(|_| {
                let (queue, run) = (queue.clone(), run.clone());
                std::thread::spawn(move || queue.work(&*run, &|_| {}))
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
    }

    #[test]
    fn a_job_is_named_by_its_book_s_card() {
        let tmp = std::env::temp_dir().join(format!("armarius-queue-named-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        crate::folder::ensure_marker(&library, 0).unwrap();
        let dir = library.join("Ann Author/Alpha");
        std::fs::create_dir_all(&dir).unwrap();
        crate::folder::card::Card { format: 1, id: "card-alpha".into(), title: "Alpha".into(), ..Default::default() }.write(&dir).unwrap();
        crate::folder::index::scan(&library, &data, |_, _| {}).unwrap();
        let number = crate::folder::index::by_card_id(&data, "card-alpha").unwrap().unwrap().id;
        let jobs = named(&data, vec![Job::own(number, false), Job::own(number + 100, false)]);
        assert_eq!(jobs[0].card.as_deref(), Some("card-alpha"));
        assert_eq!(jobs[1].card, None);
        crate::folder::index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn does_several_covers_at_a_time_and_each_once() {
        let queue = Arc::new(Queue::default());
        let workers = queue.add((1..=7).map(job).collect());
        assert_eq!(workers, WORKERS);
        // a book already in the line is not added again, and needs no more workers
        assert_eq!(queue.add(vec![job(3), job(7)]), 0);
        assert_eq!(queue.view().asked, 7);

        let together = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let (t, m) = (together.clone(), most.clone());
        // (the first three covers start together: the test waits for all three to be at work)
        let gate = Arc::new(Barrier::new(WORKERS));
        let first = Arc::new(AtomicUsize::new(0));
        drain(
            &queue,
            workers,
            Arc::new(move |_, _, progress| {
                let now = t.fetch_add(1, Ordering::SeqCst) + 1;
                m.fetch_max(now, Ordering::SeqCst);
                if first.fetch_add(1, Ordering::SeqCst) < WORKERS {
                    gate.wait();
                }
                progress(Progress::Enhance { percent: 50.0 });
                m.fetch_max(t.load(Ordering::SeqCst), Ordering::SeqCst);
                t.fetch_sub(1, Ordering::SeqCst);
                Ok(enhanced())
            }),
        );
        let view = queue.view();
        assert_eq!(most.load(Ordering::SeqCst), WORKERS);
        assert_eq!((view.asked, view.finished, view.done.len(), view.failed.len()), (7, 7, 7, 0));
        let mut books: Vec<i64> = view.done.iter().map(|d| d.book).collect();
        books.sort();
        assert_eq!(books, [1, 2, 3, 4, 5, 6, 7]);
        assert!(view.running.is_empty() && view.waiting.is_empty());

        // a new line starts from nothing; "clear" forgets a line that is over
        assert_eq!(queue.add(vec![job(9)]), 1);
        assert_eq!((queue.view().asked, queue.view().done.len()), (1, 0));
        drain(&queue, 1, Arc::new(|_, _, _| Ok(enhanced())));
        queue.clear();
        assert_eq!((queue.view().asked, queue.view().done.len()), (0, 0));
    }

    #[test]
    fn tries_a_cover_again_by_itself_then_goes_on_one_at_a_time() {
        let queue = Arc::new(Queue::default());
        let workers = queue.add((1..=6).map(job).collect());
        let together = Arc::new(AtomicUsize::new(0));
        let tries = Arc::new(Mutex::new(Vec::<(i64, usize)>::new()));
        let (t, seen) = (together.clone(), tries.clone());
        let gate = Arc::new(Barrier::new(WORKERS));
        let first = Arc::new(AtomicUsize::new(0));
        let book_two = Arc::new(AtomicUsize::new(0));
        drain(
            &queue,
            workers,
            Arc::new(move |job, _, _| {
                let now = t.fetch_add(1, Ordering::SeqCst) + 1;
                if first.fetch_add(1, Ordering::SeqCst) < WORKERS {
                    gate.wait();
                }
                seen.lock().unwrap().push((job.book, now));
                // book 2 fails the first time, with books 1 and 3 (all three start together), and
                // succeeds alone; book 5 always fails
                let result = match job.book {
                    2 if book_two.fetch_add(1, Ordering::SeqCst) == 0 => Err(AppError::new("enhanceFailed", "vkAllocateMemory failed")),
                    5 => Err(AppError::new("enhanceFailed", "no")),
                    _ => Ok(enhanced()),
                };
                t.fetch_sub(1, Ordering::SeqCst);
                result
            }),
        );
        let view = queue.view();
        assert_eq!((view.asked, view.finished), (6, 6));
        assert_eq!(view.failed.iter().map(|f| f.book).collect::<Vec<_>>(), [5]);
        assert!(view.done.iter().any(|d| d.book == 2));
        // once a cover failed in company, the covers after it were done one at a time
        let tries = tries.lock().unwrap();
        let again = tries.iter().rposition(|(book, _)| *book == 2).unwrap();
        assert!(tries.iter().filter(|(book, _)| *book == 2).count() == 2);
        assert!(tries[again..].iter().all(|(_, together)| *together == 1), "{tries:?}");
    }

    #[test]
    fn a_cover_failing_after_its_company_is_over_is_tried_again() {
        let queue = Arc::new(Queue::default());
        let workers = queue.add(vec![job(1), job(2)]);
        assert_eq!(workers, 2);
        let gate = Arc::new(Barrier::new(2));
        let tries = Arc::new(AtomicUsize::new(0));
        let (q, n) = (queue.clone(), tries.clone());
        drain(
            &queue,
            workers,
            Arc::new(move |job, _, _| {
                if job.book == 1 {
                    gate.wait();
                    return Ok(enhanced());
                }
                // book 2 started with book 1, and fails only once book 1 is over
                if n.fetch_add(1, Ordering::SeqCst) == 0 {
                    gate.wait();
                    while !q.view().done.iter().any(|d| d.book == 1) {
                        std::thread::yield_now();
                    }
                    return Err(AppError::new("enhanceFailed", "vkAllocateMemory failed"));
                }
                Ok(enhanced())
            }),
        );
        let view = queue.view();
        assert_eq!(tries.load(Ordering::SeqCst), 2);
        assert!(view.failed.is_empty(), "{:?}", view.failed);
        assert_eq!((view.asked, view.finished, view.done.len()), (2, 2, 2));
    }

    #[test]
    fn stops_one_cover_or_the_whole_line() {
        let queue = Arc::new(Queue::default());
        queue.add((1..=5).map(job).collect());
        // one waiting cover is taken out of the line
        queue.cancel(Some(4));
        assert_eq!(queue.view().waiting, [1, 2, 3, 5]);
        assert_eq!(queue.view().asked, 4);

        // a cover being done is told to stop; the rest of the line is emptied
        let q = queue.clone();
        drain(
            &queue,
            1,
            Arc::new(move |job, cancel, _| {
                assert_eq!(job.book, 1);
                q.cancel(None);
                assert!(cancel.load(Ordering::SeqCst));
                Err(AppError::new("cancelled", ""))
            }),
        );
        let view = queue.view();
        assert_eq!((view.asked, view.finished, view.done.len(), view.failed.len()), (0, 0, 0, 0));
        assert!(view.waiting.is_empty() && view.running.is_empty());
    }
}
