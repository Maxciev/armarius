//! Makes the file Armarius reads (`file`) from the backup ISFDB publishes of its database: a dump
//! of MySQL, 1.6 GB, of which seven tables are read and little is kept: the books, and the short pieces published by
//! themselves or in a series that has books; their other titles, their authors, the name each came
//! out under, and what each omnibus holds. Nothing of ISFDB's users or editors is read.
//!
//! Run by the maintainer (`examples/isfdb_file.rs`), never by the application.

use super::file::{GRAPHIC, INDEXES, KINDS, SCHEMA, SHORT, VERSION};
use super::{letters, name_key};
use crate::bookfile::language_short;
use crate::error::{AppError, AppResult};
use rusqlite::{Connection, params};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::BufRead;

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::new("source", format!("isfdb's backup: {e}"))
}

/// A value of a row, as the dump writes it: none for NULL.
type Value = Option<Vec<u8>>;

/// The rows of `INSERT INTO ... VALUES (1,'it\'s',NULL),(...);`, from the first bracket on.
fn rows(text: &[u8], mut each: impl FnMut(&[Value])) -> AppResult<()> {
    let mut at = 0;
    let mut row: Vec<Value> = Vec::new();
    let wrong = |at: usize| failed(format!("a row not understood, at {at}: {}", String::from_utf8_lossy(&text[at.min(text.len())..(at + 60).min(text.len())])));
    loop {
        if text.get(at) != Some(&b'(') {
            return Err(wrong(at));
        }
        row.clear();
        loop {
            at += 1;
            if text.get(at) == Some(&b'\'') {
                let mut value = Vec::new();
                loop {
                    at += 1;
                    match text.get(at) {
                        Some(b'\\') => {
                            at += 1;
                            value.push(match text.get(at) {
                                Some(b'n') => b'\n',
                                Some(b'r') => b'\r',
                                Some(b't') => b'\t',
                                Some(b'0') => 0,
                                Some(other) => *other,
                                None => return Err(wrong(at)),
                            });
                        }
                        Some(b'\'') if text.get(at + 1) == Some(&b'\'') => {
                            at += 1;
                            value.push(b'\'');
                        }
                        Some(b'\'') => break,
                        Some(other) => value.push(*other),
                        None => return Err(wrong(at)),
                    }
                }
                at += 1;
                row.push(Some(value));
            } else {
                let from = at;
                while text.get(at).is_some_and(|b| !matches!(b, b',' | b')')) {
                    at += 1;
                }
                let value = &text[from..at.min(text.len())];
                row.push((value != b"NULL").then(|| value.to_vec()));
            }
            match text.get(at) {
                Some(b',') => {}
                Some(b')') => break,
                _ => return Err(wrong(at)),
            }
        }
        each(&row);
        at += 1;
        match text.get(at) {
            Some(b',') => at += 1,
            Some(b';') => return Ok(()),
            _ => return Err(wrong(at)),
        }
    }
}

/// The columns read of each table; the dump says where they stand in it.
const TABLES: [(&str, &[&str]); 7] = [
    ("authors", &["author_id", "author_canonical", "author_language"]),
    ("canonical_author", &["title_id", "author_id", "ca_status"]),
    ("languages", &["lang_id", "lang_code"]),
    ("pseudonyms", &["author_id", "pseudonym"]),
    ("pub_content", &["title_id", "pub_id"]),
    ("series", &["series_id", "series_title", "series_parent", "series_parent_position"]),
    ("titles", &["title_id", "title_title", "title_ttype", "title_parent", "series_id", "title_seriesnum", "title_seriesnum_2", "title_copyright", "title_language", "title_content", "title_graphic"]),
];

struct Title {
    name: String,
    kind: i64,
    parent: u32,
    series: u32,
    number: Option<f64>,
    date: i64,
    language: u32,
    /// What ISFDB writes after an omnibus: "1-3", "1,2+stories", "10N".
    told: Option<String>,
}

#[derive(Default)]
struct Dump {
    authors: HashMap<u32, (String, u32)>,
    wrote: Vec<(u32, u32)>,
    languages: HashMap<u32, String>,
    pens: Vec<(u32, u32)>,
    contents: Vec<(u32, u32)>,
    /// What ISFDB calls a short piece's own edition: the piece is another title, inside it.
    chapbooks: HashSet<u32>,
    series: HashMap<u32, (String, u32, Option<i64>)>,
    titles: HashMap<u32, Title>,
}

fn number(value: &Value) -> u32 {
    value.as_deref().and_then(|v| std::str::from_utf8(v).ok()).and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// Text of the database: UTF-8, and entities ("&#19977;") for what its Latin-1 pages cannot write.
fn text(value: &Value) -> String {
    let raw = String::from_utf8_lossy(value.as_deref().unwrap_or_default());
    html_escape::decode_html_entities(&raw).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "2006-03-07" → 20060307; the parts not known are 00.
fn date(value: &Value) -> i64 {
    String::from_utf8_lossy(value.as_deref().unwrap_or_default()).replace('-', "").parse().unwrap_or(0)
}

/// The number of a title in its series: "3", and "5" beside it for 3.5.
fn place(whole: &Value, part: &Value) -> Option<f64> {
    let whole = String::from_utf8_lossy(whole.as_deref()?).into_owned();
    let part = String::from_utf8_lossy(part.as_deref().unwrap_or_default()).into_owned();
    let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if digits { format!("{whole}.{part}") } else { whole }.parse().ok().filter(|n: &f64| *n >= 0.0)
}

impl Dump {
    fn read(mut lines: impl BufRead) -> AppResult<Dump> {
        let mut dump = Dump::default();
        let mut columns: HashMap<&'static str, (Vec<usize>, usize)> = HashMap::new();
        // the table being described, and its columns so far
        let mut described: Option<(&'static str, Vec<String>)> = None;
        let mut line = Vec::new();
        loop {
            line.clear();
            if lines.read_until(b'\n', &mut line)? == 0 {
                break;
            }
            if let Some((table, names)) = &mut described {
                let trimmed = line.trim_ascii_start();
                if let Some(rest) = trimmed.strip_prefix(b"`") {
                    names.push(String::from_utf8_lossy(rest.split(|b| *b == b'`').next().unwrap_or_default()).into_owned());
                } else if trimmed.starts_with(b")") {
                    let wanted = TABLES.iter().find(|(name, _)| name == table).map(|(_, wanted)| *wanted).unwrap_or_default();
                    let at = wanted.iter().map(|w| names.iter().position(|n| n == w).ok_or_else(|| failed(format!("no column {w} in {table}")))).collect::<AppResult<Vec<usize>>>()?;
                    columns.insert(table, (at, names.len()));
                    described = None;
                }
                continue;
            }
            let after = |start: &[u8]| {
                let rest = line.strip_prefix(start)?;
                let end = rest.iter().position(|b| *b == b'`')?;
                TABLES.iter().find(|(name, _)| name.as_bytes() == &rest[..end]).map(|(name, _)| (*name, start.len() + end))
            };
            if let Some((table, _)) = after(b"CREATE TABLE `") {
                described = Some((table, Vec::new()));
            } else if let Some((table, end)) = after(b"INSERT INTO `") {
                let (at, count) = columns.get(table).ok_or_else(|| failed(format!("rows of {table} before its columns")))?;
                let values = line[end..].strip_prefix(b"` VALUES ").ok_or_else(|| failed(format!("rows of {table} not understood")))?;
                let mut wrong = None;
                rows(values, |row| {
                    if row.len() == *count {
                        dump.keep(table, |i| &row[at[i]]);
                    } else {
                        wrong = Some(row.len());
                    }
                })?;
                if let Some(found) = wrong {
                    return Err(failed(format!("a row of {table} has {found} values, not {count}")));
                }
            }
        }
        if let Some((missing, _)) = TABLES.iter().find(|(name, _)| !columns.contains_key(name)) {
            return Err(failed(format!("no table {missing}")));
        }
        Ok(dump)
    }

    fn keep<'a>(&mut self, table: &str, value: impl Fn(usize) -> &'a Value) {
        let id = number(value(0));
        match table {
            "authors" => drop(self.authors.insert(id, (text(value(1)), number(value(2))))),
            // (1: who wrote it; the others are those interviewed, or whose book is reviewed)
            "canonical_author" if number(value(2)) == 1 => self.wrote.push((id, number(value(1)))),
            "languages" => drop(self.languages.insert(id, text(value(1)))),
            "pseudonyms" => self.pens.push((id, number(value(1)))),
            "pub_content" => self.contents.push((id, number(value(1)))),
            "series" => drop(self.series.insert(id, (text(value(1)), number(value(2)), value(3).as_ref().map(|_| i64::from(number(value(3))))))),
            "titles" if value(2).as_deref() == Some(b"CHAPBOOK") => drop(self.chapbooks.insert(id)),
            "titles" => {
                let Some(kind) = KINDS.iter().position(|(kind, _)| value(2).as_deref() == Some(kind.as_bytes())) else { return };
                let graphic = value(10).as_deref() == Some(b"Yes") && kind == 0;
                let title = Title {
                    name: text(value(1)),
                    kind: if graphic { GRAPHIC } else { kind as i64 },
                    parent: number(value(3)),
                    series: number(value(4)),
                    number: place(value(5), value(6)),
                    date: date(value(7)),
                    language: number(value(8)),
                    told: value(9).as_ref().map(|_| text(value(9))).filter(|told| !told.is_empty()),
                };
                self.titles.insert(id, title);
            }
            _ => {}
        }
    }

    /// The work a title is, or is another title of.
    fn work(&self, id: u32) -> Option<u32> {
        let title = self.titles.get(&id)?;
        if title.parent == 0 { Some(id) } else { self.titles.contains_key(&title.parent).then_some(title.parent) }
    }

    /// The works a reader has as a book: all but the short pieces that never came out by themselves.
    fn books(&self) -> HashSet<u32> {
        let own_edition: HashSet<u32> = self.contents.iter().filter(|(title, _)| self.chapbooks.contains(title)).map(|(_, edition)| *edition).collect();
        let short = |id: u32| self.titles[&id].kind == SHORT;
        let alone = self.contents.iter().filter(|(_, edition)| own_edition.contains(edition)).filter_map(|(title, _)| self.work(*title)).filter(|id| short(*id));
        self.titles.iter().filter(|(id, t)| t.parent == 0 && !short(**id)).map(|(id, _)| *id).chain(alone).collect()
    }

    /// The works each omnibus holds, by what its editions hold: those that are in more than half
    /// of them. What ISFDB writes after its title ("[O/1-3]") adds to it when the two say the same
    /// otherwise, and stands alone when no edition says. An omnibus of which less than two books
    /// are known is not in the answer.
    fn holds(&self) -> HashMap<u32, HashSet<u32>> {
        let book = |id: u32| self.titles.get(&id).is_some_and(|t| KINDS.get(t.kind as usize).is_some_and(|(kind, _)| matches!(*kind, "NOVEL" | "COLLECTION" | "ANTHOLOGY")));
        let is_omnibus = |id: u32| self.titles.get(&id).is_some_and(|t| t.kind == 1);
        // an edition that holds one omnibus, and no other
        let mut edition_of: HashMap<u32, Option<u32>> = HashMap::new();
        for (title, edition) in &self.contents {
            if let Some(work) = self.work(*title).filter(|work| is_omnibus(*work)) {
                edition_of.entry(*edition).and_modify(|of| *of = of.filter(|of| *of == work)).or_insert(Some(work));
            }
        }
        let mut inside: HashMap<u32, HashSet<u32>> = HashMap::new();
        for (title, edition) in &self.contents {
            if matches!(edition_of.get(edition), Some(Some(_)))
                && let Some(work) = self.work(*title).filter(|work| book(*work))
            {
                inside.entry(*edition).or_default().insert(work);
            }
        }
        let mut editions: HashMap<u32, (usize, HashMap<u32, usize>)> = HashMap::new();
        for (edition, works) in &inside {
            let Some(Some(omnibus)) = edition_of.get(edition) else { continue };
            let (count, seen) = editions.entry(*omnibus).or_default();
            *count += 1;
            works.iter().for_each(|work| *seen.entry(*work).or_default() += 1);
        }
        let mut held: HashMap<u32, HashSet<u32>> =
            editions.into_iter().map(|(omnibus, (count, seen))| (omnibus, seen.into_iter().filter(|(_, times)| times * 2 > count).map(|(work, _)| work).collect())).collect();

        let mut numbered: HashMap<u32, Vec<(f64, u32)>> = HashMap::new();
        for (id, title) in self.titles.iter().filter(|(id, t)| t.series != 0 && t.parent == 0 && book(**id)) {
            numbered.entry(title.series).or_default().extend(title.number.map(|n| (n, *id)));
        }
        for (id, title) in self.titles.iter().filter(|(_, t)| t.kind == 1) {
            let Some(ranges) = title.told.as_deref().and_then(told) else { continue };
            // (said of another title of the omnibus, the numbers are the work's series')
            let Some(work) = self.work(*id) else { continue };
            let of_series = numbered.get(&self.titles[&work].series).map(Vec::as_slice).unwrap_or_default();
            let said: HashSet<u32> = of_series.iter().filter(|(n, _)| within(&ranges, *n)).map(|(_, id)| *id).collect();
            let known = held.entry(work).or_default();
            if known.len() < 2 || known.iter().filter(|id| self.titles[id].series == self.titles[&work].series).all(|id| said.contains(id)) {
                known.extend(said);
            }
        }
        held.retain(|_, works| works.len() >= 2);
        held
    }

    fn write(&self, db: &mut Connection, day: &str) -> AppResult<()> {
        db.execute_batch(SCHEMA).map_err(failed)?;
        let language = |id: u32| self.languages.get(&id).map(|code| language_short(code).unwrap_or_else(|| code.clone()));
        // a series of short pieces that never came out by themselves is no book of anybody's
        let top = |series: u32| {
            let mut at = series;
            // (a loop of series would never end)
            for _ in 0..20 {
                match self.series.get(&at) {
                    Some((_, parent, _)) if *parent != 0 && *parent != at => at = *parent,
                    _ => break,
                }
            }
            at
        };
        let books = self.books();
        let with_books: HashSet<u32> = books.iter().map(|id| self.titles[id].series).filter(|series| *series != 0).map(top).collect();
        let in_series = |t: &Title| self.series.contains_key(&t.series) && with_books.contains(&top(t.series));
        let kept = |id: u32| self.titles.get(&id).is_some_and(|t| t.parent == 0 && (books.contains(&id) || in_series(t)));
        let mut wrote: HashMap<u32, BTreeSet<u32>> = HashMap::new();
        for (title, author) in self.wrote.iter().filter(|(title, author)| self.titles.contains_key(title) && self.authors.contains_key(author)) {
            wrote.entry(*title).or_default().insert(*author);
        }
        let english = self.languages.iter().find(|(_, code)| *code == "eng").map(|(id, _)| *id);
        let tx = db.transaction().map_err(failed)?;
        {
            let mut about = tx.prepare("insert into about values(?, ?)").map_err(failed)?;
            for (name, value) in [("version", VERSION.to_string().as_str()), ("date", day), ("source", "Internet Speculative Fiction Database (https://www.isfdb.org)"), ("licence", "CC BY 4.0")] {
                about.execute((name, value)).map_err(failed)?;
            }
            let mut series = HashSet::new();
            let mut insert = tx.prepare("insert into title values(?, ?, ?, ?, ?, ?, ?, ?)").map_err(failed)?;
            let mut credited: Vec<(u32, u32)> = Vec::new();
            let mut ids: Vec<u32> = self.titles.keys().copied().collect();
            ids.sort_unstable();
            for id in ids {
                let title = &self.titles[&id];
                let lang = language(title.language);
                if kept(id) {
                    let of = Some(title.series).filter(|_| in_series(title));
                    series.extend(of);
                    insert.execute(params![id, title.name, None::<u32>, of, title.number.filter(|_| of.is_some()), title.date, title.kind, lang]).map_err(failed)?;
                } else if title.parent != 0 && kept(title.parent) {
                    let work = &self.titles[&title.parent];
                    // under a pen name (a translation writes the names its own way: not kept)
                    let names = wrote.get(&id).filter(|names| (title.language == work.language || Some(title.language) == english) && wrote.get(&title.parent) != Some(*names));
                    if names.is_none() && title.language == work.language && title.name == work.name {
                        continue;
                    }
                    credited.extend(names.into_iter().flatten().map(|author| (*author, id)));
                    insert.execute(params![id, title.name, title.parent, None::<u32>, None::<f64>, title.date, title.kind, lang]).map_err(failed)?;
                }
            }
            let mut around: Vec<u32> = series.iter().copied().collect();
            while let Some(id) = around.pop() {
                let parent = self.series[&id].1;
                if parent != 0 && self.series.contains_key(&parent) && series.insert(parent) {
                    around.push(parent);
                }
            }
            let mut insert = tx.prepare("insert into series values(?, ?, ?, ?, ?)").map_err(failed)?;
            for id in &series {
                let (name, parent, place) = &self.series[id];
                insert.execute(params![id, name, name_key(name), (*parent != 0).then_some(parent), place]).map_err(failed)?;
            }
            let mut insert = tx.prepare("insert or ignore into wrote values(?, ?)").map_err(failed)?;
            let mut writers = HashSet::new();
            for (title, authors) in wrote.iter().filter(|(title, _)| kept(**title)) {
                for author in authors {
                    writers.insert(*author);
                    insert.execute((author, title)).map_err(failed)?;
                }
            }
            let mut insert = tx.prepare("insert into credited values(?, ?)").map_err(failed)?;
            for pair in &credited {
                insert.execute(*pair).map_err(failed)?;
            }
            let mut insert = tx.prepare("insert into author values(?, ?, ?, ?)").map_err(failed)?;
            for id in writers.iter().chain(credited.iter().map(|(author, _)| author)).collect::<HashSet<_>>() {
                let (name, lang) = &self.authors[id];
                insert.execute(params![id, name, letters(name), language(*lang)]).map_err(failed)?;
            }
            let mut insert = tx.prepare("insert or ignore into pen values(?, ?)").map_err(failed)?;
            for (author, pen) in self.pens.iter().filter(|(author, _)| writers.contains(author)) {
                if let Some((name, _)) = self.authors.get(pen) {
                    insert.execute((letters(name), author)).map_err(failed)?;
                }
            }
            let mut insert = tx.prepare("insert into holds values(?, ?)").map_err(failed)?;
            for (omnibus, works) in self.holds().into_iter().filter(|(omnibus, _)| kept(*omnibus)) {
                for work in works.into_iter().filter(|work| kept(*work)) {
                    insert.execute((omnibus, work)).map_err(failed)?;
                }
            }
        }
        tx.commit().map_err(failed)?;
        db.execute_batch(INDEXES).map_err(failed)
    }
}

/// The numbers of the volumes an omnibus holds, as ISFDB writes them: "1-3" (1 to 3), "1,2,4",
/// "1,2,3+stories". Nothing for a count ("10N", ten novels), which does not say which.
pub(super) fn told(said: &str) -> Option<Vec<(f64, f64)>> {
    let numbers = said.trim().trim_start_matches('/').split('+').next().unwrap_or_default();
    let number = |text: &str| text.trim().parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0);
    let ranges: Option<Vec<(f64, f64)>> = numbers
        .split(',')
        .map(|part| match part.split_once('-') {
            Some((from, to)) => number(from).zip(number(to)).filter(|(from, to)| to > from && to - from <= 30.0),
            None => number(part).map(|n| (n, n)),
        })
        .collect();
    // one number alone is a volume, not a book holding several
    ranges.filter(|ranges| ranges.len() > 1 || ranges.iter().any(|(from, to)| to > from))
}

/// Whether a volume is in these: a half number only when it is one of their ends.
pub(super) fn within(ranges: &[(f64, f64)], n: f64) -> bool {
    ranges.iter().any(|(from, to)| n >= from - 1e-6 && n <= to + 1e-6 && (n.fract() == 0.0 || n == *from || n == *to))
}

/// Writes what Armarius keeps of a dump in an empty database. `day`: the backup's ("2026-12-26").
pub fn make(dump: impl BufRead, db: &mut Connection, day: &str) -> AppResult<()> {
    Dump::read(dump)?.write(db, day)
}

/// A dump of these rows, in the form of ISFDB's, with the columns read alone.
#[cfg(test)]
pub(crate) fn dump_of(rows: &[(&str, String)]) -> String {
    let mut dump = String::from("/*!40101 SET NAMES utf8 */;\n");
    for (table, columns) in TABLES {
        let columns: String = columns.iter().map(|column| format!("  `{column}` text,\n")).collect();
        dump += &format!("CREATE TABLE `{table}` (\n{columns}  PRIMARY KEY (`id`)\n) ENGINE=MyISAM;\n");
        let rows: Vec<&str> = rows.iter().filter(|(of, _)| *of == table).map(|(_, row)| row.as_str()).collect();
        if !rows.is_empty() {
            dump += &format!("INSERT INTO `{table}` VALUES {};\n", rows.join(","));
        }
    }
    dump
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two series of ISFDB's backup of 2026-12-26, row for row.
    const TWO_SERIES: &str = include_str!("../isfdb_pages/two_series.sql");

    fn made(dump: &str) -> AppResult<Connection> {
        let mut db = Connection::open_in_memory().unwrap();
        make(dump.as_bytes(), &mut db, "2026-12-26").map(|()| db)
    }

    fn all(db: &Connection, sql: &str) -> Vec<String> {
        db.prepare(sql).unwrap().query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
    }

    #[test]
    fn rows_as_mysqldump_writes_them() {
        let read = |text: &str| {
            let mut found = Vec::new();
            rows(text.as_bytes(), |row| found.push(row.iter().map(|v| v.as_ref().map(|v| String::from_utf8(v.clone()).unwrap())).collect::<Vec<_>>())).map(|()| found)
        };
        let said = |list: &[Option<&str>]| list.iter().map(|v| v.map(str::to_string)).collect::<Vec<_>>();
        assert_eq!(
            read(r"(1,'The Daemon\'s Curse',NULL),(2,'a),(b; \\ \n','it''s');").unwrap(),
            [said(&[Some("1"), Some("The Daemon's Curse"), None]), said(&[Some("2"), Some("a),(b; \\ \n"), Some("it's")])]
        );
        // cut on the way
        for cut in ["(1,'The", "(1,2", "(1,2),", "(1,2)", ""] {
            assert!(read(cut).is_err(), "{cut}");
        }
    }

    #[test]
    fn what_an_omnibus_holds_as_isfdb_writes_it() {
        assert_eq!(told("1-3"), Some(vec![(1.0, 3.0)]));
        assert_eq!(told("1,2,4"), Some(vec![(1.0, 1.0), (2.0, 2.0), (4.0, 4.0)]));
        assert_eq!(told("1,2,3+stories"), told("1,2,3"));
        // not said, a count, one number
        for said in ["", "10N", "3", "3-1", "1-900"] {
            assert_eq!(told(said), None, "{said}");
        }
        let ranges = told("1-3,5.5").unwrap();
        assert!([1.0, 2.0, 3.0, 5.5].iter().all(|n| within(&ranges, *n)) && ![2.5, 4.0, 5.0].iter().any(|n| within(&ranges, *n)));
    }

    #[test]
    fn two_series_out_of_a_backup() {
        let db = made(TWO_SERIES).unwrap();
        assert_eq!(all(&db, "select name || ' < ' || coalesce((select name from series up where up.id = series.parent), '') from series order by id").len(), 4);
        let holds = |id: u32| all(&db, &format!("select title.name from holds join title on title.id = holds.title where omnibus = {id} order by number"));
        // two omnibuses of one number, of 2009 and of 2022: their editions say what each holds
        assert_eq!(holds(1018969), ["Warpsword", "Lord of Ruin"]);
        assert_eq!(holds(3011628), ["Warpsword", "Lord of Ruin", "Deathblade"]);
        assert_eq!(holds(1111588), ["The Daemon's Curse", "Bloodstorm", "Reaper of Souls"]);
        assert_eq!(holds(2439187).len(), 4);
        // translations, with their language; no cover, no essay, no map
        assert_eq!(all(&db, "select name || ' ' || lang from title where parent = 958059"), ["Frühling der Vergeltung de"]);
        assert_eq!(all(&db, "select name from title where name like '%map%' or name like '%Introduction%' or id = 891567"), Vec::<String>::new());
        assert_eq!(all(&db, "select value from about where name in ('version', 'date') order by name"), ["2026-12-26", "1"]);
        // the pen names of a writer, in any script
        assert!(all(&db, "select key from pen where author = 10297").contains(&"jamessacorey".to_string()));
    }

    /// The backup holds the accounts of ISFDB's editors too.
    #[test]
    fn nothing_of_isfdbs_users_is_kept() {
        let users = "CREATE TABLE `mw_user` (\n  `user_id` int,\n  `user_name` text\n);\nINSERT INTO `mw_user` VALUES (1,'somebody-who-edits');\n";
        let db = made(&format!("{users}{TWO_SERIES}{users}")).unwrap();
        let tables = all(&db, "select name from sqlite_master where type = 'table' order by name");
        assert_eq!(tables, ["about", "author", "credited", "holds", "pen", "series", "title", "wrote"]);
        let path = std::env::temp_dir().join(format!("armarius-isfdb-users-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        db.execute("vacuum into ?", [path.to_str().unwrap()]).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(!bytes.windows(18).any(|w| w == b"somebody-who-edits") && bytes.windows(9).any(|w| w == b"Warpsword"));
    }

    #[test]
    fn a_backup_of_another_form_is_refused() {
        let said = |dump: &str| made(dump).unwrap_err().detail;
        assert!(said(&TWO_SERIES.replace("`title_seriesnum`", "`title_number`")).contains("no column title_seriesnum in titles"));
        assert!(said(&TWO_SERIES.replace("`pub_content`", "`pub_contents`")).contains("no table pub_content"));
        assert!(said(&dump_of(&[("series", "(1,'One',NULL)".into())])).contains("a row of series has 3 values, not 4"));
        assert!(said("").contains("no table"));
    }

    /// (id, kind, series, number, what ISFDB writes of an omnibus)
    fn title(id: u32, kind: &str, series: u32, number: Option<u32>, told: Option<&str>) -> (&'static str, String) {
        let or_null = |value: Option<String>| value.map_or("NULL".to_string(), |v| format!("'{v}'"));
        ("titles", format!("({id},'Title {id}','{kind}',0,{series},{},NULL,'2001-00-00',17,{},'No')", or_null(number.map(|n| n.to_string())), or_null(told.map(str::to_string))))
    }

    #[test]
    fn what_an_omnibus_holds_when_its_editions_or_its_numbers_say_otherwise() {
        let mut rows: Vec<(&str, String)> = vec![("languages", "(17,'eng')".into()), ("series", "(1,'One',NULL,NULL)".into()), ("series", "(2,'Two',NULL,NULL)".into())];
        rows.extend((1..=6).map(|n| title(n, "NOVEL", 1, Some(n), None)));
        rows.extend((11..=12).map(|n| title(n, "NOVEL", 2, Some(n - 10), None)));
        rows.push(title(20, "SHORTFICTION", 1, None, None));
        /// An omnibus, its numbers, its editions.
        type Omnibus = (u32, Option<&'static str>, &'static [&'static [u32]]);
        let omnibuses: [Omnibus; 6] = [
            // a sampler of the next book in one edition of three, a story in all
            (101, None, &[&[1, 2, 20], &[1, 2, 20], &[1, 2, 3, 20]]),
            // entered in part: the numbers complete it
            (102, Some("1-3"), &[&[1, 2]]),
            // numbers of something else: the editions are right
            (103, Some("1,2"), &[&[3, 4]]),
            // no edition says
            (104, Some("4-6"), &[&[]]),
            // nothing is said, or one book alone
            (105, None, &[&[]]),
            (106, Some("10N"), &[&[5]]),
        ];
        let mut edition = 0;
        for (id, told, editions) in omnibuses {
            rows.push(title(id, "OMNIBUS", 1, None, told));
            for inside in editions {
                edition += 1;
                rows.extend(inside.iter().chain([&id]).map(|title| ("pub_content", format!("({title},{edition})"))));
            }
        }
        // two omnibuses in one box: whose are the books?
        rows.extend([101, 105, 11, 12].iter().map(|title| ("pub_content", format!("({title},99)"))));
        let db = made(&dump_of(&rows)).unwrap();
        let holds = |id: u32| all(&db, &format!("select cast(title as text) from holds where omnibus = {id} order by title")).join(" ");
        assert_eq!([101, 102, 103, 104, 105, 106].map(holds), ["1 2", "1 2 3", "3 4", "4 5 6", "", ""]);
    }

    #[test]
    fn books_in_no_series_and_the_names_they_came_out_under() {
        let other = |id: u32, name: &str, of: u32, lang: u32| ("titles", format!("({id},'{name}','NOVEL',{of},0,NULL,NULL,'2002-00-00',{lang},NULL,'No')"));
        let rows = [
            ("languages", "(17,'eng'),(22,'fre')".to_string()),
            ("series", "(1,'Novellas',NULL,NULL),(2,'Stories',NULL,NULL)".into()),
            ("authors", "(1,'Ada Vale',17),(2,'A. V.',17),(3,'Nobody',17)".into()),
            title(1, "NOVEL", 0, Some(7), None),
            // under a pen name, a year later; under the same name; in French, the names written otherwise
            other(2, "Title 1", 1, 17),
            other(3, "Title 1", 1, 17),
            other(4, "Titre", 1, 22),
            // a novella by itself, then in a collection; a story in the collection alone, one in a series
            title(10, "SHORTFICTION", 1, Some(1), None),
            title(11, "CHAPBOOK", 0, None, None),
            title(12, "SHORTFICTION", 0, None, None),
            title(13, "SHORTFICTION", 2, Some(1), None),
            title(14, "COLLECTION", 0, None, None),
            title(15, "POEM", 0, None, None),
            ("pub_content", "(10,1),(11,1),(10,2),(12,2),(13,2),(14,2)".into()),
            ("canonical_author", "(1,1,1),(2,2,1),(3,1,1),(4,2,1),(10,1,1),(14,1,1),(14,3,2)".into()),
        ];
        let db = made(&dump_of(&rows)).unwrap();
        assert_eq!(all(&db, "select id || ' ' || coalesce(series, '-') || ' ' || coalesce(number, '-') from title order by id"), ["1 - -", "2 - -", "4 - -", "10 1 1.0", "14 - -"]);
        assert_eq!(all(&db, "select name from series"), ["Novellas"]);
        assert_eq!(all(&db, "select title || ' ' || name from credited join author on id = author"), ["2 A. V."]);
        assert_eq!(all(&db, "select name from author order by id"), ["Ada Vale", "A. V."]);
    }

    #[test]
    fn a_series_of_short_pieces_alone_is_left_out_and_a_loop_ends() {
        let rows = [
            ("languages", "(17,'eng')".to_string()),
            ("series", "(1,'Stories',NULL,NULL)".into()),
            ("series", "(2,'Inside',3,NULL)".into()),
            ("series", "(3,'Around',2,NULL)".into()),
            title(1, "SHORTFICTION", 1, Some(1), None),
            title(2, "NOVEL", 2, Some(1), None),
            title(3, "SHORTFICTION", 2, Some(2), None),
        ];
        let db = made(&dump_of(&rows)).unwrap();
        assert_eq!(all(&db, "select name from title order by id"), ["Title 2", "Title 3"]);
        assert_eq!(all(&db, "select name from series order by id"), ["Inside", "Around"]);
    }
}
