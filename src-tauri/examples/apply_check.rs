//! Writes a few books of a batch into an Armarius library, checks the result, then undoes it.
//!
//!   cargo run --release --example apply_check -- "<data folder>" "<batch folder>" [number of books]
//!
//! The data folder must be the one of a TEST library (a copy made for the test): its cards and covers
//! are changed, then put back. Covers are really downloaded.

use armarius_lib::folder::card::{CARD_FILE, COVER_FILE, Card, history};
use armarius_lib::folder::{apply, index};
use armarius_lib::library;
use armarius_lib::sorting::review::{self, BookChoice};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// A book before the test: calibre id, folder, card and cover as they were.
struct Before {
    id: i64,
    folder: String,
    card: Vec<u8>,
    cover: Option<Vec<u8>>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: apply_check <data folder> <batch folder> [number of books]");
        std::process::exit(2);
    }
    let data = PathBuf::from(&args[0]);
    let count: usize = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(3);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let library = PathBuf::from(library::read_config(&data).and_then(|c| c.library_folder).expect("a data folder with an Armarius library"));

    let batch = review::open_scripts_batch(&data, Path::new(&args[1]), now).expect("batch");
    let picked: Vec<i64> = batch.batch.books.iter().filter(|d| index::by_calibre_id(&data, d.id).ok().flatten().is_some()).map(|d| d.id).take(count).collect();
    println!("batch {}: {} books, {} picked", batch.name, batch.batch.books.len(), picked.len());

    // what is there before
    let before: Vec<Before> = picked
        .iter()
        .map(|id| {
            let folder = index::by_calibre_id(&data, *id).unwrap().unwrap().folder;
            let dir = library.join(&folder);
            Before { id: *id, card: fs::read(dir.join(CARD_FILE)).unwrap(), cover: fs::read(dir.join(COVER_FILE)).ok(), folder }
        })
        .collect();
    for id in &picked {
        review::set_choice(&data, &batch.id, *id, BookChoice { status: "validated".into(), ..Default::default() }).unwrap();
    }

    let outcome = apply::apply_batch(&library, &data, &batch.id, now, &apply::download_cover, |_, _| {}).expect("apply");
    for f in &outcome.failed {
        println!("  FAILED [{}] {}: {} {}", f.book, f.title, f.code, f.detail);
    }
    for w in &outcome.applied {
        let dir = library.join(&w.applied.folder);
        let card = Card::read(&dir).expect("card");
        let cover = fs::metadata(dir.join(COVER_FILE)).map(|m| m.len()).unwrap_or(0);
        let files_ok = card.files.iter().all(|f| dir.join(&f.name).is_file());
        println!(
            "  [{}] {} → {}\n       fields: {} | new cover: {} ({} KB) | files in place: {} | history: {}",
            w.book,
            card.title,
            w.applied.folder,
            w.applied.fields.join(", "),
            w.applied.cover,
            cover / 1000,
            files_ok,
            history(&dir).len()
        );
    }

    // undo everything and compare with what was there
    let mut restored = 0;
    for Before { id, folder, card, cover } in &before {
        if !outcome.applied.iter().any(|w| w.book == *id && (w.applied.cover || !w.applied.fields.is_empty())) {
            continue;
        }
        let book = apply::revert_in_batch(&library, &data, &batch.id, *id).expect("revert");
        let dir = library.join(&book.path);
        // the card is the same but for the names of the files, which did not change either
        let same_card = fs::read(dir.join(CARD_FILE)).unwrap() == *card;
        let same_cover = fs::read(dir.join(COVER_FILE)).ok() == *cover;
        if book.path == *folder && same_card && same_cover {
            restored += 1;
        } else {
            println!("  NOT RESTORED [{id}]: folder {} (was {folder}), card {same_card}, cover {same_cover}", book.path);
        }
    }
    println!("{} written, {} failed, {} restored exactly", outcome.applied.len(), outcome.failed.len(), restored);
    review::remove(&data, &batch.id).unwrap();
}
