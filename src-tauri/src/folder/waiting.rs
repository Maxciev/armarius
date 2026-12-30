//! The names a book could not be given, because another program had one of its files open.
//!
//! Windows gives no other name to a file a program holds, nor to the folder it is in. The card is
//! written all the same, and names the file as it is on the disk. What it should be called is kept
//! here, in the data folder: it is given at the next Ctrl+Z on the book, or at the next start.

use super::card::{self, BookFile, Card, Open};
use super::undo::library_key;
use super::{apply, index, names};
use crate::error::AppResult;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

const FILE: &str = "names-waiting.json";

/// The books kept, the last ones: on a disk that lets nothing be renamed, every start would otherwise
/// try every book ever edited again.
const MOST: usize = 100;

static WRITING: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Waiting {
    library: String,
    /// The id of the book's card, and what the names are made from: another title since, given here
    /// or on another computer, is not theirs.
    book: String,
    title: String,
    authors: Vec<String>,
    /// Where its folder is, and where it should be.
    folder: String,
    wanted: String,
    /// The name each file of the card has, and the one it should have, in the card's order.
    files: Vec<(String, String)>,
}

/// What a book's folder and files should be called: the folder it is in and no name when they are
/// called so.
pub struct Called {
    pub folder: String,
    pub files: Vec<String>,
}

impl Called {
    /// These files under the names they should have.
    pub fn name(&self, files: &[BookFile]) -> Vec<BookFile> {
        let mut named = files.to_vec();
        if self.files.len() == files.len() {
            named.iter_mut().zip(&self.files).for_each(|(file, name)| file.name.clone_from(name));
        }
        named
    }
}

fn alone() -> MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn read(data: &Path) -> Vec<Waiting> {
    fs::read(data.join(FILE)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// (Names alone are at stake: a file that cannot be written leaves them to the book's next change.)
fn write(data: &Path, all: &[Waiting]) {
    let at = data.join(FILE);
    let _ = if all.is_empty() { fs::remove_file(at).map_err(Into::into) } else { card::write_json(&at, &all) };
}

fn is_of(waiting: &Waiting, library: &Path, book: &str) -> bool {
    waiting.book == book && waiting.library == library_key(library)
}

/// The book was given its names, or not all of them: it is in `folder` and should be in `wanted`, and
/// its card's files should be called `files`.
pub(super) fn note(library: &Path, data: &Path, card: &Card, folder: &str, wanted: &str, files: &[String]) {
    let files: Vec<(String, String)> = card.files.iter().map(|file| file.name.clone()).zip(files.iter().cloned()).collect();
    let _alone = alone();
    let mut all = read(data);
    let before = all.len();
    all.retain(|waiting| !is_of(waiting, library, &card.id));
    let waits = folder != wanted || files.iter().any(|(now, wanted)| now != wanted);
    if waits {
        let (title, authors) = (card.title.clone(), card.authors.clone());
        all.push(Waiting { library: library_key(library), book: card.id.clone(), title, authors, folder: folder.into(), wanted: wanted.into(), files });
    }
    let over = all.len().saturating_sub(MOST);
    all.drain(..over);
    if waits || all.len() != before {
        write(data, &all);
    }
}

/// What the book in `folder` should be called. (Its title, its authors or its files' names changed
/// since: what was kept is no longer true. Its folder alone: it stays where it was put.)
pub fn called(library: &Path, data: &Path, card: &Card, folder: &str) -> Called {
    let found = read(data).into_iter().find(|waiting| is_of(waiting, library, &card.id));
    let still = |waiting: &Waiting| {
        (&waiting.title, &waiting.authors) == (&card.title, &card.authors) && waiting.files.len() == card.files.len() && waiting.files.iter().zip(&card.files).all(|((now, _), file)| *now == file.name)
    };
    match found.filter(still) {
        Some(waiting) => {
            Called { folder: if names::key(&waiting.folder) == names::key(folder) { waiting.wanted } else { folder.into() }, files: waiting.files.into_iter().map(|(_, wanted)| wanted).collect() }
        }
        None => Called { folder: folder.into(), files: Vec::new() },
    }
}

/// Gives the book the names it waits for, if it does. `wait`: see `durable::rename_waiting`.
pub(super) fn again(library: &Path, data: &Path, id: i64, wait: bool) -> AppResult<()> {
    let (location, mut open) = Open::book(library, data, id)?;
    if !read(data).iter().any(|waiting| is_of(waiting, library, &open.card.id)) {
        return Ok(());
    }
    let called = called(library, data, &open.card, &location.folder);
    if called.files.is_empty() && called.folder == location.folder {
        note(library, data, &open.card, &location.folder, &location.folder, &[]);
        return Ok(());
    }
    let files = called.name(&open.card.files);
    // (marked first: a cut before the index is told has the folder read again)
    index::moving(data, &[id])?;
    let folder = apply::tidy_back(library, data, &location.folder, &mut open, |_| {}, &apply::Names { folder: Some(&called.folder), files: &files, wait })?;
    drop(open);
    index::refresh(library, data, id, &folder)?;
    Ok(())
}

/// The same for every book of the library, when it is opened: a file open the last time is not any
/// more. One that still is waits on.
pub fn all_again(library: &Path, data: &Path) {
    let all = read(data);
    for waiting in all.iter().filter(|waiting| waiting.library == library_key(library)) {
        match index::by_card_id(data, &waiting.book) {
            Ok(Some(at)) => drop(again(library, data, at.id, false)),
            // (a book that is gone)
            Ok(None) => {
                let _alone = alone();
                let mut all = read(data);
                all.retain(|other| !is_of(other, library, &waiting.book));
                write(data, &all);
            }
            Err(_) => return,
        }
    }
}
