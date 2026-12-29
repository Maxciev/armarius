//! What ISFDB says about a book, from the file made of its backup (`releases::isfdb`): nothing is
//! asked of the site, whose pages refuse every program since 2026-12-24.
//!
//! The records have the shape the reference scripts gave them, from ISFDB's pages.

use super::collect::norm;
use crate::error::AppResult;
use crate::releases::isfdb::Isfdb;
use crate::releases::isfdb::books::{Series, SeriesTitle, Title};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};

/// Records kept for one book, at most.
const MOST: usize = 4;
/// The sagas around a series, the nearest first, at most: a saga of sagas is rare.
const SAGAS: usize = 3;
/// A work that came out so many years after another of the same name and the same authors is the same
/// one again (a story of 1895 and the collection of 1975 that bears its name), not a book of theirs.
const AGAIN: i64 = 50;

/// The titles of an author on ISFDB, the likeliest first among those of one name.
#[derive(Default, Debug)]
pub struct IsfdbIndex {
    titles: Vec<(String, Title)>,
    /// Why the file could not be read, when it was not.
    failed: Option<String>,
}

impl IsfdbIndex {
    fn of(titles: Vec<Title>) -> Self {
        let mut index = IsfdbIndex::default();
        for title in titles {
            let name = norm(&title.name);
            // (a work and the same under other names: both, each a reader's book)
            if !name.is_empty() && !index.titles.iter().any(|(known, t)| t.id == title.id && *known == name && t.people == title.people) {
                index.titles.push((name, title));
            }
        }
        index
    }

    /// Whether the author has a title of this name (`norm`).
    pub fn knows(&self, name: &str) -> bool {
        self.titles.iter().any(|(known, _)| known == name)
    }

    /// The titles of this name a book by these authors may be. An adaptation often bears the name of
    /// the classic it is made from ("Frankenstein", retold in 1993), with one more author: it is left
    /// out when the author has a title of that name alone, and so is what came out long after it.
    fn named(&self, name: &str, authors: &[String]) -> Vec<&Title> {
        let all: Vec<(usize, &Title)> = self.titles.iter().filter(|(known, _)| known == name).map(|(_, title)| (title.apart_from(authors), title)).collect();
        // (compared in one language: a translation may be under a name written otherwise)
        let same = |title: &Title| all.iter().filter(|(_, other)| other.lang == title.lang).map(|(apart, other)| (*apart, other.since)).collect::<Vec<_>>();
        let kept = all.iter().filter(|(apart, title)| {
            let same = same(title);
            let first = same.iter().filter(|(other, _)| other == apart).filter_map(|(_, since)| *since).min();
            same.iter().all(|(other, _)| other >= apart) && !matches!((title.since, first), (Some(since), Some(first)) if since > first + AGAIN)
        });
        kept.map(|(_, title)| *title).collect()
    }

    /// The titles a book by these authors may be, searched under these names.
    fn matching(&self, authors: &[String], names: &[String]) -> Vec<&Title> {
        let mut found: Vec<&Title> = Vec::new();
        for name in names.iter().map(|name| norm(name)) {
            for title in self.named(&name, authors) {
                if !found.iter().any(|t| t.id == title.id) {
                    found.push(title);
                }
            }
            if found.is_empty() && !name.is_empty() {
                // a partial match with one work alone, e.g. "First Fall" → "The Chronicles of Pern: First Fall";
                // not "Buy Jupiter and Other Stories" for the story alone, which the file may not have
                let begins = |known: &str| known.strip_prefix(&format!("{name} ")).is_some_and(|rest| !rest.starts_with("and other "));
                let mut near = self.titles.iter().filter(|(known, _)| known.ends_with(&format!(" {name}")) || begins(known));
                if let Some((_, title)) = near.next()
                    && near.all(|(_, other)| other.work.0 == title.work.0)
                {
                    found.push(title);
                }
            }
        }
        found.truncate(MOST);
        found
    }

    #[cfg(test)]
    pub fn of_titles(names: &[&str]) -> Self {
        let title = |(n, name): (usize, &&str)| Title { id: n as i64, name: name.to_string(), work: (n as i64, name.to_string()), ..Default::default() };
        IsfdbIndex::of(names.iter().enumerate().map(title).collect())
    }
}

/// ISFDB in a run: its file, opened (and brought, once a day) when the first book is looked for;
/// the bibliographies already read, by author, and the sagas, by series.
#[derive(Default)]
pub struct Authors {
    /// The data folder that keeps the file, and what stops its download. None: no ISFDB.
    kept_in: Option<(PathBuf, Arc<AtomicBool>)>,
    file: OnceLock<Option<Mutex<Isfdb>>>,
    known: Mutex<HashMap<String, Arc<IsfdbIndex>>>,
    sagas: Mutex<HashMap<i64, Arc<Vec<SeriesTitle>>>>,
}

impl Authors {
    pub fn kept_in(data: PathBuf, cancel: Arc<AtomicBool>) -> Self {
        Authors { kept_in: Some((data, cancel)), ..Default::default() }
    }

    /// Asks the file, when there is one. A failure is in words, as the other sources' are.
    fn ask<T>(&self, question: impl FnOnce(&Isfdb) -> AppResult<T>) -> Result<T, String> {
        let file = self.file.get_or_init(|| self.kept_in.as_ref().and_then(|(data, cancel)| Isfdb::brought(data, cancel)).map(Mutex::new));
        let file = file.as_ref().ok_or("no file of ISFDB's")?;
        question(&file.lock().unwrap_or_else(|e| e.into_inner())).map_err(|e| e.detail)
    }

    /// The bibliography of the first of these authors ISFDB knows.
    pub fn index(&self, authors: &[String]) -> Arc<IsfdbIndex> {
        let mut found = Arc::default();
        for author in authors.iter().take(3) {
            found = self.of_author(author);
            if !found.titles.is_empty() || found.failed.is_some() {
                break;
            }
        }
        found
    }

    fn of_author(&self, author: &str) -> Arc<IsfdbIndex> {
        if let Some(found) = self.known.lock().expect("authors").get(author) {
            return found.clone();
        }
        let read = match self.ask(|file| file.titles_by(author)) {
            Ok(titles) => IsfdbIndex::of(titles),
            Err(e) => IsfdbIndex { failed: Some(e), ..Default::default() },
        };
        let read = Arc::new(read);
        self.known.lock().expect("authors").insert(author.to_string(), read.clone());
        read
    }

    /// The records of a book by these authors searched under these names; one that says why, when
    /// ISFDB could not be read.
    pub fn records(&self, index: &IsfdbIndex, authors: &[String], names: &[String]) -> Vec<Value> {
        if let Some(why) = &index.failed {
            return vec![json!({ "error": why })];
        }
        index.matching(authors, names).into_iter().map(|title| self.record(title).unwrap_or_else(|e| json!({ "id": title.id.to_string(), "error": e }))).collect()
    }

    fn record(&self, title: &Title) -> Result<Value, String> {
        let authors = self.ask(|file| file.authors_of(title))?;
        // (the engine reads "English" as the script wrote it; the others by their two letters)
        let language = title.lang.as_deref().map(|lang| if lang == "en" { "English" } else { lang });
        let mut record = json!({
            "id": title.id.to_string(), "work": title.work.0.to_string(), "title": title.name, "authors": authors, "date": title.date, "type": title.kind, "language": language,
            "variant_of": (!title.is_the_work()).then_some(&title.work.1),
        });
        let Some((id, series)) = title.series.map(|id| self.ask(|file| file.series_of(id)).map(|series| (id, series))).transpose()? else { return Ok(record) };
        let Some(Series { name, mut parent }) = series else { return Ok(record) };
        record["series"] = json!(name);
        record["series_number"] = json!(title.number.map(|n| n.to_string()));
        // how many books the series really has: a "series" of one book is not kept as a series
        record["series_count"] = json!(self.ask(|file| file.books_with(id, title.work.0))?);
        // in the sagas it is part of ("Dragonlance: Raistlin Chronicles" in "Dragonlance"), the
        // book's place in the order they came out
        let (mut around, mut places) = (vec![id], Vec::new());
        while let Some(up) = parent.take().filter(|up| around.len() <= SAGAS && !around.contains(up)) {
            around.push(up);
            let Some(saga) = self.ask(|file| file.series_of(up))? else { break };
            if let Some((position, total)) = saga_place(&self.saga(up)?, title.work.0) {
                places.push(json!({ "name": saga.name, "position": position, "total": total }));
            }
            parent = saga.parent;
        }
        if !places.is_empty() {
            record["saga"] = json!(places);
        }
        Ok(record)
    }

    fn saga(&self, id: i64) -> Result<Arc<Vec<SeriesTitle>>, String> {
        if let Some(found) = self.sagas.lock().expect("sagas").get(&id) {
            return Ok(found.clone());
        }
        let read = Arc::new(self.ask(|file| file.books_in(id))?);
        self.sagas.lock().expect("sagas").insert(id, read.clone());
        Ok(read)
    }

    /// The other titles the book was published under (British and American titles, for example),
    /// and the first publication of the work, from its records.
    pub fn title_variants(&self, records: &[Value]) -> Value {
        let entries: Vec<&Value> = records.iter().filter(|e| e.get("error").is_none() && matches!(e["language"].as_str(), None | Some("English"))).collect();
        let big = entries.iter().find(|e| matches!(e["type"].as_str(), Some("NOVEL" | "COLLECTION" | "OMNIBUS" | "ANTHOLOGY")));
        let Some(work) = big.or(entries.first()).and_then(|e| e["work"].as_str()?.parse().ok()) else { return json!({}) };
        let titles = match self.ask(|file| file.titles_of(work)) {
            Ok(titles) => titles,
            Err(e) => return json!({ "error": e }),
        };
        let Some((first, others)) = titles.split_first() else { return json!({}) };
        let mut seen = vec![norm(&first.name)];
        let mut variants = Vec::new();
        for other in others {
            // (one without a date never came out, or nobody knows when)
            let (Some(date), name) = (&other.date, norm(&other.name)) else { continue };
            if !seen.contains(&name) {
                seen.push(name);
                variants.push(json!({ "year": &date[..4], "title": other.name }));
            }
        }
        json!({ "canonical": { "title": first.name, "date": first.date, "id": first.id.to_string() }, "variants": variants })
    }
}

/// The place of a work among the books of a saga, in the order they came out (those of one year in
/// ISFDB's order): its number, and how many there are.
fn saga_place(books: &[SeriesTitle], work: i64) -> Option<(usize, usize)> {
    let mut ordered: Vec<&SeriesTitle> = books.iter().collect();
    ordered.sort_by_key(|book| book.year);
    ordered.iter().position(|book| book.id == work).map(|at| (at + 1, ordered.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::releases::isfdb::backup::dump_of;

    /// A title of the dump: id, name, kind, the work it is another title of, series, number, date, language.
    type Row = (u32, &'static str, &'static str, u32, u32, &'static str, &'static str, u32);

    const TITLES: [Row; 44] = [
        // a work, its American title, a translation, a guide under a title that begins the same
        (10, "Northern Lights", "NOVEL", 0, 1, "1", "1995-07-00", 17),
        (11, "The Golden Compass", "NOVEL", 10, 0, "", "1996-04-00", 17),
        (12, "Les royaumes du nord", "NOVEL", 10, 0, "", "1998-00-00", 22),
        (13, "The Golden Compass", "NOVEL", 10, 0, "", "2007-00-00", 17),
        (14, "Compass Lost", "NOVEL", 10, 0, "", "8888-00-00", 17),
        // its series: a second novel, what is no book of it, one by somebody else, one given up
        (20, "The Subtle Knife", "NOVEL", 0, 1, "2", "1997-00-00", 17),
        (21, "Lyra Told", "SHORTFICTION", 0, 1, "", "1996-00-00", 17),
        (22, "Both at Once", "OMNIBUS", 0, 1, "", "1999-00-00", 17),
        (23, "A Guide to the North", "NONFICTION", 0, 1, "", "1999-00-00", 17),
        (24, "After the North", "NOVEL", 0, 1, "3", "2005-00-00", 17),
        (25, "Never Finished", "NOVEL", 0, 1, "4", "8888-00-00", 17),
        // the world around it
        (30, "Before the North", "NOVEL", 0, 2, "", "1995-01-00", 17),
        (31, "Tales of the North", "COLLECTION", 0, 2, "1", "1995-03-00", 17),
        // the same title three times: a story, a novel, a play of it; the novel is in no series
        (40, "Lowball", "SHORTFICTION", 0, 0, "", "1980-00-00", 17),
        (41, "Lowball", "NOVEL", 0, 0, "", "1984-00-00", 17),
        (42, "Lowball", "NOVEL", 41, 0, "", "1986-00-00", 22),
        // two writers under one name, which is not theirs
        (50, "Leviathan", "NOVEL", 0, 3, "1.5", "2011-06-02", 17),
        (51, "Leviathan", "NOVEL", 50, 0, "", "2012-00-00", 17),
        // written in Chinese
        (60, "三体", "NOVEL", 0, 0, "", "2006-00-00", 30),
        (61, "The Three-Body Problem", "NOVEL", 60, 0, "", "2014-11-11", 17),
        // stories: in a magazine alone, and published by itself
        (70, "Lost in a Magazine", "SHORTFICTION", 0, 0, "", "1970-00-00", 17),
        (71, "Alone", "SHORTFICTION", 0, 0, "", "1971-00-00", 17),
        (72, "Alone", "CHAPBOOK", 0, 0, "", "1971-00-00", 17),
        (73, "No Day Known", "NOVEL", 0, 0, "", "0000-00-00", 17),
        // a classic under its short title, and what was made of it: retold with somebody, then again
        (80, "Marrow; or, The Late Doctor", "NOVEL", 0, 0, "", "1818-01-01", 17),
        (81, "Marrow", "NOVEL", 80, 0, "", "1831-00-00", 17),
        (82, "Marrow", "NOVEL", 0, 4, "1", "1993-00-00", 17),
        (83, "Marrow", "NOVEL", 0, 4, "2", "2005-00-00", 17),
        // a long story published by itself, and the collection named after it eighty years later
        (84, "The Clock", "SHORTFICTION", 0, 0, "", "1895-00-00", 17),
        (85, "The Clock", "CHAPBOOK", 0, 0, "", "1895-00-00", 17),
        (86, "The Clock", "COLLECTION", 0, 0, "", "1975-00-00", 17),
        // a story in a magazine alone, and the collection that begins with its name
        (87, "Buy Saturn", "SHORTFICTION", 0, 0, "", "1970-00-00", 17),
        (88, "Buy Saturn and Other Stories", "COLLECTION", 0, 0, "", "1975-00-00", 17),
        // written by two, and sold under the name of one
        (78, "Mirror Song", "NOVEL", 0, 0, "", "1996-06-00", 17),
        (79, "Mirror Song", "NOVEL", 78, 0, "", "1996-06-00", 17),
        // a title with its end, which its translation has too; an omnibus older than what else has its name
        (95, "Omens: The Nice Prophecies", "NOVEL", 0, 0, "", "1990-05-00", 17),
        (96, "Omens: Les belles prophéties", "NOVEL", 95, 0, "", "1995-00-00", 22),
        (97, "The Rest", "OMNIBUS", 0, 0, "", "1964-00-00", 17),
        (98, "The Rest", "COLLECTION", 88, 0, "", "1968-00-00", 17),
        // a novel in parts, each published by itself, then together; one with a story beside it
        (90, "An Eye for an Eye", "SHORTFICTION", 0, 5, "1", "1997-01-00", 17),
        (91, "Twist of Fate", "SHORTFICTION", 0, 5, "2", "1997-02-00", 17),
        (92, "The Stone Chronicles", "COLLECTION", 0, 5, "", "1998-00-00", 17),
        (93, "Rook", "NOVEL", 0, 6, "1", "1990-00-00", 17),
        (94, "Appendix to Rook", "SHORTFICTION", 0, 6, "2", "1990-00-00", 17),
    ];

    fn authors() -> Authors {
        let mut rows: Vec<(&str, String)> = [(17, "eng"), (22, "fre"), (30, "chi")].iter().map(|(id, code)| ("languages", format!("({id},'{code}')"))).collect();
        for (id, name) in [(1, "Ada Vale"), (2, "Ben Oak"), (3, "Cy Elm"), (4, "J. J. Reed"), (5, "刘慈欣"), (6, "Cixin Liu")] {
            rows.push(("authors", format!("({id},'{name}',17)")));
        }
        rows.push(("series", "(1,'The North',2,1)".into()));
        rows.push(("series", "(2,'The North Universe',NULL,NULL)".into()));
        for (id, name) in [(3, "The Expanse"), (4, "Marrow Retold"), (5, "The Stone Chronicles"), (6, "Rook")] {
            rows.push(("series", format!("({id},'{name}',NULL,NULL)")));
        }
        for (id, name, kind, parent, series, number, date, lang) in TITLES {
            let (whole, part) = number.split_once('.').unwrap_or((number, ""));
            let or_null = |text: &str| if text.is_empty() { "NULL".to_string() } else { format!("'{text}'") };
            rows.push(("titles", format!("({id},'{name}','{kind}',{parent},{series},{},{},'{date}',{lang},NULL,'No')", or_null(whole), or_null(part))));
        }
        let wrote = |id: u32| match id {
            24 => vec![2],
            50 => vec![2, 3],
            51 => vec![4],
            60 => vec![5],
            61 => vec![6],
            78 | 82 => vec![1, 3],
            _ => vec![1],
        };
        rows.extend(TITLES.iter().flat_map(|t| wrote(t.0).into_iter().map(move |author| ("canonical_author", format!("({},{author},1)", t.0)))));
        rows.extend([(71, 1), (72, 1), (70, 2), (40, 2), (84, 3), (85, 3), (87, 2)].map(|(title, edition)| ("pub_content", format!("({title},{edition})"))));
        let known = Authors::default();
        assert!(known.file.set(Some(Mutex::new(Isfdb::of_dump(&dump_of(&rows))))).is_ok());
        known
    }

    fn found(known: &Authors, title: &str, author: &str) -> Vec<Value> {
        known.records(&known.index(&[author.to_string()]), &[author.to_string()], &[title.to_string()])
    }

    #[test]
    fn a_book_under_its_other_title() {
        let known = authors();
        let records = found(&known, "The golden compass", "Vale, Ada");
        assert_eq!(records.len(), 2);
        assert_eq!(
            records[0],
            json!({
                "id": "11", "work": "10", "title": "The Golden Compass", "authors": ["Ada Vale"], "date": "1996-04-00", "type": "NOVEL", "language": "English", "variant_of": "Northern Lights",
                // the second novel and itself; no story, omnibus, guide, sequel by another, nor book given up
                "series": "The North", "series_number": "1", "series_count": 2,
                // out in the order of the years, those of one year in ISFDB's: the numbered first
                "saga": [{ "name": "The North Universe", "position": 3, "total": 5 }],
            })
        );
        // the first publication, and the other title once; neither a translation nor one never out
        assert_eq!(
            known.title_variants(&records),
            json!({ "canonical": { "title": "Northern Lights", "date": "1995-07-00", "id": "10" }, "variants": [{ "year": "1996", "title": "The Golden Compass" }] })
        );
        // a translation says the work it is of, and nothing of its English titles
        let french = found(&known, "Les Royaumes du Nord", "Ada Vale");
        assert_eq!((french.len(), &french[0]["language"], &french[0]["variant_of"]), (1, &json!("fr"), &json!("Northern Lights")));
        assert_eq!(known.title_variants(&french), json!({}));
    }

    #[test]
    fn a_book_in_no_series_and_one_known_in_part() {
        let known = authors();
        // the novel before the translation; the story of the same name came out in a magazine alone
        let records = found(&known, "Lowball", "Ada Vale");
        assert_eq!(records.iter().map(|r| r["id"].as_str().unwrap()).collect::<Vec<_>>(), ["41", "42"]);
        assert!(records[0].get("series").is_none() && records[0]["variant_of"].is_null());
        let ids = |title: &str| found(&known, title, "Ada Vale").iter().map(|r| r["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!((ids("Lost in a Magazine"), ids("Alone")), (vec![], vec!["71".to_string()]));
        // one title alone that ends or begins so; not several
        assert_eq!((ids("Knife"), ids("Royaumes du nord"), ids("The"), ids("North")), (vec!["20".to_string()], vec!["12".to_string()], vec![], vec![]));
        assert_eq!((ids("Omens"), ids("The Rest")), (vec!["95".to_string()], vec!["97".to_string(), "98".to_string()]));
        assert_eq!(found(&known, "No Day Known", "Ada Vale")[0]["date"], Value::Null);
        assert!(known.index(&["Ada Vale".into()]).knows("lowball") && !known.index(&["Ada Vale".into()]).knows("leviathan"));
    }

    #[test]
    fn a_classic_is_not_what_was_made_of_it() {
        let known = authors();
        let of = |records: Vec<Value>| records.iter().map(|r| r["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        // neither the one with another author, nor the one that came out long after
        let marrow = found(&known, "Marrow", "Ada Vale");
        assert_eq!((&marrow[0]["authors"], &marrow[0]["variant_of"], marrow.len()), (&json!(["Ada Vale"]), &json!("Marrow; or, The Late Doctor"), 1));
        assert_eq!(known.title_variants(&marrow)["canonical"]["date"], json!("1818-01-01"));
        // the retelling itself, when the book says who retold it
        let both = ["Ada Vale".to_string(), "Elm, Cy".to_string()];
        assert_eq!(of(known.records(&known.index(&both), &both, &["Marrow".into()])), ["82"]);
        assert_eq!(of(found(&known, "The Clock", "Ada Vale")), ["84"]);
        // a story the file does not have is not the collection that begins with its name
        assert_eq!((of(found(&known, "Buy Saturn", "Ada Vale")), of(found(&known, "Buy Saturn and Other Stories", "Ada Vale"))), (vec![], vec!["88".to_string()]));
    }

    #[test]
    fn short_pieces_that_are_volumes_make_a_series() {
        let known = authors();
        let books = |title: &str| found(&known, title, "Ada Vale")[0]["series_count"].clone();
        assert_eq!((books("The Stone Chronicles"), books("Rook")), (json!(3), json!(1)));
    }

    #[test]
    fn a_book_keeps_the_name_it_came_out_under() {
        let known = authors();
        let by = |author: &str| {
            let records = found(&known, "Leviathan", author);
            assert_eq!(records.len(), 1, "{author}: {records:?}");
            records[0].clone()
        };
        // under the pen name: that name, and the date of the first publication
        let reed = by("J.J. Reed");
        assert_eq!((&reed["authors"], &reed["id"], &reed["date"], &reed["variant_of"]), (&json!(["J. J. Reed"]), &json!("50"), &json!("2011-06-02"), &Value::Null));
        assert_eq!((&reed["series"], &reed["series_number"], &reed["series_count"]), (&json!("The Expanse"), &json!("1.5"), &json!(1)));
        assert_eq!(by("Cy Elm")["authors"], json!(["Ben Oak", "Cy Elm"]));
        // under the name of one of its two writers, or of both
        let song = |authors: &[String]| {
            let records = known.records(&known.index(authors), authors, &["Mirror Song".into()]);
            assert_eq!((records.len(), &records[0]["id"], &records[0]["variant_of"]), (1, &json!("78"), &Value::Null));
            records[0]["authors"].clone()
        };
        assert_eq!((song(&["Ada Vale".into()]), song(&["Ada Vale".into(), "Cy Elm".into()])), (json!(["Ada Vale"]), json!(["Ada Vale", "Cy Elm"])));
        // a translation into English under a name written otherwise
        let liu = &found(&known, "The Three-Body Problem", "Cixin Liu")[0];
        assert_eq!((&liu["authors"], &liu["variant_of"], &liu["language"]), (&json!(["Cixin Liu"]), &json!("三体"), &json!("English")));
        assert_eq!(known.title_variants(std::slice::from_ref(liu)), json!({ "canonical": { "title": "三体", "date": "2006-00-00", "id": "60" }, "variants": [] }));
    }

    #[test]
    fn a_book_isfdb_does_not_have_is_not_one_it_could_not_be_asked_about() {
        let known = authors();
        assert!(found(&known, "Northern Lights", "Nobody Here").is_empty() && found(&known, "Another Book", "Ada Vale").is_empty() && found(&known, "", "").is_empty());
        // the first of the authors it knows
        assert_eq!(
            {
                let both = ["Nobody Here".to_string(), "Ada Vale".to_string()];
                known.records(&known.index(&both), &both, &["Northern Lights".into()]).len()
            },
            1
        );
        // no file yet: each book says that it was not read
        let none = Authors::default();
        assert_eq!(found(&none, "Northern Lights", "Ada Vale"), [json!({ "error": "no file of ISFDB's" })]);
        assert_eq!(none.title_variants(&found(&none, "Northern Lights", "Ada Vale")), json!({}));
    }
}
