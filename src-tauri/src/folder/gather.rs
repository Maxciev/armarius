//! Starting a "To sort" batch from books of the library: the sources are asked about each book
//! (`sorting::collect`), and what they answer is kept in Librarian's data folder, where the
//! arbitration engine reads it. The library itself is only read.

use super::card::{Card, COVER_FILE};
use super::index;
use crate::error::{AppError, AppResult};
use crate::sorting::collect::{collect_book, Authors, Net};
use crate::sorting::review::{self, ReviewBatch};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// How many books are searched at the same time. The pauses each source asks for are shared
/// between them, so more would not go faster.
const WORKERS: usize = 3;

/// The book as the sources need to know it (the shape of the reference scripts' book list),
/// and the file whose text can be read.
pub fn describe(library: &Path, id: i64, folder: &str, card: &Card) -> (Value, Option<PathBuf>) {
    let dir = library.join(folder);
    let cover = dir.join(COVER_FILE);
    let size = image::ImageReader::open(&cover).ok().and_then(|r| r.with_guessed_format().ok()).and_then(|r| r.into_dimensions().ok());
    let formats: Vec<Value> = card.files.iter().map(|f| json!({ "fmt": f.format, "name": f.name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(&f.name) })).collect();
    let current = json!({
        "id": id,
        "title": card.title,
        "authors": card.authors,
        "series": card.series.as_ref().map(|s| s.name.clone()),
        "series_index": card.series.as_ref().and_then(|s| s.index),
        "pubdate": card.published,
        "publisher": card.publisher,
        "tags": card.tags,
        "languages": card.languages,
        "identifiers": card.identifiers,
        "comments_len": card.description.as_ref().map_or(0, |d| d.chars().count()),
        "formats": formats,
        "path": folder,
        "has_cover": cover.is_file(),
        "cover": size.map(|(w, h)| json!({ "w": w, "h": h, "bytes": fs::metadata(&cover).map(|m| m.len()).unwrap_or(0) })),
    });
    let readable = ["EPUB", "KEPUB"].iter().find_map(|format| card.files.iter().find(|f| f.format.eq_ignore_ascii_case(format))).map(|f| dir.join(&f.name)).filter(|p| p.is_file());
    (current, readable)
}

/// Asks the sources about the given books (index ids) and makes a batch of their answers.
/// `keys` are the user's own Hardcover and Google Books keys, when they have some.
/// Stopped before the end, the batch holds the books already done; with none done, nothing is kept.
#[allow(clippy::too_many_arguments)]
pub fn run<F>(library: &Path, data: &Path, name: &str, books: &[i64], keys: (Option<String>, Option<String>), now: i64, cancel: Arc<AtomicBool>, progress: F) -> AppResult<ReviewBatch>
where
    F: Fn(usize, usize, &str) + Sync,
{
    let id = review::new_id(data, name);
    let cand = review::cand_dir(data, &id);
    fs::create_dir_all(&cand)?;
    let (hardcover_token, google_books_key) = keys;
    let net = Net::new(cancel.clone(), hardcover_token, google_books_key);
    let authors = Authors::default();
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let failure: Mutex<Option<AppError>> = Mutex::new(None);
    progress(0, books.len(), "");
    std::thread::scope(|scope| {
        for _ in 0..WORKERS.min(books.len()) {
            scope.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::SeqCst);
                let Some(book) = books.get(n) else { break };
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let outcome = (|| -> AppResult<()> {
                    let Some(location) = index::by_id(data, *book)? else { return Ok(()) };
                    let card = Card::read(&library.join(&location.folder))?;
                    progress(done.load(Ordering::Relaxed), books.len(), &card.title);
                    let (current, file) = describe(library, *book, &location.folder, &card);
                    // the progress line names the source being asked: "1984 · Apple Books"
                    let asking = |source: &str| progress(done.load(Ordering::Relaxed), books.len(), &format!("{} · {source}", card.title));
                    let found = collect_book(&net, &authors, &current, file.as_deref(), &asking);
                    // a book the search was stopped in the middle of is not kept: its answers are incomplete
                    if !cancel.load(Ordering::Relaxed) {
                        fs::write(cand.join(format!("{book}.json")), serde_json::to_vec(&found).map_err(|e| AppError::new("internal", e))?)?;
                    }
                    Ok(())
                })();
                if let Err(error) = outcome {
                    failure.lock().expect("failure").get_or_insert(error);
                }
                progress(done.fetch_add(1, Ordering::Relaxed) + 1, books.len(), "");
            });
        }
    });
    match review::create_collected(data, &id, name, now) {
        Ok(batch) => Ok(batch),
        Err(error) => {
            // nothing was collected: leave no empty batch behind
            let _ = review::remove(data, &id);
            Err(failure.into_inner().expect("failure").unwrap_or(if cancel.load(Ordering::Relaxed) { AppError::new("cancelled", "") } else { error }))
        }
    }
}
