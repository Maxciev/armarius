//! What another Armarius takes from this one (docs/NETWORK.md, "Another Armarius"): the library's
//! name and its shelves, the books there are with what tells whether one changed, then each book's
//! card, its cover and its files. The other side is `taking`, whose questions these are.
//!
//! It is only read, as the catalogue is: what the other one changes stays with it. No place of the
//! disk is said: a file goes by the name its card gives it, and the card goes without the calibre
//! library it came from, which is a path.

use super::files::{folder_of, has_cover};
use super::http::{Request, Response};
use super::{Shared, guard, not_there};
use crate::error::{AppError, AppResult};
use crate::folder::card::{CARD_FILE, COVER_FILE, Card, own_file};
use crate::folder::people::{self, Whose};
use crate::folder::{self, computers, index, shelves};
use crate::taking::{CardGiven, FORMAT, FileGiven, LibraryGiven, Listed, ShelfGiven};
use std::collections::HashSet;
use std::fs::File;
use std::path::Path;

/// `/sync` and what is under it.
pub fn answer(shared: &Shared, request: &Request) -> AppResult<Response> {
    match request.parts().as_slice() {
        ["sync"] => json(&library(shared, request)?),
        ["sync", "books"] => json(&books(shared, request, None)?),
        ["sync", "books", shelf] => books(shared, request, Some(shelf))?.map_or_else(|| Ok(not_there()), |listed| json(&listed)),
        ["sync", "card", card] => card_of(shared, card)?.map_or_else(|| Ok(not_there()), |given| json(&given)),
        ["sync", "cover", card] => super::files::cover(shared, request, card),
        ["sync", "file", card, name] => file(shared, request, card, name),
        _ => Ok(not_there()),
    }
}

fn json<T: serde::Serialize>(said: &T) -> AppResult<Response> {
    let bytes = serde_json::to_vec(said).map_err(|e| AppError::new("internal", e))?;
    Ok(Response::new("application/json; charset=utf-8", bytes).with("Cache-Control", "no-store"))
}

/// Whose shelves are given: as in the catalogue, those of the person whose name comes with the
/// password; everyone's alone when, among several people, that name is nobody's there. (An error when
/// it cannot be known now: a shelf missing for a moment would be a shelf that is no longer given.)
fn whose(library: &Path, request: &Request) -> AppResult<Whose> {
    people::named(library, &guard::user(request))
}

/// Whose library it is, and its shelves, those with a book on them.
fn library(shared: &Shared, request: &Request) -> AppResult<LibraryGiven> {
    let library = shared.library()?;
    let whose = whose(&library, request)?;
    let marker = folder::read_marker(&library).ok_or_else(|| AppError::new("noLibrary", ""))?;
    let (books, shelves) = shared.of_the_index(|| Ok((index::count(&shared.data)?, shelves::list_of(&library, &shared.data, &whose, crate::now_secs())?)))?;
    Ok(LibraryGiven {
        format: FORMAT,
        library: marker.id,
        name: name(shared),
        books,
        shelves: shelves.into_iter().filter(|shelf| !shelf.books.is_empty()).map(|shelf| ShelfGiven { id: shelf.id, name: shelf.name, kind: shelf.kind, books: shelf.books.len() }).collect(),
    })
}

/// The name the user gave this computer, else the one it has on the network. (None is made for a
/// call: an identity is written once a book was read here.)
fn name(shared: &Shared) -> String {
    let given = computers::own_id(&shared.data).and_then(|_| computers::this(&shared.data).ok()).map(|computer| computer.name);
    given.filter(|name| !name.is_empty()).or_else(|| shared.name.clone()).unwrap_or_default()
}

/// Every book, or those of a shelf (None when there is no such shelf): read in the index alone.
fn books(shared: &Shared, request: &Request, shelf: Option<&str>) -> AppResult<Option<Vec<Listed>>> {
    let library = shared.library()?;
    let whose = whose(&library, request)?;
    shared.of_the_index(|| {
        let on: Option<HashSet<i64>> = match shelf {
            None => None,
            Some(id) => {
                // (a shelf that is not said to be there gives nothing)
                let now = crate::now_secs();
                let books = match shelves::list_of(&library, &shared.data, &whose, now)?.into_iter().find(|shelf| shelf.id == id) {
                    None => None,
                    Some(shelf) if whose == Whose::Nobody => Some(shelf.books),
                    // (asked again apart: a search that fails is an error, and not a shelf with no book)
                    Some(_) => shelves::books_on(&library, &shared.data, &whose, id, now)?,
                };
                let Some(books) = books else { return Ok(None) };
                Some(books.into_iter().collect())
            }
        };
        let seen = index::seen(&shared.data, None)?;
        Ok(Some(seen.into_iter().filter(|book| on.as_ref().is_none_or(|on| on.contains(&book.id))).map(|book| Listed { stamp: stamp(book.times), id: book.card }).collect()))
    })
}

/// What changes when a book's card or its cover does.
fn stamp((card, cover): (i64, Option<i64>)) -> String {
    format!("{card:x}-{:x}", cover.unwrap_or(0))
}

/// A book's card, and what comes with it: the files that are there, each with its size, and with its
/// print when it is still of the size the card says (a print of what the file was says nothing).
fn card_of(shared: &Shared, card: &str) -> AppResult<Option<CardGiven>> {
    let Some(dir) = folder_of(shared, card)? else { return Ok(None) };
    // (looked at before the card is read: one written meanwhile is asked for again, not missed)
    let written = |name: &str| folder::stat(&dir.join(name)).map(|(time, _)| time);
    let stamp = stamp((written(CARD_FILE).unwrap_or(0), written(COVER_FILE)));
    let mut card = Card::read(&dir)?;
    let files = files(&dir, &card);
    card.origin = None;
    // (said, so that a file lost here is not taken there for one that was removed)
    let missing =
        card.files.iter().filter(|file| files.iter().all(|given| given.name != file.name)).map(|file| FileGiven { name: file.name.clone(), size: file.size, sha256: file.sha256.clone() }).collect();
    card.files.retain(|file| files.iter().any(|given| given.name == file.name));
    let cover = has_cover(&dir);
    Ok(Some(CardGiven { stamp, card: serde_json::to_value(&card).map_err(|e| AppError::new("internal", e))?, files, missing, cover }))
}

fn files(dir: &Path, card: &Card) -> Vec<FileGiven> {
    let mut given: Vec<FileGiven> = Vec::new();
    for file in &card.files {
        let Some(size) = own_file(dir, &file.name).and_then(|path| std::fs::metadata(path).ok()).map(|about| about.len()) else { continue };
        if given.iter().all(|other| other.name != file.name) {
            given.push(FileGiven { name: file.name.clone(), size, sha256: file.sha256.clone().filter(|_| size == file.size) });
        }
    }
    given
}

/// `/sync/file/<card>/<name>`: a file the card names, and no other of the folder.
fn file(shared: &Shared, request: &Request, card: &str, name: &str) -> AppResult<Response> {
    let Some(dir) = folder_of(shared, card)? else { return Ok(not_there()) };
    if !Card::read(&dir)?.files.iter().any(|file| file.name == name) {
        return Ok(not_there());
    }
    let Some(path) = own_file(&dir, name) else { return Ok(not_there()) };
    Ok(Response::file(File::open(path)?, "application/octet-stream", request)?.with("Content-Disposition", "attachment").with("Cache-Control", "private, no-cache"))
}
