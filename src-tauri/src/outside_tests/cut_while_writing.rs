//! A library cut while Armarius writes in it (audit, session 14).
//!
//! A second process (this test binary again, running `worker`) opens a library of no value and
//! writes in it without a pause: books added (their originals moved in, as "move" does), cards
//! changed by hand, covers given, a batch of "To organize" written, a change undone, a book
//! removed. It is killed at a moment drawn at random, and the library is then read: every book is
//! whole or absent, every card reads, no file is half written under its final name, and the
//! `.part` files left are found by the reading. The library is cut that way several times in a
//! row, each cut on what the last one left, as someone would open Armarius again after a crash.
//!
//! Everything is drawn from a seed: the books, what the worker does and when it is killed, as a
//! step of its work (the opening, or the first, second… thing it does) and a number of
//! milliseconds after that step begins. The same seed gives the same library, the same work and a
//! kill in the same step at the same delay; the work itself takes a few milliseconds more or less
//! from one run to the next, so a fault a seed showed once shows again most times, not every time
//! (`ARMARIUS_CUT_SEEDS=17,17,17` runs it three times). A cut after the first also depends on
//! what the cuts before it left.
//!
//! What a kill cannot show: the system keeps what a killed process wrote, even what is still in
//! its memory and not yet on the disk. A cut of the power loses that. This test stands for a crash
//! of Armarius, not for the power cut, which only the maintainer can try.
//!
//! By hand: `ARMARIUS_CUT_SEEDS=1-100 cargo test --lib cut_while_writing -- --nocapture`;
//! `ARMARIUS_CUT_ROUNDS` sets how many cuts each library takes (3).
//!
//! Since session 39 the worker also makes two books one, attaches a file to a book (in place of
//! one of its formats, now and then) and renames every folder `Author/Title`: the libraries start
//! with their folders named as calibre names them (`Title (12)`). These take a few milliseconds
//! at this size, too short for a kill drawn at random to fall in them often; so a second test
//! (`a_merge_a_file_attached_and_a_renaming_cut_at_each_step`) cuts each of them at every step
//! they have, one after the other (`folder::cut_point`, which ends the process there in a test
//! build), and reads the library after each. After a cut in one of them, the index is looked at
//! before anything reads the folder: a book's folder it names must hold that book, or the index
//! must say it is to be read again (what a renaming cut halfway leaves).
//!
//! Since session RD1 a book's notes are written the same two ways, and cut at each step too: every
//! book has a note before the first cut, and none may be lost, the merge's included.

use crate::calibre::Book;
use crate::error::AppError;
use crate::folder::add::{Originals, add_with};
use crate::folder::apply::{Fetch, apply_batch};
use crate::folder::card::{CARD_FILE, COVER_FILE, Card, HISTORY_DIR};
use crate::folder::create::hash_file;
use crate::folder::edit::{self, Edit};
use crate::folder::index;
use crate::folder::{merge, names, notes};
use crate::sorting::review::{self, BookChoice, ReviewBatch};
use crate::sorting::{Batch, Cover, CurrentView, Decision, Proposed};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The seeds the workflow runs: each a library cut `ROUNDS` times.
const SEEDS: [u64; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
const ROUNDS: u64 = 3;
/// The kill comes in one of the worker's first steps (the opening, then each thing it does)…
const STEPS: u64 = 6;
/// … at most this long after that step began.
const WITHIN_MS: u64 = 400;
/// Books the library holds before the first cut.
const FIRST_BOOKS: u64 = 8;

/// Set for the worker only: `<root>|<seed>|<round>`, or `<root>|<seed>|<round>|<op>` for a worker
/// that does that one thing and is cut at the `ARMARIUS_CUT_AT`-th step of it.
const WORKER: &str = "ARMARIUS_CUT_WORKER";
const CUT_AT: &str = "ARMARIUS_CUT_AT";
/// What session 39 added, and the notes of session RD1, cut at each of their steps: (what, how many steps it has at most).
const STEPPED: [(&str, usize); 4] = [("merge", 10), ("attach", 8), ("rename", 4), ("notes", 8)];
/// How the words begin of a note each book is given before the cuts, which none of them may lose.
const KEPT_WORDS: &str = "kept, ";
/// Seeds to run in place of `SEEDS`: `1-300`, or `5,17,42`.
const SEEDS_ASKED: &str = "ARMARIUS_CUT_SEEDS";
const ROUNDS_ASKED: &str = "ARMARIUS_CUT_ROUNDS";

const AUTHORS: [&str; 5] = ["Ann Author", "Bea Writer", "Cy Penman", "Dora Quill", "Ezra Inkwell"];
const WORDS: [&str; 12] = ["Harbour", "Lantern", "Orchard", "Winter", "Copper", "Meadow", "Signal", "Thistle", "Ember", "Glass", "River", "Falcon"];
const TAGS: [&str; 6] = ["Fantasy", "History", "Poetry", "Travel", "Essays", "Mystery"];

// ---------------------------------------------------------------- Drawing

/// Numbers drawn from a seed (splitmix64): the same seed, the same numbers, on any computer.
struct Draw(u64);

impl Draw {
    fn new(seed: u64) -> Draw {
        Draw(seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0x9E37_79B9_7F4A_7C15)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }

    fn title(&mut self) -> String {
        format!("{} {}", self.pick(&WORDS), self.pick(&WORDS))
    }

    fn tags(&mut self) -> Vec<String> {
        TAGS.iter().filter(|_| self.chance(30)).map(|t| t.to_string()).collect()
    }
}

// ---------------------------------------------------------------- What the worker writes with

/// A JPEG of one colour, as a cover is.
fn picture(draw: &mut Draw, width: u32, height: u32) -> Vec<u8> {
    let colour = image::Rgb([draw.below(256) as u8, draw.below(256) as u8, draw.below(256) as u8]);
    let mut out = Vec::new();
    image::RgbImage::from_pixel(width, height, colour).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Jpeg).unwrap();
    out
}

/// An EPUB of this title and author, with a cover or not, and some text of its own: from a few
/// kilobytes to 800 kilobytes, so that a kill can come in the middle of its copy.
fn make_epub(path: &Path, title: &str, author: &str, draw: &mut Draw) {
    let cover = draw.chance(60);
    let (meta, item) = if cover { (r#"<meta name="cover" content="cover-img"/>"#, r#"<item id="cover-img" href="cover.jpg" media-type="image/jpeg"/>"#) } else { ("", "") };
    let opf = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf"><dc:title>{title}</dc:title><dc:creator opf:role="aut">{author}</dc:creator><dc:language>en</dc:language><dc:identifier id="id">{}</dc:identifier>{meta}</metadata><manifest>{item}<item id="text" href="text.xhtml" media-type="application/xhtml+xml"/></manifest></package>"#,
        draw.next()
    );
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    zip.start_file("META-INF/container.xml", stored).unwrap();
    zip.write_all(br#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#)
        .unwrap();
    zip.start_file("OEBPS/content.opf", stored).unwrap();
    zip.write_all(opf.as_bytes()).unwrap();
    if cover {
        zip.start_file("OEBPS/cover.jpg", stored).unwrap();
        zip.write_all(&picture(draw, 200, 300)).unwrap();
    }
    zip.start_file("OEBPS/text.xhtml", stored).unwrap();
    let words = [4_000, 40_000, 200_000, 800_000][draw.below(4) as usize] / 8;
    let text: Vec<u8> = (0..words).flat_map(|_| draw.next().to_le_bytes()).collect();
    zip.write_all(&text).unwrap();
    zip.finish().unwrap();
}

/// What the worker notes as it goes, one line at a time, so that the reading after the cut knows
/// what it was doing and which originals it had made. A line is one write: a kill leaves it
/// whole or absent.
struct Journal(fs::File);

impl Journal {
    fn open(root: &Path) -> Journal {
        Journal(OpenOptions::new().create(true).append(true).open(root.join("journal.txt")).unwrap())
    }

    fn note(&mut self, line: String) {
        self.0.write_all(format!("{line}\n").as_bytes()).unwrap();
    }
}

/// The library, its data folder, and where the originals and the removed books go.
struct Places {
    root: PathBuf,
    library: PathBuf,
    data: PathBuf,
    inbox: PathBuf,
    bin: PathBuf,
}

impl Places {
    fn at(root: &Path) -> Places {
        Places { root: root.into(), library: root.join("library"), data: root.join("data"), inbox: root.join("inbox"), bin: root.join("bin") }
    }
}

/// Makes `count` books as EPUBs (now and then with a text file of the same name beside, the
/// same book in two formats) in the inbox, and moves them into the library. Each original is
/// noted before it is given to the adding.
fn add_books(places: &Places, draw: &mut Draw, journal: &mut Journal, count: u64, now: i64) -> Result<(), AppError> {
    let staging = places.root.join("staging");
    fs::create_dir_all(&staging)?;
    fs::create_dir_all(&places.inbox)?;
    let mut paths = Vec::new();
    for _ in 0..count {
        let (title, author) = (draw.title(), draw.pick(&AUTHORS).to_string());
        let stem = format!("{title} - {author} {}", draw.below(1_000_000));
        let mut made = vec![format!("{stem}.epub")];
        make_epub(&staging.join(&made[0]), &title, &author, draw);
        if draw.chance(20) {
            made.push(format!("{stem}.txt"));
            fs::write(staging.join(&made[1]), format!("{title}, as plain text. {}", draw.next()))?;
        }
        for name in made {
            // (in the inbox whole, or not at all)
            fs::rename(staging.join(&name), places.inbox.join(&name))?;
            let (hash, _) = hash_file(&places.inbox.join(&name))?;
            journal.note(format!("source {hash} {name}"));
            paths.push(places.inbox.join(name));
        }
    }
    // a test leaves nothing in the system's recycle bin: an original is deleted, once its book is in
    let discard = |file: &Path| fs::remove_file(file).map_err(|e| e.to_string());
    let report = add_with(&places.library, &places.data, &paths, Some(&Originals { readers: &[], discard: &discard }), now, |_, _| {})?;
    match report.failed.first() {
        Some(failed) => Err(AppError::new("addFailed", format!("{}: {}", failed.file, failed.detail))),
        None => Ok(()),
    }
}

/// A change made by hand: always the tags and the summary, often the title (the files and the
/// folder are renamed), sometimes the author (the folder moves).
fn change_card(places: &Places, draw: &mut Draw, book: &Book, now: i64) -> Result<(), AppError> {
    let card = Card::read(&places.library.join(&book.path))?;
    let edit = Edit {
        title: if draw.chance(50) { draw.title() } else { card.title.clone() },
        authors: if draw.chance(20) { vec![draw.pick(&AUTHORS).to_string()] } else { card.authors.clone() },
        tags: draw.tags(),
        languages: card.languages.clone(),
        description: Some(format!("<p>Changed by hand, {}.</p>", draw.next())),
        rating: Some(draw.below(6) as f64),
        ..Default::default()
    };
    edit::update(&places.library, &places.data, book.id, &edit, now).map(|_| ())
}

/// A new cover given by hand: the earlier one is kept in the book's history.
fn give_cover(places: &Places, draw: &mut Draw, book: &Book, now: i64) -> Result<(), AppError> {
    let image = places.root.join(format!("picture-{}.jpg", draw.below(1_000_000)));
    fs::write(&image, picture(draw, 300, 450))?;
    edit::set_cover(&places.library, &places.data, book.id, &image, now).map(|_| ())
}

/// A batch of "To organize" made in the app for 1 to 4 books, every book validated, then written:
/// new titles and authors (renames), series, tags, and a cover each (its download stood in).
fn write_batch(places: &Places, draw: &mut Draw, books: &[Book], now: i64) -> Result<(), AppError> {
    let id = format!("cut-{}", draw.below(1_000_000_000));
    let mut chosen: Vec<&Book> = (0..1 + draw.below(4)).map(|_| draw.pick(books)).collect();
    chosen.sort_by_key(|book| book.id);
    chosen.dedup_by_key(|book| book.id);
    let mut cards = BTreeMap::new();
    let mut decisions = Vec::new();
    for book in &chosen {
        if let Some(card) = index::card_id_of(&places.data, book.id)? {
            cards.insert(book.id, card);
        }
        decisions.push(Decision {
            id: book.id,
            path: book.path.clone(),
            current: CurrentView { title: book.title.clone(), ..Default::default() },
            proposed: Proposed {
                title: draw.title(),
                authors: vec![draw.pick(&AUTHORS).to_string()],
                series: Some(format!("The {} Cycle", draw.pick(&WORDS))),
                series_index: Some(1.0 + draw.below(9) as f64),
                tags: Some(draw.tags()),
                languages: vec!["eng".into()],
                ..Default::default()
            },
            covers: vec![Cover { key: "found".into(), w: 300, h: 450, kind: "apple".into(), full: "https://is1-ssl.mzstatic.com/cover.jpg".into(), ..Default::default() }],
            cover_recommended: Some("found".into()),
            ..Default::default()
        });
    }
    let batch = ReviewBatch { id: id.clone(), name: id.clone(), library_ids: true, batch: Batch { books: decisions, ..Default::default() }, cards, ..Default::default() };
    let file = places.data.join("sorting").join(&id).join("batch.json");
    fs::create_dir_all(file.parent().unwrap())?;
    crate::durable::write(&file, &serde_json::to_vec(&batch).map_err(|e| AppError::new("internal", e))?)?;
    for book in &chosen {
        review::set_choice(&places.data, &id, book.id, BookChoice { status: "validated".into(), ..Default::default() })?;
    }
    let cover = picture(draw, 300, 450);
    let fetch: Fetch = &|_| Ok(cover.clone());
    let outcome = apply_batch(&places.library, &places.data, &id, now, fetch, |_, _| {})?;
    match outcome.failed.first() {
        Some(failed) => Err(AppError::new(failed.code, format!("{}: {}", failed.title, failed.detail))),
        None => Ok(()),
    }
}

/// A book removed: its folder goes to a bin beside the library, in one rename, as the system's
/// recycle bin takes it on the same disk.
fn remove_book(places: &Places, draw: &mut Draw, book: &Book) -> Result<(), AppError> {
    fs::create_dir_all(&places.bin)?;
    let target = places.bin.join(format!("{}-{}", book.id, draw.below(1_000_000_000)));
    edit::remove_with(&places.library, &places.data, book.id, &|dir| fs::rename(dir, &target).map_err(|e| e.to_string())).map(|_| ())
}

/// Two books made one, the choices proposed taken: the other's folder goes to the bin beside the
/// library, in one rename.
fn merge_two(places: &Places, draw: &mut Draw, books: &[Book], now: i64) -> Result<(), AppError> {
    if books.len() < 2 {
        return Ok(());
    }
    let keep = draw.pick(books).id;
    let others: Vec<&Book> = books.iter().filter(|b| b.id != keep).collect();
    let other = draw.pick(&others).id;
    fs::create_dir_all(&places.bin)?;
    let target = places.bin.join(format!("{other}-{}", draw.below(1_000_000_000)));
    let to_bin = |dir: &Path| fs::rename(dir, &target).map_err(|e| e.to_string());
    merge::merge_noted(&places.library, &places.data, keep, other, &merge::Picks::default(), now, &to_bin, &mut Vec::new()).map(|_| ())
}

/// A file attached to a book: a PDF of 400 kilobytes, so that a kill can come in its copy; in
/// place of the book's own PDF when it has one.
fn attach_file(places: &Places, draw: &mut Draw, book: &Book, now: i64) -> Result<(), AppError> {
    let staging = places.root.join("staging");
    fs::create_dir_all(&staging)?;
    let file = staging.join(format!("attached-{}.pdf", draw.below(1_000_000_000)));
    let bytes: Vec<u8> = (0..50_000).flat_map(|_| draw.next().to_le_bytes()).collect();
    fs::write(&file, bytes)?;
    let replace = book.formats.iter().any(|f| f == "PDF");
    merge::attach_noted(&places.library, &places.data, book.id, &file, replace, now, &mut Vec::new()).map(|_| ())
}

/// A book's notes: one made, changed, removed and restored.
fn write_notes(places: &Places, draw: &mut Draw, book: &Book, now: i64) -> Result<(), AppError> {
    let mut draft = notes::tests::highlight(&draw.title(), draw.below(100) as f64 / 100.0);
    let made = notes::put(&places.library, &places.data, book.id, &draft, now)?;
    draft.id = Some(made.id.clone());
    draft.words = draw.title();
    notes::put(&places.library, &places.data, book.id, &draft, now)?;
    notes::remove(&places.library, &places.data, book.id, &made.id, now)?;
    notes::restore(&places.library, &places.data, book.id, &made.id, now).map(|_| ())
}

/// The words `KEPT_WORDS` notes of the library's books that are not gone.
fn kept_notes(places: &Places) -> BTreeSet<String> {
    let books = index::load(&places.data).unwrap_or_default();
    let all = books.iter().flat_map(|book| notes::get(&places.library, &places.data, book.id).unwrap_or_default());
    all.map(|note| note.words).filter(|words| words.starts_with(KEPT_WORDS)).collect()
}

/// Every folder renamed `Author/Title`.
fn rename_folders(places: &Places) -> Result<(), AppError> {
    names::rename_all(&places.library, &places.data, &std::sync::atomic::AtomicBool::new(false), &|_, _| {}, &mut Vec::new()).map(|_| ())
}

/// Gives every book's folder the name calibre would give it (`Title (12)`), and reads the folder:
/// what a library taken over from calibre in place looks like.
fn name_as_calibre(places: &Places) {
    for (n, book) in index::load(&places.data).unwrap().into_iter().enumerate() {
        let (author, title) = book.path.split_once('/').unwrap();
        fs::rename(places.library.join(&book.path), places.library.join(format!("{author}/{title} ({})", 100 + n))).unwrap();
    }
    index::scan(&places.library, &places.data, |_, _| {}).unwrap();
}

/// The second process: opens the library, as Armarius does at its start, then writes in it
/// until it is killed. Run by `a_library_cut_while_it_is_written_opens_again` alone.
#[test]
#[ignore = "the second process of a_library_cut_while_it_is_written_opens_again, which starts it"]
fn worker() {
    let Ok(job) = std::env::var(WORKER) else { return };
    let mut parts = job.split('|');
    let (root, seed, round) = (PathBuf::from(parts.next().unwrap()), parts.next().unwrap().parse::<u64>().unwrap(), parts.next().unwrap().parse::<u64>().unwrap());
    let places = Places::at(&root);
    if let Some(op) = parts.next() {
        // one thing, cut at one of its steps (`folder::cut_point`); the journal says it began
        let mut draw = Draw::new(seed);
        let mut journal = Journal::open(&root);
        let books = index::load(&places.data).unwrap();
        journal.note(format!("{round} begin 0 {op}"));
        fs::write(root.join(format!("ready-{round}")), b"").unwrap();
        let now = 1_795_429_800 + 100_000 * round as i64;
        let done = match op {
            "merge" => merge_two(&places, &mut draw, &books, now),
            "attach" => {
                let book = draw.pick(&books).clone();
                attach_file(&places, &mut draw, &book, now)
            }
            "notes" => {
                let book = draw.pick(&books).clone();
                write_notes(&places, &mut draw, &book, now)
            }
            _ => rename_folders(&places),
        };
        journal.note(match done {
            Ok(()) => format!("{round} end 0 {op}"),
            Err(e) => format!("{round} failed 0 {op} {}: {}", e.code, e.detail),
        });
        return;
    }
    let mut draw = Draw::new(seed.wrapping_mul(1_000).wrapping_add(round));
    let mut journal = Journal::open(&root);
    fs::write(root.join(format!("ready-{round}")), b"").unwrap();
    let started = Instant::now();
    let base = 1_795_429_800 + 100_000 * round as i64;

    journal.note(format!("{round} begin open"));
    let opened = index::scan(&places.library, &places.data, |_, _| {});
    journal.note(format!("{round} end open {}", opened.err().map(|e| format!("failed {}: {}", e.code, e.detail)).unwrap_or_default()));
    for step in 0.. {
        // never ends by itself before it is killed; a parent gone leaves no worker behind
        if started.elapsed() > Duration::from_secs(120) {
            return;
        }
        let now = base + step;
        let books = index::load(&places.data).unwrap_or_default();
        let roll = draw.below(100);
        let op = match roll {
            _ if books.is_empty() => "add",
            0..16 => "add",
            16..40 => "change",
            40..52 => "cover",
            52..64 => "batch",
            64..72 => "remove",
            72..80 => "undo",
            80..88 => "merge",
            88..94 => "attach",
            94..97 => "notes",
            _ => "rename",
        };
        journal.note(format!("{round} begin {step} {op}"));
        let book = books.get(draw.below(books.len() as u64) as usize);
        let done = match (op, book) {
            ("add", _) => {
                let count = 1 + draw.below(3);
                add_books(&places, &mut draw, &mut journal, count, now)
            }
            ("change", Some(book)) => change_card(&places, &mut draw, book, now),
            ("cover", Some(book)) => give_cover(&places, &mut draw, book, now),
            ("batch", _) => write_batch(&places, &mut draw, &books, now),
            ("remove", Some(book)) => remove_book(&places, &mut draw, book),
            ("undo", Some(book)) => edit::undo(&places.library, &places.data, book.id).map(|_| ()),
            ("merge", _) => merge_two(&places, &mut draw, &books, now),
            ("attach", Some(book)) => attach_file(&places, &mut draw, book, now),
            ("notes", Some(book)) => write_notes(&places, &mut draw, book, now),
            ("rename", _) => rename_folders(&places),
            _ => Ok(()),
        };
        match done {
            // (nothing was changed on that book yet)
            Err(e) if e.code == "nothingToUndo" => journal.note(format!("{round} end {step} {op}")),
            Err(e) => journal.note(format!("{round} failed {step} {op} {}: {}", e.code, e.detail)),
            Ok(()) => journal.note(format!("{round} end {step} {op}")),
        }
    }
}

// ---------------------------------------------------------------- The cuts

/// What the cuts found and where they came, for the summary.
#[derive(Default)]
struct Tally {
    cuts: usize,
    /// What the worker was doing when it was killed → how many times.
    during: BTreeMap<String, usize>,
    /// `.part` files found by the reading, each counted once.
    parts_found: usize,
    books_read: usize,
    /// Operations that failed in the worker, which no cut explains: (seed, line).
    failed_ops: Vec<(u64, String)>,
    /// Books' folders an adding left with no card, found by the reading, each counted once.
    no_card_found: usize,
    /// How long the workers took to start, in all.
    starting: Duration,
}

fn seeds_to_run() -> Vec<u64> {
    let Ok(asked) = std::env::var(SEEDS_ASKED) else { return SEEDS.to_vec() };
    asked
        .split(',')
        .flat_map(|part| match part.trim().split_once('-') {
            Some((from, to)) => (from.parse::<u64>().unwrap()..=to.parse::<u64>().unwrap()).collect::<Vec<_>>(),
            None => vec![part.trim().parse::<u64>().unwrap()],
        })
        .collect()
}

#[test]
fn a_library_cut_while_it_is_written_opens_again() {
    let rounds = std::env::var(ROUNDS_ASKED).ok().and_then(|r| r.parse().ok()).unwrap_or(ROUNDS);
    let started = Instant::now();
    let mut tally = Tally::default();
    let mut faults: Vec<String> = Vec::new();
    for (n, seed) in seeds_to_run().into_iter().enumerate() {
        // (a seed asked twice is run in a folder of its own each time)
        let root = super::scratch(&format!("cut-{seed}-{n}"));
        let found = cut_library(&root, seed, rounds, &mut tally);
        if found.is_empty() {
            let _ = fs::remove_dir_all(&root);
        } else {
            faults.extend(found.into_iter().map(|fault| format!("seed {seed}: {fault}")));
            faults.push(format!("seed {seed}: the library is left in {}", root.display()));
        }
    }
    println!(
        "{} cuts in {:.0} s (a worker starts in {:.0} ms); killed during: {:?}; {} books read after the cuts; found by the reading: {} .part files, {} books' folders with no card",
        tally.cuts,
        started.elapsed().as_secs_f64(),
        tally.starting.as_secs_f64() * 1000.0 / tally.cuts.max(1) as f64,
        tally.during,
        tally.books_read,
        tally.parts_found,
        tally.no_card_found
    );
    for (seed, line) in &tally.failed_ops {
        println!("seed {seed}, failed in the worker: {line}");
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// A merge, a file attached and a renaming, each cut at every step it has (`folder::cut_point`),
/// each cut on what the one before left; the library read after each, as after a kill.
#[test]
fn a_merge_a_file_attached_and_a_renaming_cut_at_each_step() {
    let mut tally = Tally::default();
    let mut faults: Vec<String> = Vec::new();
    for (op, steps) in STEPPED {
        let root = super::scratch(&format!("cut-steps-{op}"));
        let places = Places::at(&root);
        let mut draw = Draw::new(39);
        crate::folder::open(&places.data, &places.library, 0).unwrap();
        let mut journal = Journal::open(&root);
        add_books(&places, &mut draw, &mut journal, FIRST_BOOKS, 1_795_400_000).unwrap();
        name_as_calibre(&places);
        // (every book a PDF, so that a file attached takes the place of one)
        if op == "attach" {
            for book in index::load(&places.data).unwrap() {
                let staging = root.join("staging");
                fs::create_dir_all(&staging).unwrap();
                let pdf = staging.join(format!("first-{}.pdf", book.id));
                fs::write(&pdf, format!("the first PDF of {}", book.title)).unwrap();
                merge::attach_noted(&places.library, &places.data, book.id, &pdf, false, 1_795_400_100, &mut Vec::new()).unwrap();
            }
        }
        // (every book a note: a merge brings them together, and no writing may lose one)
        for book in index::load(&places.data).unwrap() {
            let note = notes::NoteDraft { words: format!("{KEPT_WORDS}{}", book.id), ..notes::tests::highlight(&book.title, 0.5) };
            notes::put(&places.library, &places.data, book.id, &note, 1_795_400_200).unwrap();
        }
        let kept = kept_notes(&places);
        assert_eq!(kept.len(), index::load(&places.data).unwrap().len());
        index::close(&places.data);
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut cut_steps = 0;
        for at in 1..=steps {
            let round = at as u64;
            let status = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "outside_tests::cut_while_writing::worker", "--ignored", "--test-threads=1", "--quiet"])
                .env(WORKER, format!("{}|{at}|{round}|{op}", root.display()))
                .env(CUT_AT, at.to_string())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(fs::File::create(root.join(format!("worker-{round}.txt"))).unwrap())
                .status()
                .unwrap();
            let lines = fs::read_to_string(root.join("journal.txt")).unwrap();
            // (a step it did not reach: the work ended before, whole)
            if !status.success() {
                cut_steps += 1;
            }
            let found = read_after_cut(&places, &lines, &mut seen, &mut tally, true);
            faults.extend(found.into_iter().map(|fault| format!("{op} cut at its step {at}: {fault}")));
            let lost: Vec<String> = kept.difference(&kept_notes(&places)).cloned().collect();
            if !lost.is_empty() {
                faults.push(format!("{op} cut at its step {at}: notes lost: {lost:?}"));
            }
            for line in lines.lines().filter(|l| l.starts_with(&format!("{round} failed"))) {
                faults.push(format!("{op} cut at its step {at}: {line}"));
            }
            index::close(&places.data);
        }
        println!("{op}: cut at {cut_steps} of {steps} steps");
        assert!(cut_steps >= 2, "{op} was cut at {cut_steps} steps only");
        if faults.is_empty() {
            let _ = fs::remove_dir_all(&root);
        } else {
            faults.push(format!("{op}: the library is left in {}", root.display()));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// One library of no value, made from `seed`, cut `rounds` times. Returns the faults found.
fn cut_library(root: &Path, seed: u64, rounds: u64, tally: &mut Tally) -> Vec<String> {
    let places = Places::at(root);
    let mut draw = Draw::new(seed);
    crate::folder::open(&places.data, &places.library, 0).unwrap();
    let mut journal = Journal::open(root);
    add_books(&places, &mut draw, &mut journal, FIRST_BOOKS, 1_795_400_000).unwrap();
    name_as_calibre(&places);
    index::close(&places.data);
    let mut faults = Vec::new();
    // what an earlier cut left and the reading saw already: nothing takes it away
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for round in 0..rounds {
        // 0 is the opening; then the steps of the work, from 0
        let step = draw.below(STEPS);
        let delay = Duration::from_millis(draw.below(WITHIN_MS + 1));
        let begun = if step == 0 { format!("{round} begin open") } else { format!("{round} begin {} ", step - 1) };
        let at = if step == 0 { "the opening".to_string() } else { format!("step {}", step - 1) };
        let mut worker = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "outside_tests::cut_while_writing::worker", "--ignored", "--test-threads=1", "--quiet"])
            .env(WORKER, format!("{}|{seed}|{round}", root.display()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(fs::File::create(root.join(format!("worker-{round}.txt"))).unwrap())
            .spawn()
            .unwrap();
        let waiting = Instant::now();
        while !root.join(format!("ready-{round}")).exists() {
            assert!(waiting.elapsed() < Duration::from_secs(60), "seed {seed}: the worker did not start");
            if let Some(status) = worker.try_wait().unwrap() {
                panic!("seed {seed}: the worker ended at its start ({status}): {}", fs::read_to_string(root.join(format!("worker-{round}.txt"))).unwrap_or_default());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        tally.starting += waiting.elapsed();
        while !fs::read_to_string(root.join("journal.txt")).unwrap_or_default().lines().any(|line| line.starts_with(&begun)) {
            assert!(waiting.elapsed() < Duration::from_secs(60), "seed {seed}: the worker never reached {at}");
            if worker.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(delay);
        if worker.try_wait().unwrap().is_some() {
            faults.push(format!("round {round}: the worker ended before it was cut"));
        }
        worker.kill().unwrap();
        worker.wait().unwrap();
        tally.cuts += 1;

        let lines = fs::read_to_string(root.join("journal.txt")).unwrap();
        let during = during(&lines, round);
        *tally.during.entry(during.clone()).or_default() += 1;
        for line in lines.lines().filter(|l| l.starts_with(&format!("{round} failed")) || (l.starts_with(&format!("{round} end open")) && l.contains("failed"))) {
            tally.failed_ops.push((seed, line.to_string()));
        }
        let found = read_after_cut(&places, &lines, &mut seen, tally, STEPPED.iter().any(|(op, _)| *op == during));
        faults.extend(found.into_iter().map(|fault| format!("round {round}, cut {} ms into {at}, during {during}: {fault}", delay.as_millis())));
        index::close(&places.data);
    }
    faults
}

/// What the worker of this round had begun and not ended when it was killed.
fn during(lines: &str, round: u64) -> String {
    let prefix = format!("{round} ");
    let mut current = "its start".to_string();
    for line in lines.lines().filter_map(|l| l.strip_prefix(&prefix)) {
        let words: Vec<&str> = line.split(' ').collect();
        match words.as_slice() {
            ["begin", "open"] => current = "open".into(),
            ["begin", _, op] => current = op.to_string(),
            ["end", ..] | ["failed", ..] => current = "between two".into(),
            _ => {}
        }
    }
    current
}

/// Every file under `dir`, as paths from it with `/`.
fn files_under(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut todo = vec![(dir.to_path_buf(), String::new())];
    while let Some((at, prefix)) = todo.pop() {
        for entry in fs::read_dir(&at).into_iter().flatten().flatten() {
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                todo.push((entry.path(), format!("{name}/")));
            } else {
                out.push(name);
            }
        }
    }
    out.sort();
    out
}

/// What is wrong with the book in `dir`: a card that does not read, a file it names missing or not
/// whole, a cover or an entry of its history that does not read. Its card when it reads.
fn whole_book(dir: &Path, name: &str, faults: &mut Vec<String>) -> Option<Card> {
    let card = match Card::read(dir) {
        Ok(card) => card,
        Err(e) => {
            faults.push(format!("{name}: its card does not read ({}: {})", e.code, e.detail));
            return None;
        }
    };
    for file in &card.files {
        match hash_file(&dir.join(&file.name)) {
            Err(e) => faults.push(format!("{name}: {} is named by the card and cannot be read ({e})", file.name)),
            Ok((hash, size)) if size != file.size || file.sha256.as_ref().is_some_and(|h| *h != hash) => {
                faults.push(format!("{name}: {} is not whole ({size} bytes, {} in the card)", file.name, file.size))
            }
            Ok(_) => {}
        }
    }
    let notes_file = dir.join(notes::NOTES_FILE);
    if notes_file.exists()
        && let Err(e) = fs::read(&notes_file).map_err(AppError::from).and_then(|bytes| notes::Notes::parse(&bytes, &notes_file))
    {
        faults.push(format!("{name}: its notes do not read ({}: {})", e.code, e.detail));
    }
    if !card.renaming.is_empty() {
        faults.push(format!("{name}: its card is still renaming {:?}", card.renaming));
    }
    let cover = dir.join(COVER_FILE);
    if card.cover.is_some() && !cover.is_file() {
        faults.push(format!("{name}: its card names a cover and there is none"));
    }
    if cover.is_file() && fs::read(&cover).ok().and_then(|bytes| image::load_from_memory(&bytes).ok()).is_none() {
        faults.push(format!("{name}: its cover does not read"));
    }
    for entry in fs::read_dir(dir.join(HISTORY_DIR)).into_iter().flatten().flatten() {
        let (file, bytes) = (entry.file_name().to_string_lossy().into_owned(), fs::read(entry.path()).unwrap_or_default());
        let reads = if file.ends_with("-book.json") {
            serde_json::from_slice::<Card>(&bytes).is_ok()
        } else if file.ends_with(".jpg") {
            image::load_from_memory(&bytes).is_ok()
        } else {
            true
        };
        if !reads {
            faults.push(format!("{name}: {HISTORY_DIR}/{file} does not read"));
        }
    }
    Some(card)
}

/// Reads the library a cut left, as Armarius would at its next start, and says what is wrong.
/// What an earlier cut left and the reading found already (`seen`) is counted once.
fn read_after_cut(places: &Places, journal: &str, seen: &mut BTreeSet<String>, tally: &mut Tally, index_first: bool) -> Vec<String> {
    let mut faults = Vec::new();
    // as the next opening finds it: an index that names a folder not the book's is read again first
    if index_first && !index::stale(&places.data) {
        for book in index::load(&places.data).unwrap_or_default() {
            let holds = Card::read(&places.library.join(&book.path)).is_ok_and(|card| Some(&card.id) == book.uuid.as_ref());
            if !holds {
                faults.push(format!("the index puts {} in {}, which does not hold it, and nothing marks it to be read again", book.title, book.path));
            }
        }
    }
    // books' folders with no card: what an adding cut before its card leaves, as `Author/Title/`
    let mut no_card: BTreeSet<String> = BTreeSet::new();
    // what is on the disk, before anything reads it
    let parts: Vec<String> = files_under(&places.library).into_iter().filter(|f| f.ends_with(crate::durable::PART)).collect();
    let mut books: BTreeMap<String, String> = BTreeMap::new();
    let mut hashes: BTreeSet<String> = BTreeSet::new();
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    for author in fs::read_dir(&places.library).unwrap().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
        let author_name = author.file_name().to_string_lossy().into_owned();
        if author_name.starts_with('.') {
            continue;
        }
        for book in fs::read_dir(author.path()).unwrap().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
            let name = format!("{author_name}/{}", book.file_name().to_string_lossy());
            if !book.path().join(CARD_FILE).exists() {
                no_card.insert(format!("{name}/"));
                continue;
            }
            if let Some(card) = whole_book(&book.path(), &name, &mut faults) {
                hashes.extend(card.files.iter().filter_map(|f| f.sha256.clone()));
                if let Some(other) = ids.insert(card.id.clone(), name.clone()) {
                    faults.push(format!("{name} and {other} have one card id"));
                }
                books.insert(name, card.id);
            }
        }
    }
    for removed in fs::read_dir(&places.bin).into_iter().flatten().flatten() {
        if let Some(card) = whole_book(&removed.path(), &format!("bin/{}", removed.file_name().to_string_lossy()), &mut faults) {
            hashes.extend(card.files.iter().filter_map(|f| f.sha256.clone()));
        }
    }
    // an original taken away is in the library, or in the bin with its book
    for line in journal.lines() {
        if let Some((hash, name)) = line.strip_prefix("source ").and_then(|l| l.split_once(' '))
            && !places.inbox.join(name).exists()
            && !hashes.contains(hash)
        {
            faults.push(format!("the original {name} is gone, and no book holds it"));
        }
    }

    // the reading
    match index::scan(&places.library, &places.data, |_, _| {}) {
        Err(e) => faults.push(format!("the reading failed ({}: {})", e.code, e.detail)),
        Ok(report) => {
            // a `.part` is found as itself, or with the folder it is in
            let found = |part: &String| report.unfinished.iter().any(|u| u == part || (u.ends_with('/') && part.starts_with(u.as_str())));
            for part in parts.iter().filter(|part| !found(part)) {
                faults.push(format!("{part} is left, and the reading does not find it"));
            }
            tally.parts_found += parts.iter().filter(|p| found(p) && seen.insert(p.to_string())).count();
            for folder in &no_card {
                if !report.unfinished.contains(folder) {
                    faults.push(format!("{folder} has no card, holding {:?}, and the reading does not find it", files_under(&places.library.join(folder))));
                } else if seen.insert(folder.clone()) {
                    tally.no_card_found += 1;
                }
            }
            if !report.unreadable.is_empty() || !report.duplicates.is_empty() || !report.conflicts.is_empty() {
                faults.push(format!("the reading found cards it cannot read {:?}, copies {:?}, conflicts {:?}", report.unreadable, report.duplicates, report.conflicts));
            }
            match index::load(&places.data) {
                Err(e) => faults.push(format!("the index does not load ({}: {})", e.code, e.detail)),
                Ok(indexed) => {
                    tally.books_read += indexed.len();
                    let indexed: BTreeSet<String> = indexed.into_iter().map(|b| b.path).collect();
                    let on_disk: BTreeSet<String> = books.keys().cloned().collect();
                    if indexed != on_disk {
                        faults.push(format!("the index holds {:?}, the folder {:?}", indexed.difference(&on_disk).collect::<Vec<_>>(), on_disk.difference(&indexed).collect::<Vec<_>>()));
                    }
                }
            }
        }
    }
    // the batches of "To organize": a file there reads
    for batch in fs::read_dir(places.data.join("sorting")).into_iter().flatten().flatten() {
        for file in ["batch.json", "choices.json"] {
            let path = batch.path().join(file);
            if path.is_file() && serde_json::from_slice::<serde_json::Value>(&fs::read(&path).unwrap_or_default()).is_err() {
                faults.push(format!("sorting/{}/{file} does not read", batch.file_name().to_string_lossy()));
            }
        }
    }
    faults
}
