//! What a card says of its reader: being read, read (and on which days), set aside, and the stars
//! (READING-LIFE.md, decisions 1 to 3). `edit.rs` marks a book read; this is the rest.
//!
//! On the card: `reading` (being read or read, how far, who said so), `aside` (when the book was set
//! aside) and `finished` (a day for each time it was read to its end). A book read is never "set
//! aside": becoming read takes the word away; and one set aside keeps how far it was read, so that
//! taking the word away gives it back as it was.
//!
//! A card says this of the library's first person. What another says is in a file of theirs
//! (`people.rs`), and changes by the same rules: [`Holds`] is either, held for writing.
//!
//! Each mark set by the user is one gesture Ctrl+Z takes back (`undo::Way::Reading`), and renames
//! neither the folder nor the files.

use super::card::{self, Card, Open, Reading};
use super::people::{self, OpenMark};
use super::undo::Way;
use super::{days, index, shelves};
use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use crate::sorting::Message;
use std::cell::RefCell;
use std::path::Path;

/// "read", "aside" or "reading"; None for a book not begun, or a status not known here.
pub fn state(card: &Card) -> Option<&'static str> {
    match card.reading.as_ref().map(|r| r.status.as_str()) {
        Some("read") => Some("read"),
        _ if card.aside.is_some() => Some("aside"),
        Some("reading") => Some("reading"),
        _ => None,
    }
}

pub fn is_read(card: &Card) -> bool {
    state(card) == Some("read")
}

/// These days as a card keeps them: each once, the oldest first.
pub fn days_of(days: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut days: Vec<String> = days.into_iter().collect();
    days.sort();
    days.dedup();
    days
}

/// The days the book was finished, those that are days: another program may have written there.
pub fn days(card: &Card) -> Vec<String> {
    days_of(card.finished.iter().filter(|day| days::is_day(day)).cloned())
}

/// A day another service gives this near to one the card has is of the same reading: a book finished
/// here in the evening is often noted there on the days after.
const SAME_READING: i64 = 7;

/// The days of `said` that a book finished on the days of `have` does not have: real ones, today at
/// the latest, and not of a reading it has already.
pub(crate) fn more_days(have: &[String], said: &[String], now: i64) -> Vec<String> {
    let today = days::day_of(now);
    let new = |day: &&String| days::is_day(day) && **day <= today && !have.iter().any(|known| days::apart(known, day).is_some_and(|days| days <= SAME_READING));
    days_of(said.iter().filter(new).cloned())
}

/// Whether a book finished on `said`, elsewhere, was so well before `last`, a day it was being read
/// here: this is another reading of it.
pub(crate) fn before(said: &[String], last: &str) -> bool {
    said.iter().max().is_some_and(|day| day.as_str() < last && days::apart(day, last).is_some_and(|days| days > SAME_READING))
}

fn stamp(card: &mut Card, field: &str, now: i64) {
    card.changed.insert(field.into(), card::iso(now));
}

/// The book is read: on this day, when it is known.
pub(crate) fn finish(card: &mut Card, reading: Reading, day: Option<String>, now: i64) {
    card.reading = Some(reading);
    stamp(card, "reading", now);
    no_longer_aside(card, now);
    add_days(card, day, now);
}

/// Adds these days to those the book was finished. Whether that changed the card.
pub(crate) fn add_days(card: &mut Card, days: impl IntoIterator<Item = String>, now: i64) -> bool {
    let new: Vec<String> = days.into_iter().filter(|day| !card.finished.contains(day)).collect();
    if new.is_empty() {
        return false;
    }
    card.finished = days_of(card.finished.iter().cloned().chain(new));
    stamp(card, "finished", now);
    true
}

/// Sets aside a book that is not read, nor set aside already. Whether that changed the card.
pub(crate) fn put_aside(card: &mut Card, now: i64) -> bool {
    let new = !matches!(state(card), Some("read" | "aside"));
    if new {
        card.aside = Some(card::iso(now));
        stamp(card, "aside", now);
    }
    new
}

pub(crate) fn no_longer_aside(card: &mut Card, now: i64) {
    if card.aside.take().is_some() {
        stamp(card, "aside", now);
    }
}

/// The book was read to its end between these two: it became read, or was read once more.
pub(crate) fn was_finished(before: &Card, after: &Card) -> bool {
    is_read(after) && (!is_read(before) || after.finished.len() > before.finished.len())
}

/// A day the user gives: one of the calendar, today at the latest.
fn given(day: &str, now: i64) -> AppResult<String> {
    let day = day.trim();
    if days::is_day(day) && *day <= *days::day_of(now) { Ok(day.to_string()) } else { Err(AppError::new("badDate", day)) }
}

/// What is said of a book, held for writing: its card, or another person's mark, shown as a card
/// with nothing else on it.
pub(crate) trait Holds {
    /// What is on the disk: as read, or as last written.
    fn card(&self) -> &Card;
    /// Keeps the card in `history/`; the entry's name. A person's mark has no such entries, and the
    /// name is empty: what it was is in the journal of gestures alone.
    fn keep(&mut self, now: i64) -> AppResult<String>;
    /// Lets go of such an entry.
    fn forget(&self, kept: &str);
    /// Writes what `change` makes of what is on the disk (it may be asked more than once, see
    /// `card::Open::write`); nothing when it changes nothing. Whether it wrote.
    fn write(&mut self, now: i64, change: &dyn Fn(&mut Card)) -> AppResult<bool>;
    /// Whose mark it is when it is not the library's first person's, and the title of the book.
    fn whose(&self) -> Option<(String, String)> {
        None
    }
    /// The way back, saying whose mark it is of.
    fn sign(&self, way: Way) -> Way {
        match self.whose() {
            Some((person, title)) => way.said_by(&person, &title),
            None => way,
        }
    }
}

impl Holds for Open {
    fn card(&self) -> &Card {
        &self.card
    }

    fn keep(&mut self, now: i64) -> AppResult<String> {
        Open::keep(self, now, false)
    }

    fn forget(&self, kept: &str) {
        card::forget_entry(&self.dir, kept);
    }

    fn write(&mut self, _now: i64, change: &dyn Fn(&mut Card)) -> AppResult<bool> {
        Open::write(self, |card| change(card))
    }
}

/// A book held for its marks: this person's, or its card's for the library's first (None).
pub(crate) struct Held {
    book: Open,
    theirs: Option<(String, OpenMark)>,
}

impl Held {
    pub(crate) fn of(book: Open, library: &Path, person: Option<&str>) -> AppResult<Held> {
        let theirs = person.map(|person| OpenMark::open(library, person, &book.card.id).map(|mark| (person.to_string(), mark))).transpose()?;
        Ok(Held { book, theirs })
    }

    /// The book's own card.
    pub(crate) fn book(&self) -> &Card {
        &self.book.card
    }
}

impl Holds for Held {
    fn card(&self) -> &Card {
        self.theirs.as_ref().map_or(&self.book.card, |(_, mark)| &mark.card)
    }

    fn keep(&mut self, now: i64) -> AppResult<String> {
        if self.theirs.is_some() { Ok(String::new()) } else { Holds::keep(&mut self.book, now) }
    }

    fn forget(&self, kept: &str) {
        if self.theirs.is_none() {
            Holds::forget(&self.book, kept);
        }
    }

    fn write(&mut self, now: i64, change: &dyn Fn(&mut Card)) -> AppResult<bool> {
        match &mut self.theirs {
            Some((_, mark)) => mark.write(now, change),
            None => Holds::write(&mut self.book, now, change),
        }
    }

    fn whose(&self) -> Option<(String, String)> {
        self.theirs.as_ref().map(|(person, _)| (person.clone(), self.book.card.title.clone()))
    }
}

/// Writes a mark of the person at the window into the book's card (into their own file, when they
/// are not the library's first), and notes how it is taken back. A card `change` leaves as it
/// is is not written, and gives no way. A change that takes days off the card keeps it in `history/`
/// first: typed by the user, they are nowhere else. A book finished leaves the shelf "To read".
pub(super) fn marked(library: &Path, data: &Path, id: i64, now: i64, noted: &mut Vec<Way>, change: impl Fn(&mut Card)) -> AppResult<Book> {
    let person = people::at_window(library, data)?;
    let (location, open) = Open::book(library, data, id)?;
    let mut open = Held::of(open, library, person.as_deref())?;
    // (`write` makes the change again on the card another program left: the last is the one written over)
    let earlier = RefCell::new(open.card().clone());
    let mut wanted = open.card().clone();
    change(&mut wanted);
    let days_off = open.card().finished.iter().any(|day| !wanted.finished.contains(day));
    let kept = days_off.then(|| open.keep(now)).transpose()?;
    let wrote = open.write(now, &|card| {
        earlier.replace(card.clone());
        change(card);
    })?;
    if let Some(kept) = kept.as_ref().filter(|_| !wrote) {
        open.forget(kept);
    }
    let (before, after) = (earlier.into_inner(), open.card().clone());
    let mut way = open.sign(Way::reading(id, &before, &after));
    drop(open);
    if wrote {
        way.kept_days(kept);
        if was_finished(&before, &after) {
            way.left_to_read(shelves::leave_to_read(library, person.as_deref(), &after.id, now));
        }
        noted.push(way);
    }
    index::refresh(library, data, id, &location.folder)
}

/// Marks the book as read, on this day when one is given, or as not read: nothing is then said of
/// its reading, the days it was finished included. A book read already gains the day: it was read
/// once more.
pub fn set_read(library: &Path, data: &Path, id: i64, read: bool, on: Option<&str>, now: i64, noted: &mut Vec<Way>) -> AppResult<Book> {
    let day = on.filter(|_| read).map(|on| given(on, now)).transpose()?;
    // when it was last read: then, when that is not today
    let date = day.as_ref().filter(|day| **day != days::day_of(now)).map_or_else(|| card::iso(now), |day| format!("{day}T12:00:00Z"));
    marked(library, data, id, now, noted, |card| {
        if read {
            let last = days(card).last().cloned();
            // (a day before the last one it was read does not make it last read then)
            let date = if day.is_some() && last > day { card.reading.as_ref().and_then(|r| r.date.clone()).unwrap_or_else(|| date.clone()) } else { date.clone() };
            finish(card, Reading { status: "read".into(), percent: None, date: Some(date), source: None }, day.clone(), now);
            return;
        }
        card.reading = None;
        stamp(card, "reading", now);
        no_longer_aside(card, now);
        if !card.finished.is_empty() {
            card.finished.clear();
            stamp(card, "finished", now);
        }
    })
}

/// Sets the book aside, or takes it up again: how far it was read stays. A book read to its end is
/// not set aside: nothing is written.
pub fn set_aside(library: &Path, data: &Path, id: i64, aside: bool, now: i64, noted: &mut Vec<Way>) -> AppResult<Book> {
    marked(library, data, id, now, noted, |card| {
        if !aside {
            no_longer_aside(card, now);
        } else {
            put_aside(card, now);
        }
    })
}

/// Writes the days the book was finished, in place of those it had. Whether it is read is another
/// thing, left as it is.
pub fn set_finished(library: &Path, data: &Path, id: i64, given_days: &[String], now: i64, noted: &mut Vec<Way>) -> AppResult<Book> {
    let wanted = days_of(given_days.iter().map(|day| given(day, now)).collect::<AppResult<Vec<_>>>()?);
    marked(library, data, id, now, noted, |card| {
        if card.finished != wanted {
            card.finished = wanted.clone();
            stamp(card, "finished", now);
        }
    })
}

/// Gives the book its stars, from 0.5 to 5 by halves, or takes them away (None, or 0). The card is
/// kept in `history/` first, as by any edit of the stars; its folder is not renamed.
pub fn rate(library: &Path, data: &Path, id: i64, rating: Option<f64>, now: i64, noted: &mut Vec<Way>) -> AppResult<Book> {
    let rating = super::edit::stars(rating);
    let person = people::at_window(library, data)?;
    let (location, open) = Open::book(library, data, id)?;
    let mut open = Held::of(open, library, person.as_deref())?;
    if open.card().rating != rating {
        let kept = open.keep(now)?;
        let earlier = RefCell::new(open.card().clone());
        let wrote = open.write(now, &|card| {
            earlier.replace(card.clone());
            if card.rating != rating {
                card.rating = rating;
                stamp(card, "rating", now);
                card.sources.insert("rating".into(), vec![Message::new("manual")]);
            }
        })?;
        if wrote {
            noted.push(open.sign(Way::rated(id, &earlier.into_inner(), open.card(), kept)));
        } else {
            open.forget(&kept);
        }
    }
    drop(open);
    index::refresh(library, data, id, &location.folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::undo::{self, Bins, Kind, Turned, What};
    use crate::folder::{edit, ensure_marker};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

    /// 2026-11-23, at 10:30.
    const NOW: i64 = 1_795_429_800;

    struct Place {
        tmp: PathBuf,
        library: PathBuf,
        data: PathBuf,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            index::close(&self.data);
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }

    /// A library of these books, by one author, and their numbers.
    fn place(name: &str, titles: &[&str]) -> (Place, Vec<i64>) {
        let tmp = std::env::temp_dir().join(format!("armarius-marks-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let place = Place { library: tmp.join("library"), data: tmp.join("data"), tmp };
        ensure_marker(&place.library, 0).unwrap();
        for title in titles {
            let dir = place.library.join("Author").join(title);
            fs::create_dir_all(&dir).unwrap();
            Card { format: card::CARD_FORMAT, id: title.to_lowercase(), title: (*title).into(), authors: vec!["Author".into()], ..Default::default() }.write(&dir).unwrap();
        }
        index::scan(&place.library, &place.data, |_, _| {}).unwrap();
        let books = index::load(&place.data).unwrap();
        let ids = titles.iter().map(|title| books.iter().find(|b| b.title == *title).unwrap().id).collect();
        (place, ids)
    }

    impl Place {
        fn card(&self, title: &str) -> Card {
            Card::read(&self.library.join("Author").join(title)).unwrap()
        }

        /// One gesture, noted as the window's are.
        fn does(&self, kind: Kind, gesture: impl FnOnce(&mut Vec<Way>) -> AppResult<Book>) -> Book {
            let mut ways = Vec::new();
            let book = gesture(&mut ways).unwrap();
            assert_eq!(ways.len(), 1, "one gesture");
            undo::record(&self.data, &self.library, What { kind, count: 1, name: String::new() }, ways, NOW).unwrap();
            book
        }

        fn turn(&self, back: bool) -> Turned {
            let bins = Bins { take: &|_| Err("no bin here".into()), restore: &|_| Err("no bin here".into()) };
            let turned = undo::turn(&self.library, &self.data, None, back, NOW + 60, &AtomicBool::new(false), &|_, _| {}, &bins).unwrap();
            assert_eq!(turned.count, 1);
            turned
        }

        fn to_read(&self) -> Vec<i64> {
            shelves::list(&self.library, &self.data, 0).unwrap().into_iter().find(|s| s.id == shelves::TO_READ).map(|s| s.books).unwrap_or_default()
        }
    }

    /// The card without the moments its fields changed at.
    fn said(card: &Card) -> Card {
        Card { changed: Default::default(), ..card.clone() }
    }

    #[test]
    fn each_mark_is_written_and_taken_back() {
        let (place, ids) = place("each", &["Mort"]);
        let id = ids[0];
        let (library, data) = (&place.library, &place.data);
        let on = |day: &str| Some(day.to_string());
        type Gesture<'a> = (Kind, Box<dyn Fn(&mut Vec<Way>) -> AppResult<Book> + 'a>, (Option<&'a str>, Option<String>, Option<f64>));
        let gestures: Vec<Gesture> = vec![
            (Kind::Aside, Box::new(|w| set_aside(library, data, id, true, NOW, w)), (Some("aside"), None, None)),
            (Kind::NotAside, Box::new(|w| set_aside(library, data, id, false, NOW, w)), (None, None, None)),
            (Kind::Aside, Box::new(|w| set_aside(library, data, id, true, NOW, w)), (Some("aside"), None, None)),
            (Kind::Rated, Box::new(|w| rate(library, data, id, Some(4.5), NOW, w)), (Some("aside"), None, Some(4.5))),
            // (marked by hand: no day is made up, and the book is no longer set aside)
            (Kind::Read, Box::new(|w| set_read(library, data, id, true, None, NOW, w)), (Some("read"), None, Some(4.5))),
            // read twice, on two days
            (Kind::Read, Box::new(|w| set_read(library, data, id, true, Some("2026-03-14"), NOW, w)), (Some("read"), on("2026-03-14"), Some(4.5))),
            (Kind::Read, Box::new(|w| set_read(library, data, id, true, Some("2024-08-02"), NOW, w)), (Some("read"), on("2026-03-14"), Some(4.5))),
            (Kind::Finished, Box::new(|w| set_finished(library, data, id, &["2025-01-02".into(), "2024-08-02".into(), "2025-01-02".into()], NOW, w)), (Some("read"), on("2025-01-02"), Some(4.5))),
            (Kind::Unread, Box::new(|w| set_read(library, data, id, false, None, NOW, w)), (None, None, Some(4.5))),
            (Kind::Rated, Box::new(|w| rate(library, data, id, None, NOW, w)), (None, None, None)),
        ];
        let folder = index::load(data).unwrap()[0].path.clone();
        for (at, (kind, gesture, expected)) in gestures.into_iter().enumerate() {
            let before = place.card("Mort");
            let book = place.does(kind, |ways| gesture(ways));
            // (the index counts half stars)
            #[allow(clippy::cast_precision_loss)]
            let shown = |book: &Book| (book.read.clone(), book.finished.clone(), book.rating.map(|halves| halves as f64 / 2.0));
            assert_eq!(shown(&book), (expected.0.map(str::to_string), expected.1, expected.2), "{at}");
            let after = place.card("Mort");
            place.turn(true);
            assert_eq!(place.card("Mort"), before, "{at}: taken back, whole");
            place.turn(false);
            assert_eq!(said(&place.card("Mort")), said(&after), "{at}: done again");
            assert_eq!(shown(&index::load(data).unwrap()[0]), shown(&book), "{at}");
        }
        assert_eq!(index::load(data).unwrap()[0].path, folder, "a mark renames nothing");
    }

    #[test]
    fn the_days_a_book_was_read_twice_are_both_kept() {
        let (place, ids) = place("twice", &["Mort"]);
        for day in ["2026-03-14", "2024-08-02", "2026-03-14"] {
            set_read(&place.library, &place.data, ids[0], true, Some(day), NOW, &mut Vec::new()).unwrap();
        }
        assert_eq!(edit::details(&place.library, &place.data, ids[0]).unwrap().finished, ["2024-08-02", "2026-03-14"]);
        // when it was last read stays the latest of them
        assert_eq!(place.card("Mort").reading.unwrap().date.as_deref(), Some("2026-03-14T12:00:00Z"));
        // read again to its end in Armarius: still read, and the window adds the day itself
        assert_eq!(edit::mark_reading(&place.library, &place.data, ids[0], 100, NOW).unwrap().finished.as_deref(), Some("2026-03-14"));
    }

    #[test]
    fn a_book_read_to_its_end_here_gets_its_day() {
        let (place, ids) = place("end", &["Mort"]);
        let (library, data, id) = (&place.library, &place.data, ids[0]);
        edit::mark_reading(library, data, id, 40, NOW).unwrap();
        set_aside(library, data, id, true, NOW, &mut Vec::new()).unwrap();
        // set aside, how far it was read stays, and taking it up again gives it back
        assert_eq!(set_aside(library, data, id, false, NOW, &mut Vec::new()).unwrap().read.as_deref(), Some("reading"));
        assert_eq!(place.card("Mort").reading.unwrap().percent, Some(40));
        set_aside(library, data, id, true, NOW, &mut Vec::new()).unwrap();
        // opened again at the same place: it is being read
        assert_eq!(edit::mark_reading(library, data, id, 40, NOW).unwrap().read.as_deref(), Some("reading"));
        let book = edit::mark_reading(library, data, id, 100, NOW).unwrap();
        assert_eq!((book.read.as_deref(), book.finished), (Some("read"), Some(days::day_of(NOW))));
        // a book read is not set aside: nothing is written, there is nothing to take back
        let (before, mut ways) = (place.card("Mort"), Vec::new());
        assert_eq!(set_aside(library, data, id, true, NOW, &mut ways).unwrap().read.as_deref(), Some("read"));
        assert_eq!((place.card("Mort"), ways.len()), (before, 0));
    }

    #[test]
    fn what_is_no_day_is_refused() {
        let (place, ids) = place("refused", &["Mort"]);
        let (library, data, id) = (&place.library, &place.data, ids[0]);
        let before = place.card("Mort");
        // (the 25th is after today)
        for day in ["2026-02-30", "yesterday", "", "2026-11-25", "2026-3-1"] {
            assert_eq!(set_read(library, data, id, true, Some(day), NOW, &mut Vec::new()).unwrap_err().code, "badDate", "{day}");
            assert_eq!(set_finished(library, data, id, &["2026-01-01".into(), day.into()], NOW, &mut Vec::new()).unwrap_err().code, "badDate", "{day}");
        }
        for write in [set_read(library, data, 999, true, None, NOW, &mut Vec::new()), rate(library, data, 999, Some(3.0), NOW, &mut Vec::new())] {
            assert!(write.is_err(), "a book that is not there");
        }
        assert_eq!(place.card("Mort"), before);
        // stars that are none: nothing changes, and no version is kept for nothing
        rate(library, data, id, Some(0.0), NOW, &mut Vec::new()).unwrap();
        assert_eq!(edit::details(library, data, id).unwrap().history, 0);
        assert_eq!(rate(library, data, id, Some(9.0), NOW, &mut Vec::new()).unwrap().rating, Some(10));
    }

    #[test]
    fn a_book_read_leaves_the_books_to_read() {
        let (place, ids) = place("to-read", &["Dune", "Mort", "Eric"]);
        let (library, data) = (&place.library, &place.data);
        // the shelf is made by its first book
        assert!(shelves::hand_books(library, shelves::TO_READ).unwrap().is_empty());
        assert_eq!(shelves::put(library, data, shelves::TO_READ, &[ids[0]], false, NOW).unwrap_err().code, "shelfMissing");
        let shelf = shelves::put(library, data, shelves::TO_READ, &ids, true, NOW).unwrap();
        assert_eq!((shelf.kind.as_deref(), shelf.pinned, shelf.books), (Some("toRead"), true, ids.clone()));

        place.does(Kind::Read, |ways| set_read(library, data, ids[1], true, None, NOW, ways));
        assert_eq!(place.to_read(), [ids[0], ids[2]]);
        // Ctrl+Z puts it back where it was, and doing it again takes it off
        assert!(place.turn(true).shelves);
        assert_eq!(place.to_read(), ids);
        assert!(place.turn(false).shelves);
        assert_eq!(place.to_read(), [ids[0], ids[2]]);
        assert!(place.turn(true).shelves);
        // off the shelf by hand since: taking the mark back a second time puts it back once only
        assert_eq!(place.to_read(), ids);

        // set aside, a book stays there; read to its end here, it leaves
        set_aside(library, data, ids[2], true, NOW, &mut Vec::new()).unwrap();
        assert_eq!(place.to_read().len(), 3);
        edit::mark_reading(library, data, ids[2], 100, NOW).unwrap();
        assert_eq!(place.to_read(), [ids[0], ids[1]]);
        // put there again to be read again, it leaves once it is
        shelves::put(library, data, shelves::TO_READ, &[ids[2]], true, NOW).unwrap();
        set_read(library, data, ids[2], true, Some("2026-01-05"), NOW, &mut Vec::new()).unwrap();
        assert_eq!(place.to_read(), [ids[0], ids[1]]);
    }

    #[test]
    fn a_shelf_is_put_in_the_order_given() {
        let (place, ids) = place("order", &["Dune", "Mort", "Eric", "Emma"]);
        let (library, data) = (&place.library, &place.data);
        let [dune, mort, eric, emma] = ids[..] else { panic!("four books") };
        shelves::put(library, data, shelves::TO_READ, &[dune, mort, eric], true, NOW).unwrap();
        // one not on the shelf is not put on it, one named twice counts once
        assert_eq!(shelves::order(library, data, shelves::TO_READ, &[eric, emma, eric, 999, dune, mort], NOW).unwrap().books, [eric, dune, mort]);
        // one the window did not know of keeps its place
        assert_eq!(shelves::order(library, data, shelves::TO_READ, &[mort, eric], NOW).unwrap().books, [mort, dune, eric]);
        assert_eq!(shelves::order(library, data, "nothing-here", &[mort], NOW).unwrap_err().code, "shelfMissing");
        let smart = shelves::create(library, data, "All", Some(Default::default()), &[], NOW).unwrap();
        assert_eq!(shelves::order(library, data, &smart.id, &[mort], NOW).unwrap_err().code, "shelfSmart");
        // (a shelf of the user's own has no kind)
        assert_eq!(smart.kind, None);
    }

    /// Days typed by hand, then taken off with "not read": kept in `history/`, for when the card
    /// changed again and Ctrl+Z is refused.
    #[test]
    fn days_taken_off_are_kept_in_the_history() {
        let (place, ids) = place("kept", &["Mort"]);
        let (library, data, id) = (&place.library, &place.data, ids[0]);
        let history = || edit::details(library, data, id).unwrap().history;
        let typed = vec!["2019-05-02".to_string(), "2024-08-02".to_string()];
        place.does(Kind::Finished, |ways| set_finished(library, data, id, &typed, NOW, ways));
        assert_eq!(history(), 0, "days added take nothing off");
        place.does(Kind::Unread, |ways| set_read(library, data, id, false, None, NOW, ways));
        assert_eq!(history(), 1);
        // taken back and done again: one entry while they are off, none while they are there
        for _ in 0..2 {
            place.turn(true);
            assert_eq!((days(&place.card("Mort")), history()), (typed.clone(), 0));
            place.turn(false);
            assert_eq!((days(&place.card("Mort")).len(), history()), (0, 1));
        }
        // on the book's page, the same step gives them back
        edit::undo(library, data, id).unwrap();
        assert_eq!(days(&place.card("Mort")), typed);
        set_finished(library, data, id, &typed[1..], NOW + 5, &mut Vec::new()).unwrap();
        // the card written since by something else: the days are still in the folder
        edit::mark_reading(library, data, id, 100, NOW + 10).unwrap();
        let entry = card::history(&library.join("Author/Mort")).pop().unwrap();
        assert!(fs::read_to_string(entry.card).unwrap().contains("2019-05-02"));
        // and the page's "Undo" puts them beside the day written since
        set_read(library, data, id, true, Some("2026-03-14"), NOW + 20, &mut Vec::new()).unwrap();
        edit::undo(library, data, id).unwrap();
        assert_eq!((days(&place.card("Mort")), history()), (vec!["2019-05-02".into(), "2024-08-02".into(), "2026-03-14".into(), days::day_of(NOW + 10)], 0));
    }

    /// A gesture an earlier version noted says nothing of `aside` nor of the days: taking it back
    /// leaves them as they are.
    #[test]
    fn a_gesture_of_an_earlier_version_is_taken_back() {
        let (place, ids) = place("gesture", &["Mort"]);
        let (library, data, id) = (&place.library, &place.data, ids[0]);
        let mut ways = Vec::new();
        set_read(library, data, id, true, Some("2026-01-05"), NOW, &mut ways).unwrap();
        let mut old = serde_json::to_value(&ways).unwrap();
        assert!(old[0].as_object_mut().unwrap().remove("marks").is_some(), "{old}");
        let ways: Vec<Way> = serde_json::from_value(old).unwrap();
        undo::record(data, library, What { kind: Kind::Read, count: 1, name: String::new() }, ways, NOW).unwrap();
        place.turn(true);
        let card = place.card("Mort");
        assert_eq!((state(&card), days(&card).len()), (None, 1));
    }

    /// Armarius 0.9.3 knows neither `aside` nor `finished`: it keeps on the card what it does not
    /// know, whatever it writes of the reading.
    #[test]
    fn an_earlier_version_keeps_what_it_does_not_know() {
        #[derive(serde::Serialize, serde::Deserialize)]
        struct Old {
            #[serde(default, skip_serializing_if = "Option::is_none")]
            reading: Option<Reading>,
            #[serde(flatten)]
            extra: serde_json::Map<String, serde_json::Value>,
        }
        let (place, ids) = place("older", &["Mort"]);
        let (library, data, id) = (&place.library, &place.data, ids[0]);
        set_finished(library, data, id, &["2024-08-02".into()], NOW, &mut Vec::new()).unwrap();
        set_aside(library, data, id, true, NOW, &mut Vec::new()).unwrap();
        let file = library.join("Author/Mort").join(card::CARD_FILE);
        let mut old: Old = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        // (an e-reader that has the book begun)
        old.reading = Some(Reading { status: "reading".into(), percent: Some(30), date: None, source: Some("Kobo".into()) });
        card::write_json(&file, &old).unwrap();
        let card = place.card("Mort");
        assert_eq!((state(&card), days(&card)), (Some("aside"), vec!["2024-08-02".to_string()]));
        assert!(card.extra.is_empty());
    }

    #[test]
    fn days_another_program_wrote_wrongly_are_left_and_not_shown() {
        let (place, ids) = place("wrong", &["Mort"]);
        let dir = place.library.join("Author/Mort");
        let card = Card {
            finished: vec!["soon".into(), "2026-01-02".into(), "2026-01-02".into(), "2024-05-06".into()],
            reading: Some(Reading { status: "paused".into(), ..Default::default() }),
            ..place.card("Mort")
        };
        card.write(&dir).unwrap();
        index::scan(&place.library, &place.data, |_, _| {}).unwrap();
        let details = edit::details(&place.library, &place.data, ids[0]).unwrap();
        assert_eq!((details.finished, details.book.finished.as_deref(), details.book.read), (vec!["2024-05-06".into(), "2026-01-02".into()], Some("2026-01-02"), None));
        // a shape that is not expected there: the book is still read, and nothing it said is lost
        let file = dir.join(card::CARD_FILE);
        let plain: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        for (finished, aside, kept) in
            [("\"2026-01-02\"", "null", vec!["2026-01-02"]), ("null", "false", vec![]), ("[2024, null, \"2026-01-02\"]", "true", vec!["2024", "2026-01-02"]), ("{\"a\":1}", "12", vec!["{\"a\":1}"])]
        {
            let mut odd = plain.clone();
            odd.insert("finished".into(), serde_json::from_str(finished).unwrap());
            odd.insert("aside".into(), serde_json::from_str(aside).unwrap());
            fs::write(&file, serde_json::to_vec(&odd).unwrap()).unwrap();
            let card = place.card("Mort");
            assert_eq!((card.finished.clone(), card.aside.is_some()), (kept.iter().map(|k| k.to_string()).collect::<Vec<_>>(), aside == "true" || aside == "12"), "{finished}");
        }
    }
}
