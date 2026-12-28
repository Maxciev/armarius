//! What was read, brought from elsewhere: the file Babelio gives its members of their own shelves
//! ("Biblio_export….csv"), compared with the library, shown, then written into the books' cards.
//!
//! The file is the member's, exported by them: nothing here asks Babelio anything. It is text in
//! the Windows code page, its fields between quotes and parted by semicolons:
//!
//! ```text
//! "ISBN";"Titre";"Auteur";"Editeur";"Date de publication";"Date d`entrée dans Babelio";"Statut";"Note"
//! "9782253191230";"Les archives de Roshar, tome 1 : La voie des rois (1/2)";"Sanderson Brandon";…;"Lu";"0.0"
//! ```
//!
//! It lists paper editions, most often translations, where the library holds e-books, sometimes in
//! the language they were written in. A line is looked for by its ISBN, by its title and its author,
//! by its series and its number, then, when the user asks for it, by the original title the
//! Bibliothèque nationale de France knows for its ISBN.
//!
//! A book sold in two volumes ("(1/2)", "(2/2)") that the library holds whole is read once both
//! halves are. A mark only ever goes forward (nothing, being read, read), and a rating the book
//! has is kept.

use super::edit::Brought;
use super::index;
use crate::error::{AppError, AppResult};
use crate::sorting::bnf;
use crate::sorting::collect::Net;
use crate::titles::{forms, norm, split_edition_base};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

/// The largest file read: a shelf of 100,000 books is some 15 MB.
const MOST_BYTES: u64 = 64 << 20;
/// How many ISBNs one question to the BnF names (it answers twenty records at most).
const ASKED_AT_ONCE: usize = 8;
/// Questions left without an answer one after the other before the rest is given up.
const GIVEN_UP: usize = 2;

/// How far a book is, the least first: the furthest of several lines is kept.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    ToRead,
    Reading,
    Read,
}

/// One line of the file.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    isbn: Option<String>,
    title: String,
    author: String,
    /// None for a status that says nothing of a reading (a book given up, one lent).
    status: Option<Status>,
    /// Stars, by halves; None for a book not rated ("0.0").
    rating: Option<f64>,
}

/// How a book of the library was found.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum By {
    Isbn,
    Title,
    /// By the title it had in its first language.
    Original,
}

/// A book of the library the file says something new of.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub id: i64,
    pub uuid: String,
    pub title: String,
    pub authors: Vec<String>,
    /// The mark it would be given; None when only its rating is new.
    pub status: Option<Status>,
    pub rating: Option<f64>,
    pub by: By,
    /// False when only a part of the title is the same, or only the series and the number: shown,
    /// and not chosen unless the user does. True, the mark and the rating are both of sure lines.
    pub sure: bool,
    /// The titles in the file.
    pub from: Vec<String>,
}

/// A line of the file whose book the library does not have, as far as is known.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub title: String,
    pub author: String,
}

/// What the file would change, before anything is written.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    /// The books of the file.
    pub lines: usize,
    pub found: Vec<Found>,
    /// Books of the library that say it already, or that the file only means to read.
    pub same: usize,
    pub missing: Vec<Missing>,
    /// How many ISBNs the BnF was not asked about, of the lines not found or not surely.
    pub askable: usize,
    /// Those ISBNs (not sent to the window).
    #[serde(skip)]
    to_ask: Vec<String>,
    /// The BnF did not answer for some.
    pub unanswered: bool,
    pub stopped: bool,
}

// ---------------------------------------------------------------- The file

/// The file's text: UTF-8 when it is, else the Windows code page Babelio writes.
fn text_of(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned(),
    }
}

/// The rows of the file. A quote ends its field only before a separator or the line's end: one
/// left alone inside a title is a part of it.
fn rows(text: &str, separator: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    // `alone`: a quote was found by itself inside this field, so whoever wrote it doubles none
    let (mut quoted, mut alone) = (false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c != '"' {
                field.push(c);
            } else if chars.peek() == Some(&'"') && !alone {
                chars.next();
                field.push('"');
            } else if chars.peek().is_none_or(|next| *next == separator || matches!(next, '\r' | '\n')) {
                quoted = false;
            } else {
                alone = true;
                field.push('"');
            }
        } else if c == '"' && field.is_empty() {
            (quoted, alone) = (true, false);
        } else if c == separator {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else if c != '\r' {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|row| row.iter().any(|field| !field.trim().is_empty()));
    rows
}

/// The ISBN as thirteen digits; None when it is none.
fn isbn(text: &str) -> Option<String> {
    let kept: String = text.chars().filter(|c| c.is_ascii_digit() || matches!(c, 'x' | 'X')).collect();
    match kept.len() {
        13 if kept.bytes().all(|b| b.is_ascii_digit()) => Some(kept),
        10 if kept.bytes().take(9).all(|b| b.is_ascii_digit()) => {
            let head = format!("978{}", &kept[..9]);
            let sum: u32 = head.bytes().enumerate().map(|(at, b)| u32::from(b - b'0') * if at % 2 == 0 { 1 } else { 3 }).sum();
            Some(format!("{head}{}", (10 - sum % 10) % 10))
        }
        _ => None,
    }
}

/// The same ISBN as ten characters, for the books that have it so.
fn short_isbn(isbn: &str) -> Option<String> {
    let body = isbn.strip_prefix("978")?.get(..9)?;
    let sum: u32 = body.bytes().zip((2..=10).rev()).map(|(b, weight)| u32::from(b - b'0') * weight).sum();
    Some(match (11 - sum % 11) % 11 {
        10 => format!("{body}X"),
        check => format!("{body}{check}"),
    })
}

fn status(text: &str) -> Option<Status> {
    match norm(text).as_str() {
        "lu" => Some(Status::Read),
        "en cours" => Some(Status::Reading),
        // ("A lire", its first word taken for an English article by `norm`)
        "lire" | "a lire" => Some(Status::ToRead),
        _ => None,
    }
}

fn parse(bytes: &[u8]) -> AppResult<Vec<Line>> {
    let text = text_of(bytes);
    let head = text.lines().next().unwrap_or("");
    let separator = if head.matches(';').count() >= head.matches(',').count() { ';' } else { ',' };
    let mut rows = rows(&text, separator).into_iter();
    let names: Vec<String> = rows.next().unwrap_or_default().iter().map(|name| norm(name)).collect();
    let column = |name: &str| names.iter().position(|n| n == name).ok_or_else(|| AppError::new("notReadings", name));
    let (title, author, said) = (column("titre")?, column("auteur")?, column("statut")?);
    let (number, stars) = (column("isbn").ok(), column("note").ok());
    let get = |row: &[String], at: usize| row.get(at).map(|field| field.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
    Ok(rows
        .map(|row| Line {
            isbn: number.and_then(|at| isbn(&get(&row, at))),
            title: get(&row, title),
            author: get(&row, author),
            status: status(&get(&row, said)),
            rating: stars.and_then(|at| get(&row, at).replace(',', ".").parse::<f64>().ok()).filter(|n| *n > 0.0 && *n <= 5.0).map(|n| ((n * 2.0).round() / 2.0).max(0.5)),
        })
        .filter(|line| !line.title.is_empty())
        .collect())
}

// ---------------------------------------------------------------- Titles

/// A title without the volume it is of a work sold in several ("(1/2)"), and that volume.
fn part_of(title: &str) -> (String, Option<(u32, u32)>) {
    let trimmed = title.trim();
    if let Some((head, inside)) = trimmed.strip_suffix(')').and_then(|t| t.rsplit_once('('))
        && let Some((at, of)) = inside.split_once('/')
        && let (Ok(at), Ok(of)) = (at.trim().parse::<u32>(), of.trim().parse::<u32>())
        && (1..=of).contains(&at)
        && (2..=12).contains(&of)
    {
        return (head.trim().to_string(), Some((at, of)));
    }
    (trimmed.to_string(), None)
}

/// A title of the file, taken apart.
#[derive(Debug, PartialEq)]
struct Named {
    /// The title that names the book, as compared: what follows "…, tome 3 :", else the whole.
    own: String,
    /// The series and the number said before it.
    volume: Option<(String, f64)>,
    /// The series and the number are all it says: no title after them.
    bare: bool,
    /// Other ways it may be written: enough to propose the book, not to be sure of it.
    loose: HashSet<String>,
}

/// "Fils des brumes, tome 1 : L'Empire ultime": the series, its number, the title.
fn named(title: &str) -> Named {
    let (head, tail) = title.split_once(" : ").or_else(|| title.split_once(": ")).unwrap_or((title, ""));
    let volume = head.to_lowercase().rfind(", tome ").and_then(|at| {
        // (lower case may be of another length: the cut is looked for again in the title itself)
        let at = if head.is_char_boundary(at) && head[at..].to_lowercase().starts_with(", tome ") { at } else { return None };
        let number = head[at + ", tome ".len()..].trim().replace(',', ".").parse::<f64>().ok()?;
        Some((norm(&head[..at]), number))
    });
    match volume {
        Some(volume) if !tail.trim().is_empty() => Named { own: norm(tail), volume: Some(volume), bare: false, loose: forms(tail) },
        Some(volume) => Named { own: norm(title), volume: Some(volume), bare: true, loose: HashSet::new() },
        None => Named { own: norm(title), volume: None, bare: false, loose: forms(title) },
    }
}

/// The words of a name, its initials left out.
fn words(name: &str) -> BTreeSet<String> {
    norm(name).split(' ').filter(|w| w.chars().count() > 1).map(str::to_string).collect()
}

/// Whether one of the book's authors is the file's ("Sanderson Brandon" is "Brandon Sanderson").
fn same_author(theirs: &BTreeSet<String>, ours: &[BTreeSet<String>]) -> bool {
    !theirs.is_empty() && ours.iter().any(|one| !one.is_empty() && (one.is_subset(theirs) || theirs.is_subset(one)))
}

// ---------------------------------------------------------------- The library

/// A book of the library, with what the comparison needs.
struct Owned {
    id: i64,
    uuid: String,
    title: String,
    authors: Vec<String>,
    read: Option<Status>,
    rated: bool,
    series: Option<(String, f64)>,
    /// The title as compared, without the volume it is of its work.
    own: String,
    part: Option<(u32, u32)>,
    /// A volume of a work sold in several that its title does not say in full ("Part One").
    split: bool,
}

/// The library's books, and where each is under its titles.
struct Shelf {
    books: Vec<Owned>,
    people: Vec<Vec<BTreeSet<String>>>,
    own: HashMap<String, Vec<usize>>,
    loose: HashMap<String, Vec<usize>>,
    volumes: HashMap<(String, u64), Vec<usize>>,
    at: HashMap<i64, usize>,
    /// The books of the authors who have this word in their name.
    by_word: HashMap<String, Vec<usize>>,
}

impl Shelf {
    fn new(books: Vec<Owned>) -> Shelf {
        let mut shelf = Shelf { people: Vec::new(), own: HashMap::new(), loose: HashMap::new(), volumes: HashMap::new(), at: HashMap::new(), by_word: HashMap::new(), books: Vec::new() };
        for (at, book) in books.iter().enumerate() {
            shelf.at.insert(book.id, at);
            let people: Vec<BTreeSet<String>> = book.authors.iter().map(|name| words(name)).collect();
            for word in people.iter().flatten().collect::<BTreeSet<_>>() {
                shelf.by_word.entry(word.clone()).or_default().push(at);
            }
            shelf.people.push(people);
            shelf.own.entry(book.own.clone()).or_default().push(at);
            let (title, _) = part_of(&book.title);
            let mut loose = forms(&title);
            // "Skyward 1 - Vers les étoiles"
            loose.extend(title.split_once(" - ").map(|(_, after)| norm(after)));
            for form in loose.into_iter().filter(|form| *form != book.own && !form.is_empty()) {
                shelf.loose.entry(form).or_default().push(at);
            }
            if let Some((name, number)) = &book.series {
                shelf.volumes.entry((name.clone(), number.to_bits())).or_default().push(at);
            }
        }
        shelf.books = books;
        shelf
    }

    fn read(data: &Path) -> AppResult<Shelf> {
        let read = || -> AppResult<Vec<Owned>> {
            let conn = index::open(data)?;
            let mut stmt = conn.prepare(
                "SELECT id, uuid, json_extract(view, '$.title'), json_extract(view, '$.authors'), json_extract(view, '$.read'), json_extract(view, '$.rating'), \
                 json_extract(view, '$.series'), json_extract(view, '$.seriesIndex') FROM books ORDER BY id",
            )?;
            let rows = stmt.query_map([], |r| {
                let title = r.get::<_, Option<String>>(2)?.unwrap_or_default();
                let (plain, part) = part_of(&title);
                let series = r.get::<_, Option<String>>(6)?.map(|name| norm(&name)).zip(r.get::<_, Option<f64>>(7)?);
                Ok(Owned {
                    id: r.get(0)?,
                    uuid: r.get(1)?,
                    authors: r.get::<_, Option<String>>(3)?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
                    read: match r.get::<_, Option<String>>(4)?.as_deref() {
                        Some("read") => Some(Status::Read),
                        Some("reading") => Some(Status::Reading),
                        _ => None,
                    },
                    rated: r.get::<_, Option<i64>>(5)?.is_some_and(|stars| stars > 0),
                    series,
                    own: norm(&plain),
                    part,
                    split: part.is_none() && split_edition_base(&title).is_some(),
                    title,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        };
        read().map(Shelf::new).map_err(|error| if error.code == "database" { index::when_damaged(data, error) } else { error })
    }

    /// The books of these keys by this author, whose volume does not say otherwise.
    fn among(&self, places: &[&Vec<usize>], theirs: &BTreeSet<String>, part: Option<(u32, u32)>) -> Vec<usize> {
        let mut out: Vec<usize> = places.iter().flat_map(|p| p.iter().copied()).filter(|at| same_author(theirs, &self.people[*at]) && self.fits(*at, part)).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Whether the book can be what a line of this volume names: a whole book can be any volume's;
    /// a volume is only itself.
    fn fits(&self, at: usize, part: Option<(u32, u32)>) -> bool {
        self.books[at].part.is_none_or(|ours| part == Some(ours))
    }

    /// The books by this author whose title is this one but for a letter or two: the catalogue has
    /// its own slips ("Rythm of war"). Never two titles that differ by a number.
    fn nearly(&self, title: &str, theirs: &BTreeSet<String>, part: Option<(u32, u32)>) -> Vec<usize> {
        let digits = |text: &str| text.chars().filter(char::is_ascii_digit).collect::<String>();
        let own = norm(title);
        if own.chars().count() < 8 {
            return Vec::new();
        }
        let places: Vec<&Vec<usize>> = theirs.iter().filter_map(|word| self.by_word.get(word)).collect();
        let mut near = self.among(&places, theirs, part);
        near.retain(|at| digits(&self.books[*at].own) == digits(&own) && strsim::normalized_levenshtein(&self.books[*at].own, &own) >= 0.9);
        near
    }

    /// Whether the title of the book, found by its series and its number, agrees with the line's:
    /// one of the two gives none, or a part of them is the same.
    fn agrees(&self, at: usize, named: &Named) -> bool {
        let ours = self::named(&self.books[at].title);
        let has = |form: &String| self.books[at].own == *form || self.loose.get(form).is_some_and(|places| places.contains(&at));
        named.bare || (ours.bare && ours.volume == named.volume) || has(&named.own) || named.loose.iter().any(has)
    }

    /// The books a title names, and whether that is sure. The same number in the series is not
    /// enough when the titles differ: a translation has another title, and so has the half of a
    /// novel an edition split, whose series is then numbered otherwise ("Le Trône de fer, tome 2 :
    /// Le Donjon rouge" is of the first novel).
    fn titled(&self, named: &Named, theirs: &BTreeSet<String>, part: Option<(u32, u32)>) -> Option<(Vec<usize>, bool)> {
        let own: Vec<&Vec<usize>> = self.own.get(&named.own).into_iter().collect();
        let mut sure = self.among(&own, theirs, part);
        if let Some((series, number)) = named.volume.as_ref().filter(|_| sure.is_empty()) {
            let numbered: Vec<&Vec<usize>> = self.volumes.get(&(series.clone(), number.to_bits())).into_iter().collect();
            let numbered = self.among(&numbered, theirs, part);
            sure = numbered.iter().copied().filter(|at| self.agrees(*at, named)).collect();
            if sure.is_empty() && !numbered.is_empty() {
                return Some((numbered, false));
            }
        }
        if !sure.is_empty() {
            // (a book that is itself a volume, without saying which, is for the user to say)
            let whole = sure.iter().all(|at| !self.books[*at].split);
            return Some((sure, whole));
        }
        let mut loose: Vec<&Vec<usize>> = self.loose.get(&named.own).into_iter().collect();
        for form in &named.loose {
            loose.extend(self.own.get(form));
            loose.extend(self.loose.get(form));
        }
        let loose = self.among(&loose, theirs, part);
        (!loose.is_empty()).then_some((loose, false))
    }
}

/// The books that have this ISBN on their card.
fn with_isbn(data: &Path, isbns: &[Option<String>]) -> AppResult<Vec<Vec<i64>>> {
    let conn = index::open(data)?;
    let mut stmt = conn.prepare("SELECT rowid FROM search WHERE search MATCH ?1")?;
    let mut out = Vec::with_capacity(isbns.len());
    for isbn in isbns {
        let mut ids = Vec::new();
        if let Some(isbn) = isbn {
            let asked = match short_isbn(isbn) {
                Some(short) => format!("ids : (\"{isbn}\" OR \"{short}\")"),
                None => format!("ids : \"{isbn}\""),
            };
            for id in stmt.query_map([asked], |r| r.get::<_, i64>(0))? {
                ids.push(id?);
            }
        }
        out.push(ids);
    }
    Ok(out)
}

// ---------------------------------------------------------------- The comparison

/// What some lines say of one book.
#[derive(Default)]
struct Said {
    by: Option<By>,
    from: Vec<String>,
    /// The furthest of the lines that name the whole book.
    whole: Option<Status>,
    /// The volumes of a work sold in several, and how far each is: (of how many, which).
    parts: BTreeMap<(u32, u32), Status>,
    rating: Option<f64>,
}

impl Said {
    fn add(&mut self, line: &Line, by: By, part: Option<(u32, u32)>) {
        self.by = Some(self.by.map_or(by, |known| known.min(by)));
        self.from.push(line.title.clone());
        if let Some(status) = line.status {
            match part {
                None => self.whole = self.whole.max(Some(status)),
                Some((at, of)) => {
                    let known = self.parts.entry((of, at)).or_insert(status);
                    *known = status.max(*known);
                }
            }
        }
        // (two halves rated apart: the first said)
        self.rating = self.rating.or(line.rating);
    }

    /// How far the book is: a work sold in several volumes is read once they all are, and being
    /// read as soon as one was begun.
    fn status(&self) -> Option<Status> {
        let of_parts = self.parts.keys().map(|(of, _)| *of).collect::<BTreeSet<_>>().into_iter().filter_map(|of| {
            let known: Vec<Status> = self.parts.iter().filter(|((n, _), _)| *n == of).map(|(_, status)| *status).collect();
            if known.len() == of as usize && known.iter().all(|s| *s == Status::Read) {
                Some(Status::Read)
            } else if known.iter().any(|s| *s >= Status::Reading) {
                Some(Status::Reading)
            } else {
                known.into_iter().max()
            }
        });
        of_parts.chain(self.whole).max()
    }
}

/// The books of the library a line names, how they were found, and whether that is sure.
type Match = (Vec<usize>, By, bool);

/// Looks for one line: by its ISBN, its title, then its original title.
fn matched(shelf: &Shelf, line: &Line, ids: &[i64], originals: &HashMap<String, Vec<String>>) -> Option<Match> {
    let (title, part) = part_of(&line.title);
    let theirs = words(&line.author);
    let places: Vec<usize> = ids.iter().filter_map(|id| shelf.at.get(id).copied()).filter(|at| shelf.fits(*at, part)).collect();
    if !places.is_empty() {
        return Some((places, By::Isbn, true));
    }
    let own = shelf.titled(&named(&title), &theirs, part).map(|(places, sure)| (places, By::Title, sure));
    if own.as_ref().is_some_and(|(_, _, sure)| *sure) {
        return own;
    }
    // (the original title may be sure where the translated one was not)
    let titles = line.isbn.as_ref().and_then(|isbn| originals.get(isbn)).map(Vec::as_slice).unwrap_or_default();
    let original: Vec<Match> = titles.iter().filter_map(|t| shelf.titled(&named(t), &theirs, part)).map(|(places, sure)| (places, By::Original, sure)).collect();
    let sure = original.iter().position(|(_, _, sure)| *sure);
    let near = || titles.iter().map(|t| shelf.nearly(t, &theirs, part)).find(|places| !places.is_empty()).map(|places| (places, By::Original, false));
    match sure {
        Some(at) => original.into_iter().nth(at),
        None => own.or_else(|| original.into_iter().next()).or_else(near),
    }
}

/// Compares the lines with the library. `originals`: the original titles known of an ISBN.
fn compare(shelf: &Shelf, lines: &[Line], by_isbn: &[Vec<i64>], originals: &HashMap<String, Vec<String>>) -> Look {
    let mut matches: Vec<Option<Match>> = lines.iter().zip(by_isbn).map(|(line, ids)| matched(shelf, line, ids, originals)).collect();
    // A volume of a work sold in several is of the book its other volumes are of: the catalogue
    // often knows one half and not the other. (So is one found, but not surely, when another is.)
    let work = |line: &Line| {
        let (title, part) = part_of(&line.title);
        part.map(|(_, of)| (norm(&title), words(&line.author), of))
    };
    let mut works: HashMap<_, Match> = HashMap::new();
    for (line, found) in lines.iter().zip(&matches) {
        if let (Some(work), Some((places, by, sure))) = (work(line), found) {
            let whole: Vec<usize> = places.iter().copied().filter(|at| shelf.books[*at].part.is_none() && !shelf.books[*at].split).collect();
            if !whole.is_empty() && works.get(&work).is_none_or(|known| *sure && !known.2) {
                works.insert(work, (whole, *by, *sure));
            }
        }
    }
    for (line, found) in lines.iter().zip(&mut matches) {
        if found.as_ref().is_none_or(|(_, _, sure)| !sure)
            && let Some(known) = work(line).and_then(|work| works.get(&work)).filter(|known| found.is_none() || known.2)
        {
            *found = Some(known.clone());
        }
    }

    // what the sure lines say of each book, and what all of them do
    let mut said: BTreeMap<usize, (Said, Said)> = BTreeMap::new();
    let mut look = Look { lines: lines.len(), ..Look::default() };
    for (line, found) in lines.iter().zip(matches) {
        // (the original title may find the book, or say that it is another)
        if let Some(isbn) = line.isbn.as_ref().filter(|isbn| !matches!(found, Some((_, _, true))) && !originals.contains_key(*isbn) && !look.to_ask.contains(isbn)) {
            look.to_ask.push(isbn.clone());
        }
        match found {
            Some((places, by, sure)) => {
                let (_, part) = part_of(&line.title);
                for at in places {
                    // a book that is that very volume is read when the volume is
                    let part = part.filter(|_| shelf.books[at].part.is_none() && !shelf.books[at].split);
                    let (sure_ones, all) = said.entry(at).or_default();
                    if sure {
                        sure_ones.add(line, by, part);
                    }
                    all.add(line, by, part);
                }
            }
            None => look.missing.push(Missing { title: line.title.clone(), author: line.author.clone() }),
        }
    }
    look.askable = look.to_ask.len();
    for (at, (sure_ones, all)) in said {
        let book = &shelf.books[at];
        let news = |said: &Said| {
            let status = said.status().filter(|s| *s != Status::ToRead && Some(*s) > book.read);
            let rating = said.rating.filter(|_| !book.rated);
            (status.is_some() || rating.is_some()).then_some((status, rating))
        };
        // The sure lines first, and alone: a doubtful one adds nothing to what is proposed as
        // sure. (What it says more is proposed, to be checked, once the rest is in the library.)
        let (said, sure, (status, rating)) = if let Some(new) = news(&sure_ones) {
            (sure_ones, true, new)
        } else if let Some(new) = news(&all) {
            (all, false, new)
        } else {
            look.same += 1;
            continue;
        };
        look.found.push(Found {
            id: book.id,
            uuid: book.uuid.clone(),
            title: book.title.clone(),
            authors: book.authors.clone(),
            status,
            rating,
            by: said.by.unwrap_or(By::Title),
            sure,
            from: said.from,
        });
    }
    look
}

/// The original titles the BnF knows for these ISBNs; an ISBN it was asked about and knows none
/// for has an empty list. Whether some were left without an answer.
fn originals(net: &Net, isbns: &[String], progress: &dyn Fn(usize, usize)) -> (HashMap<String, Vec<String>>, bool) {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    let (mut unanswered, mut silent) = (false, 0);
    progress(0, isbns.len());
    for (at, some) in isbns.chunks(ASKED_AT_ONCE).enumerate() {
        if net.cancelled() || silent >= GIVEN_UP {
            break;
        }
        match bnf::by_isbns(net, some) {
            Ok(records) => {
                silent = 0;
                for isbn in some {
                    out.entry(isbn.clone()).or_default();
                }
                for (isbn, title) in records {
                    if let Some(titles) = self::isbn(&isbn).and_then(|isbn| out.get_mut(&isbn))
                        && !titles.contains(&title)
                    {
                        titles.push(title);
                    }
                }
            }
            Err(_) => {
                silent += 1;
                unanswered = true;
            }
        }
        progress(((at + 1) * ASKED_AT_ONCE).min(isbns.len()), isbns.len());
    }
    (out, unanswered && !net.cancelled())
}

/// Reads the file at `path` and says what it would change; writes nothing. With `net`, the BnF is
/// asked for the original titles of the books not found, or not surely (`progress`: ISBNs done, in
/// all).
pub fn look(data: &Path, path: &Path, net: Option<&Net>, progress: &dyn Fn(usize, usize)) -> AppResult<Look> {
    if std::fs::metadata(path)?.len() > MOST_BYTES {
        return Err(AppError::new("notReadings", path.display()));
    }
    let lines = parse(&std::fs::read(path)?).map_err(|e| AppError::new(e.code, path.display()))?;
    let shelf = Shelf::read(data)?;
    let by_isbn = with_isbn(data, &lines.iter().map(|line| line.isbn.clone()).collect::<Vec<_>>())?;
    let first = compare(&shelf, &lines, &by_isbn, &HashMap::new());
    let Some(net) = net.filter(|_| first.askable > 0) else { return Ok(first) };
    let (known, unanswered) = originals(net, &first.to_ask, progress);
    Ok(Look { unanswered, stopped: net.cancelled(), ..compare(&shelf, &lines, &by_isbn, &known) })
}

/// The marks and ratings chosen among those of a [`Look`], as the window sends them back.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Chosen {
    pub id: i64,
    pub uuid: String,
    #[serde(default)]
    pub status: Option<Status>,
    #[serde(default)]
    pub rating: Option<f64>,
}

impl Chosen {
    pub fn brought(&self) -> Brought {
        let status = match self.status {
            Some(Status::Read) => Some("read"),
            Some(Status::Reading) => Some("reading"),
            _ => None,
        };
        Brought { status, rating: self.rating }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "\"ISBN\";\"Titre\";\"Auteur\";\"Editeur\";\"Date de publication\";\"Date d`entrée dans Babelio\";\"Statut\";\"Note\"\r\n";

    fn file(lines: &[(&str, &str, &str, &str, &str)]) -> Vec<u8> {
        let mut text = HEAD.to_string();
        for (isbn, title, author, status, note) in lines {
            text.push_str(&format!("\"{isbn}\";\"{title}\";\"{author}\";\"Éditeur\";\"2015-05-20\";\"2026-12-26 20:49:28\";\"{status}\";\"{note}\"\r\n"));
        }
        encoding_rs::WINDOWS_1252.encode(&text).0.into_owned()
    }

    fn owned(id: i64, title: &str, author: &str, read: Option<Status>) -> Owned {
        let (plain, part) = part_of(title);
        Owned {
            id,
            uuid: format!("u{id}"),
            title: title.into(),
            authors: vec![author.into()],
            read,
            rated: false,
            series: None,
            own: norm(&plain),
            part,
            split: part.is_none() && split_edition_base(title).is_some(),
        }
    }

    fn looked(books: Vec<Owned>, bytes: &[u8], originals: &[(&str, &str)]) -> Look {
        let lines = parse(bytes).unwrap();
        let known = originals.iter().map(|(isbn, title)| (isbn.to_string(), vec![title.to_string()])).collect();
        compare(&Shelf::new(books), &lines, &vec![vec![]; lines.len()], &known)
    }

    #[test]
    fn reads_the_file_babelio_writes() {
        let bytes = file(&[
            ("9782000000013", "La mer émeraude ", "Durand Zoé", "A lire", "0.0"),
            ("2-266-08068-7", "Le \"grand\" livre; suite", "Durand Zoé", "En cours", "3.5"),
            ("", "Un autre", "Durand Zoé", "Lu", "4.0"),
            ("", "Dit \"non\"", "Durand Zoé", "Abandonné", "7"),
        ]);
        assert!(std::str::from_utf8(&bytes).is_err());
        let lines = parse(&bytes).unwrap();
        assert_eq!(lines[0], Line { isbn: Some("9782000000013".into()), title: "La mer émeraude".into(), author: "Durand Zoé".into(), status: Some(Status::ToRead), rating: None });
        assert_eq!((lines[1].title.as_str(), lines[1].isbn.as_deref(), lines[1].rating), ("Le \"grand\" livre; suite", Some("9782266080682"), Some(3.5)));
        assert_eq!((lines[2].status, lines[2].isbn.as_deref(), lines[2].rating), (Some(Status::Read), None, Some(4.0)));
        assert_eq!((lines[3].title.as_str(), lines[3].status, lines[3].rating), ("Dit \"non\"", None, None));
        // the same in UTF-8, as a spreadsheet saves it, with commas and quotes only where needed
        let saved = parse("\u{feff}ISBN,Titre,Auteur,Statut\n,\"Dire \"\"non\"\"\",Durand Zoé,Lu".as_bytes()).unwrap();
        assert_eq!((saved.len(), saved[0].title.as_str(), saved[0].status), (1, "Dire \"non\"", Some(Status::Read)));
    }

    #[test]
    fn says_a_file_that_is_no_list_of_readings() {
        for bytes in [&b""[..], b"title;author\nMort;Pratchett", b"\x00\x01\x02\xff"] {
            assert_eq!(parse(bytes).unwrap_err().code, "notReadings");
        }
    }

    #[test]
    fn writes_an_isbn_both_ways() {
        assert_eq!(isbn("2-266-08068-7").as_deref(), Some("9782266080682"));
        assert_eq!(short_isbn("9782266080682").as_deref(), Some("2266080687"));
        assert_eq!(isbn("12345"), None);
        assert_eq!(short_isbn("9791032102138"), None);
    }

    #[test]
    fn takes_a_title_apart() {
        assert_eq!(part_of("La voie des rois (1/2)"), ("La voie des rois".into(), Some((1, 2))));
        assert_eq!(part_of("Fahrenheit (451)"), ("Fahrenheit (451)".into(), None));
        let n = named("Fils des brumes, tome 1 : L'Empire ultime");
        assert_eq!((n.own.as_str(), n.volume), ("empire ultime", Some(("fils des brumes".into(), 1.0))));
        assert_eq!(named("Les Annales, tome 2,5 : Entre deux").volume, Some(("annales".into(), 2.5)));
        assert_eq!(named("Dune").volume, None);
    }

    #[test]
    fn finds_a_book_by_its_title_and_its_author_turned_round() {
        let books = || vec![owned(1, "La Voie des rois", "Brandon Sanderson", None), owned(2, "La Voie des rois", "Quelqu'un Autre", None)];
        let look = looked(books(), &file(&[("", "Les archives, tome 1 : La voie des rois", "Sanderson Brandon", "Lu", "4.5")]), &[]);
        assert_eq!(look.found.len(), 1);
        let found = &look.found[0];
        assert_eq!((found.id, found.status, found.rating, found.by, found.sure), (1, Some(Status::Read), Some(4.5), By::Title, true));
    }

    #[test]
    fn keeps_the_volumes_of_a_series_apart() {
        // the titles differ by one figure: "tome 1" is not "tome 2"
        let mut second = owned(2, "Autre titre", "Zoé Durand", None);
        second.series = Some(("saga longue de la mer".into(), 2.0));
        let look = looked(vec![owned(1, "Saga longue de la mer, tome 1", "Zoé Durand", None), second], &file(&[("", "Saga longue de la mer, tome 2", "Durand Zoé", "Lu", "0.0")]), &[]);
        assert_eq!(look.found.iter().map(|f| (f.id, f.sure)).collect::<Vec<_>>(), [(2, true)]);
    }

    #[test]
    fn a_part_of_the_title_alone_is_proposed_and_not_sure() {
        let look = looked(vec![owned(1, "Dune", "Frank Herbert", None)], &file(&[("", "Dune : le messie", "Herbert Frank", "Lu", "0.0")]), &[]);
        assert_eq!(look.found.iter().map(|f| (f.id, f.sure)).collect::<Vec<_>>(), [(1, false)]);
    }

    #[test]
    fn what_is_sure_comes_from_sure_lines_only() {
        let dune = || vec![owned(1, "Dune", "Frank Herbert", None)];
        let said = |lines: &[(&str, &str, &str, &str, &str)]| looked(dune(), &file(lines), &[]).found.into_iter().map(|f| (f.status, f.rating, f.sure)).collect::<Vec<_>>();
        let messiah = ("", "Dune : le messie", "Herbert Frank", "Lu", "2.0");
        // the line of the book itself says it is not read: what the other says stays to be checked
        for lines in [[messiah, ("", "Dune", "Herbert Frank", "A lire", "0.0")], [("", "Dune", "Herbert Frank", "A lire", "0.0"), messiah]] {
            assert_eq!(said(&lines), [(Some(Status::Read), Some(2.0), false)]);
        }
        // it says something new: that alone is proposed, and is sure
        assert_eq!(said(&[messiah, ("", "Dune", "Herbert Frank", "En cours", "0.0")]), [(Some(Status::Reading), None, true)]);
        assert_eq!(said(&[messiah, ("", "Dune", "Herbert Frank", "A lire", "4.5")]), [(None, Some(4.5), true)]);
        assert_eq!(looked(dune(), &file(&[messiah, ("", "Dune", "Herbert Frank", "Lu", "4.5")]), &[]).found[0].from, ["Dune"]);
    }

    /// The cases of the review of 2026-12-28, as it tried them.
    #[test]
    fn the_reviews_two_wrong_marks_are_not_ticked() {
        let dune = |first: (&str, &str)| {
            let lines = [("", "Dune", "Herbert Frank", first.0, first.1), ("", "Dune : le messie", "Herbert Frank", "Lu", "2.0")];
            looked(vec![owned(1, "Dune", "Frank Herbert", None)], &file(&lines), &[]).found
        };
        // read, not rated: the other's two stars are not lent to it
        let found = dune(("Lu", "0.0"));
        assert_eq!(found.iter().map(|f| (f.status, f.rating, f.sure)).collect::<Vec<_>>(), [(Some(Status::Read), None, true)]);
        assert_eq!(found[0].from, ["Dune"]);
        // to read: nothing of the other's is ticked
        assert!(dune(("A lire", "0.0")).iter().all(|f| !f.sure));

        let mut storm = owned(3, "A Storm of Swords", "George R.R. Martin", None);
        storm.series = Some((norm("Le Trône de fer"), 3.0));
        let look = looked(vec![storm], &file(&[("", "Le Trône de fer, tome 3 : La Bataille des rois", "Martin George R.R.", "Lu", "4.0")]), &[]);
        assert_eq!(look.found.iter().map(|f| (f.id, f.sure)).collect::<Vec<_>>(), [(3, false)]);
    }

    /// French editions split novels and number the halves: the second book of the file is the
    /// second half of the first novel.
    #[test]
    fn the_same_number_under_another_title_is_not_sure() {
        let numbered = |id: i64, title: &str, number: f64| {
            let mut book = owned(id, title, "George R. R. Martin", None);
            book.series = Some((norm("Le Trône de fer"), number));
            book
        };
        let books = || vec![numbered(1, "A Game of Thrones", 1.0), numbered(2, "A Clash of Kings", 2.0)];
        let line = |title: &str| file(&[("9782000000013", title, "Martin George R. R.", "Lu", "0.0")]);
        let found = |look: Look| look.found.into_iter().map(|f| (f.id, f.by, f.sure)).collect::<Vec<_>>();
        let keep = "Le Trône de fer, tome 2 : Le Donjon rouge";
        // proposed all the same: it is how a translated title is found
        let look = looked(books(), &line(keep), &[]);
        assert_eq!(look.askable, 1, "its original title may be asked for");
        assert_eq!(found(look), [(2, By::Title, false)]);
        // a sure original title wins
        assert_eq!(found(looked(books(), &line(keep), &[("9782000000013", "A Game of Thrones")])), [(1, By::Original, true)]);
        // no other title in the line, or in the book, to say it is another: sure
        assert_eq!(found(looked(books(), &line("Le Trône de fer, tome 2"), &[])), [(2, By::Title, true)]);
        assert_eq!(found(looked(vec![numbered(2, "Le Trône de fer, tome 2", 2.0)], &line(keep), &[])), [(2, By::Title, true)]);
        // a part of the title is the same besides the number: sure
        assert_eq!(found(looked(vec![numbered(2, "Le Donjon rouge (édition de poche)", 2.0)], &line(keep), &[])), [(2, By::Title, true)]);
    }

    /// One half found by its number alone, the other by its original title: both are of that book.
    #[test]
    fn a_doubtful_half_follows_the_sure_one() {
        let mut second = owned(1, "Words of Radiance", "Brandon Sanderson", None);
        second.series = Some(("archives".into(), 2.0));
        let bytes = file(&[
            ("9782000000020", "Les archives, tome 2 : Les Radieux (2/2)", "Sanderson Brandon", "Lu", "0.0"),
            ("9782000000013", "Les archives, tome 2 : Les Radieux (1/2)", "Sanderson Brandon", "Lu", "0.0"),
        ]);
        let look = looked(vec![second], &bytes, &[("9782000000013", "Words of radiance")]);
        assert_eq!(look.found.iter().map(|f| (f.status, f.sure)).collect::<Vec<_>>(), [(Some(Status::Read), true)]);
    }

    #[test]
    fn finds_the_book_in_its_first_language_by_its_original_title() {
        let bytes = file(&[("9782000000013", "Les archives, tome 3 : Justicière (1/2)", "Sanderson Brandon", "Lu", "0.0")]);
        let books = || vec![owned(1, "Oathbringer", "Brandon Sanderson", None)];
        let before = looked(books(), &bytes, &[]);
        assert_eq!((before.found.len(), before.missing.len(), before.askable), (0, 1, 1));
        let after = looked(books(), &bytes, &[("9782000000013", "Oathbringer")]);
        // one half of two: being read
        assert_eq!((after.found[0].status, after.found[0].by, after.missing.len()), (Some(Status::Reading), By::Original, 0));
        // asked, and nothing known: not to be asked again
        let nothing = looked(books(), &bytes, &[("9782000000013", "Something Else")]);
        assert_eq!((nothing.missing.len(), nothing.askable), (1, 0));
    }

    #[test]
    fn a_book_in_two_volumes_is_read_when_both_are() {
        let two = |second: &str| file(&[("", "Justicière (2/2)", "Sanderson Brandon", second, "0.0"), ("", "Justicière (1/2)", "Sanderson Brandon", "Lu", "0.0")]);
        let whole = |second: &str| looked(vec![owned(1, "Justicière", "Brandon Sanderson", None)], &two(second), &[]).found[0].status;
        assert_eq!(whole("Lu"), Some(Status::Read));
        assert_eq!(whole("A lire"), Some(Status::Reading));
        // a library that has the volumes: each its own
        let look = looked(vec![owned(1, "Justicière (1/2)", "Brandon Sanderson", None), owned(2, "Justicière (2/2)", "Brandon Sanderson", None)], &two("A lire"), &[]);
        assert_eq!(look.found.iter().map(|f| (f.id, f.status)).collect::<Vec<_>>(), [(1, Some(Status::Read))]);
        assert_eq!(look.same, 1);
    }

    #[test]
    fn a_volume_the_catalogue_does_not_know_is_of_the_book_of_the_other() {
        let bytes = file(&[
            ("9782000000020", "Les archives, tome 2 : Les Radieux (2/2)", "Sanderson Brandon", "Lu", "0.0"),
            ("9782000000013", "Les archives, tome 2 : Les Radieux (1/2)", "Sanderson Brandon", "Lu", "0.0"),
        ]);
        let look = looked(vec![owned(1, "Words of Radiance", "Brandon Sanderson", None)], &bytes, &[("9782000000013", "Words of radiance")]);
        assert_eq!((look.found.len(), look.found[0].status, look.found[0].sure, look.missing.len()), (1, Some(Status::Read), true, 0));
    }

    #[test]
    fn a_slip_in_the_catalogue_is_proposed_and_not_sure() {
        let bytes = file(&[("9782000000013", "Rythme de guerre", "Sanderson Brandon", "Lu", "0.0")]);
        let books = || vec![owned(1, "Rhythm of War", "Brandon Sanderson", None), owned(2, "Rhythm of War", "Quelqu'un Autre", None)];
        assert_eq!(looked(books(), &bytes, &[("9782000000013", "Rythm of war")]).found.iter().map(|f| (f.id, f.sure)).collect::<Vec<_>>(), [(1, false)]);
        // one figure is another volume, not a slip
        assert_eq!(looked(vec![owned(1, "White Sand, Volume 1", "Brandon Sanderson", None)], &bytes, &[("9782000000013", "White Sand, Volume 2")]).found, []);
    }

    #[test]
    fn a_mark_never_goes_back_and_a_rating_is_kept() {
        let mut rated = owned(1, "Mort", "Terry Pratchett", Some(Status::Read));
        rated.rated = true;
        let look = looked(
            vec![rated, owned(2, "Thud!", "Terry Pratchett", Some(Status::Read))],
            &file(&[("", "Mort", "Pratchett Terry", "En cours", "2.0"), ("", "Thud!", "Pratchett Terry", "A lire", "5.0")]),
            &[],
        );
        assert_eq!(look.same, 1);
        assert_eq!(look.found.iter().map(|f| (f.id, f.status, f.rating)).collect::<Vec<_>>(), [(2, None, Some(5.0))]);
    }
}
