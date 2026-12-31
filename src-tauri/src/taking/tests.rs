//! A library taken from one Armarius by another, on this computer: the server of `served` gives a
//! made-up library, `take` brings it into a data folder of its own. Where the network goes, or the
//! other side says what it should not, something stands between the two (`Between`, `says`).

use super::*;
use crate::folder::bin::tests::folder_bytes;
use crate::folder::card::{BookFile, CARD_FORMAT, SeriesRef};
use crate::folder::{edit, shelves, undo};
use crate::served::Server;
use crate::settings::Served;
use serde_json::json;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

mod walks;

const PASSWORD: &str = "un été à lire";

/// The computer: a library of six books and its server; and the phone's folder, empty.
struct Two {
    root: PathBuf,
    library: PathBuf,
    computer: PathBuf,
    phone: PathBuf,
    server: Server,
    address: String,
}

impl Drop for Two {
    fn drop(&mut self) {
        self.server.stop();
        index::close(&self.computer);
        index::close(&self.phone);
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn id(n: usize) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

fn bytes(n: usize, size: usize) -> Vec<u8> {
    (0..size).map(|at| ((at * 7 + at / 251 + n * 13) % 251) as u8).collect()
}

fn picture(red: u8) -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbImage::from_pixel(60, 90, image::Rgb([red, 60, 30])).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Jpeg).unwrap();
    out
}

fn file(dir: &Path, name: &str, format: &str, bytes: &[u8]) -> BookFile {
    fs::write(dir.join(name), bytes).unwrap();
    BookFile { name: name.into(), format: format.into(), size: bytes.len() as u64, sha256: Some(print_of_bytes(bytes)), converted: None }
}

fn two(name: &str) -> Two {
    let root = std::env::temp_dir().join(format!("armarius-taking-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (library, computer, phone) = (root.join("books"), root.join("computer"), root.join("phone"));
    folder::ensure_marker(&library, 0).unwrap();
    fs::create_dir_all(&computer).unwrap();
    fs::create_dir_all(&phone).unwrap();
    library::write_config(&computer, &library::Config { calibre_library: String::new(), imported_at: 0, library_folder: Some(library.to_string_lossy().into_owned()) }).unwrap();
    for n in 0..6 {
        let dir = library.join(format!("Author {n}/Book {n}"));
        fs::create_dir_all(&dir).unwrap();
        let mut card = Card {
            format: CARD_FORMAT,
            id: id(n),
            title: format!("Book {n}"),
            authors: vec![format!("Author {n}")],
            series: Some(SeriesRef { name: "Saga".into(), index: Some(n as f64) }),
            files: vec![file(&dir, "Été 100% #1.epub", "EPUB", &bytes(n, 5_000))],
            origin: Some(card::Origin { calibre: Some(card::CalibreOrigin { id: 7, library: Some(root.to_string_lossy().into_owned()) }) }),
            ..Default::default()
        };
        if n == 0 {
            card.files.push(file(&dir, "Book 0.pdf", "PDF", &bytes(100, 400_000)));
            // (one the card names and the disk has not: it is not given)
            card.files.push(BookFile { name: "gone.mobi".into(), format: "MOBI".into(), size: 9, ..Default::default() });
        }
        if n < 3 {
            fs::write(dir.join(COVER_FILE), picture(n as u8 * 40)).unwrap();
            card.cover = Some(COVER_FILE.into());
        }
        card.write(&dir).unwrap();
    }
    index::scan(&library, &computer, |_, _| {}).unwrap();
    let server = Server::new(&computer, Some("127.0.0.1:0".into()), |_| {});
    server.follow(&Served { on: true, armarius: true, ..Default::default() }, Some(PASSWORD));
    let address = server.state().addresses.remove(0);
    Two { root, library, computer, phone, server, address }
}

impl Two {
    fn take_from(&self, address: &str, shelves: Option<&[String]>) -> AppResult<Report> {
        take(&self.phone, address, PASSWORD, shelves, 1_795_000_000, &AtomicBool::new(false), &|_| {})
    }

    fn take(&self) -> Report {
        let report = self.take_from(&self.address, None).unwrap();
        assert!(report.stopped.is_none() && report.failed.is_empty(), "{report:?}");
        report
    }

    fn at(&self, data: &Path, n: usize) -> PathBuf {
        let library = if data == self.phone { self.phone.join(LIBRARY_DIR) } else { self.library.clone() };
        library.join(index::by_card_id(data, &id(n)).unwrap().unwrap().folder)
    }

    /// The book as the phone has it.
    fn here(&self, n: usize) -> PathBuf {
        self.at(&self.phone, n)
    }

    /// Changes a card on one side, as an application does: its library read again after.
    fn change(&self, data: &Path, n: usize, change: impl Fn(&mut Card)) {
        let dir = self.at(data, n);
        // (a card's time is what tells that it changed: two writings of one millisecond are one)
        std::thread::sleep(Duration::from_millis(5));
        assert!(Open::at(&dir).unwrap().write(change).unwrap());
        self.read_again(data);
    }

    fn read_again(&self, data: &Path) {
        let library = if data == self.phone { self.phone.join(LIBRARY_DIR) } else { self.library.clone() };
        index::scan(&library, data, |_, _| {}).unwrap();
    }
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir).unwrap().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn counts(report: &Report) -> (usize, usize, usize, usize) {
    (report.taken, report.changed, report.total, report.left)
}

#[test]
fn a_library_is_taken_whole_and_the_computer_s_is_not_touched() {
    let two = two("whole");
    let before = folder_bytes(&two.library);
    let (views, books, titles) = (Mutex::new(0), Mutex::new(HashSet::new()), Mutex::new(HashSet::new()));
    let report = take(&two.phone, &two.address, PASSWORD, None, 1_795_000_000, &AtomicBool::new(false), &|came| match came {
        Came::Library(view) => {
            *views.lock().unwrap() += 1;
            assert_eq!(view.books, 0, "the library is shown before its books come");
        }
        Came::Books(changed) => books.lock().unwrap().extend(changed.books.into_iter().map(|book| book.title)),
        Came::Progress(progress) => {
            assert!(progress.total == 6 && progress.came <= progress.size, "{progress:?}");
            titles.lock().unwrap().insert(progress.title);
        }
    })
    .unwrap();
    assert_eq!((counts(&report), report.stopped.is_none(), report.failed.len()), ((6, 0, 6, 0), true, 0));
    assert_eq!((*views.lock().unwrap(), books.lock().unwrap().len(), titles.lock().unwrap().len()), (1, 6, 6));
    assert!(folder_bytes(&two.library) == before, "nothing is written in the library given");

    let library = two.phone.join(LIBRARY_DIR);
    assert_eq!(library::read_config(&two.phone).unwrap().library_folder.as_deref(), Some(&*library.to_string_lossy()));
    // each book as it is there: its files, its cover, and what its card says
    for n in 0..6 {
        let (there, here) = (two.at(&two.computer, n), two.here(n));
        assert_eq!(names_in(&there), names_in(&here));
        let (theirs, mine) = (Card::read(&there).unwrap(), Card::read(&here).unwrap());
        assert_eq!(mine.files, theirs.files.iter().filter(|file| file.name != "gone.mobi").cloned().collect::<Vec<_>>());
        for file in &mine.files {
            assert!(fs::read(there.join(&file.name)).unwrap() == fs::read(here.join(&file.name)).unwrap());
        }
        assert_eq!(fs::read(there.join(COVER_FILE)).ok(), fs::read(here.join(COVER_FILE)).ok());
        assert_eq!((mine.title, mine.series, mine.cover, mine.origin), (theirs.title, theirs.series, theirs.cover, None));
    }
    // nothing of the way there is left
    assert!(!two.phone.join(COMING_DIR).exists());
    let known = kept(&two.phone).unwrap();
    assert_eq!((known.address.as_str(), known.shelves, known.last.is_some()), (two.address.as_str(), None, true));
    assert!(!fs::read_to_string(two.phone.join(KEPT_FILE)).unwrap().contains(PASSWORD));

    // asked again, nothing is brought and nothing written
    let taken = folder_bytes(&library);
    assert_eq!(counts(&two.take()), (0, 0, 6, 0));
    assert!(folder_bytes(&library) == taken);

    // forgotten, the books stay
    forget(&two.phone).unwrap();
    forget(&two.phone).unwrap();
    assert!(kept(&two.phone).is_none() && folder_bytes(&library) == taken);
}

#[test]
fn the_books_of_the_shelves_chosen_and_no_other() {
    let two = two("shelves");
    let ids = index::ids_by_uuid(&two.computer).unwrap();
    let shelf = |name: &str, books: &[usize]| shelves::create(&two.library, &two.computer, name, None, &books.iter().map(|n| ids[&id(*n)]).collect::<Vec<_>>(), 0).unwrap().id;
    let (sea, sun, empty) = (shelf("Sea & sun", &[1, 2]), shelf("Sun", &[2, 3]), shelf("Empty", &[]));
    let offer = look(&two.address, PASSWORD).unwrap();
    assert_eq!((offer.books, offer.address.as_str()), (6, two.address.as_str()));
    assert_eq!(offer.shelves.iter().map(|shelf| (shelf.name.as_str(), shelf.books)).collect::<Vec<_>>(), [("Sea & sun", 2), ("Sun", 2)]);
    assert!(!two.phone.join("config.json").exists() && kept(&two.phone).is_none(), "looking keeps nothing");

    let report = two.take_from(&two.address, Some(&[sea.clone(), sun, empty])).unwrap();
    assert_eq!(counts(&report), (3, 0, 3, 0), "a book on two shelves comes once");
    // another choice: what is no longer chosen stays, and is counted
    let report = two.take_from(&two.address, Some(std::slice::from_ref(&sea))).unwrap();
    assert_eq!(counts(&report), (0, 0, 2, 1));
    assert!(two.here(3).is_dir());
    // a shelf that is gone gives nothing, and takes nothing away
    let report = two.take_from(&two.address, Some(&["gone".to_string()])).unwrap();
    assert_eq!((counts(&report), index::count(&two.phone).unwrap()), ((0, 0, 0, 3), 3));
}

#[test]
fn what_changed_on_either_side_is_kept() {
    let two = two("changes");
    two.take();
    // the computer: a title, a rating; the phone: a rating, a day finished
    two.change(&two.computer, 1, |card| {
        card.title = "Another title".into();
        card.rating = Some(2.0);
        card.changed.insert("title".into(), "2026-12-29T00:00:00Z".into());
    });
    two.change(&two.phone, 1, |card| {
        card.rating = Some(5.0);
        card.finished = vec!["2026-12-28".into()];
    });
    // a book changed here alone is not asked for, nor changed
    two.change(&two.phone, 2, |card| card.rating = Some(4.0));
    let alone = folder_bytes(&two.here(2));
    assert_eq!(counts(&two.take()), (0, 1, 6, 0));
    let card = Card::read(&two.here(1)).unwrap();
    assert_eq!((card.title.as_str(), card.rating, card.finished.len(), card.changed.contains_key("title")), ("Another title", Some(5.0), 1, true));
    assert!(folder_bytes(&two.here(2)) == alone);
    // the next change is told from what was given the last time
    two.change(&two.computer, 1, |card| card.title = "A third title".into());
    two.take();
    let card = Card::read(&two.here(1)).unwrap();
    assert_eq!((card.title.as_str(), card.rating, card.finished.len()), ("A third title", Some(5.0), 1));
    // a value taken away on the computer goes here too
    two.change(&two.computer, 1, |card| card.series = None);
    two.take();
    assert_eq!(Card::read(&two.here(1)).unwrap().series, None);
}

#[test]
fn files_and_covers_follow_the_computer_s_but_for_what_is_this_device_s_own() {
    let two = two("files");
    two.take();
    let there = two.at(&two.computer, 0);
    let here = two.here(0);
    // the phone: a file of its own, and the EPUB removed; the computer: the PDF is another, and a new file
    let own = file(&here, "Own.txt", "TXT", b"made here");
    fs::remove_file(here.join("Été 100% #1.epub")).unwrap();
    two.change(&two.phone, 0, |card| {
        card.files.retain(|file| file.format != "EPUB");
        card.files.push(own.clone());
    });
    let (pdf, new) = (file(&there, "Book 0.pdf", "PDF", &bytes(200, 300_000)), file(&there, "New.azw3", "AZW3", &bytes(3, 900)));
    fs::write(there.join(COVER_FILE), picture(200)).unwrap();
    two.change(&two.computer, 0, |card| {
        card.files.retain(|file| file.format == "EPUB");
        card.files.extend([pdf.clone(), new.clone()]);
    });
    assert_eq!(counts(&two.take()), (0, 1, 6, 0));
    let files = |dir: &Path| Card::read(dir).unwrap().files.into_iter().map(|file| file.name).collect::<Vec<_>>();
    assert_eq!(files(&here), ["Book 0.pdf", "New.azw3", "Own.txt"]);
    assert!(fs::read(here.join("Book 0.pdf")).unwrap() == bytes(200, 300_000) && fs::read(here.join("Own.txt")).unwrap() == b"made here");
    assert_eq!(fs::read(here.join(COVER_FILE)).unwrap(), picture(200));
    let in_bin = |what: &[u8]| folder_bytes(&bin::dir(&two.phone.join(LIBRARY_DIR))).values().any(|bytes| bytes == what);
    assert!(in_the_bin(&two) == 1 && in_bin(&bytes(100, 400_000)), "what the computer replaces is in the bin");

    // a file the computer now calls by other capitals, and one it adds under a name used here
    fs::remove_file(there.join("New.azw3")).unwrap();
    let new = file(&there, "NEW.azw3", "AZW3", &bytes(4, 901));
    let theirs = file(&there, "own.TXT", "TXT", b"made there");
    two.change(&two.computer, 0, |card| {
        card.files.retain(|file| file.format != "AZW3");
        card.files.extend([new.clone(), theirs.clone()]);
    });
    two.take();
    assert_eq!(files(&here), ["Book 0.pdf", "NEW.azw3", "Own.txt"]);
    assert!(fs::read(here.join("NEW.azw3")).unwrap() == bytes(4, 901) && fs::read(here.join("Own.txt")).unwrap() == b"made here");

    // the computer takes a file back; the phone changed the other, and the cover
    let mine = file(&here, "Book 0.pdf", "PDF", b"changed here");
    fs::write(here.join(COVER_FILE), picture(10)).unwrap();
    two.change(&two.phone, 0, |card| card.files[0] = mine.clone());
    let again = file(&there, "Book 0.pdf", "PDF", &bytes(300, 100_000));
    fs::remove_file(there.join("NEW.azw3")).unwrap();
    fs::remove_file(there.join("own.TXT")).unwrap();
    fs::write(there.join(COVER_FILE), picture(220)).unwrap();
    two.change(&two.computer, 0, |card| {
        card.files.retain(|file| file.format == "EPUB");
        card.files.push(again.clone());
    });
    assert_eq!(counts(&two.take()), (0, 1, 6, 0));
    assert_eq!((files(&here), here.join("NEW.azw3").exists()), (vec!["Book 0.pdf".to_string(), "Own.txt".to_string()], false));
    assert_eq!(fs::read(here.join("Book 0.pdf")).unwrap(), b"changed here", "a file changed here stays");
    assert_eq!(fs::read(here.join(COVER_FILE)).unwrap(), picture(10), "a cover chosen here stays");
    // the one taken back is in the library's bin, with the two replaced
    assert_eq!(in_the_bin(&two), 3);
    assert!(in_bin(&bytes(4, 901)));

    // a cover that the computer has no more goes, where it was not changed here
    fs::remove_file(two.at(&two.computer, 1).join(COVER_FILE)).unwrap();
    two.change(&two.computer, 1, |card| card.cover = None);
    two.take();
    assert!(!two.here(1).join(COVER_FILE).exists() && Card::read(&two.here(1)).unwrap().cover.is_none());
}

/// The PDF of the first book, put on one side.
fn put(two: &Two, data: &Path, bytes: &[u8]) {
    let new = file(&two.at(data, 0), "Book 0.pdf", "PDF", bytes);
    two.change(data, 0, |card| {
        card.files.retain(|file| file.name != new.name);
        card.files.push(new.clone());
    });
}

#[test]
fn a_file_changed_here_stays_however_many_times_the_book_is_brought_up_to_date() {
    for removed in [false, true] {
        let two = two(if removed { "stays-removed" } else { "stays" });
        two.take();
        let here = two.here(0);
        put(&two, &two.phone, b"changed here");
        // (the card alone, then the file)
        two.change(&two.computer, 0, |card| card.rating = Some(3.0));
        two.take();
        if removed {
            fs::remove_file(two.at(&two.computer, 0).join("Book 0.pdf")).unwrap();
            two.change(&two.computer, 0, |card| card.files.retain(|file| file.format != "PDF"));
        } else {
            put(&two, &two.computer, &bytes(300, 100_000));
        }
        two.take();
        let card = Card::read(&here).unwrap();
        assert_eq!(fs::read(here.join("Book 0.pdf")).unwrap(), b"changed here", "removed there: {removed}");
        assert!(card.files.iter().any(|file| file.name == "Book 0.pdf") && card.rating == Some(3.0));
    }
}

#[test]
fn a_file_written_over_here_is_known_by_its_bytes_not_by_its_size() {
    let two = two("same-size");
    two.take();
    // (another program wrote it: the card here says nothing of it)
    let here = two.here(0).join("Book 0.pdf");
    fs::write(&here, bytes(101, 400_000)).unwrap();
    put(&two, &two.computer, &bytes(300, 100_000));
    two.take();
    assert!(fs::read(&here).unwrap() == bytes(101, 400_000));
}

#[test]
fn a_file_missing_on_the_computer_takes_nothing_away_here_and_comes_once_it_is_back() {
    let two = two("missing");
    two.take();
    let (there, here) = (two.at(&two.computer, 0), two.here(0));
    let lost = |name: &str| fs::rename(there.join(name), two.root.join(name)).unwrap();
    lost("Book 0.pdf");
    lost(COVER_FILE);
    two.change(&two.computer, 0, |card| card.rating = Some(3.0));
    assert_eq!(counts(&two.take()), (0, 1, 6, 0));
    let whole = |card: &Card| card.files.iter().any(|file| file.name == "Book 0.pdf") && card.cover.is_some();
    assert!(whole(&Card::read(&here).unwrap()));
    assert!(fs::read(here.join("Book 0.pdf")).unwrap() == bytes(100, 400_000) && here.join(COVER_FILE).is_file());
    assert_eq!(counts(&two.take()), (0, 0, 6, 0), "asked again, and nothing to bring");
    // one it never had is back: its card says nothing new, and the file comes
    fs::write(there.join("gone.mobi"), b"back here").unwrap();
    assert_eq!(counts(&two.take()), (0, 1, 6, 0));
    assert_eq!(fs::read(here.join("gone.mobi")).unwrap(), b"back here");
    for name in ["Book 0.pdf", COVER_FILE] {
        fs::rename(two.root.join(name), there.join(name)).unwrap();
    }
    two.take();
    // (nothing came again: the card alone follows the order the computer has them in)
    assert_eq!(Card::read(&here).unwrap().files.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(), ["Été 100% #1.epub", "Book 0.pdf", "gone.mobi"]);
    assert_eq!(counts(&two.take()), (0, 0, 6, 0));
    // removed there by its user, it goes, to the bin
    fs::remove_file(there.join("Book 0.pdf")).unwrap();
    two.change(&two.computer, 0, |card| card.files.retain(|file| file.format != "PDF"));
    two.take();
    assert!(!here.join("Book 0.pdf").exists());
    assert_eq!(bin::list(&two.phone.join(LIBRARY_DIR)).unwrap().len(), 1);
}

#[test]
fn a_change_stopped_between_the_files_and_the_card_is_the_computer_s_still() {
    let two = two("between");
    two.take();
    let (there, here) = (two.at(&two.computer, 0), two.here(0));
    put(&two, &two.computer, &bytes(300, 100_000));
    fs::write(there.join(COVER_FILE), picture(200)).unwrap();
    two.change(&two.computer, 0, |card| card.rating = Some(3.0));
    // (as a program ended there leaves it: what came is in its place, the card and the record are the old
    // ones, and the record says what was about to come)
    let old = fs::read(here.join("book.json")).unwrap();
    let mut record = record_of(&two.phone, &id(0)).unwrap().unwrap();
    two.take();
    fs::write(here.join("book.json"), old).unwrap();
    record.placing = [bytes(300, 100_000), picture(200)].iter().map(|came| print_of_bytes(came)).zip(["Book 0.pdf".to_string(), COVER_FILE.to_string()]).collect();
    card::write_json(&record_path(&two.phone, &id(0)), &record).unwrap();
    two.read_again(&two.phone);
    fs::write(there.join(COVER_FILE), picture(220)).unwrap();
    put(&two, &two.computer, &bytes(301, 90_000));
    two.take();
    assert_eq!(fs::read(here.join(COVER_FILE)).unwrap(), picture(220));
    assert!(fs::read(here.join("Book 0.pdf")).unwrap() == bytes(301, 90_000));
    // (what was replaced, each time, is in the bin)
    assert!(record_of(&two.phone, &id(0)).unwrap().unwrap().placing.is_empty() && in_the_bin(&two) == 2);
}

#[test]
fn a_book_of_the_same_name_has_a_folder_of_its_own() {
    let two = two("names");
    // (two of the computer's books with one author and one title)
    two.change(&two.computer, 1, |card| (card.title, card.authors) = ("Book 0".into(), vec!["Author 0".into()]));
    two.take();
    let library = two.phone.join(LIBRARY_DIR);
    assert_eq!(names_in(&library.join("Author 0")), ["Book 0", "Book 0 (2)"]);
    // a book removed here comes again while it is given
    index::forget(&two.phone, index::ids_by_uuid(&two.phone).unwrap()[&id(4)]).unwrap();
    fs::remove_dir_all(library.join("Author 4")).unwrap();
    assert_eq!(counts(&two.take()), (1, 0, 6, 0));
    // one in its place that the index was not told of (a cut) is found, not taken twice
    index::forget(&two.phone, index::ids_by_uuid(&two.phone).unwrap()[&id(5)]).unwrap();
    assert_eq!(counts(&two.take()), (0, 0, 6, 0));
    assert_eq!(names_in(&library.join("Author 5")), ["Book 5"]);
}

// ---------------------------------------------------------------- The network that goes

/// Stands between the two: each question goes to the server, and `cut` says after how many bytes of
/// its answer the line is cut, by the question and its number.
struct Between {
    address: String,
    asked: Arc<Mutex<Vec<String>>>,
}

fn between(server: &str, cut: impl Fn(&str, usize) -> Option<usize> + Send + 'static) -> Between {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let server = server.trim_start_matches("http://").to_string();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let keeps = asked.clone();
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let Ok(mut caller) = stream else { return };
            let mut head = Vec::new();
            let mut one = [0u8];
            while !head.ends_with(b"\r\n\r\n") && caller.read(&mut one).is_ok_and(|read| read == 1) {
                head.push(one[0]);
            }
            let said = String::from_utf8_lossy(&head).into_owned();
            let most = cut(&said, n);
            keeps.lock().unwrap().push(said);
            let Ok(mut there) = TcpStream::connect(&server) else { continue };
            there.write_all(&head).unwrap();
            let mut answer = Vec::new();
            let _ = there.read_to_end(&mut answer);
            answer.truncate(most.unwrap_or(usize::MAX));
            let _ = caller.write_all(&answer);
        }
    });
    Between { address, asked }
}

const PDF: &str = "Book%200.pdf";

#[test]
fn a_file_cut_short_goes_on_where_it_was() {
    let two = two("cut");
    // the PDF of 400,000 bytes comes by pieces of a third of it at most
    let line = between(&two.address, |said, _| said.contains(PDF).then_some(130_000));
    let report = two.take_from(&line.address, None).unwrap();
    assert_eq!((counts(&report), report.stopped.is_none()), ((6, 0, 6, 0), true), "{report:?}");
    assert!(fs::read(two.here(0).join("Book 0.pdf")).unwrap() == bytes(100, 400_000));
    let asked = line.asked.lock().unwrap();
    let pieces: Vec<&String> = asked.iter().filter(|said| said.contains(PDF)).collect();
    assert!(
        pieces.len() == 4
            && pieces[1..].iter().all(|said| said.to_lowercase().contains("range: bytes=1") || said.to_lowercase().contains("range: bytes=2") || said.to_lowercase().contains("range: bytes=3")),
        "{pieces:?}"
    );
}

#[test]
fn a_taking_that_stops_is_gone_on_with_the_next_time() {
    let two = two("stops");
    // the line goes in the middle of the PDF, and does not come back
    let line = between(&two.address, |said, n| if n < 6 { said.contains(PDF).then_some(150_000) } else { Some(0) });
    let report = two.take_from(&line.address, None).unwrap();
    assert_eq!(report.stopped.as_ref().map(|why| why.code), Some("takingLost"), "{report:?}");
    assert_eq!((report.taken, kept(&two.phone).unwrap().last), (0, None));
    // nothing half made is in the library
    assert_eq!(names_in(&two.phone.join(LIBRARY_DIR)), ["armarius.json"]);
    // the next time, what had come of the file is not asked for again
    let line = between(&two.address, |_, _| None);
    let report = two.take_from(&line.address, None).unwrap();
    assert_eq!((counts(&report), report.stopped.is_none()), ((6, 0, 6, 0), true), "{report:?}");
    assert!(fs::read(two.here(0).join("Book 0.pdf")).unwrap() == bytes(100, 400_000));
    let asked = line.asked.lock().unwrap();
    let pdf: Vec<&String> = asked.iter().filter(|said| said.contains(PDF)).collect();
    assert!(pdf.len() == 1 && pdf[0].to_lowercase().contains("if-range"), "{pdf:?}");
    assert_eq!(asked.iter().filter(|said| said.contains("%231.epub") && said.contains(&id(0))).count(), 0, "a file that came whole is not asked again");
}

#[test]
fn a_file_replaced_between_two_pieces_is_begun_again() {
    let two = two("replaced");
    let line = between(&two.address, |said, _| if said.contains(PDF) { Some(150_000) } else { None });
    let stopped = AtomicBool::new(false);
    // stopped by hand once a piece of the PDF came
    let report = take(&two.phone, &line.address, PASSWORD, None, 0, &stopped, &|came| {
        if let Came::Progress(progress) = came
            && progress.came > 5_000
        {
            stopped.store(true, Ordering::SeqCst);
        }
    });
    // (told four times a second: a computer in a hurry may have ended the book before it was told)
    let report = report.unwrap();
    assert!(report.stopped.as_ref().is_none_or(|why| why.code == "cancelled"), "{report:?}");
    // the same length, other bytes, and a card that does not know: its print is of what was
    std::thread::sleep(Duration::from_millis(5));
    fs::write(two.at(&two.computer, 0).join("Book 0.pdf"), bytes(101, 400_000)).unwrap();
    two.change(&two.computer, 0, |card| card.rating = Some(3.0));
    let report = two.take();
    assert_eq!(index::count(&two.phone).unwrap(), 6, "{report:?}");
    let pdf = fs::read(two.here(0).join("Book 0.pdf")).unwrap();
    let is = |n| pdf == bytes(n, 400_000);
    assert!(is(101) || is(100), "a file made of two");
    let card = Card::read(&two.here(0)).unwrap();
    assert_eq!(card.files.iter().find(|file| file.format == "PDF").unwrap().sha256, Some(print_of_bytes(&pdf)), "the card says what the file is");
}

#[test]
fn a_taking_stopped_by_hand_keeps_what_came() {
    let two = two("cancel");
    let stop = AtomicBool::new(false);
    let report = take(&two.phone, &two.address, PASSWORD, None, 0, &stop, &|came| {
        if let Came::Progress(progress) = came
            && progress.done == 2
        {
            stop.store(true, Ordering::SeqCst);
        }
    })
    .unwrap();
    assert_eq!((report.taken, report.stopped.map(|why| why.code)), (2, Some("cancelled")));
    assert_eq!(index::count(&two.phone).unwrap(), 2);
    assert_eq!(counts(&two.take()), (4, 0, 6, 0));
}

// ---------------------------------------------------------------- What is refused

/// A server that says this, by the address asked.
fn says(answer: impl Fn(&str) -> (u16, String) + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut caller) = stream else { return };
            let mut head = Vec::new();
            let mut one = [0u8];
            while !head.ends_with(b"\r\n\r\n") && caller.read(&mut one).is_ok_and(|read| read == 1) {
                head.push(one[0]);
            }
            let path = String::from_utf8_lossy(&head).split(' ').nth(1).unwrap_or_default().to_string();
            let (status, body) = answer(&path);
            let _ = write!(caller, "HTTP/1.1 {status} Said\r\nContent-Length: {}\r\nConnection: close\r\nLocation: http://127.0.0.1:9/\r\n\r\n{body}", body.len());
        }
    });
    address
}

#[test]
fn a_computer_that_is_not_one_to_take_from_is_refused_and_nothing_is_made() {
    let two = two("refused");
    let how = |address: &str, password: &str| {
        let looked = look(address, password).unwrap_err().code;
        let taken = take(&two.phone, address, password, None, 0, &AtomicBool::new(false), &|_| {}).unwrap_err().code;
        assert_eq!(looked, taken);
        looked
    };
    assert_eq!(how(&two.address, "wrong"), "takingPassword");
    assert_eq!(how("http://127.0.0.1:9", PASSWORD), "takingNotFound");
    // one of the Web is given no password, nor is it asked
    assert_eq!(how("8.8.8.8", PASSWORD), "takingNotHouse");
    assert_eq!(how("https://192.168.1.20", PASSWORD), "takingBadAddress");
    assert_eq!(how(&says(|_| (200, "<html>".into())), PASSWORD), "takingNotArmarius");
    assert_eq!(how(&says(|_| (200, json!({ "format": 2 }).to_string())), PASSWORD), "takingNewer");
    // (sent elsewhere, the password does not follow)
    assert_eq!(how(&says(|_| (302, String::new())), PASSWORD), "takingRefused");
    two.server.follow(&Served { on: true, armarius: false, ..Default::default() }, Some(PASSWORD));
    assert_eq!(how(&two.address, PASSWORD), "takingNotGiven");
    assert_eq!(names_in(&two.phone), Vec::<String>::new());
}

#[test]
fn another_library_is_never_written_in() {
    let two = two("other");
    // the computer that gives, told to take: from itself, even
    let before = folder_bytes(&two.library);
    assert!(!possible(&two.computer) && possible(&two.phone));
    assert_eq!(take(&two.computer, &two.address, PASSWORD, None, 0, &AtomicBool::new(false), &|_| {}).unwrap_err().code, "takingOther");
    assert!(folder_bytes(&two.library) == before && !two.computer.join(LIBRARY_DIR).exists());
    two.take();
    assert!(possible(&two.phone));
}

#[test]
fn what_a_card_must_not_say_is_refused_for_that_book_alone() {
    let two = two("hostile");
    let good = json!({ "format": 1, "id": "good", "title": "Good", "authors": ["../../Up"], "files": [] });
    let address = says(move |path| {
        let card = |id: &str, name: &str| {
            (200, json!({ "stamp": "1-0", "cover": false, "card": { "format": 1, "id": id, "title": "Bad", "files": [{ "name": name, "format": "EPUB", "size": 3 }] }, "files": [{ "name": name, "size": 3 }] }).to_string())
        };
        match path {
            "/sync" => (200, json!({ "format": 1, "library": "l", "books": 5 }).to_string()),
            "/sync/books" => (200, json!(["up", "card", "other", "none", "good", "../../x"].map(|id| json!({ "id": id, "stamp": "1-0" }))).to_string()),
            "/sync/card/up" => card("up", "../../up.epub"),
            "/sync/card/card" => card("card", "book.json"),
            "/sync/card/other" => card("another", "a.epub"),
            "/sync/card/good" => (200, json!({ "stamp": "1-0", "cover": false, "card": good, "files": [] }).to_string()),
            "/sync/card/..%2F..%2Fx" => (200, json!({ "stamp": "1-0", "cover": false, "card": { "format": 1, "id": "../../x", "title": "Id", "authors": [".."] }, "files": [] }).to_string()),
            _ => (404, String::new()),
        }
    });
    let report = two.take_from(&address, None).unwrap();
    assert!(report.stopped.is_none(), "{report:?}");
    assert_eq!(report.failed.iter().map(|failed| (failed.title.as_str(), failed.code)).collect::<Vec<_>>(), [("Bad", "takingRefused"); 3]);
    assert_eq!(report.taken, 2);
    // all that was written is where it is to be
    assert_eq!(names_in(&two.root), ["books", "computer", "phone"]);
    let made = names_in(&two.phone.join(LIBRARY_DIR));
    assert!(made.len() == 3 && made.iter().all(|name| !name.starts_with("..")), "{made:?}");
}

#[test]
fn a_file_longer_than_it_was_said_to_be_is_refused() {
    let two = two("longer");
    let address = says(|path| {
        match path {
        "/sync" => (200, json!({ "format": 1, "library": "l", "books": 1 }).to_string()),
        "/sync/books" => (200, json!([{ "id": "a", "stamp": "1" }]).to_string()),
        "/sync/card/a" => (200, json!({ "stamp": "1", "cover": false, "card": { "format": 1, "id": "a", "title": "A", "files": [{ "name": "a.epub", "format": "EPUB", "size": 3 }] }, "files": [{ "name": "a.epub", "size": 3 }] }).to_string()),
        _ => (200, "far more than three bytes".into()),
    }
    });
    let report = two.take_from(&address, None).unwrap();
    assert_eq!((report.taken, report.failed.len(), report.failed[0].code), (0, 1, "takingChanged"));
}

#[test]
fn an_address_is_taken_as_it_is_typed_or_copied() {
    for (typed, at) in [
        (" 192.168.1.20 ", ("192.168.1.20", 8380)),
        ("192.168.1.20:9000", ("192.168.1.20", 9000)),
        ("HTTP://Library-PC.local:8380/opds", ("library-pc.local", 8380)),
        ("http://10.0.0.7/", ("10.0.0.7", 8380)),
    ] {
        assert_eq!(tidied(typed).unwrap(), (at.0.to_string(), at.1), "{typed}");
    }
    for typed in ["", "http://", "https://192.168.1.20:8380", "a b", "user:pass@192.168.1.20", "192.168.1.20:0", "192.168.1.20:99999", "[::1]:8380", "é.lan"] {
        assert_eq!(tidied(typed).unwrap_err().code, "takingBadAddress", "{typed}");
    }
    assert!(same_address("192.168.1.20", "http://192.168.1.20:8380/") && !same_address("192.168.1.20", "192.168.1.21"));
}

// ---------------------------------------------------------------- What is done here by the usual gestures

/// The book's title changed by hand, as the window does: its files and its folder take the names it
/// then calls for (`apply::tidy`).
fn retitle(two: &Two, data: &Path, n: usize, title: &str) {
    let library = if data == two.phone { two.phone.join(LIBRARY_DIR) } else { two.library.clone() };
    let card = Card::read(&two.at(data, n)).unwrap();
    let edit = edit::Edit { title: title.into(), authors: card.authors, series: card.series, tags: card.tags, languages: card.languages, rating: card.rating, ..Default::default() };
    std::thread::sleep(Duration::from_millis(5));
    edit::update(&library, data, index::ids_by_uuid(data).unwrap()[&id(n)], &edit, 1_795_000_100).unwrap();
}

/// The files the card names, each with its bytes; all of them are there.
fn held(dir: &Path) -> Vec<(String, Vec<u8>)> {
    Card::read(dir).unwrap().files.into_iter().map(|file| (file.name.clone(), fs::read(dir.join(&file.name)).unwrap())).collect()
}

fn in_the_bin(two: &Two) -> usize {
    bin::list(&two.phone.join(LIBRARY_DIR)).unwrap().len()
}

fn remove_file_of(two: &Two, data: &Path, n: usize, name: &str) {
    fs::remove_file(two.at(data, n).join(name)).unwrap();
    two.change(data, n, |card| card.files.retain(|file| file.name != name));
}

#[test]
fn a_book_whose_title_is_changed_here_keeps_its_files() {
    let two = two("retitled");
    two.take();
    retitle(&two, &two.phone, 0, "My own title");
    let mine = vec![("My own title - Author 0.epub".to_string(), bytes(0, 5_000)), ("My own title - Author 0.pdf".to_string(), bytes(100, 400_000))];
    assert!(held(&two.here(0)) == mine, "the edit gives the files their usual names");
    // the card alone changes there, twice
    for rating in [3.0, 4.0] {
        two.change(&two.computer, 0, |card| card.rating = Some(rating));
        assert_eq!(counts(&two.take()), (0, 1, 6, 0));
        let card = Card::read(&two.here(0)).unwrap();
        assert_eq!((card.title.as_str(), card.rating), ("My own title", Some(rating)));
        assert!(held(&two.here(0)) == mine, "{:?}", names_in(&two.here(0)));
        assert_eq!(in_the_bin(&two), 0);
    }
    // a file changed there replaces the one it was, under the name it has here
    put(&two, &two.computer, &bytes(300, 100_000));
    two.take();
    assert!(held(&two.here(0)) == [mine[0].clone(), (mine[1].0.clone(), bytes(300, 100_000))], "{:?}", names_in(&two.here(0)));
    assert_eq!(in_the_bin(&two), 1);
    // one lost there takes nothing away; one its user removed goes to the bin, and the other stays
    let there = two.at(&two.computer, 0);
    fs::remove_file(there.join("Été 100% #1.epub")).unwrap();
    remove_file_of(&two, &two.computer, 0, "Book 0.pdf");
    two.take();
    assert!(held(&two.here(0)) == mine[..1], "{:?}", names_in(&two.here(0)));
    assert_eq!(in_the_bin(&two), 2);
}

#[test]
fn a_file_changed_and_renamed_here_stays() {
    let two = two("changed-renamed");
    two.take();
    put(&two, &two.phone, b"changed here");
    retitle(&two, &two.phone, 0, "My own title");
    let own = ("My own title - Author 0.pdf".to_string(), b"changed here".to_vec());
    two.change(&two.computer, 0, |card| card.rating = Some(3.0));
    two.take();
    assert!(held(&two.here(0)).len() == 2 && held(&two.here(0)).contains(&own));
    // another one there comes beside it; removed there, only that one goes
    put(&two, &two.computer, &bytes(300, 100_000));
    two.take();
    let files = held(&two.here(0));
    assert!(files.len() == 3 && files.contains(&own) && files.contains(&("Book 0.pdf".into(), bytes(300, 100_000))));
    remove_file_of(&two, &two.computer, 0, "Book 0.pdf");
    two.take();
    assert!(held(&two.here(0)).len() == 2 && held(&two.here(0)).contains(&own));
}

#[test]
fn a_book_whose_title_is_changed_there_brings_no_file_again() {
    let two = two("retitled-there");
    two.take();
    // (removed here: the new name it takes there does not bring it back)
    remove_file_of(&two, &two.phone, 0, "Été 100% #1.epub");
    retitle(&two, &two.computer, 0, "Another title");
    let line = between(&two.address, |_, _| None);
    assert_eq!(counts(&two.take_from(&line.address, None).unwrap()), (0, 1, 6, 0));
    assert!(line.asked.lock().unwrap().iter().all(|said| !said.contains("/sync/file/")));
    assert_eq!(Card::read(&two.here(0)).unwrap().title, "Another title");
    assert!(held(&two.here(0)) == [("Book 0.pdf".to_string(), bytes(100, 400_000))]);
    // renamed once more, and lost there before it was taken: the copy here may be the last
    retitle(&two, &two.computer, 0, "A third title");
    fs::remove_file(two.at(&two.computer, 0).join("A third title - Author 0.pdf")).unwrap();
    two.take();
    assert!(held(&two.here(0)) == [("Book 0.pdf".to_string(), bytes(100, 400_000))]);
    assert_eq!(in_the_bin(&two), 0);
}

#[test]
fn a_file_that_took_the_name_of_another_is_still_itself() {
    for removed in [false, true] {
        let two = two(if removed { "took-removed" } else { "took" });
        // two files of one format, by their usual names
        let there = two.at(&two.computer, 1);
        let (first, second) = ("Book 1 - Author 1.epub", "Book 1 - Author 1 (2).epub");
        let files = [file(&there, first, "EPUB", &bytes(11, 3_000)), file(&there, second, "EPUB", &bytes(12, 3_000))];
        fs::remove_file(there.join("Été 100% #1.epub")).unwrap();
        two.change(&two.computer, 1, |card| card.files = files.to_vec());
        two.take();
        // the first removed here: at the next edit, the second takes its name
        remove_file_of(&two, &two.phone, 1, first);
        retitle(&two, &two.phone, 1, "Book 1");
        two.change(&two.phone, 1, |card| card.rating = Some(1.0));
        let edited = edit::Edit { title: "Book 1".into(), authors: vec!["Author 1".into()], rating: Some(2.0), ..Default::default() };
        edit::update(&two.phone.join(LIBRARY_DIR), &two.phone, index::ids_by_uuid(&two.phone).unwrap()[&id(1)], &edited, 1_795_000_200).unwrap();
        assert!(held(&two.here(1)) == [(first.to_string(), bytes(12, 3_000))]);
        if removed {
            // the first removed there too: it is not the one that has its name here
            remove_file_of(&two, &two.computer, 1, first);
            two.take();
            assert!(held(&two.here(1)) == [(first.to_string(), bytes(12, 3_000))]);
            assert_eq!(in_the_bin(&two), 0);
        } else {
            // the first is another one there: it comes, and writes over nothing
            let new = file(&there, first, "EPUB", &bytes(13, 2_000));
            two.change(&two.computer, 1, |card| card.files[0] = new.clone());
            two.take();
            let mut here = held(&two.here(1));
            here.sort();
            // (the name of the second is still the computer's second's)
            assert!(here == [("Book 1 - Author 1 (3).epub".to_string(), bytes(13, 2_000)), (first.to_string(), bytes(12, 3_000))], "{:?}", names_in(&two.here(1)));
        }
    }
}

#[test]
fn a_cover_deleted_here_does_not_come_back_until_it_is_another_one() {
    let two = two("cover-deleted");
    two.take();
    let library = two.phone.join(LIBRARY_DIR);
    let refused = |_: &Path| Err("no bin here".to_string());
    edit::delete_cover_noted(&library, &two.phone, index::ids_by_uuid(&two.phone).unwrap()[&id(1)], None, 1_795_000_100, &refused, &mut Vec::new()).unwrap();
    for rating in [3.0, 4.0] {
        two.change(&two.computer, 1, |card| card.rating = Some(rating));
        assert_eq!(counts(&two.take()), (0, 1, 6, 0));
        let card = Card::read(&two.here(1)).unwrap();
        assert_eq!((two.here(1).join(COVER_FILE).exists(), card.cover, card.rating), (false, None, Some(rating)));
    }
    fs::write(two.at(&two.computer, 1).join(COVER_FILE), picture(200)).unwrap();
    two.change(&two.computer, 1, |card| card.rating = Some(5.0));
    two.take();
    assert_eq!(fs::read(two.here(1).join(COVER_FILE)).unwrap(), picture(200));
    // (one the disk lost, and that the card here still names, was not deleted by anybody)
    fs::remove_file(two.here(1).join(COVER_FILE)).unwrap();
    two.change(&two.computer, 1, |card| card.rating = Some(1.0));
    two.take();
    assert_eq!(fs::read(two.here(1).join(COVER_FILE)).unwrap(), picture(200));
}

/// A file no other program can read as long as this is kept.
struct Unreadable {
    #[cfg(windows)]
    _open: File,
    #[cfg(unix)]
    path: PathBuf,
}

impl Unreadable {
    fn make(path: &Path) -> Unreadable {
        // (4: nobody reads it, and it can still be written over, as on the other systems)
        #[cfg(windows)]
        return Unreadable { _open: std::os::windows::fs::OpenOptionsExt::share_mode(File::options().read(true), 4).open(path).unwrap() };
        #[cfg(unix)]
        {
            fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
            Unreadable { path: path.to_path_buf() }
        }
    }
}

#[cfg(unix)]
impl Drop for Unreadable {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.path, std::os::unix::fs::PermissionsExt::from_mode(0o644));
    }
}

#[test]
fn a_cover_that_cannot_be_read_for_a_moment_is_not_taken_for_none() {
    let two = two("cover-held");
    two.take();
    let cover = two.here(1).join(COVER_FILE);
    fs::write(&cover, picture(10)).unwrap();
    fs::write(two.at(&two.computer, 1).join(COVER_FILE), picture(200)).unwrap();
    two.change(&two.computer, 1, |card| card.rating = Some(3.0));
    let unreadable = Unreadable::make(&cover);
    // (the superuser reads everything: nothing to see there)
    if fs::read(&cover).is_ok() {
        return;
    }
    let report = two.take_from(&two.address, None).unwrap();
    assert_eq!((report.stopped.is_none(), report.failed.len(), report.changed), (true, 1, 0), "{report:?}");
    drop(unreadable);
    assert_eq!(fs::read(&cover).unwrap(), picture(10), "the cover chosen here");
    // the next time, the book is brought up to date, and its cover stays
    assert_eq!(counts(&two.take()), (0, 1, 6, 0));
    assert_eq!((fs::read(&cover).unwrap(), Card::read(&two.here(1)).unwrap().rating), (picture(10), Some(3.0)));
}

#[test]
fn a_book_changed_here_while_its_files_come_is_looked_at_again() {
    let two = two("meanwhile");
    two.take();
    put(&two, &two.computer, &bytes(300, 100_000));
    let here = two.here(0);
    let once = std::cell::Cell::new(true);
    let report = take(&two.phone, &two.address, PASSWORD, None, 0, &AtomicBool::new(false), &|came| {
        if let Came::Progress(progress) = came
            && progress.title == "Book 0"
            && once.take()
        {
            // the PDF on its way takes another name here, and the disk loses the EPUB
            fs::rename(here.join("Book 0.pdf"), here.join("Renamed.pdf")).unwrap();
            Open::at(&here).unwrap().write(|card| card.files[1].name = "Renamed.pdf".into()).unwrap();
            fs::remove_file(here.join("Été 100% #1.epub")).unwrap();
        }
    })
    .unwrap();
    assert!(!once.get() && report.failed.is_empty(), "{report:?}");
    assert_eq!(names_in(&here), ["Renamed.pdf", "book.json", "cover.jpg", "history"]);
    assert!(fs::read(here.join("Renamed.pdf")).unwrap() == bytes(300, 100_000));
    // the EPUB was not known to be wanted when the files were asked: it comes the next time
    assert_eq!(counts(&two.take()), (0, 1, 6, 0));
    assert!(held(&here) == [("Été 100% #1.epub".to_string(), bytes(0, 5_000)), ("Renamed.pdf".to_string(), bytes(300, 100_000))]);
    assert_eq!((counts(&two.take()), in_the_bin(&two)), ((0, 0, 6, 0), 1));
}

#[test]
fn a_file_put_back_from_the_bin_is_this_device_s_own() {
    let two = two("put-back");
    two.take();
    let library = two.phone.join(LIBRARY_DIR);
    remove_file_of(&two, &two.computer, 0, "Book 0.pdf");
    two.take();
    let entry = bin::list(&library).unwrap().remove(0).entry;
    bin::put_back(&library, &two.phone, &entry).unwrap();
    // another one there, under the same name: it comes beside it
    put(&two, &two.computer, &bytes(300, 100_000));
    two.take();
    let here = two.here(0);
    assert!(fs::read(here.join("Book 0.pdf")).unwrap() == bytes(100, 400_000), "{:?}", names_in(&here));
    assert!(held(&here).contains(&("Book 0 (2).pdf".to_string(), bytes(300, 100_000))));
}

#[test]
fn a_file_of_an_earlier_time_put_back_here_stays() {
    let two = two("earlier");
    two.take();
    put(&two, &two.computer, &bytes(300, 100_000));
    two.take();
    // (the first one, from a copy the user had)
    put(&two, &two.phone, &bytes(100, 400_000));
    put(&two, &two.computer, &bytes(301, 90_000));
    two.take();
    assert!(fs::read(two.here(0).join("Book 0.pdf")).unwrap() == bytes(100, 400_000));
}

#[test]
fn a_cover_put_back_from_the_reserve_stays() {
    let two = two("cover-reserve");
    two.take();
    let library = two.phone.join(LIBRARY_DIR);
    let book = index::ids_by_uuid(&two.phone).unwrap()[&id(1)];
    let first = fs::read(two.here(1).join(COVER_FILE)).unwrap();
    let own = two.root.join("own.jpg");
    fs::write(&own, picture(10)).unwrap();
    edit::set_cover(&library, &two.phone, book, &own, 1_795_000_100).unwrap();
    fs::write(two.at(&two.computer, 1).join(COVER_FILE), picture(200)).unwrap();
    two.change(&two.computer, 1, |card| card.rating = Some(3.0));
    two.take();
    // the one the computer gave first, chosen again here
    let spare = edit::spares(&library, &two.phone, book).unwrap().into_iter().find(|spare| fs::read(two.here(1).join(&spare.name)).unwrap() == first).unwrap();
    edit::use_spare(&library, &two.phone, book, &spare.name, 1_795_000_200).unwrap();
    two.change(&two.computer, 1, |card| card.rating = Some(4.0));
    two.take();
    assert_eq!((fs::read(two.here(1).join(COVER_FILE)).unwrap(), Card::read(&two.here(1)).unwrap().rating), (first, Some(4.0)));
}

#[test]
fn a_book_whose_card_cannot_be_read_for_a_moment_is_not_taken_twice() {
    let two = two("card-held");
    two.take();
    two.change(&two.phone, 1, |card| (card.title, card.rating) = ("Mine".into(), Some(5.0)));
    // (its time moved: the card is to be read again)
    let card = two.here(1).join("book.json");
    let text = fs::read(&card).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    fs::write(&card, text).unwrap();
    let unreadable = Unreadable::make(&card);
    if fs::read(&card).is_ok() {
        return;
    }
    let report = two.take_from(&two.address, None).unwrap();
    assert_eq!((report.taken, report.failed.len(), report.failed[0].code), (0, 1, "badCard"), "{report:?}");
    drop(unreadable);
    assert_eq!(counts(&two.take()), (0, 0, 6, 0));
    assert_eq!(names_in(&two.phone.join(LIBRARY_DIR).join("Author 1")), ["Book 1"]);
    assert_eq!(Card::read(&two.here(1)).unwrap().title, "Mine");
}

#[test]
fn what_was_removed_here_does_not_come_back_when_its_record_cannot_be_read() {
    let two = two("record-held");
    two.take();
    remove_file_of(&two, &two.phone, 0, "Book 0.pdf");
    two.change(&two.phone, 0, |card| card.series = None);
    two.change(&two.computer, 0, |card| card.rating = Some(3.0));
    let record = record_path(&two.phone, &id(0));
    let unreadable = Unreadable::make(&record);
    if fs::read(&record).is_ok() {
        return;
    }
    let report = two.take_from(&two.address, None).unwrap();
    assert_eq!((report.changed, report.failed.len()), (0, 1), "{report:?}");
    drop(unreadable);
    assert_eq!(counts(&two.take()), (0, 1, 6, 0));
    let card = Card::read(&two.here(0)).unwrap();
    assert_eq!((card.series, card.files.len(), card.rating), (None, 1, Some(3.0)));
}

/// The first book out of the way: what is cut is the second's.
fn without_the_first(two: &Two) {
    fs::remove_dir_all(two.library.join("Author 0")).unwrap();
    two.read_again(&two.computer);
}

/// A taking that ends at this step of a book changed, as when the system ends the program.
fn cut_at(two: &Two, step: usize) {
    CUT.with(|cut| cut.set(step));
    let report = two.take_from(&two.address, None).unwrap();
    CUT.with(|cut| cut.set(0));
    assert!(report.stopped.is_some_and(|why| why.detail == "CUT"), "the step {step} is not one of them");
}

#[test]
fn a_book_whose_card_was_written_and_its_record_not_goes_on_following_the_computer() {
    let two = two("cut-card");
    without_the_first(&two);
    two.take();
    two.change(&two.phone, 1, |card| card.finished = vec!["2026-12-28".into()]);
    two.change(&two.computer, 1, |card| (card.title, card.rating) = ("T1".into(), Some(1.0)));
    cut_at(&two, 3);
    assert_eq!(Card::read(&two.here(1)).unwrap().title, "T1", "the card was written before the cut");
    for title in ["T2", "T3"] {
        two.change(&two.computer, 1, |card| card.title = title.into());
        two.take();
        let card = Card::read(&two.here(1)).unwrap();
        assert_eq!((card.title.as_str(), card.rating, card.finished.len()), (title, Some(1.0), 1));
    }
    // (cut before the card is written, a title changed here is still this device's)
    two.change(&two.computer, 1, |card| card.title = "T4".into());
    cut_at(&two, 2);
    two.change(&two.phone, 1, |card| card.title = "Mine".into());
    two.change(&two.computer, 1, |card| card.title = "T5".into());
    two.take();
    assert_eq!(Card::read(&two.here(1)).unwrap().title, "Mine");
}

#[test]
fn a_file_that_a_cut_left_without_a_name_is_named_or_taken_away() {
    const NEW: &str = "New.azw3";
    for (n, after) in ["nothing", "lost", "removed", "renamed", "changed"].into_iter().enumerate() {
        let two = two(&format!("cut-file-{n}"));
        without_the_first(&two);
        two.take();
        let there = two.at(&two.computer, 1);
        let new = file(&there, NEW, "AZW3", &bytes(21, 900));
        two.change(&two.computer, 1, |card| card.files.push(new.clone()));
        cut_at(&two, 2);
        let here = two.here(1);
        assert!(here.join(NEW).is_file() && Card::read(&here).unwrap().files.len() == 1, "in its place, and not on the card");
        match after {
            "lost" => fs::remove_file(there.join(NEW)).unwrap(),
            "removed" => remove_file_of(&two, &two.computer, 1, NEW),
            "renamed" => retitle(&two, &two.computer, 1, "Another title"),
            "changed" => {
                let other = file(&there, NEW, "AZW3", &bytes(22, 800));
                two.change(&two.computer, 1, |card| card.files[1] = other.clone());
            }
            _ => {}
        }
        two.take();
        let mut files = held(&here);
        assert_eq!(files.remove(0).1, bytes(1, 5_000));
        let wanted = match after {
            "removed" => vec![],
            "changed" => vec![(NEW.to_string(), bytes(22, 800))],
            _ => vec![(NEW.to_string(), bytes(21, 900))],
        };
        assert!(files == wanted, "{after}: {:?}", names_in(&here));
        assert_eq!((here.join(NEW).exists(), in_the_bin(&two)), (after != "removed", usize::from(["removed", "changed"].contains(&after))), "{after}");
        assert!(Card::read(&here).unwrap().files.iter().all(|file| !file.format.is_empty()));
    }
}

#[test]
fn a_file_replaced_before_a_cut_is_still_the_computer_s() {
    let two = two("cut-replaced");
    without_the_first(&two);
    two.take();
    retitle(&two, &two.phone, 1, "My own title");
    let there = two.at(&two.computer, 1);
    let put_there = |what: &[u8]| {
        let new = file(&there, "Été 100% #1.epub", "EPUB", what);
        two.change(&two.computer, 1, |card| card.files[0] = new.clone());
    };
    // (1: what is to come is written down; 2: what it replaces is in the bin; 3: it is in its place)
    put_there(&bytes(31, 4_000));
    cut_at(&two, 3);
    put_there(&bytes(32, 3_000));
    two.take();
    assert!(held(&two.here(1)) == [("My own title - Author 1.epub".to_string(), bytes(32, 3_000))], "{:?}", names_in(&two.here(1)));
    // and lost there after the cut, the card here says what the file is
    put_there(&bytes(33, 2_000));
    cut_at(&two, 3);
    fs::remove_file(there.join("Été 100% #1.epub")).unwrap();
    two.take();
    let files = Card::read(&two.here(1)).unwrap().files;
    assert_eq!((files.len(), files[0].size, files[0].sha256.clone()), (1, 2_000, Some(print_of_bytes(&bytes(33, 2_000)))));
}

#[test]
fn a_card_damaged_for_good_holds_back_no_book() {
    let two = two("damaged");
    two.take();
    let library = two.phone.join(LIBRARY_DIR);
    fs::write(two.here(1).join("book.json"), b"{ damaged").unwrap();
    index::forget(&two.phone, index::ids_by_uuid(&two.phone).unwrap()[&id(4)]).unwrap();
    fs::remove_dir_all(library.join("Author 4")).unwrap();
    assert_eq!(counts(&two.take()), (2, 0, 6, 0));
    // (the damaged one's folder is left as it is, with its files)
    assert_eq!(names_in(&library.join("Author 1")), ["Book 1", "Book 1 (2)"]);
    assert_eq!(counts(&two.take()), (0, 0, 6, 0));
}

#[test]
fn the_last_copy_of_a_file_the_computer_lost_is_not_replaced() {
    let two = two("last-copy");
    without_the_first(&two);
    retitle(&two, &two.computer, 1, "Right");
    two.take();
    let only = bytes(1, 5_000);
    // renamed there, lost, then the title set back: another file has the name this one has here
    retitle(&two, &two.computer, 1, "Wrong");
    fs::remove_file(two.at(&two.computer, 1).join("Wrong - Author 1.epub")).unwrap();
    retitle(&two, &two.computer, 1, "Right");
    let there = two.at(&two.computer, 1);
    let new = file(&there, "Right - Author 1.epub", "EPUB", &bytes(41, 3_000));
    two.change(&two.computer, 1, |card| card.files.push(new.clone()));
    let both = [("Right - Author 1 (2).epub".to_string(), bytes(41, 3_000)), ("Right - Author 1.epub".to_string(), only)];
    for rating in [1.0, 2.0] {
        two.take();
        let mut files = held(&two.here(1));
        files.sort();
        assert!(files == both, "{:?}", names_in(&two.here(1)));
        two.change(&two.computer, 1, |card| card.rating = Some(rating));
    }
}

#[test]
fn a_file_given_back_changed_or_lost_there_after_a_cut_is_followed() {
    const NAME: &str = "Été 100% #1.epub";
    let two = two("cut-back");
    without_the_first(&two);
    two.take();
    let there = two.at(&two.computer, 1);
    let put_there = |what: &[u8]| {
        let new = file(&there, NAME, "EPUB", what);
        two.change(&two.computer, 1, |card| card.files[0] = new.clone());
    };
    let is_here = |what: &[u8]| assert!(held(&two.here(1)) == [(NAME.to_string(), what.to_vec())], "{:?}", names_in(&two.here(1)));
    // the one before is put back there
    put_there(&bytes(31, 4_000));
    cut_at(&two, 3);
    put_there(&bytes(1, 5_000));
    two.take();
    is_here(&bytes(1, 5_000));
    // lost there, taken to the end, then another in its place
    put_there(&bytes(32, 3_000));
    cut_at(&two, 3);
    fs::remove_file(there.join(NAME)).unwrap();
    two.take();
    is_here(&bytes(32, 3_000));
    put_there(&bytes(33, 2_000));
    two.take();
    is_here(&bytes(33, 2_000));
}

#[test]
fn a_file_put_back_from_the_bin_after_a_cut_is_not_lost() {
    const NEW: &str = "New.azw3";
    let two = two("cut-put-back");
    without_the_first(&two);
    let there = two.at(&two.computer, 1);
    let theirs = file(&there, NEW, "AZW3", &bytes(21, 900));
    two.change(&two.computer, 1, |card| card.files.push(theirs.clone()));
    two.take();
    remove_file_of(&two, &two.computer, 1, NEW);
    two.take();
    // it comes again, and is cut before it is in its place; put back here from the bin meanwhile
    file(&there, NEW, "AZW3", &bytes(21, 900));
    two.change(&two.computer, 1, |card| card.files.push(theirs.clone()));
    cut_at(&two, 1);
    let library = two.phone.join(LIBRARY_DIR);
    let binned = bin::list(&library).unwrap();
    bin::put_back(&library, &two.phone, &binned[0].entry).unwrap();
    let other = file(&there, NEW, "AZW3", &bytes(22, 800));
    two.change(&two.computer, 1, |card| card.files[1] = other.clone());
    two.take();
    let left: Vec<Vec<u8>> = folder_bytes(&library).into_values().collect();
    assert!(left.contains(&bytes(21, 900)) && left.contains(&bytes(22, 800)), "{:?}", names_in(&two.here(1)));
}

#[test]
fn what_a_file_that_comes_replaces_is_in_the_bin() {
    const NAME: &str = "Été 100% #1.epub";
    let two = two("replaced-binned");
    without_the_first(&two);
    two.take();
    let there = two.at(&two.computer, 1);
    let put_there = |what: &[u8]| {
        let new = file(&there, NAME, "EPUB", what);
        two.change(&two.computer, 1, |card| card.files[0] = new.clone());
    };
    let bin = bin::dir(&two.phone.join(LIBRARY_DIR));
    let binned = || folder_bytes(&bin).into_iter().filter(|(name, _)| name.ends_with(".epub")).map(|(_, bytes)| bytes).collect::<Vec<_>>();
    // lost there, and replaced before the phone knew of it: the copy here was the last one
    fs::remove_file(there.join(NAME)).unwrap();
    two.read_again(&two.computer);
    put_there(&bytes(31, 4_000));
    two.take();
    assert!(held(&two.here(1)) == [(NAME.to_string(), bytes(31, 4_000))]);
    assert!(binned() == [bytes(1, 5_000)], "the last copy there was");
    // given back, then replaced again: the bin has one of each
    put_there(&bytes(1, 5_000));
    two.take();
    put_there(&bytes(31, 4_000));
    two.take();
    let mut both = binned();
    both.sort_by_key(Vec::len);
    assert!(both == [bytes(31, 4_000), bytes(1, 5_000)], "{}", both.len());
    assert!(!two.phone.join(COMING_DIR).exists());
}

#[test]
fn a_book_is_never_without_the_file_that_is_replaced() {
    const NAME: &str = "Été 100% #1.epub";
    for (n, after) in ["nothing", "removed", "changed", "back", "lost"].into_iter().enumerate() {
        let two = two(&format!("cut-replacing-{n}"));
        without_the_first(&two);
        two.take();
        let there = two.at(&two.computer, 1);
        let put_there = |what: &[u8]| {
            let new = file(&there, NAME, "EPUB", what);
            two.change(&two.computer, 1, |card| card.files = vec![new.clone()]);
        };
        // cut once with a file in its place that the card does not know, then between the bin and the name
        put_there(&bytes(31, 4_000));
        cut_at(&two, 3);
        put_there(&bytes(32, 3_000));
        cut_at(&two, 2);
        assert!(fs::read(two.here(1).join(NAME)).unwrap() == bytes(31, 4_000), "until the other one takes its name");
        match after {
            "removed" => remove_file_of(&two, &two.computer, 1, NAME),
            "changed" => put_there(&bytes(33, 2_000)),
            "back" => put_there(&bytes(31, 4_000)),
            "lost" => fs::remove_file(there.join(NAME)).unwrap(),
            _ => {}
        }
        two.take();
        let wanted = match after {
            "removed" => vec![],
            "changed" => vec![(NAME.to_string(), bytes(33, 2_000))],
            "back" | "lost" => vec![(NAME.to_string(), bytes(31, 4_000))],
            _ => vec![(NAME.to_string(), bytes(32, 3_000))],
        };
        assert!(held(&two.here(1)) == wanted, "{after}: {:?}", names_in(&two.here(1)));
        // (one of each; and the one removed there with them)
        assert_eq!(in_the_bin(&two), if after == "removed" { 3 } else { 2 }, "{after}");
    }
}

#[test]
fn a_file_removed_there_and_given_again_after_cuts_comes_again() {
    const NEW: &str = "New.azw3";
    // (the steps at which the first coming, the replacement with the removal, and the removal alone end)
    for (n, cuts) in [vec![], vec![2], vec![2, 4], vec![0, 4], vec![0, 5], vec![0, 6], vec![2, 5], vec![2, 6]].into_iter().enumerate() {
        let two = two(&format!("cut-again-{n}"));
        without_the_first(&two);
        two.take();
        let there = two.at(&two.computer, 1);
        let new = || {
            let new = file(&there, NEW, "AZW3", &bytes(21, 900));
            two.change(&two.computer, 1, |card| card.files.push(new.clone()));
        };
        let take = |at: usize| match cuts.get(at) {
            Some(step) if *step > 0 => cut_at(&two, *step),
            _ => drop(two.take()),
        };
        new();
        take(0);
        remove_file_of(&two, &two.computer, 1, NEW);
        let other = file(&there, "Été 100% #1.epub", "EPUB", &bytes(31, 4_000));
        two.change(&two.computer, 1, |card| card.files[0] = other.clone());
        take(1);
        assert!(!two.here(1).join(NEW).exists(), "{cuts:?}: gone with its removal there");
        new();
        two.take();
        assert!(held(&two.here(1)) == [("Été 100% #1.epub".to_string(), bytes(31, 4_000)), (NEW.to_string(), bytes(21, 900))], "{cuts:?}: {:?}", names_in(&two.here(1)));
        // (and one removed here does not come again)
        remove_file_of(&two, &two.phone, 1, NEW);
        two.change(&two.computer, 1, |card| card.rating = Some(2.0));
        two.take();
        assert_eq!(held(&two.here(1)).len(), 1, "{cuts:?}");
    }
}

#[test]
fn a_file_left_by_a_cut_and_removed_there_is_named_no_more() {
    const NAME: &str = "Été 100% #1.epub";
    let two = two("cut-named");
    without_the_first(&two);
    two.take();
    let there = two.at(&two.computer, 1);
    let new = file(&there, NAME, "EPUB", &bytes(31, 4_000));
    two.change(&two.computer, 1, |card| card.files[0] = new.clone());
    cut_at(&two, 3);
    // removed there, with another one that comes: cut once the first is in the bin
    fs::remove_file(there.join(NAME)).unwrap();
    let other = file(&there, "Other.pdf", "PDF", &bytes(41, 700));
    two.change(&two.computer, 1, |card| card.files = vec![other.clone()]);
    cut_at(&two, 3);
    assert!(!two.here(1).join(NAME).exists());
    two.take();
    assert!(held(&two.here(1)) == [("Other.pdf".to_string(), bytes(41, 700))]);
}

#[test]
fn a_file_put_back_waits_for_who_writes_in_its_book() {
    const NAME: &str = "Own.epub";
    let two = two("put-back-waits");
    two.take();
    let (library, here) = (two.phone.join(LIBRARY_DIR), two.here(1));
    let own = file(&here, NAME, "EPUB", &bytes(9, 900));
    let entry = bin::file_away(&library, &here, &Card::read(&here).unwrap(), &own, "Book 1").unwrap();
    let held = Open::at(&here).unwrap();
    std::thread::scope(|scope| {
        let back = scope.spawn(|| bin::put_back(&library, &two.phone, &entry));
        std::thread::sleep(Duration::from_millis(300));
        assert!(!back.is_finished() && !here.join(NAME).exists(), "the book is being written");
        // (the name was free when it was asked; another file has it since)
        fs::write(here.join(NAME), bytes(5, 2_000)).unwrap();
        drop(held);
        assert_eq!(back.join().unwrap().unwrap_err().code, "binPlaceTaken");
    });
    assert!(fs::read(here.join(NAME)).unwrap() == bytes(5, 2_000) && bin::holds(&library, &entry));
}

#[test]
fn a_file_given_the_name_of_one_removed_there_is_followed_after_a_cut() {
    // (1: what is to come; 2: the one removed there is in the bin; 3: the cover; 4: the card is written)
    for step in 0..=4 {
        let two = two(&format!("cut-names-{step}"));
        without_the_first(&two);
        let there = two.at(&two.computer, 1);
        let (x, y) = (bytes(11, 1_000), bytes(12, 2_000));
        let are_there = |files: &[(&str, &[u8])]| {
            for name in names_in(&there).iter().filter(|name| name.ends_with(".epub")) {
                fs::remove_file(there.join(name)).unwrap();
            }
            let files: Vec<BookFile> = files.iter().map(|(name, what)| file(&there, name, "EPUB", what)).collect();
            two.change(&two.computer, 1, |card| card.files = files.clone());
        };
        are_there(&[("A.epub", &x), ("B.epub", &y)]);
        two.take();
        are_there(&[("A.epub", &y)]);
        if step > 0 {
            cut_at(&two, step)
        } else {
            drop(two.take())
        }
        are_there(&[("A.epub", &x)]);
        two.take();
        let files: Vec<Vec<u8>> = held(&two.here(1)).into_iter().map(|(_, bytes)| bytes).collect();
        assert!(files == [x], "step {step}: {:?}", names_in(&two.here(1)));
    }
}

#[test]
fn a_file_removed_here_once_the_card_was_written_does_not_come_again() {
    const NEW: &str = "New.azw3";
    let two = two("cut-removed-here");
    without_the_first(&two);
    two.take();
    let new = file(&two.at(&two.computer, 1), NEW, "AZW3", &bytes(21, 900));
    two.change(&two.computer, 1, |card| card.files.push(new.clone()));
    // (1: what is to come; 2: it is in its place; 3: the cover; 4: the card is written)
    cut_at(&two, 4);
    remove_file_of(&two, &two.phone, 1, NEW);
    two.take();
    assert!(!two.here(1).join(NEW).exists() && Card::read(&two.here(1)).unwrap().files.len() == 1);
}

#[test]
fn a_file_whose_name_another_took_is_known_after_a_cut_between_the_two() {
    let (x, y, z) = (bytes(11, 1_000), bytes(12, 2_000), bytes(13, 3_000));
    let (a, b) = ("A.epub", "B.epub");
    // what the computer has, then has, then has again: the second taking ends at each of its steps
    type State<'a> = Vec<(&'a str, &'a [u8])>;
    let ways: [[State; 3]; 3] = [
        [vec![(a, &x), (b, &y)], vec![(a, &y), (b, &z)], vec![(a, &y), (b, &z)]],
        [vec![(a, &x)], vec![(a, &y), (b, &x)], vec![(a, &z), (b, &y)]],
        [vec![(a, &x), (b, &y)], vec![(a, &z), (b, &x)], vec![(b, &x)]],
    ];
    for (n, [first, second, third]) in ways.iter().enumerate() {
        for step in 0..=4 {
            let two = two(&format!("cut-took-{n}-{step}"));
            without_the_first(&two);
            let there = two.at(&two.computer, 1);
            let are_there = |files: &State| {
                for name in names_in(&there).iter().filter(|name| name.ends_with(".epub")) {
                    fs::remove_file(there.join(name)).unwrap();
                }
                let files: Vec<BookFile> = files.iter().map(|(name, what)| file(&there, name, "EPUB", what)).collect();
                two.change(&two.computer, 1, |card| (card.files, card.rating) = (files.clone(), Some(card.rating.unwrap_or_default() + 0.5)));
            };
            are_there(first);
            two.take();
            are_there(second);
            if step > 0 {
                cut_at(&two, step)
            } else {
                drop(two.take())
            }
            are_there(third);
            two.take();
            // (`held` reads each file the card names: none is absent)
            let mut here: Vec<Vec<u8>> = held(&two.here(1)).into_iter().map(|(_, bytes)| bytes).collect();
            here.sort();
            let mut wanted: Vec<Vec<u8>> = third.iter().map(|(_, bytes)| bytes.to_vec()).collect();
            wanted.sort();
            assert!(here == wanted, "way {n}, step {step}: {:?}", names_in(&two.here(1)));
        }
    }
}

/// The books of the phone's library, each by its card: its number and its title.
fn cards_here(two: &Two) -> Vec<(String, String)> {
    let library = two.phone.join(LIBRARY_DIR);
    let folders = folder_bytes(&library).into_keys().filter(|name| name.ends_with("book.json") && !name.starts_with('.') && name.matches('/').count() == 2);
    let mut cards: Vec<_> = folders.map(|name| Card::read(library.join(name).parent().unwrap()).unwrap()).map(|card| (card.id, card.title)).collect();
    cards.sort();
    cards
}

#[test]
fn a_book_the_reading_of_the_library_missed_does_not_come_twice() {
    for (n, changed_there) in [false, true].into_iter().enumerate() {
        let two = two(&format!("missed-{n}"));
        two.take();
        retitle(&two, &two.phone, 1, "My own title");
        if changed_there {
            two.change(&two.computer, 1, |card| card.rating = Some(3.0));
        }
        let book = index::ids_by_uuid(&two.phone).unwrap()[&id(1)];
        // (a title changed while the taking reads the library: its folder is listed by the old name, no
        // card is found in it, and the book leaves the index)
        let report = take(&two.phone, &two.address, PASSWORD, None, 0, &AtomicBool::new(false), &|came| {
            if let Came::Library(_) = came {
                index::forget(&two.phone, book).unwrap();
            }
        })
        .unwrap();
        assert_eq!((counts(&report), report.failed.len()), ((0, usize::from(changed_there), 6, 0), 0), "{report:?}");
        let cards = cards_here(&two);
        assert!(cards.len() == 6 && cards[1] == (id(1), "My own title".into()), "{cards:?}");
        assert_eq!(Card::read(&two.here(1)).unwrap().rating, changed_there.then_some(3.0));
    }
}

#[test]
fn a_book_whose_folder_changes_name_once_the_library_is_read_is_followed() {
    let two = two("moved-meanwhile");
    two.take();
    two.change(&two.computer, 1, |card| card.rating = Some(3.0));
    let library = two.phone.join(LIBRARY_DIR);
    let report = take(&two.phone, &two.address, PASSWORD, None, 0, &AtomicBool::new(false), &|came| {
        if let Came::Library(_) = came {
            fs::rename(library.join("Author 1/Book 1"), library.join("Author 1/Another")).unwrap();
        }
    })
    .unwrap();
    assert_eq!((counts(&report), report.failed.len()), ((0, 1, 6, 0), 0), "{report:?}");
    assert_eq!((cards_here(&two).len(), two.here(1).ends_with("Another"), Card::read(&two.here(1)).unwrap().rating), (6, true, Some(3.0)));
}

#[test]
fn a_book_put_back_from_the_bin_while_it_comes_again_is_there_once() {
    let two = two("book-back");
    two.take();
    let library = two.phone.join(LIBRARY_DIR);
    two.change(&two.phone, 1, |card| card.rating = Some(5.0));
    let refused = |_: &Path| Err("no bin here".to_string());
    bin::away(&library, &two.here(1), bin::Kind::Book, "Book 1", &refused).unwrap();
    two.read_again(&two.phone);
    let entry = bin::list(&library).unwrap().remove(0).entry;
    let once = std::cell::Cell::new(true);
    let report = take(&two.phone, &two.address, PASSWORD, None, 0, &AtomicBool::new(false), &|came| {
        if let Came::Progress(progress) = came
            && progress.title == "Book 1"
            && once.take()
        {
            bin::put_back(&library, &two.phone, &entry).unwrap();
        }
    })
    .unwrap();
    assert!(!once.get() && report.failed.is_empty(), "{report:?}");
    assert_eq!((cards_here(&two).len(), Card::read(&two.here(1)).unwrap().rating), (6, Some(5.0)), "{:?}", cards_here(&two));
}

#[test]
fn a_book_that_came_again_is_not_joined_by_the_one_in_the_bin() {
    let refused = |_: &Path| Err("no bin here".to_string());
    for (n, undone) in [false, true].into_iter().enumerate() {
        // put back after the taking, then (`during`) while another book of the same taking is on its way
        for during in [false, true] {
            let two = two(&format!("came-again-{n}-{during}"));
            two.take();
            let library = two.phone.join(LIBRARY_DIR);
            two.change(&two.phone, 1, |card| card.rating = Some(5.0));
            let mut ways = Vec::new();
            let number = |n: usize| index::by_card_id(&two.phone, &id(n)).unwrap().unwrap().id;
            edit::remove_with(&library, &two.phone, number(2), &refused).unwrap();
            edit::remove_noted(&library, &two.phone, number(1), &refused, &mut ways).unwrap();
            let what = undo::What { kind: undo::Kind::Remove, count: 1, name: "Book 1".into() };
            undo::record(&two.phone, &library, what, ways, 1_795_000_000).unwrap();
            let entry = bin::list(&library).unwrap().into_iter().find(|binned| binned.name == "Book 1").unwrap().entry;
            let put_back = || {
                let code = if undone {
                    let bins = undo::Bins { take: &refused, restore: &|_: &Path| Err("no bin here".to_string()) };
                    undo::turn(&library, &two.phone, None, true, 1_795_000_100, &AtomicBool::new(false), &|_, _| {}, &bins).unwrap().left.first().map(|left| left.error.code)
                } else {
                    bin::put_back(&library, &two.phone, &entry).err().map(|error| error.code)
                };
                assert_eq!(code, Some("binPlaceTaken"), "undone: {undone}, during: {during}");
            };
            let once = std::cell::Cell::new(during);
            take(&two.phone, &two.address, PASSWORD, None, 0, &AtomicBool::new(false), &|came| {
                if let Came::Progress(progress) = came
                    && progress.title == "Book 2"
                    && once.take()
                {
                    put_back();
                }
            })
            .unwrap();
            if !during {
                put_back();
            }
            assert!(!once.get() && cards_here(&two).len() == 6, "{:?}", cards_here(&two));
            // the user's own is in the bin still, and takes the place of the other once that one is removed
            edit::remove_with(&library, &two.phone, number(1), &refused).unwrap();
            bin::put_back(&library, &two.phone, &entry).unwrap();
            assert_eq!((cards_here(&two).len(), Card::read(&two.here(1)).unwrap().rating), (6, Some(5.0)));
        }
    }
}

#[test]
fn a_folder_renamed_once_the_disk_was_read_is_looked_for_again() {
    let two = two("moved-since");
    two.take();
    let library = two.phone.join(LIBRARY_DIR);
    let numbers = index::ids_by_uuid(&two.phone).unwrap();
    let mut had = 0;
    let shown = std::cell::RefCell::new(&mut had);
    let report = take(&two.phone, &two.address, PASSWORD, None, 0, &AtomicBool::new(false), &|came| match came {
        Came::Library(_) => [1, 2, 3].iter().for_each(|n| index::forget(&two.phone, numbers[&id(*n)]).unwrap()),
        // (the first of the three is found: the two others change their names)
        Came::Books(changed) if !changed.books.is_empty() => {
            let mut had = shown.borrow_mut();
            **had += 1;
            if **had == 1 {
                for n in [1, 2, 3] {
                    let dir = library.join(format!("Author {n}/Book {n}"));
                    if index::by_card_id(&two.phone, &id(n)).unwrap().is_none() {
                        fs::rename(dir, library.join(format!("Author {n}/Another"))).unwrap();
                    }
                }
            }
        }
        _ => {}
    })
    .unwrap();
    assert_eq!((counts(&report), report.failed.len(), cards_here(&two).len(), had), ((0, 0, 6, 0), 0, 6, 3), "{report:?}");
}

#[test]
fn a_book_whose_new_name_the_index_does_not_know_yet_is_neither_brought_nor_put_back_beside_it() {
    let two = two("named-behind");
    two.take();
    let library = two.phone.join(LIBRARY_DIR);
    let refused = |_: &Path| Err("no bin here".to_string());
    let number = index::by_card_id(&two.phone, &id(1)).unwrap().unwrap().id;
    edit::remove_with(&library, &two.phone, number, &refused).unwrap();
    let entry = bin::list(&library).unwrap().remove(0).entry;
    two.take();
    // (all folders being renamed: the index is told once many are)
    let (was, now) = (library.join("Author 1/Book 1"), library.join("Author 1/Another"));
    fs::rename(&was, &now).unwrap();
    assert_eq!(bin::put_back(&library, &two.phone, &entry).unwrap_err().code, "binPlaceTaken");
    fs::rename(&now, &was).unwrap();
    // the same in a taking, the cards having been read for another book before
    edit::remove_with(&library, &two.phone, index::by_card_id(&two.phone, &id(0)).unwrap().unwrap().id, &refused).unwrap();
    edit::remove_with(&library, &two.phone, index::by_card_id(&two.phone, &id(1)).unwrap().unwrap().id, &refused).unwrap();
    let once = std::cell::Cell::new(true);
    let report = take(&two.phone, &two.address, PASSWORD, None, 0, &AtomicBool::new(false), &|came| {
        if let Came::Progress(progress) = came
            && progress.title == "Book 0"
            && once.take()
        {
            bin::put_back(&library, &two.phone, &entry).unwrap();
            fs::rename(&was, &now).unwrap();
        }
    })
    .unwrap();
    assert_eq!((once.get(), counts(&report), report.failed.len(), cards_here(&two).len()), (false, (1, 0, 6, 0), 0, 6), "{report:?} {:?}", cards_here(&two));
}
