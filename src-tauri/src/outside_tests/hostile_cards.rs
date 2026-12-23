//! Cards written to do harm (audit, session CR1): a library got from someone else, whose cards name
//! files that are not in their books' folders. A card's file is the book's own or it is not there:
//! nothing Armarius does reads, copies, renames or moves another. Each test does a gesture of the
//! window on such a card and takes it back, then looks at every file: those outside the library as
//! they were, and nothing of them inside.

use super::scratch;
use crate::folder::card::{BookFile, CARD_FORMAT, Card, Open, SeriesRef};
use crate::folder::edit::{self, Edit};
use crate::folder::merge::{self, Picks};
use crate::folder::undo::{self, Bins, Kind, What};
use crate::folder::{apply, bin, gather, index, overlap};
use crate::sorting::review::{self, BookChoice, ReviewBatch};
use crate::sorting::{Batch, Decision, Proposed};
use crate::{convert, reading};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const NOW: i64 = 1_795_429_800;
/// What the files outside say, and no file of the library may.
const SECRET: &str = "the lighthouse ledger nobody was to read";

struct Place {
    root: PathBuf,
    library: PathBuf,
    data: PathBuf,
    /// The files outside the library, as they were.
    outside: BTreeMap<PathBuf, Vec<u8>>,
}

impl Drop for Place {
    fn drop(&mut self) {
        index::close(&self.data);
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn files_under(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let (mut found, mut left) = (BTreeMap::new(), vec![dir.to_path_buf()]);
    while let Some(dir) = left.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                left.push(entry.path());
            } else if kind.is_file() {
                // (the index is held open by the test itself)
                found.insert(entry.path(), fs::read(entry.path()).unwrap_or_default());
            }
        }
    }
    found
}

/// The names of a file outside its book's folder: from the folder up (as each system writes it),
/// and the whole path.
fn outside_names(place: &Place) -> Vec<String> {
    let whole = place.root.join("outside").join("secret.txt");
    vec!["../../../outside/secret.txt".into(), r"..\..\..\outside\secret.txt".into(), whole.to_string_lossy().into_owned(), whole.to_string_lossy().replace('\\', "/"), "../Beta/Beta.txt".into()]
}

fn file(name: &str, format: &str) -> BookFile {
    BookFile { name: name.into(), format: format.into(), size: 40, sha256: None, converted: None }
}

/// "Alpha", whose card names `files`; "Beta", a book like any other; a secret beside the library.
fn place(name: &str) -> Place {
    let root = scratch(&format!("hostile-{name}"));
    let (library, data) = (root.join("library"), root.join("data"));
    crate::folder::ensure_marker(&library, 0).unwrap();
    fs::create_dir_all(root.join("outside")).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(root.join("outside/secret.txt"), format!("{SECRET}\n").repeat(30)).unwrap();
    let outside = files_under(&root.join("outside"));
    Place { root, library, data, outside }
}

impl Place {
    /// Writes a book's folder: its card, naming these files, and those really there.
    fn book(&self, title: &str, files: &[BookFile], there: &[(&str, &str)]) -> PathBuf {
        let dir = self.library.join("Ann Author").join(title);
        fs::create_dir_all(&dir).unwrap();
        for (name, text) in there {
            fs::write(dir.join(name), text).unwrap();
        }
        let card = Card { format: CARD_FORMAT, id: format!("card-{title}"), title: title.into(), authors: vec!["Ann Author".into()], files: files.to_vec(), ..Default::default() };
        card.write(&dir).unwrap();
        dir
    }

    fn read_again(&self) {
        index::scan(&self.library, &self.data, |_, _| {}).unwrap();
    }

    fn id(&self, title: &str) -> i64 {
        index::by_card_id(&self.data, &format!("card-{title}")).unwrap().unwrap().id
    }

    fn dir(&self, title: &str) -> PathBuf {
        self.library.join(index::by_card_id(&self.data, &format!("card-{title}")).unwrap().unwrap().folder)
    }

    /// Notes a gesture, takes it back, does it again, takes it back.
    fn there_and_back(&self, kind: Kind, ways: Vec<undo::Way>, after: &str) {
        undo::record(&self.data, &self.library, What { kind, count: 1, name: "Alpha".into() }, ways, NOW).unwrap();
        let refuses = |_: &Path| Err("no bin here".to_string());
        let bins = Bins { take: &refuses, restore: &refuses };
        for back in [true, false, true] {
            let turned = undo::turn(&self.library, &self.data, None, back, NOW + 60, &AtomicBool::new(false), &|_, _| {}, &bins).unwrap();
            assert!(turned.left.is_empty(), "{after}, back {back}: {:?}", turned.left.iter().map(|l| &l.error).collect::<Vec<_>>());
            self.untouched(&format!("{after}, back {back}"));
        }
    }

    /// The files outside are as they were, and their words are nowhere in the library, nor in the
    /// data folder.
    fn untouched(&self, after: &str) {
        assert_eq!(files_under(&self.root.join("outside")), self.outside, "{after}: a file outside the library was changed, moved or made");
        for dir in [&self.library, &self.data] {
            for (path, bytes) in files_under(dir) {
                assert!(!bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()), "{after}: {} holds a file from outside", path.display());
            }
        }
    }
}

fn no_bin(_: &Path) -> Result<(), String> {
    Err("no bin here".into())
}

fn hash(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// A link at `at` to the file `to`; false where this computer does not let one be made.
fn link(to: &Path, at: &Path) -> bool {
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(to, at);
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(to, at);
    if let Err(e) = &made {
        eprintln!("no link can be made here, this case is not looked at: {e}");
    }
    made.is_ok()
}

#[test]
fn a_link_to_a_file_elsewhere_is_not_the_book_s_file() {
    let place = place("link");
    let dir = place.book("Alpha", &[file("Alpha.txt", "TXT")], &[]);
    if !link(&place.root.join("outside/secret.txt"), &dir.join("Alpha.txt")) {
        return;
    }
    let card = Card::read(&dir).unwrap();
    let (_, read) = gather::describe(&place.library, 1, "Ann Author/Alpha", &card, None);
    assert_eq!(read, None, "\"To organize\" and the connector would read the file a link points to");
    assert!(reading::file(&dir, &card.files, "TXT").is_err());
    place.read_again();
    assert_eq!(convert::convert(&place.library, &place.data, place.id("Alpha"), None, "EPUB", NOW, &AtomicBool::new(false), &|_| {}).unwrap_err().code, "convertNoSource");
    place.untouched("a link");

    // a link that stays in the book's folder is a file of the book as any other
    fs::remove_file(dir.join("Alpha.txt")).unwrap();
    fs::write(dir.join("the text.txt"), "Alpha's own words").unwrap();
    assert!(link(Path::new("the text.txt"), &dir.join("Alpha.txt")));
    assert_eq!(gather::describe(&place.library, 1, "Ann Author/Alpha", &card, None).1, Some(dir.join("Alpha.txt")));
    assert_eq!(reading::file(&dir, &card.files, "TXT").unwrap(), b"Alpha's own words");
}

#[test]
fn to_organize_reads_no_file_outside_the_book_s_folder() {
    let place = place("describe");
    place.book("Beta", &[file("Beta.txt", "TXT")], &[("Beta.txt", "Beta's own words")]);
    for name in outside_names(&place) {
        place.book("Alpha", &[file(&name, "TXT")], &[]);
        let card = Card::read(&place.library.join("Ann Author/Alpha")).unwrap();
        assert_eq!(gather::describe(&place.library, 1, "Ann Author/Alpha", &card, None).1, None, "{name}");
        // the book's own file is read all the same
        place.book("Alpha", &[file(&name, "TXT"), file("Alpha.rtf", "RTF")], &[("Alpha.rtf", "{\\rtf1 Alpha}")]);
        let card = Card::read(&place.library.join("Ann Author/Alpha")).unwrap();
        assert_eq!(gather::describe(&place.library, 1, "Ann Author/Alpha", &card, None).1, Some(place.library.join("Ann Author/Alpha/Alpha.rtf")), "{name}");
    }
}

#[test]
fn two_books_made_one_bring_no_file_from_outside() {
    for n in 0..5 {
        // the book that goes names it: refused as for a file that is missing, and both books stay
        let place = place(&format!("merge-{n}"));
        let name = outside_names(&place)[n].clone();
        place.book("Beta", &[file("Beta.txt", "TXT")], &[("Beta.txt", "Beta's own words")]);
        place.book("Gamma", &[file("Gamma.epub", "EPUB")], &[("Gamma.epub", "Gamma's own words")]);
        place.book("Alpha", &[file(&name, "TXT")], &[]);
        place.read_again();
        let mut ways = Vec::new();
        let refused = merge::merge_noted(&place.library, &place.data, place.id("Gamma"), place.id("Alpha"), &Picks::default(), NOW, &no_bin, &mut ways).unwrap_err();
        assert_eq!((refused.code, ways.len()), ("duplicateCopyFailed", 0), "{name}");
        assert_eq!(Card::read(&place.dir("Gamma")).unwrap().files.len(), 1);
        assert!(place.dir("Alpha").is_dir());
        place.untouched(&name);

        // the book kept names it: it is left alone, and the other's format comes and goes
        let done = merge::merge_noted(&place.library, &place.data, place.id("Alpha"), place.id("Gamma"), &Picks::default(), NOW, &no_bin, &mut ways).unwrap();
        assert_eq!(done.formats, ["EPUB"]);
        place.untouched(&name);
        place.there_and_back(Kind::Merge, ways, &name);
        assert_eq!(fs::read(place.library.join("Ann Author/Beta/Beta.txt")).unwrap(), b"Beta's own words");
    }
}

#[test]
fn a_format_replaced_moves_no_file_from_outside() {
    for n in 0..5 {
        let place = place(&format!("attach-{n}"));
        let name = outside_names(&place)[n].clone();
        place.book("Beta", &[file("Beta.txt", "TXT")], &[("Beta.txt", "Beta's own words")]);
        place.book("Alpha", &[file(&name, "TXT")], &[]);
        place.read_again();
        let given = place.root.join("another.txt");
        fs::write(&given, "Alpha's own words").unwrap();
        let mut ways = Vec::new();
        let done = merge::attach_noted(&place.library, &place.data, place.id("Alpha"), &given, true, NOW, &mut ways).unwrap();
        assert!(done.replaced, "{name}");
        let card = Card::read(&place.dir("Alpha")).unwrap();
        assert_eq!(card.files.len(), 1, "{name}: {:?}", card.files);
        assert_eq!(fs::read(place.dir("Alpha").join(&card.files[0].name)).unwrap(), b"Alpha's own words", "{name}");
        assert!(bin::list(&place.library).unwrap().is_empty(), "{name}: a file from outside is in the library's bin");
        place.untouched(&name);
        place.there_and_back(Kind::Attach, ways, &name);
        // taken back, the card says what it said
        assert_eq!(Card::read(&place.dir("Alpha")).unwrap().files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), [name.as_str()]);
        assert_eq!(fs::read(place.library.join("Ann Author/Beta/Beta.txt")).unwrap(), b"Beta's own words");
    }
}

#[test]
fn a_batch_or_an_edit_written_renames_no_file_from_outside() {
    for n in 0..5 {
        let place = place(&format!("batch-{n}"));
        let name = outside_names(&place)[n].clone();
        place.book("Beta", &[file("Beta.txt", "TXT")], &[("Beta.txt", "Beta's own words")]);
        place.book("Alpha", &[file(&name, "TXT"), file("own.epub", "EPUB")], &[("own.epub", "Alpha's own words")]);
        place.read_again();

        let decision =
            Decision { id: 1, path: "Ann Author/Alpha".into(), proposed: Proposed { title: "Alpha the First".into(), authors: vec!["Ann Author".into()], ..Default::default() }, ..Default::default() };
        let batch =
            ReviewBatch { id: "one".into(), library_ids: true, batch: Batch { books: vec![decision], ..Default::default() }, cards: [(1, "card-Alpha".to_string())].into(), ..Default::default() };
        fs::create_dir_all(place.data.join("sorting/one")).unwrap();
        fs::write(place.data.join("sorting/one/batch.json"), serde_json::to_vec(&batch).unwrap()).unwrap();
        review::set_choice(&place.data, "one", 1, BookChoice { status: "validated".into(), ..Default::default() }).unwrap();
        let written = apply::apply_batch(&place.library, &place.data, "one", NOW, &apply::download_cover, |_, _| {}).unwrap();
        assert_eq!((written.applied.len(), written.failed.len()), (1, 0), "{name}");
        // its own file takes the name the title calls for; the other name is left as it is
        let named = |place: &Place| Card::read(&place.dir("Alpha")).unwrap().files.into_iter().map(|f| f.name).collect::<Vec<_>>();
        assert_eq!(named(&place), [name.as_str(), "Alpha the First - Ann Author.epub"]);
        place.untouched(&name);
        apply::revert_in_batch(&place.library, &place.data, "one", 1).unwrap();
        assert_eq!(named(&place)[0], name);
        place.untouched(&name);

        let mut ways = Vec::new();
        let change = Edit { title: "Alpha the Second".into(), authors: vec!["Ann Author".into()], series: Some(SeriesRef { name: "Greek".into(), index: Some(1.0) }), ..Default::default() };
        edit::update_noted(&place.library, &place.data, place.id("Alpha"), &change, NOW, &mut ways).unwrap();
        place.untouched(&name);
        place.there_and_back(Kind::Edit, ways, &name);
        assert_eq!(fs::read(place.library.join("Ann Author/Beta/Beta.txt")).unwrap(), b"Beta's own words");
    }
}

#[test]
fn nothing_is_converted_opened_or_compared_from_outside() {
    let place = place("convert");
    let tale: String =
        (0..500).map(|n| format!("In the harbour tale, traveller number {n} crossed the old stone bridge and counted {} lanterns along the river before midnight.\n", n * 7 + 3)).collect();
    place.book("Beta", &[file("Beta.txt", "TXT")], &[("Beta.txt", &tale)]);
    for name in outside_names(&place) {
        let dir = place.book("Alpha", &[file(&name, "TXT")], &[]);
        place.read_again();
        let id = place.id("Alpha");
        for from in [None, Some("TXT")] {
            let refused = convert::convert(&place.library, &place.data, id, from, "EPUB", NOW, &AtomicBool::new(false), &|_| {}).unwrap_err();
            assert_eq!(refused.code, "convertNoSource", "{name}");
        }
        assert!(reading::file(&dir, &Card::read(&dir).unwrap().files, "TXT").is_err(), "{name}");
        // (the last of the names is Beta's text: read, the two books would be the same)
        let found = overlap::find(&place.library, &place.data, &AtomicBool::new(false), &|_, _| {}).unwrap();
        assert_eq!((found.compared, found.wholes.len()), (1, 0), "{name}");
        place.untouched(&name);
    }
}

/// The end of a move a cut interrupted (`Card::renaming`) is the only place where a card may name a
/// file of the library outside its book's folder: a file of no other book, whose bytes are those
/// the card says.
#[test]
fn a_move_to_be_finished_takes_only_the_file_the_card_knows() {
    let place = place("renaming");
    let beta = "Beta's own words";
    place.book("Beta", &[file("Beta.txt", "TXT")], &[("Beta.txt", beta)]);
    let secret = String::from_utf8(place.outside.values().next().unwrap().clone()).unwrap();
    let whole = place.root.join("outside/secret.txt").to_string_lossy().into_owned();
    let try_one = |new: &str, old: &str, sha256: Option<String>| -> PathBuf {
        let dir = place.library.join("Ann Author/Alpha");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let card = Card {
            format: CARD_FORMAT,
            id: "card-Alpha".into(),
            title: "Alpha".into(),
            files: vec![BookFile { sha256, ..file(new, "TXT") }],
            renaming: [(new.to_string(), old.to_string())].into(),
            ..Default::default()
        };
        card.write(&dir).unwrap();
        // (whatever becomes of the move, the card can be written, and forgets it)
        let mut open = Open::at(&dir).unwrap();
        open.write(|card| card.publisher = Some("Corgi".into())).unwrap();
        drop(open);
        let written: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("book.json")).unwrap()).unwrap();
        assert!(written["renaming"].as_object().is_none_or(|r| r.is_empty()), "{old}: {written}");
        dir
    };
    // whatever the card says it knows of it
    for old in ["../../../outside/secret.txt", r"..\..\..\outside\secret.txt", "../../Ann Author/../../outside/secret.txt", whole.as_str()] {
        for sha256 in [None, Some(hash(&secret))] {
            let dir = try_one("Alpha.txt", old, sha256);
            assert!(!dir.join("Alpha.txt").exists(), "{old}");
            place.untouched(old);
        }
    }
    // another book's file stays that book's
    for sha256 in [None, Some(hash(beta))] {
        try_one("Alpha.txt", "../../Ann Author/Beta/Beta.txt", sha256.clone());
        try_one("Alpha.txt", "../Beta/Beta.txt", sha256);
        assert_eq!(fs::read(place.library.join("Ann Author/Beta/Beta.txt")).unwrap(), beta.as_bytes());
    }
    // a file that is no book's, and is not the one the card knows
    fs::create_dir_all(place.library.join("Inbox")).unwrap();
    let loose = place.library.join("Inbox/loose.txt");
    fs::write(&loose, "loose words").unwrap();
    for sha256 in [None, Some(hash("other words"))] {
        assert!(!try_one("Alpha.txt", "../../Inbox/loose.txt", sha256).join("Alpha.txt").exists());
        assert!(loose.is_file());
    }
    // nor is it moved out of the library
    for new in ["../../../outside/taken.txt", r"..\..\..\outside\taken.txt"] {
        try_one(new, "../../Inbox/loose.txt", Some(hash("loose words")));
        if new.contains('/') || cfg!(windows) {
            assert!(loose.is_file(), "{new}");
        }
        fs::write(&loose, "loose words").unwrap();
        place.untouched(new);
    }
    // the one it knows is, as after a cut
    let dir = try_one("Alpha.txt", "../../Inbox/loose.txt", Some(hash("loose words")));
    assert_eq!(fs::read(dir.join("Alpha.txt")).unwrap(), b"loose words");
    assert!(!loose.exists());
}

/// The format a card gives a file whose name has no extension becomes the extension of its copy.
#[test]
fn a_format_written_as_a_path_makes_no_file_outside() {
    let place = place("format");
    let format = "/../../../../outside/made";
    place.book("Alpha", &[file("words", format)], &[("words", "Alpha's own words")]);
    place.book("Gamma", &[file("Gamma.epub", "EPUB")], &[("Gamma.epub", "Gamma's own words")]);
    place.read_again();
    let mut ways = Vec::new();
    merge::merge_noted(&place.library, &place.data, place.id("Gamma"), place.id("Alpha"), &Picks::default(), NOW, &no_bin, &mut ways).unwrap();
    let dir = place.dir("Gamma");
    let card = Card::read(&dir).unwrap();
    assert!(card.files.iter().all(|f| dir.join(&f.name).parent() == Some(dir.as_path()) && dir.join(&f.name).is_file()), "{:?}", card.files);
    place.untouched("a merge");
    place.there_and_back(Kind::Merge, ways, "a merge");

    // the file of such a card changes name with its title
    let change = Edit { title: "Alpha the Second".into(), authors: vec!["Ann Author".into()], ..Default::default() };
    edit::update(&place.library, &place.data, place.id("Alpha"), &change, NOW).unwrap();
    let dir = place.dir("Alpha");
    assert!(dir.join(&Card::read(&dir).unwrap().files[0].name).is_file());
    place.untouched("an edit");
}
