//! One writer at a time for each book, for each shelf, for each batch of "To organize", for the
//! library's rules and for its fields, inside Armarius.
//!
//! A card is read, changed and written back by many hands: the window's edits, a batch of "To
//! organize", the covers being enlarged in the background, a reader being read, a merge of
//! duplicates. Each takes the book's lock for the whole of its read and its write, so that none
//! writes back a card read before another's change: the second waits, then reads the card the
//! first one wrote. The lock is named by the card's id, which the book keeps when its folder is
//! renamed.
//!
//! This holds within one Armarius only. Another program (a sync tool, a second device) knows
//! nothing of it: what it does is caught by the second look `card::Open` takes just before
//! writing.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Table {
    /// Lock → the thread that holds it, and how many times it took it.
    held: Mutex<HashMap<String, (ThreadId, usize)>>,
    freed: Condvar,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(Table::default)
}

/// The name of a book's lock.
pub fn book(card_id: &str) -> String {
    format!("book:{card_id}")
}

/// The name of a shelf's lock.
pub fn shelf(shelf_id: &str) -> String {
    format!("shelf:{shelf_id}")
}

/// The name of the lock of a library's shelves while the file of one is written and what the window
/// knows of it noted. (Taken after a shelf's, never before.)
pub fn shelves(library: &Path) -> String {
    format!("shelves:{}", library.display())
}

/// The name of the lock of a batch of "To organize": its proposals and the user's choices.
pub fn batch(data: &Path, batch_id: &str) -> String {
    format!("batch:{}:{batch_id}", data.display())
}

/// The name of the lock of a library's rules.
pub fn rules(library: &Path) -> String {
    format!("rules:{}", library.display())
}

/// The name of the lock of a library's fields of one's own.
pub fn fields(library: &Path) -> String {
    format!("fields:{}", library.display())
}

/// The name of the lock of a library's goals of reading.
pub fn goals(library: &Path) -> String {
    format!("goals:{}", library.display())
}

/// The name of the lock of what a library remembers of its e-readers.
pub fn readers(library: &Path) -> String {
    format!("readers:{}", library.display())
}

/// The name of the lock of a library's list of people. (Taken after that of a person's marks, never
/// before.)
pub fn people(library: &Path) -> String {
    format!("people:{}", library.display())
}

/// The name of the lock of what one person says of the books, by its file. (Taken after a book's,
/// never before.)
pub fn marks(file: &Path) -> String {
    format!("marks:{}", file.display())
}

/// Locks held; they are let go when this is dropped.
#[must_use = "the locks are let go as soon as this is dropped"]
pub struct Held {
    names: Vec<String>,
}

/// Takes these locks, all together, waiting while another thread holds any of them. Taking all
/// at once is what keeps two writers of several books from each waiting for the other. A thread
/// may take again a lock it holds already (a writer calling another).
pub fn hold<I: IntoIterator<Item = String>>(names: I) -> Held {
    held_by(names, None).expect("waited for as long as it takes")
}

/// The same for who would rather do without than wait longer than `most`: None then.
pub fn hold_within<I: IntoIterator<Item = String>>(names: I, most: Duration) -> Option<Held> {
    held_by(names, Some(Instant::now() + most))
}

fn held_by<I: IntoIterator<Item = String>>(names: I, until: Option<Instant>) -> Option<Held> {
    let mut names: Vec<String> = names.into_iter().collect();
    names.sort();
    names.dedup();
    let me = thread::current().id();
    let table = table();
    let mut held = table.held.lock().unwrap_or_else(PoisonError::into_inner);
    while names.iter().any(|name| held.get(name).is_some_and(|(owner, _)| *owner != me)) {
        held = match until {
            None => table.freed.wait(held).unwrap_or_else(PoisonError::into_inner),
            Some(until) => {
                let left = until.checked_duration_since(Instant::now())?;
                table.freed.wait_timeout(held, left).unwrap_or_else(PoisonError::into_inner).0
            }
        };
    }
    for name in &names {
        held.entry(name.clone()).or_insert((me, 0)).1 += 1;
    }
    Some(Held { names })
}

impl Drop for Held {
    fn drop(&mut self) {
        let table = table();
        let mut held = table.held.lock().unwrap_or_else(PoisonError::into_inner);
        for name in &self.names {
            if let Some((_, count)) = held.get_mut(name) {
                *count -= 1;
                if *count == 0 {
                    held.remove(name);
                }
            }
        }
        drop(held);
        table.freed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn who_would_not_wait_goes_without() {
        let name = || [book("lock-test-within")];
        let held = hold(name());
        thread::scope(|threads| {
            assert!(threads.spawn(|| hold_within(name(), Duration::from_millis(20)).is_none()).join().unwrap());
            let waits = threads.spawn(|| hold_within(name(), Duration::from_secs(60)).is_some());
            thread::sleep(Duration::from_millis(20));
            drop(held);
            assert!(waits.join().unwrap());
        });
        assert!(!table().held.lock().unwrap().contains_key(&name()[0]));
    }

    #[test]
    fn one_holder_at_a_time_and_the_same_thread_may_take_it_again() {
        let name = book("lock-test-one-holder");
        let inside = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let (name, inside, most) = (name.clone(), inside.clone(), most.clone());
                thread::spawn(move || {
                    for _ in 0..20 {
                        let _held = hold([name.clone()]);
                        // taken again by the thread that holds it: no waiting for itself
                        let _again = hold([name.clone(), shelf("lock-test-other")]);
                        let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(now, Ordering::SeqCst);
                        thread::sleep(Duration::from_millis(1));
                        inside.fetch_sub(1, Ordering::SeqCst);
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(most.load(Ordering::SeqCst), 1);
        assert!(!table().held.lock().unwrap().contains_key(&name));
    }
}
