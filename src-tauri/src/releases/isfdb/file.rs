//! The part of ISFDB Armarius works from: one file, made from the backup ISFDB publishes of its
//! database (`backup`), published on armarius.app and kept in the data folder.
//!
//! ISFDB's pages are not asked: since 2026-12-24 every one of them is behind a check that a person
//! is there, against the programs that had made the site unusable. Its backups are what it gives to
//! programs. The data is ISFDB's, under CC BY 4.0.

use super::{Entry, Node, When, author_name, letters, name_key};
use crate::error::{AppError, AppResult};
use crate::faults;
use crate::net::{Client, fetch_to};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

/// The form of the file. Another form is published beside the earlier ones, under its own number: an
/// Armarius that reads this one goes on finding it.
pub const VERSION: i64 = 1;
/// Where it is published.
const AT: &str = "https://armarius.app/releases/isfdb/";
/// A newer file is looked for once a day at most.
const EVERY: Duration = Duration::from_secs(24 * 3600);
/// The most the file may weigh, packed and unpacked (25 and 51 MB on 2026-12-26).
const MOST_PACKED: u64 = 64 << 20;
const MOST_UNPACKED: u64 = 256 << 20;
/// The name of the database in the packed file.
pub const INSIDE: &str = "series.db";

/// `kind` of a title.
pub const KINDS: [(&str, Option<&str>); 6] = [("NOVEL", None), ("OMNIBUS", Some("O")), ("COLLECTION", Some("C")), ("ANTHOLOGY", Some("A")), ("SHORTFICTION", Some("SF")), ("NONFICTION", Some("NF"))];
pub const SHORT: i64 = 4;
pub const GRAPHIC: i64 = 100;

/// `title.date` is year, month and day as one number (20261226), 0 for what is not known.
/// `title.parent` is the work a title is another title of; `series` and `number` are the work's.
/// `wrote` is said of a work, by the writer's own name; `credited` of a title that came out under
/// another ("Leviathan Wakes", by James S. A. Corey, a work of two writers). `holds` is said of an
/// omnibus: the works in it.
pub const SCHEMA: &str = "
    create table about(name text primary key, value text) without rowid;
    create table series(id integer primary key, name text not null, key text not null, parent integer, place integer);
    create table title(id integer primary key, name text not null, parent integer, series integer, number real, date integer not null, kind integer not null, lang text);
    create table author(id integer primary key, name text not null, key text not null, lang text);
    create table pen(key text, author integer, primary key(key, author)) without rowid;
    create table wrote(author integer, title integer, primary key(author, title)) without rowid;
    create table credited(author integer, title integer, primary key(author, title)) without rowid;
    create table holds(omnibus integer, title integer, primary key(omnibus, title)) without rowid;";
pub const INDEXES: &str = "
    create index title_series on title(series) where series is not null;
    create index title_parent on title(parent) where parent is not null;
    create index series_parent on series(parent) where parent is not null;
    create index author_key on author(key);
    create index wrote_title on wrote(title);
    create index credited_title on credited(title);";

/// What is published beside the file, to say which one is the last.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Announced {
    /// The day of ISFDB's backup it was made from ("2026-12-26").
    pub date: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Where a form of the file is announced, and the file of a day.
pub fn announcement() -> String {
    format!("v{VERSION}.json")
}

pub fn packed_name(date: &str) -> String {
    format!("series-v{VERSION}-{date}.zip")
}

fn kept_name(date: &str) -> String {
    format!("series-v{VERSION}-{date}.db")
}

pub fn is_a_day(date: &str) -> bool {
    date.len() == 10 && date.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() })
}

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::new("source", format!("isfdb: {e}"))
}

/// The file, open.
pub struct Isfdb {
    pub(super) db: Connection,
    /// In a test, authors whose series are those of a page of ISFDB's.
    #[cfg(test)]
    pages: Vec<(String, Vec<Node>)>,
}

impl Isfdb {
    pub fn open(path: &Path) -> AppResult<Isfdb> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(failed)?;
        Isfdb::of(db)
    }

    /// (a file that came from elsewhere: nothing in its schema is run)
    pub(super) fn of(db: Connection) -> AppResult<Isfdb> {
        db.execute_batch("pragma trusted_schema = off; pragma cell_size_check = on;").map_err(failed)?;
        let version: String = db.query_row("select value from about where name = 'version'", [], |row| row.get(0)).map_err(failed)?;
        if version != VERSION.to_string() {
            return Err(failed(format!("a file of version {version}")));
        }
        // (the first files made, never published, had no such table)
        db.prepare("select author from credited").map_err(failed)?;
        Ok(Isfdb {
            db,
            #[cfg(test)]
            pages: Vec::new(),
        })
    }

    /// An empty file, but for these authors: their series are read from pages ISFDB answered.
    #[cfg(test)]
    pub fn of_pages(pages: &[(&str, &[u8])]) -> Isfdb {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(&format!("{SCHEMA} insert into about values('version', '{VERSION}');")).unwrap();
        Isfdb { pages: pages.iter().map(|(author, html)| (author.to_string(), super::pages::parse(&super::pages::decode(html)))).collect(), ..Isfdb::of(db).unwrap() }
    }

    /// The file made from this dump.
    #[cfg(test)]
    pub fn of_dump(dump: &str) -> Isfdb {
        let mut db = Connection::open_in_memory().unwrap();
        super::backup::make(dump.as_bytes(), &mut db, "2026-12-26").unwrap();
        Isfdb::of(db).unwrap()
    }

    /// The one kept in this data folder, whatever its day.
    pub fn kept(data: &Path) -> Option<Isfdb> {
        kept_files(&folder(data)).into_iter().rev().find_map(|(_, path)| Isfdb::open(&path).ok())
    }

    /// The one kept, after a look, once a day, at whether a newer one is published. None when there
    /// is none yet: the other sources do without it.
    pub fn brought(data: &Path, cancel: &AtomicBool) -> Option<Isfdb> {
        // one look at a time for a data folder, where two would write the same files; another
        // folder's does not wait for it, which may last as long as the site takes to answer
        static ONE: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner()).entry(data.to_path_buf()).or_default().clone();
        let _one = one.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(error) = bring(data, cancel) {
            faults::note_error("isfdb", &error);
        }
        Isfdb::kept(data)
    }

    /// The series an author wrote in, as a tree from the outermost: each with their own titles
    /// alone. None for an author ISFDB does not know. For a pen name with no work of its own, those
    /// of the writer behind it ("Sandy Mitchell", Alex Stewart).
    pub(super) fn author(&self, name: &str) -> AppResult<Vec<Node>> {
        #[cfg(test)]
        if let Some((_, page)) = self.pages.iter().find(|(author, _)| author == name) {
            return Ok(page.clone());
        }
        self.read_author(&letters(&author_name(name))).map_err(failed)
    }

    fn read_author(&self, key: &str) -> rusqlite::Result<Vec<Node>> {
        if key.is_empty() {
            return Ok(Vec::new());
        }
        let of = |sql: &str| self.db.prepare_cached(sql)?.query_row([key], |row| row.get::<_, i64>(0)).optional();
        // (two authors of one name: the one who wrote the most)
        const MOST: &str = "join wrote on wrote.author = author.id join title on title.id = wrote.title and title.series is not null";
        let found = match of(&format!("select author.id from author {MOST} where author.key = ? group by author.id order by count(*) desc, author.id limit 1"))? {
            Some(found) => Some(found),
            None => of(&format!("select author.id from pen join author on author.id = pen.author {MOST} where pen.key = ? group by author.id order by count(*) desc, author.id limit 1"))?,
        };
        let Some(id) = found else { return Ok(Vec::new()) };
        let mut titles = self.db.prepare_cached(&format!("select {TITLE} from wrote join title t on t.id = wrote.title where wrote.author = ? and t.series is not null order by {ORDER}"))?;
        let rows = titles.query_map([id], title)?.collect::<Result<Vec<_>, _>>()?;
        let mut entries: HashMap<i64, Vec<Entry>> = HashMap::new();
        for row in rows {
            let series = row.series;
            entries.entry(series).or_default().push(self.entry(row, false)?);
        }
        // the series they are in, up to the outermost
        let mut known: BTreeMap<i64, Series> = BTreeMap::new();
        let mut to_read: Vec<i64> = entries.keys().copied().collect();
        while let Some(id) = to_read.pop() {
            if !known.contains_key(&id)
                && let Some(series) = self.db.prepare_cached("select id, name, parent, place from series where id = ?")?.query_row([id], Series::read).optional()?
            {
                to_read.extend(series.parent);
                known.insert(id, series);
            }
        }
        Ok(tree(known, entries, None))
    }

    /// A series and its sub-series, with the titles of every author.
    pub(super) fn series(&self, id: &str) -> AppResult<Vec<Node>> {
        self.read_series(id.parse().unwrap_or_default()).map_err(failed)
    }

    fn read_series(&self, id: i64) -> rusqlite::Result<Vec<Node>> {
        const INSIDE: &str = "with recursive inside(id) as (select ?1 union select series.id from series join inside on series.parent = inside.id)";
        let mut all = self.db.prepare_cached(&format!("{INSIDE} select id, name, parent, place from series where id in inside"))?;
        let known: BTreeMap<i64, Series> = all.query_map([id], Series::read)?.map(|row| row.map(|series| (series.id, series))).collect::<Result<_, _>>()?;
        let mut titles = self.db.prepare_cached(&format!("{INSIDE} select {TITLE} from title t where t.series in inside order by {ORDER}"))?;
        let rows = titles.query_map([id], title)?.collect::<Result<Vec<_>, _>>()?;
        let mut entries: HashMap<i64, Vec<Entry>> = HashMap::new();
        for row in rows {
            let series = row.series;
            entries.entry(series).or_default().push(self.entry(row, true)?);
        }
        Ok(tree(known, entries, Some(id)))
    }

    /// The series whose name holds this one: (number, name).
    pub(super) fn named(&self, name: &str) -> AppResult<Vec<(String, String)>> {
        self.read_named(&name_key(name)).map_err(failed)
    }

    fn read_named(&self, key: &str) -> rusqlite::Result<Vec<(String, String)>> {
        if key.is_empty() {
            return Ok(Vec::new());
        }
        let mut found = self.db.prepare_cached("select id, name from series where instr(key, ?) > 0 order by id")?;
        found.query_map([key], |row| Ok((row.get::<_, i64>(0)?.to_string(), row.get(1)?)))?.collect()
    }

    fn entry(&self, row: Title, with_authors: bool) -> rusqlite::Result<Entry> {
        let mut writers = self.db.prepare_cached("select name, lang from wrote join author on author.id = wrote.author where wrote.title = ? order by wrote.author")?;
        let writers: Vec<(String, Option<String>)> = writers.query_map([row.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        // a book in its author's own language is the work; in another, it came out only there
        let elsewhere = row.lang.is_some() && !writers.iter().any(|(_, lang)| lang.is_none() || *lang == row.lang);
        // (the same title under a pen name is no other title)
        let mut others = self.db.prepare_cached("select name, lang from title where parent = ?1 and not (lang is ?2 and name = ?3) order by lang is not ?2, date, name")?;
        let others = others
            .query_map((row.id, &row.lang, &row.name), |r| Ok((r.get::<_, Option<String>>(1)?, r.get::<_, String>(0)?)))?
            .map(|other| other.map(|(lang, name)| (lang.filter(|lang| Some(lang) != row.lang.as_ref()), name)))
            .collect::<Result<_, _>>()?;
        let kind = if row.kind == GRAPHIC { Some("graphic format") } else { KINDS.get(row.kind as usize).and_then(|(_, kind)| *kind) };
        let holds = if kind == Some("O") {
            self.db.prepare_cached("select title from holds where omnibus = ? order by title")?.query_map([row.id], |r| Ok(r.get::<_, i64>(0)?.to_string()))?.collect::<Result<_, _>>()?
        } else {
            Vec::new()
        };
        Ok(Entry {
            id: row.id.to_string(),
            number: row.number,
            title: row.name,
            when: match row.date / 10_000 {
                8888 => When::Unpublished,
                9999 => When::Forthcoming,
                year if year > 0 && year < 8888 => When::Year(year as i32),
                _ => When::Unknown,
            },
            day: ((row.date / 100 % 100) as u32, (row.date % 100) as u32),
            kind: kind.map(str::to_string),
            holds,
            authors: if with_authors { writers.into_iter().map(|(name, _)| name).collect() } else { Vec::new() },
            others,
            language: row.lang.filter(|_| elsewhere),
        })
    }
}

const TITLE: &str = "t.id, t.name, t.series, t.number, t.date, t.kind, t.lang";
/// As ISFDB's pages: what is not numbered first, then by number, then by date.
const ORDER: &str = "t.number is not null, t.number, t.date, t.name";

struct Title {
    id: i64,
    name: String,
    series: i64,
    number: Option<f64>,
    date: i64,
    kind: i64,
    lang: Option<String>,
}

fn title(row: &Row) -> rusqlite::Result<Title> {
    Ok(Title { id: row.get(0)?, name: row.get(1)?, series: row.get(2)?, number: row.get(3)?, date: row.get(4)?, kind: row.get(5)?, lang: row.get(6)? })
}

struct Series {
    id: i64,
    name: String,
    parent: Option<i64>,
    place: Option<f64>,
}

impl Series {
    fn read(row: &Row) -> rusqlite::Result<Series> {
        Ok(Series { id: row.get(0)?, name: row.get(1)?, parent: row.get(2)?, place: row.get(3)? })
    }
}

/// These series as trees, from `root` or from those that are in none. (Were two series inside one
/// another, neither would be reached, nor turned round.)
fn tree(known: BTreeMap<i64, Series>, mut entries: HashMap<i64, Vec<Entry>>, root: Option<i64>) -> Vec<Node> {
    let mut inside: HashMap<i64, Vec<&Series>> = HashMap::new();
    let mut roots: Vec<&Series> = Vec::new();
    for series in known.values() {
        match series.parent.filter(|parent| root != Some(series.id) && known.contains_key(parent)) {
            Some(parent) => inside.entry(parent).or_default().push(series),
            None => roots.push(series),
        }
    }
    let in_order =
        |a: &&Series, b: &&Series| (a.place.is_some(), a.place.unwrap_or_default()).partial_cmp(&(b.place.is_some(), b.place.unwrap_or_default())).unwrap().then_with(|| a.name.cmp(&b.name));
    inside.values_mut().for_each(|list| list.sort_by(in_order));
    roots.sort_by(in_order);
    fn node(series: &Series, inside: &HashMap<i64, Vec<&Series>>, entries: &mut HashMap<i64, Vec<Entry>>) -> Node {
        Node {
            id: series.id.to_string(),
            name: series.name.clone(),
            number: series.place,
            entries: entries.remove(&series.id).unwrap_or_default(),
            children: inside.get(&series.id).into_iter().flatten().map(|child| node(child, inside, entries)).collect(),
        }
    }
    roots.into_iter().filter(|series| root.is_none_or(|root| root == series.id)).map(|series| node(series, &inside, &mut entries)).collect()
}

/// The pages of ISFDB, which a reader opens.
const BASE: &str = "https://www.isfdb.org/cgi-bin/";

/// The address of a series and of a title at ISFDB, for a reader who wants to see for themselves.
pub(super) fn series_url(id: &str) -> String {
    format!("{BASE}pe.cgi?{id}")
}

pub(super) fn title_url(id: &str) -> String {
    format!("{BASE}title.cgi?{id}")
}

// ---------------------------------------------------------------- Bringing it

fn folder(data: &Path) -> PathBuf {
    data.join("isfdb")
}

/// The files kept, the oldest first: (day, path).
fn kept_files(folder: &Path) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let date = name.strip_prefix(&format!("series-v{VERSION}-"))?.strip_suffix(".db")?.to_string();
            is_a_day(&date).then(|| (date, file.path()))
        })
        .collect();
    found.sort();
    found
}

/// Looks whether a newer file is published, and brings it. Nothing is kept of one that did not
/// come whole.
fn bring(data: &Path, cancel: &AtomicBool) -> AppResult<()> {
    let folder = folder(data);
    let looked = folder.join("looked");
    if fs::metadata(&looked).and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|since| since < EVERY) {
        return Ok(());
    }
    fs::create_dir_all(&folder)?;
    let client = Client::<&'static str>::new(Duration::from_secs(30), None);
    let (status, body) = client.get("isfdb", &format!("{AT}{}", announcement()), &[], 1 << 16).map_err(failed)?;
    let kept = kept_files(&folder);
    match status {
        200 => {
            let last: Announced = serde_json::from_slice(&body).map_err(failed)?;
            if !is_a_day(&last.date) || last.bytes > MOST_PACKED {
                return Err(failed("an announcement that cannot be right"));
            }
            if kept.last().is_none_or(|(date, path)| *date < last.date || Isfdb::open(path).is_err()) {
                install(&folder, &last, cancel)?;
            }
        }
        // none is published
        404 => {}
        status => return Err(failed(format!("HTTP {status}"))),
    }
    fs::write(&looked, "")?;
    // what is of no use any more: the files before the last (one still being read goes another
    // day), and the authors' pages earlier versions kept
    let kept = kept_files(&folder);
    let before = kept.iter().take(kept.len().saturating_sub(1)).map(|(_, path)| path.clone());
    let pages = fs::read_dir(&folder)?.flatten().filter(|f| f.file_name().to_str().is_some_and(|n| n.starts_with("author-") && n.ends_with(".html"))).map(|f| f.path());
    for file in before.chain(pages) {
        let _ = fs::remove_file(file);
    }
    Ok(())
}

fn install(folder: &Path, last: &Announced, cancel: &AtomicBool) -> AppResult<()> {
    let packed = folder.join("series.zip.part");
    let unpacked = folder.join("series.db.part");
    let outcome = (|| {
        fetch_to(&format!("{AT}{}", packed_name(&last.date)), last.bytes, &packed, "source", cancel, &|_, _| {})?;
        let sha256: String = Sha256::digest(fs::read(&packed)?).iter().map(|byte| format!("{byte:02x}")).collect();
        if sha256 != last.sha256 {
            return Err(failed("not the file announced"));
        }
        let mut archive = zip::ZipArchive::new(fs::File::open(&packed)?).map_err(failed)?;
        let mut inside = archive.by_name(INSIDE).map_err(failed)?.take(MOST_UNPACKED);
        std::io::copy(&mut inside, &mut fs::File::create(&unpacked)?)?;
        Isfdb::open(&unpacked)?;
        fs::rename(&unpacked, folder.join(kept_name(&last.date)))?;
        Ok(())
    })();
    let _ = fs::remove_file(&packed);
    let _ = fs::remove_file(&unpacked);
    outcome
}

/// The distinct series and titles of a file, to say what it holds (the tool that makes it).
pub fn counts(path: &Path) -> AppResult<Vec<(&'static str, i64)>> {
    let file = Isfdb::open(path)?;
    ["series", "title", "author", "pen", "credited", "holds"]
        .into_iter()
        .map(|table| Ok((table, file.db.query_row(&format!("select count(*) from {table}"), [], |row| row.get(0)).map_err(failed)?)))
        .collect()
}

/// A file made from this dump, in this data folder, as if it had been brought a moment ago.
#[cfg(test)]
pub(crate) fn keep_for_a_test(data: &Path, dump: &str) {
    fs::create_dir_all(folder(data)).unwrap();
    let mut db = Connection::open(folder(data).join(kept_name("2026-12-26"))).unwrap();
    super::backup::make(dump.as_bytes(), &mut db, "2026-12-26").unwrap();
    fs::write(folder(data).join("looked"), "").unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::testing::stand_in_for_the_internet;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::Arc;

    const TWO_SERIES: &str = include_str!("../isfdb_pages/two_series.sql");

    fn titles(node: &Node) -> Vec<&str> {
        node.entries.iter().map(|e| e.title.as_str()).collect()
    }

    #[test]
    fn an_authors_series_and_a_whole_one() {
        let file = Isfdb::of_dump(TWO_SERIES);
        // under the series that hold it, each author's own titles
        let roots = file.author("Abnett, Dan").unwrap();
        let [universe] = roots.as_slice() else { panic!("{roots:?}") };
        let darkblade = &universe.children[0].children[0];
        assert_eq!((universe.name.as_str(), darkblade.id.as_str(), darkblade.name.as_str()), ("Warhammer Universe", "12037", "The Chronicles of Malus Darkblade"));
        assert!(titles(darkblade).contains(&"Warpsword") && !titles(darkblade).contains(&"Deathblade"));
        let whole = file.series("12037").unwrap();
        assert_eq!((whole.len(), whole[0].name.as_str(), whole[0].entries.len()), (1, "The Chronicles of Malus Darkblade", 11));
        let last = whole[0].entries.last().unwrap();
        assert_eq!((last.title.as_str(), last.number, last.when.clone(), last.day, last.authors.clone()), ("Deathblade", Some(6.0), When::Year(2015), (1, 15), vec!["C. L. Werner".to_string()]));
        // the world around it is read with all it holds
        assert_eq!(file.series("12119").unwrap()[0].children[0].children[0].entries.len(), 11);
        // a pen name with no series of its own is the writer behind it, however it is spaced
        for name in ["James S.A. Corey", "M. L. N. Hanover", "daniel abraham"] {
            let roots = file.author(name).unwrap();
            assert_eq!(roots.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["The Long Price Quartet"], "{name}");
        }
        let long_price = file.author("Daniel Abraham").unwrap();
        let seasons = long_price[0].entries.iter().find(|e| e.title == "Seasons of War").unwrap();
        assert_eq!((seasons.kind.as_deref(), seasons.holds.join(" "), seasons.others.clone()), (Some("O"), "829462 958059".to_string(), vec![(None, "The Price of War".to_string())]));
        let summer = long_price[0].entries.iter().find(|e| e.title == "A Shadow in Summer").unwrap();
        assert!(summer.language.is_none() && summer.others.contains(&(Some("de".into()), "Sommer der Zwietracht".into())), "{:?}", summer.others);
        for nobody in ["Nobody At All", "", "&"] {
            assert!(file.author(nobody).unwrap().is_empty(), "{nobody}");
        }
        assert!(file.series("1").unwrap().is_empty() && file.series("x").unwrap().is_empty());
        assert_eq!(file.named("Malus Darkblade").unwrap(), [("12037".to_string(), "The Chronicles of Malus Darkblade".to_string())]);
        assert!(file.named("%").unwrap().is_empty() && file.named("").unwrap().is_empty());
    }

    /// What is in the file for the organizing alone changes nothing of an author's series.
    #[test]
    fn a_book_in_no_series_and_a_pen_name_change_no_series() {
        let whole = Isfdb::of_dump(TWO_SERIES);
        // the pen name has a book of its own, in no series, and the first volume came out under it
        let dump = TWO_SERIES.replace(
            "INSERT INTO `titles` VALUES ",
            "INSERT INTO `titles` VALUES (7,'Alone',NULL,NULL,NULL,NULL,NULL,'2011-00-00',NULL,'NOVEL',NULL,NULL,0,NULL,NULL,NULL,17,NULL,NULL,'No',NULL,NULL,NULL),(8,'A Shadow in Summer',NULL,NULL,NULL,NULL,NULL,'2012-00-00',NULL,'NOVEL',NULL,NULL,180822,NULL,NULL,NULL,17,NULL,NULL,'No',NULL,NULL,NULL),",
        );
        let pen: u32 = dump.split_once(",'M. L. N. Hanover'").and_then(|(before, _)| before.rsplit('(').next()?.parse().ok()).unwrap();
        let dump = dump.replace("INSERT INTO `canonical_author` VALUES ", &format!("INSERT INTO `canonical_author` VALUES (NULL,7,{pen},1),(NULL,8,{pen},1),"));
        let wider = Isfdb::of_dump(&dump);
        for name in ["Daniel Abraham", "M. L. N. Hanover"] {
            assert_eq!(format!("{:?}", wider.author(name).unwrap()), format!("{:?}", whole.author(name).unwrap()), "{name}");
        }
        assert_eq!(wider.titles_by("M. L. N. Hanover").unwrap().iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Alone", "A Shadow in Summer"]);
    }

    /// A book ISFDB has in another language than its author's came out there alone.
    #[test]
    fn a_book_out_in_translation_alone_says_its_language() {
        let dump = TWO_SERIES.replace(
            "INSERT INTO `titles` VALUES ",
            "INSERT INTO `titles` VALUES (7,'Der lange Preis',NULL,NULL,NULL,11700,NULL,'2011-00-00',NULL,'OMNIBUS',NULL,NULL,0,NULL,NULL,NULL,26,NULL,NULL,'No',NULL,NULL,'1-4'),",
        );
        let dump = dump.replace("INSERT INTO `canonical_author` VALUES ", "INSERT INTO `canonical_author` VALUES (NULL,7,10297,1),");
        let roots = Isfdb::of_dump(&dump).author("Daniel Abraham").unwrap();
        let german = roots[0].entries.iter().find(|e| e.id == "7").unwrap();
        assert_eq!((german.language.as_deref(), german.holds.len()), (Some("de"), 4));
    }

    /// What the website holds, by path, and what it was asked.
    type Held = (HashMap<String, Vec<u8>>, Vec<String>);

    #[derive(Clone, Default)]
    struct Site(Arc<Mutex<Held>>);

    impl Site {
        fn serve(&self) -> String {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let at = format!("http://{}", listener.local_addr().unwrap());
            let site = self.clone();
            std::thread::spawn(move || {
                for mut stream in listener.incoming().flatten() {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let (mut line, mut header) = (String::new(), String::new());
                    let _ = reader.read_line(&mut line);
                    while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
                        header.clear();
                    }
                    let path = line.split(' ').nth(1).unwrap_or("").trim_start_matches("/armarius.app/releases/isfdb/").to_string();
                    let mut held = site.0.lock().unwrap();
                    held.1.push(path.clone());
                    let (status, body) = held.0.get(&path).map_or((404, Vec::new()), |body| (200, body.clone()));
                    let _ = write!(stream, "HTTP/1.1 {status} Answer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = stream.write_all(&body);
                }
            });
            at
        }

        /// A file of this day, and its announcement.
        fn publish(&self, day: &str, scratch: &Path) {
            let made = scratch.join("made.db");
            let _ = fs::remove_file(&made);
            super::super::backup::make(TWO_SERIES.as_bytes(), &mut Connection::open(&made).unwrap(), day).unwrap();
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            zip.start_file(INSIDE, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(&fs::read(&made).unwrap()).unwrap();
            let packed = zip.finish().unwrap().into_inner();
            let said = Announced { date: day.into(), bytes: packed.len() as u64, sha256: Sha256::digest(&packed).iter().map(|b| format!("{b:02x}")).collect() };
            self.put(&packed_name(day), packed);
            self.put(&announcement(), serde_json::to_vec(&said).unwrap());
        }

        fn put(&self, path: &str, body: Vec<u8>) {
            self.0.lock().unwrap().0.insert(path.into(), body);
        }

        fn asked(&self) -> Vec<String> {
            std::mem::take(&mut self.0.lock().unwrap().1)
        }
    }

    #[test]
    fn the_file_is_brought_once_and_replaced_by_a_newer_one() {
        let scratch = std::env::temp_dir().join(format!("armarius-isfdb-brought-{}", std::process::id()));
        let _ = fs::remove_dir_all(&scratch);
        let data = scratch.join("data");
        fs::create_dir_all(&data).unwrap();
        let site = Site::default();
        let _standing = stand_in_for_the_internet(&site.serve());
        let brought = || Isfdb::brought(&data, &AtomicBool::new(false)).is_some();
        let kept = || {
            let mut names: Vec<String> = fs::read_dir(folder(&data)).unwrap().flatten().map(|f| f.file_name().into_string().unwrap()).collect();
            names.sort();
            names
        };
        let a_day_later = || fs::remove_file(folder(&data).join("looked")).unwrap();

        // none is published: no ISFDB, and it is not looked for again that day
        assert!(!brought() && !brought());
        assert_eq!(site.asked(), ["v1.json"]);
        // the first, with what an earlier Armarius left there
        a_day_later();
        fs::write(folder(&data).join("author-0123456789abcdef.html"), "a page").unwrap();
        site.publish("2026-12-26", &scratch);
        assert!(brought() && brought());
        assert_eq!(site.asked(), ["v1.json", "series-v1-2026-12-26.zip"]);
        assert_eq!(kept(), ["looked", "series-v1-2026-12-26.db"]);
        // no newer one: nothing is downloaded
        a_day_later();
        assert!(brought());
        assert_eq!(site.asked(), ["v1.json"]);
        // a newer one that is not what was announced: the one kept stays, and is tried again
        a_day_later();
        site.publish("2027-01-30", &scratch);
        let good = site.0.lock().unwrap().0["series-v1-2027-01-30.zip"].clone();
        let mut bad = good.clone();
        bad[200] ^= 1;
        site.put("series-v1-2027-01-30.zip", bad);
        assert!(brought());
        assert_eq!(kept(), ["series-v1-2026-12-26.db"]);
        site.put("series-v1-2027-01-30.zip", good);
        assert!(brought());
        assert_eq!(kept(), ["looked", "series-v1-2027-01-30.db"]);
        // an announcement that names a path, a weight nobody would send, something else, or a wait stopped
        for said in [r#"{"date":"../../../x","bytes":1,"sha256":""}"#, r#"{"date":"2028-01-01","bytes":99999999999,"sha256":""}"#, "<html>"] {
            a_day_later();
            site.asked();
            site.put("v1.json", said.into());
            assert!(brought(), "{said}");
            assert_eq!(site.asked(), ["v1.json"], "{said}");
            fs::write(folder(&data).join("looked"), "").unwrap();
        }
        a_day_later();
        site.publish("2028-01-01", &scratch);
        assert!(Isfdb::brought(&data, &AtomicBool::new(true)).is_some());
        assert_eq!(kept(), ["series-v1-2027-01-30.db"]);
        fs::remove_dir_all(&scratch).unwrap();
    }

    /// A look for one data folder does not wait for another's, whose site holds its answer.
    #[test]
    fn a_look_does_not_wait_for_another_data_folders() {
        let scratch = std::env::temp_dir().join(format!("armarius-isfdb-two-{}", std::process::id()));
        let _ = fs::remove_dir_all(&scratch);
        let (slow, quick) = (scratch.join("slow"), scratch.join("quick"));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let holding = format!("http://{}", listener.local_addr().unwrap());
        let (asked, was_asked) = std::sync::mpsc::channel();
        let (let_go, held) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            asked.send(()).unwrap();
            let _ = held.recv();
            drop(stream);
        });
        let waiting = std::thread::spawn(move || {
            let _standing = stand_in_for_the_internet(&holding);
            Isfdb::brought(&slow, &AtomicBool::new(false)).is_some()
        });
        was_asked.recv().unwrap();
        let _standing = stand_in_for_the_internet(&Site::default().serve());
        let from = std::time::Instant::now();
        assert!(Isfdb::brought(&quick, &AtomicBool::new(false)).is_none());
        assert!(from.elapsed() < Duration::from_secs(5), "{:?}", from.elapsed());
        let_go.send(()).unwrap();
        assert!(!waiting.join().unwrap());
        fs::remove_dir_all(&scratch).unwrap();
    }

    /// Two looks for one data folder go one after the other: the second asks nothing before the
    /// first has ended.
    #[test]
    fn two_looks_for_one_data_folder_go_one_after_the_other() {
        let scratch = std::env::temp_dir().join(format!("armarius-isfdb-one-{}", std::process::id()));
        let _ = fs::remove_dir_all(&scratch);
        let data = scratch.join("data");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let holding = format!("http://{}", listener.local_addr().unwrap());
        let (asked, was_asked) = std::sync::mpsc::channel();
        // the requests held, until none is any more
        let held: Arc<Mutex<Option<Vec<std::net::TcpStream>>>> = Arc::new(Mutex::new(Some(Vec::new())));
        let holds = held.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if let Some(held) = holds.lock().unwrap().as_mut() {
                    held.push(stream);
                }
                if asked.send(()).is_err() {
                    break;
                }
            }
        });
        let look = || {
            let (data, holding) = (data.clone(), holding.clone());
            std::thread::spawn(move || {
                let _standing = stand_in_for_the_internet(&holding);
                Isfdb::brought(&data, &AtomicBool::new(false)).is_some()
            })
        };
        let first = look();
        was_asked.recv().unwrap();
        let second = look();
        assert!(was_asked.recv_timeout(Duration::from_millis(500)).is_err(), "the second asked while the first was held");
        *held.lock().unwrap() = None;
        // the first is refused, and only then does the second ask
        was_asked.recv_timeout(Duration::from_secs(20)).unwrap();
        assert!(!first.join().unwrap() && !second.join().unwrap());
        fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    fn a_file_of_another_form_or_damaged_is_not_read() {
        let folder = std::env::temp_dir().join(format!("armarius-isfdb-form-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        keep_for_a_test(&folder, TWO_SERIES);
        assert!(Isfdb::kept(&folder).is_some());
        let path = kept_files(&folder.join("isfdb"))[0].1.clone();
        Connection::open(&path).unwrap().execute("update about set value = '2' where name = 'version'", []).unwrap();
        assert!(Isfdb::kept(&folder).is_none());
        fs::write(&path, "not a database").unwrap();
        assert!(Isfdb::kept(&folder).is_none());
        fs::remove_dir_all(&folder).unwrap();
    }
}
