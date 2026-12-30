//! The journal of reading, and the year made of it (READING-LIFE.md, decisions 4 to 6 and 8).
//!
//! Each stretch read in Armarius's reader is a line, in a file a computer and a year:
//!
//! ```text
//! <library>/.armarius/computers/<computer>/journal/<year>.jsonl
//! { "at": "2026-12-28T21:40:12Z", "book": "<card's id>", "by": null, "from": 0.412, "to": 0.447, "seconds": 1260, "pages": 19, "with": "armarius" }
//! ```
//!
//! Only this computer writes its files, at their end: no sync tool ever meets two versions. The
//! statistics read every computer's. A line that does not read (cut in the middle, or of a later
//! version) is passed over; the others count. `by` is whose reading it is (`people.rs`): absent or
//! null for the library's first person. The year and the goals are those of who is at the window.
//!
//! The days books were finished are on their cards (`marks.rs`), and in the index from there.

use super::card;
use super::computers::{self, COMPUTERS_DIR};
use super::fields::number_value;
use super::find::{self, Count};
use super::{days, index, people};
use crate::error::{AppError, AppResult};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

const JOURNAL_DIR: &str = "journal";
/// The least a stretch lasts to be kept: a book opened to look at something is not read.
const LEAST_SECONDS: f64 = 20.0;
/// The most one stretch can say, a day: more is a clock that was moved.
const MOST_SECONDS: f64 = 86_400.0;
const MOST_PAGES: f64 = 100_000.0;
/// How many authors, tags and languages the year's lists hold.
const MOST_READ: i64 = 10;

/// One writer of this computer's journal at a time.
static WRITING: Mutex<()> = Mutex::new(());

/// A stretch read without a pause, as the window tells it.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Stretch {
    /// The part of the book before it, and after it, 0 to 1.
    pub from: f64,
    pub to: f64,
    pub seconds: f64,
    pub pages: f64,
}

/// Writes down a stretch that ends now, in the book of this card's id. One too short is not kept,
/// nor one in a book that is not the library's (a tab kept from another library).
pub fn note(library: &Path, data: &Path, book: &str, stretch: Stretch, now: i64) -> AppResult<()> {
    let Stretch { from, to, seconds, pages } = stretch;
    if ![from, to, seconds, pages].iter().all(|n| n.is_finite()) {
        return Err(AppError::new("internal", "a stretch of reading that is no number"));
    }
    if seconds < LEAST_SECONDS || find::numbers_of(data, &[book.to_string()])?.is_empty() {
        return Ok(());
    }
    let by = people::at_window(library, data)?;
    let at = card::iso(now);
    let part = |part: f64| number_value((part.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0);
    let line = json!({
        "at": at,
        "book": book,
        "by": by,
        "from": part(from),
        "to": part(to),
        "seconds": number_value(seconds.min(MOST_SECONDS).round()),
        "pages": number_value((pages.clamp(0.0, MOST_PAGES) * 10.0).round() / 10.0),
        "with": "armarius",
    });
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = computers::own_folder(library, data)?.join(JOURNAL_DIR);
    fs::create_dir_all(&dir)?;
    let mut file = fs::File::options().read(true).append(true).create(true).open(dir.join(format!("{}.jsonl", &at[..4])))?;
    // (a line a cut left without its end is ended first: this one would be lost with it)
    let mut text = String::new();
    if file.metadata()?.len() > 0 {
        let mut last = [0u8];
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        if last[0] != b'\n' {
            text.push('\n');
        }
    }
    text.push_str(&line.to_string());
    text.push('\n');
    file.write_all(text.as_bytes())?;
    file.sync_data()?;
    Ok(())
}

/// What the statistics need of a line.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    at: i64,
    seconds: f64,
    pages: f64,
}

/// A line of this person (None: the library's first); None for one that does not read, or is
/// another's.
fn line(text: &str, person: Option<&str>) -> Option<Line> {
    let line: Value = serde_json::from_str(text.trim()).ok()?;
    let by = line.get("by").filter(|by| !by.is_null());
    if by.map(Value::as_str) != person.map(Some) {
        return None;
    }
    let number = |key: &str, most: f64| line.get(key).and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, most);
    Some(Line { at: card::secs_of(line.get("at")?.as_str()?)?, seconds: number("seconds", MOST_SECONDS), pages: number("pages", MOST_PAGES) })
}

/// Every computer's files of the journal, each with its year.
fn files(library: &Path) -> Vec<(i64, PathBuf)> {
    let inside = |dir: PathBuf| fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path());
    inside(library.join(COMPUTERS_DIR))
        .flat_map(|computer| inside(computer.join(JOURNAL_DIR)))
        .filter_map(|path| {
            // (a copy a sync tool left has another name, and is not counted twice)
            let year = path.file_name()?.to_str()?.strip_suffix(".jsonl").filter(|year| year.len() == 4)?.parse().ok()?;
            Some((year, path))
        })
        .collect()
}

/// The lines of a file that are this person's.
fn lines_of(path: &Path, person: Option<&str>) -> Vec<Line> {
    // (read as bytes: a line that is not text costs that line alone)
    let bytes = fs::read(path).unwrap_or_default();
    bytes.split(|b| *b == b'\n').filter_map(|text| line(std::str::from_utf8(text).ok()?, person)).collect()
}

/// The stretches this person read that ended from one moment to another (not itself), on every
/// computer. A file's year is the universal one: the moments of a year here may be in the files of
/// the ones beside it.
fn stretches(files: &[(i64, PathBuf)], person: Option<&str>, from: i64, to: i64) -> Vec<Line> {
    let year = |secs: i64| card::iso(secs)[..4].parse::<i64>().unwrap_or(0);
    let (first, last) = (year(from), year(to));
    files.iter().filter(|(year, _)| (first..=last).contains(year)).flat_map(|(_, path)| lines_of(path, person)).filter(|read| (from..to).contains(&read.at)).collect()
}

#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Month {
    pub books: usize,
    pub pages: u64,
    pub seconds: u64,
}

/// A book finished, and the day it was.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FinishedOn {
    pub id: i64,
    pub on: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReadingYear {
    pub year: i64,
    /// The years that have something, latest first.
    pub years: Vec<i64>,
    /// Twelve.
    pub months: Vec<Month>,
    /// Finished that year, in order: a book finished twice is there twice.
    pub books: Vec<FinishedOn>,
    /// Books read with no day known, in the whole library.
    pub undated: usize,
    /// The most read that year, by their number of books (each once).
    pub authors: Vec<Count>,
    pub tags: Vec<Count>,
    pub languages: Vec<Count>,
    /// How many of the year's books have each half star, from 0.5 to 5.
    pub ratings: Vec<usize>,
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(sum: f64) -> u64 {
    sum.round() as u64
}

/// This year, here.
fn this_year(now: i64) -> i64 {
    days::day_of(now)[..4].parse().unwrap_or(1970)
}

/// What was read in a year (this one when None): the days on the cards, as the index has them, and
/// every computer's journal.
pub fn year(library: &Path, data: &Path, year: Option<i64>, now: i64) -> AppResult<ReadingYear> {
    let year = year.unwrap_or_else(|| this_year(now)).clamp(1, 9998);
    let conn = index::open(data)?;
    if find::stale(&conn) {
        return Err(AppError::new("searchNotReady", ""));
    }
    let person = index::shown(data)?;
    let person = person.as_deref();
    let files = files(library);
    let mut months = vec![Month::default(); 12];

    let books: Vec<FinishedOn> = conn
        .prepare_cached("SELECT book, day FROM finished_days WHERE day >= ?1 AND day < ?2 ORDER BY day, book")?
        .query_map([format!("{year:04}-01-01"), format!("{:04}-01-01", year + 1)], |r| Ok(FinishedOn { id: r.get(0)?, on: r.get(1)? }))?
        .collect::<Result<_, _>>()?;
    let month_of = |day: &str| day.get(5..7).and_then(|month| month.parse::<usize>().ok()).filter(|month| (1..=12).contains(month)).map(|month| month - 1);
    for at in books.iter().filter_map(|book| month_of(&book.on)) {
        months[at].books += 1;
    }

    let begins: Vec<i64> = (0..=12).map(|month| if month < 12 { days::starts(&format!("{year:04}-{:02}-01", month + 1)) } else { days::starts(&format!("{:04}-01-01", year + 1)) }).collect();
    let mut sums = [(0.0, 0.0); 12];
    for read in stretches(&files, person, begins[0], begins[12]) {
        let month = begins.partition_point(|begin| *begin <= read.at).clamp(1, 12) - 1;
        sums[month].0 += read.pages;
        sums[month].1 += read.seconds;
    }
    for (month, (pages, seconds)) in months.iter_mut().zip(sums) {
        (month.pages, month.seconds) = (whole(pages), whole(seconds));
    }

    // (alone, every file is the first's; else a year is a person's when they read something in it)
    let alone = people::list(library).is_ok_and(|people| people.len() == 1);
    let mut years: BTreeSet<i64> = files.iter().filter(|(_, path)| alone || !lines_of(path, person).is_empty()).map(|(year, _)| *year).collect();
    for with_books in conn.prepare_cached("SELECT DISTINCT CAST(substr(day, 1, 4) AS INTEGER) FROM finished_days")?.query_map([], |r| r.get(0))? {
        years.insert(with_books?);
    }

    let numbers = serde_json::to_string(&books.iter().map(|book| book.id).collect::<BTreeSet<_>>()).map_err(|e| AppError::new("internal", e))?;
    let most = |question: &str| -> AppResult<Vec<Count>> {
        let mut stmt = conn.prepare_cached(question)?;
        Ok(stmt.query_map(params![numbers, MOST_READ], |r| Ok(Count { value: r.get(0)?, books: r.get::<_, i64>(1)? as usize }))?.collect::<Result<_, _>>()?)
    };
    let labels = |kind: &str| {
        most(&format!(
            "SELECT l.value, count(*) AS books FROM json_each(?1) j CROSS JOIN labels l ON l.book = j.value WHERE +l.kind = '{kind}' AND l.value <> '{}' GROUP BY l.value ORDER BY books DESC, l.value LIMIT ?2",
            if kind == "lang" { find::NO_LANGUAGE } else { "" }
        ))
    };
    let mut ratings = vec![0; 10];
    let mut stmt = conn.prepare_cached("SELECT f.rating, count(*) FROM json_each(?1) j CROSS JOIN facts f ON f.book = j.value WHERE f.rating BETWEEN 1 AND 10 GROUP BY f.rating")?;
    for row in stmt.query_map([&numbers], |r| Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize)))? {
        let (halves, books) = row?;
        ratings[halves - 1] = books;
    }
    Ok(ReadingYear {
        year,
        years: years.into_iter().rev().collect(),
        months,
        undated: undated(&conn)?,
        authors: most("SELECT min(a.name), count(*) AS books FROM json_each(?1) j CROSS JOIN book_authors a ON a.book = j.value GROUP BY a.person ORDER BY books DESC, min(a.name) LIMIT ?2")?,
        tags: labels("tag")?,
        languages: labels("lang")?,
        ratings,
        books,
    })
}

fn undated(conn: &Connection) -> AppResult<usize> {
    let books: i64 = conn.prepare_cached("SELECT count(*) FROM facts WHERE read = 'read' AND book NOT IN (SELECT book FROM finished_days)")?.query_row([], |r| r.get(0))?;
    Ok(books as usize)
}

/// Where the goals stand: this year's books, this week's minutes and pages (it began on Monday).
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GoalsNow {
    pub books: usize,
    pub minutes: u64,
    pub pages: u64,
}

pub fn goals_now(library: &Path, data: &Path, now: i64) -> AppResult<GoalsNow> {
    let conn = index::open(data)?;
    if find::stale(&conn) {
        return Err(AppError::new("searchNotReady", ""));
    }
    let year = this_year(now);
    let books: i64 = conn.prepare_cached("SELECT count(*) FROM finished_days WHERE day >= ?1 AND day < ?2")?.query_row([format!("{year:04}-01-01"), format!("{:04}-01-01", year + 1)], |r| r.get(0))?;
    let monday = days::starts(&days::monday_of(&days::day_of(now)));
    let (mut seconds, mut pages) = (0.0, 0.0);
    for read in stretches(&files(library), index::shown(data)?.as_deref(), monday, now + 1) {
        seconds += read.seconds;
        pages += read.pages;
    }
    Ok(GoalsNow { books: books as usize, minutes: whole((seconds / 60.0_f64).floor()), pages: whole(pages) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::card::{CARD_FORMAT, Card, Reading};
    use crate::folder::ensure_marker;

    /// 2026-11-23, a Monday, at 10:30.
    const NOW: i64 = 1_795_429_800;

    fn line(text: &str) -> Option<Line> {
        super::line(text, None)
    }

    fn library(name: &str, cards: Vec<Card>) -> (PathBuf, PathBuf, PathBuf) {
        let tmp = std::env::temp_dir().join(format!("armarius-journal-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        for card in cards {
            let dir = library.join("Author").join(&card.title);
            fs::create_dir_all(&dir).unwrap();
            Card { format: CARD_FORMAT, id: card.title.to_lowercase(), ..card }.write(&dir).unwrap();
        }
        index::scan(&library, &data, |_, _| {}).unwrap();
        (tmp, library, data)
    }

    fn written(library: &Path) -> String {
        files(library).iter().map(|(_, path)| fs::read_to_string(path).unwrap()).collect()
    }

    fn stretch(seconds: f64, pages: f64) -> Stretch {
        Stretch { from: 0.41234, to: 0.447, seconds, pages }
    }

    #[test]
    fn a_stretch_is_kept_and_one_too_short_is_not() {
        let (tmp, library, data) = library("kept", vec![Card { title: "Mort".into(), ..Default::default() }]);
        note(&library, &data, "mort", stretch(19.9, 1.0), NOW).unwrap();
        // (a book of another library)
        note(&library, &data, "not-here", stretch(300.0, 5.0), NOW).unwrap();
        assert!(!library.join(COMPUTERS_DIR).exists(), "nothing kept, nothing made");
        assert_eq!(note(&library, &data, "mort", stretch(f64::NAN, 1.0), NOW).unwrap_err().code, "internal");

        note(&library, &data, "mort", stretch(1260.4, 19.0), NOW).unwrap();
        assert_eq!(written(&library), "{\"at\":\"2026-11-23T10:30:00Z\",\"book\":\"mort\",\"by\":null,\"from\":0.4123,\"pages\":19,\"seconds\":1260,\"to\":0.447,\"with\":\"armarius\"}\n");
        // a line a cut left without its end is lost alone
        let (_, file) = files(&library).remove(0);
        fs::write(&file, format!("{}{{\"at\":\"2026-11-2", written(&library))).unwrap();
        note(&library, &data, "mort", Stretch { from: -3.0, to: 9.0, seconds: 1e9, pages: -4.0 }, NOW).unwrap();
        let text = written(&library);
        assert_eq!(text.lines().count(), 3);
        assert_eq!(text.lines().filter_map(line).collect::<Vec<_>>(), [Line { at: NOW, seconds: 1260.0, pages: 19.0 }, Line { at: NOW, seconds: 86_400.0, pages: 0.0 }]);
        // its disk unplugged, the library's folder is not made again
        fs::rename(&library, tmp.join("unplugged")).unwrap();
        assert_eq!(note(&library, &data, "mort", stretch(300.0, 5.0), NOW).unwrap_err().code, "libraryUnreachable");
        assert!(!library.exists());
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    fn read(title: &str, by: &str, days: &[&str], rating: Option<f64>) -> Card {
        Card {
            title: title.into(),
            authors: vec![by.into()],
            tags: vec!["Fantasy".into()],
            rating,
            languages: if title == "Eric" { vec![] } else { vec!["eng".into()] },
            reading: Some(Reading { status: "read".into(), ..Default::default() }),
            finished: days.iter().map(|day| day.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_year_is_made_of_two_computers_journals() {
        let cards = vec![
            read("Mort", "Terry Pratchett", &["2024-08-02", "2026-03-14", "2026-11-20"], Some(4.5)),
            read("Sourcery", "Terry Pratchett", &["2026-03-01"], Some(4.5)),
            read("Dune", "Frank Herbert", &["2026-01-01"], None),
            read("Eric", "Terry Pratchett", &[], Some(1.0)),
            Card { title: "Emma".into(), ..Default::default() },
        ];
        let (tmp, library, data) = library("year", cards);
        let at = |day: &str, hours: i64| days::starts(day) + hours * 3600;
        note(&library, &data, "mort", stretch(600.0, 10.0), at("2026-03-13", 20)).unwrap();
        note(&library, &data, "mort", stretch(600.0, 10.4), at("2026-11-22", 23)).unwrap();
        note(&library, &data, "mort", stretch(90.0, 2.0), at("2026-11-23", 1)).unwrap();
        // the other computer's, with lines that do not read and someone else's
        let other = library.join(COMPUTERS_DIR).join("0123456789abcdef").join(JOURNAL_DIR);
        fs::create_dir_all(&other).unwrap();
        let (first, last, next) = (card::iso(at("2026-01-01", 0)), card::iso(at("2027-01-01", 0) - 1), card::iso(at("2027-01-01", 0)));
        let line = |at: &str, by: &str, seconds: i64| format!("{{\"at\":\"{at}\",\"book\":\"mort\",\"by\":{by},\"seconds\":{seconds},\"pages\":1,\"mood\":\"later\"}}\n");
        for (moment, seconds) in [(&first, 100), (&last, 200), (&next, 400)] {
            let mut file = fs::File::options().create(true).append(true).open(other.join(format!("{}.jsonl", &moment[..4]))).unwrap();
            file.write_all(line(moment, "null", seconds).as_bytes()).unwrap();
            file.write_all(line(moment, "\"p-2\"", 5000).as_bytes()).unwrap();
            file.write_all(b"\xff\xfe no text\n[]\n{\"at\":12}\n").unwrap();
        }
        // (what a sync tool leaves of a clash is not counted a second time)
        fs::write(other.join("2026 (conflict).jsonl"), line(&first, "null", 9000)).unwrap();
        fs::write(library.join(COMPUTERS_DIR).join("a-file"), "").unwrap();

        let year_of = |year: Option<i64>| year_checked(&library, &data, year);
        let made = year_of(None);
        assert_eq!((made.year, made.months.len(), made.undated), (2026, 12, 1));
        assert_eq!(made.years.iter().filter(|year| [2024, 2026].contains(year)).count(), 2);
        assert!(made.years.is_sorted_by(|a, b| a > b), "{:?}", made.years);
        assert_eq!((made.months[0], made.months[2]), (Month { books: 1, pages: 1, seconds: 100 }, Month { books: 2, pages: 10, seconds: 600 }));
        assert_eq!((made.months[10], made.months[11]), (Month { books: 1, pages: 12, seconds: 690 }, Month { books: 0, pages: 1, seconds: 200 }));
        assert_eq!(made.books.iter().map(|b| b.on.as_str()).collect::<Vec<_>>(), ["2026-01-01", "2026-03-01", "2026-03-14", "2026-11-20"]);
        // a book read twice in the year counts once among the most read
        let counts = |counts: &[Count]| counts.iter().map(|c| (c.value.clone(), c.books)).collect::<Vec<_>>();
        assert_eq!(counts(&made.authors), [("Terry Pratchett".to_string(), 2), ("Frank Herbert".to_string(), 1)]);
        assert_eq!((counts(&made.tags), counts(&made.languages)), (vec![("Fantasy".to_string(), 3)], vec![("en".to_string(), 3)]));
        assert_eq!(made.ratings, [0, 0, 0, 0, 0, 0, 0, 0, 2, 0]);
        // another year, and one with nothing
        assert_eq!((year_of(Some(2024)).books.len(), year_of(Some(2027)).months[0].seconds), (1, 400));
        assert!(year_of(Some(1999)).books.is_empty());

        // the goals: this year's books, and the week since Monday (the 22nd was a Sunday)
        assert_eq!(goals_now(&library, &data, NOW).unwrap(), GoalsNow { books: 4, minutes: 1, pages: 2 });
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    fn year_checked(library: &Path, data: &Path, asked: Option<i64>) -> ReadingYear {
        year(library, data, asked, NOW).unwrap()
    }
}
