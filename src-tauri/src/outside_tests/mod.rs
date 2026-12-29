//! Tests of what other code calls, kept apart from the code they test (audit, session 10): the
//! network client of the sources, the reading of a calibre database, the opening of a library,
//! the search's filter by reader and the shelves, the start of the application, the files made to
//! harm the converter, a library cut while it is written (session 14), cards
//! that name files outside their books' folders (session CR1), and a batch of "To organize"
//! from the sources asked to the books written and taken back (session 67). Each goes through the
//! functions the rest of Armarius calls, not through what is inside them, so that they hold while
//! that inside is tidied.
#![cfg(test)]

mod calibre_database;
mod cut_while_writing;
mod finding;
mod hardcover;
mod hostile_cards;
mod hostile_files;
mod library_opening;
mod network;
mod organizing;
mod own_fields;
mod startup;

use crate::folder::card::{CARD_FORMAT, COVER_FILE, Card};
use crate::library::{self, Config};
use std::fs;
use std::path::{Path, PathBuf};

/// A temporary folder of its own for one test, empty.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("armarius-outside-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A book of a made-up library: its card's id, title and author, and its cover's bytes if any.
struct Made<'a> {
    id: &'a str,
    title: &'a str,
    author: &'a str,
    cover: Option<Vec<u8>>,
}

/// A library folder holding these books, each in `Author/Title` with its card, and a data folder
/// whose configuration names it, as Armarius leaves them once a library is made. Returns the
/// library folder and the data folder, under `root`.
fn library_of(root: &Path, books: &[Made]) -> (PathBuf, PathBuf) {
    let (folder, data) = (root.join("library"), root.join("data"));
    crate::folder::ensure_marker(&folder, 0).unwrap();
    for book in books {
        let dir = folder.join(book.author).join(book.title);
        fs::create_dir_all(&dir).unwrap();
        Card { format: CARD_FORMAT, id: book.id.into(), title: book.title.into(), authors: vec![book.author.into()], ..Default::default() }.write(&dir).unwrap();
        if let Some(cover) = &book.cover {
            fs::write(dir.join(COVER_FILE), cover).unwrap();
        }
    }
    fs::create_dir_all(&data).unwrap();
    library::write_config(&data, &Config { calibre_library: String::new(), imported_at: 0, library_folder: Some(folder.to_string_lossy().into_owned()) }).unwrap();
    (folder, data)
}

/// A JPEG of this size, as a cover is.
fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbImage::from_pixel(width, height, image::Rgb([120, 60, 30])).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Jpeg).unwrap();
    out
}
