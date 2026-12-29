//! What the file says of one book, for "Organizing": an author's titles, the names a title came out
//! under, the series it is in and the sagas around it.

use super::file::{Isfdb, KINDS};
use super::{Entry, When, author_name, letters};
use crate::error::{AppError, AppResult};
use rusqlite::{OptionalExtension, Row, params};
use std::collections::BTreeSet;

/// A title of an author: a work, or another title of one (a translation, an American title).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Title {
    /// The title's number at ISFDB. A work under a pen name has the work's.
    pub id: i64,
    pub name: String,
    /// "1987-11-12", "00" for what is not known; none for a book without a date.
    pub date: Option<String>,
    /// "NOVEL", "COLLECTION"…
    pub kind: &'static str,
    /// Two letters, "en".
    pub lang: Option<String>,
    /// The work: its number, its title.
    pub work: (i64, String),
    pub series: Option<i64>,
    pub number: Option<f64>,
    /// The year the work came out.
    pub(crate) since: Option<i64>,
    /// The title whose names it came out under, when they are not the work's.
    pub(crate) credited: Option<i64>,
    /// Its people, by the letters of their names.
    pub(crate) people: Vec<String>,
}

impl Title {
    pub fn is_the_work(&self) -> bool {
        self.id == self.work.0
    }

    /// How many people are on this title and not among these authors, or the other way round.
    pub fn apart_from(&self, authors: &[String]) -> usize {
        let theirs: BTreeSet<String> = authors.iter().map(|author| letters(&author_name(author))).collect();
        let its: BTreeSet<String> = self.people.iter().cloned().collect();
        theirs.symmetric_difference(&its).count()
    }
}

/// A series and the series it is in.
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub name: String,
    pub parent: Option<i64>,
}

/// A book of a series or of one of its sub-series.
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesTitle {
    pub id: i64,
    pub title: String,
    pub year: i32,
}

fn failed(e: rusqlite::Error) -> AppError {
    AppError::new("source", format!("isfdb: {e}"))
}

fn date(day: i64) -> Option<String> {
    let year = day / 10_000;
    (1..8888).contains(&year).then(|| format!("{year:04}-{:02}-{:02}", day / 100 % 100, day % 100))
}

fn kind(kind: i64) -> &'static str {
    KINDS.get(kind as usize).map_or("NOVEL [graphic format]", |(name, _)| name)
}

/// A title `t` with its work `w`, and its people: those it came out under, when they are not the
/// work's, then the work's.
const TITLE: &str = "select t.id, t.name, t.date, t.kind, t.lang, w.id, w.name, w.date, w.lang, w.series, w.number,
    (select group_concat(key, ' ') from credited join author on author.id = author where title = t.id), (select group_concat(key, ' ') from wrote join author on author.id = author where title = w.id)
    from title t join title w on w.id = coalesce(t.parent, t.id)";

fn title(row: &Row) -> rusqlite::Result<Title> {
    let (id, name, lang): (i64, String, Option<String>) = (row.get(0)?, row.get(1)?, row.get(4)?);
    let (work, of, its_lang): (i64, String, Option<String>) = (row.get(5)?, row.get(6)?, row.get(8)?);
    let (under, wrote): (Option<String>, Option<String>) = (row.get(11)?, row.get(12)?);
    let credited = under.is_some().then_some(id);
    // (the work itself, under a pen name: it came out when the work did)
    let same = name == of && lang == its_lang;
    Ok(Title {
        id: if same { work } else { id },
        date: date(row.get(if same { 7 } else { 2 })?),
        kind: kind(row.get(3)?),
        name,
        lang,
        work: (work, of),
        series: row.get(9)?,
        number: row.get(10)?,
        since: Some(row.get::<_, i64>(7)? / 10_000).filter(|year| (1..8888).contains(year)),
        credited,
        people: under.or(wrote).unwrap_or_default().split(' ').map(str::to_string).collect(),
    })
}

impl Isfdb {
    /// The titles of an author, or of a pen name: the works, their other titles, what came out
    /// under that name. In English first, a novel before a collection or an omnibus, those before a short piece,
    /// a work before its other titles, the oldest first. None for an author ISFDB does not
    /// have.
    pub fn titles_by(&self, author: &str) -> AppResult<Vec<Title>> {
        let key = letters(&author_name(author));
        // (two authors of one name: the one with the most titles)
        let one = "select id from author where key = ? and key <> '' order by (select count(*) from wrote where author = id) + (select count(*) from credited where author = id) desc, id limit 1";
        let Some(author) = self.db.prepare_cached(one).and_then(|mut one| one.query_row([key], |row| row.get::<_, i64>(0)).optional()).map_err(failed)? else { return Ok(Vec::new()) };
        let all = format!(
            "{TITLE} where t.id in (select title from wrote where author = ?1 union select title from credited where author = ?1) or t.parent in (select title from wrote where author = ?1)
             order by t.lang is not null and t.lang <> 'en', case when t.kind in (1, 2, 3) then 1 else t.kind end, t.parent is not null, t.date = 0, t.date, t.id"
        );
        self.titles(&all, author).map_err(failed)
    }

    /// The titles a work came out under in its own language, itself first.
    pub fn titles_of(&self, work: i64) -> AppResult<Vec<Title>> {
        self.titles(&format!("{TITLE} where w.id = ?1 and t.lang is w.lang and (t.id = ?1 or t.parent = ?1) order by t.id <> ?1, t.date, t.id"), work).map_err(failed)
    }

    fn titles(&self, sql: &str, of: i64) -> rusqlite::Result<Vec<Title>> {
        self.db.prepare_cached(sql)?.query_map([of], title)?.collect()
    }

    /// The people of a title, as they are named on it.
    pub fn authors_of(&self, title: &Title) -> AppResult<Vec<String>> {
        let (table, id) = title.credited.map_or(("wrote", title.work.0), |id| ("credited", id));
        let names = || -> rusqlite::Result<Vec<String>> {
            self.db.prepare_cached(&format!("select name from {table} join author on author.id = author where title = ? order by author.id"))?.query_map([id], |row| row.get(0))?.collect()
        };
        names().map_err(failed)
    }

    pub fn series_of(&self, id: i64) -> AppResult<Option<Series>> {
        let one = || self.db.prepare_cached("select name, parent from series where id = ?")?.query_row([id], |row| Ok(Series { name: row.get(0)?, parent: row.get(1)? })).optional();
        one().map_err(failed)
    }

    /// How many books of a series, its sub-series' included, are by a writer of this work: no short
    /// piece, no omnibus, no book about the series, none that was given up, nor one by somebody else
    /// (a sequel by another writer). Where they wrote no novel, the volumes are its numbered short
    /// pieces (a novel in six parts, then the six in one book).
    pub fn books_with(&self, series: i64, work: i64) -> AppResult<u32> {
        let count = "with recursive inside(id) as (select ?1 union select series.id from series join inside on series.parent = inside.id),
            theirs as (select distinct t.id, t.kind, t.number from title t join wrote on wrote.title = t.id
                where t.series in inside and t.date / 10000 <> 8888 and wrote.author in (select author from wrote where title = ?2))
            select count(*) from theirs where kind in (0, 2, 3, 100) or kind = 4 and number is not null and not exists (select 1 from theirs where kind in (0, 100))";
        self.db.prepare_cached(count).and_then(|mut count| count.query_row(params![series, work], |row| row.get(0))).map_err(failed)
    }

    /// The books of a series, then those of its sub-series, in the order of ISFDB's page of a series
    /// (what is numbered first): novels, collections and anthologies that have a year. Not short pieces, books about the series nor omnibus
    /// volumes (books already counted).
    pub fn books_in(&self, series: i64) -> AppResult<Vec<SeriesTitle>> {
        let whole = self.series(&series.to_string())?;
        let mut parts = Vec::new();
        whole.iter().for_each(|node| node.walk(&mut parts));
        let numbered = |of: bool| move |e: &&Entry| e.number.is_some() == of;
        let entries = parts.iter().flat_map(|part| part.entries.iter().filter(numbered(true)).chain(part.entries.iter().filter(numbered(false))));
        let books = entries.filter(|e| matches!(e.kind.as_deref(), None | Some("C" | "A" | "graphic format")));
        Ok(books
            .filter_map(|e| match e.when {
                When::Year(year) => Some(SeriesTitle { id: e.id.parse().ok()?, title: e.title.clone(), year }),
                _ => None,
            })
            .collect())
    }
}
