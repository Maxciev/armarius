//! The lines of a file of readings looked for among the library's books, and what they say that the
//! books' cards do not: by the ISBN, by the title and the author, by the series and its number, then
//! by the original title when it is known.
//!
//! A book sold in two volumes ("(1/2)", "(2/2)") that the library holds whole is read once both
//! halves are.

use super::{By, Found, Line, Look, Missing, Service, Status};
use crate::error::AppResult;
use crate::folder::card::Card;
use crate::folder::{index, marks, people, shelves};
use crate::titles::{forms, norm, split_edition_base};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

// ---------------------------------------------------------------- Titles

/// A title without the volume it is of a work sold in several ("(1/2)"), and that volume.
pub(super) fn part_of(title: &str) -> (String, Option<(u32, u32)>) {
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
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Named {
    /// The title that names the book, as compared: what follows "…, tome 3 :", else the whole.
    pub(super) own: String,
    /// The series and the number said with it.
    pub(super) volume: Option<(String, f64)>,
    /// The series and the number are all it says: no title after them.
    bare: bool,
    /// Other ways it may be written: enough to propose the book, not to be sure of it.
    loose: HashSet<String>,
}

/// "Fils des brumes, tome 1 : L'Empire ultime": the series, its number, the title.
pub(super) fn named(title: &str) -> Named {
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

/// The words of a name, its initials left out. A single character of Chinese or Japanese is a name
/// ("李 白"), not an initial.
pub(super) fn words(name: &str) -> BTreeSet<String> {
    let initial = |word: &str| word.chars().count() == 1 && word.chars().all(|c| c < '\u{2E80}');
    norm(name).split(' ').filter(|word| !word.is_empty() && !initial(word)).map(str::to_string).collect()
}

/// Whether one of the book's authors is one of the file's ("Sanderson Brandon" is "Brandon
/// Sanderson").
fn same_author(theirs: &[BTreeSet<String>], ours: &[BTreeSet<String>]) -> bool {
    let same = |one: &BTreeSet<String>, other: &BTreeSet<String>| !one.is_empty() && !other.is_empty() && (one.is_subset(other) || other.is_subset(one));
    ours.iter().any(|one| theirs.iter().any(|other| same(one, other)))
}

// ---------------------------------------------------------------- The library

/// A book of the library, with what the comparison needs.
pub(super) struct Owned {
    pub id: i64,
    uuid: String,
    pub title: String,
    authors: Vec<String>,
    pub folder: String,
    /// Set aside, being read or read.
    pub read: Option<Status>,
    /// On the shelf "To read".
    pub wanted: bool,
    /// The days it was finished.
    pub finished: Vec<String>,
    /// Of a book being read, the day it last was, when the card says it.
    last: Option<String>,
    /// Its stars.
    pub rated: Option<f64>,
    series: Option<(String, f64)>,
    /// The title as compared, without the volume it is of its work.
    own: String,
    part: Option<(u32, u32)>,
    /// A volume of a work sold in several that its title does not say in full ("Part One").
    split: bool,
}

impl Owned {
    /// Not one volume of a work sold in several.
    pub fn whole(&self) -> bool {
        self.part.is_none() && !self.split
    }
}

/// The library's books, and where each is under its titles.
pub(super) struct Shelf {
    pub books: Vec<Owned>,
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

    pub(super) fn read(library: &Path, data: &Path) -> AppResult<Shelf> {
        // (a shelf that cannot be read is said when a book is put on it)
        // (the reading of who is at the window, as the index shows it)
        let person = index::shown(data)?;
        let wanted: HashSet<String> = shelves::hand_books(library, &shelves::to_read_of(person.as_deref())).unwrap_or_default().into_iter().collect();
        let whose = people::Whose::of(person);
        let read = || -> AppResult<Vec<Owned>> {
            let conn = index::open(data)?;
            let mut stmt = conn.prepare(
                "SELECT id, uuid, json_extract(view, '$.title'), json_extract(view, '$.authors'), json_extract(view, '$.read'), json_extract(view, '$.rating'), \
                 json_extract(view, '$.series'), json_extract(view, '$.seriesIndex'), \
                 (SELECT group_concat(day) FROM finished_days WHERE book = books.id), folder FROM books ORDER BY id",
            )?;
            let rows = stmt.query_map([], |r| {
                let title = r.get::<_, Option<String>>(2)?.unwrap_or_default();
                let (plain, part) = part_of(&title);
                let series = r.get::<_, Option<String>>(6)?.map(|name| norm(&name)).zip(r.get::<_, Option<f64>>(7)?);
                let read = match r.get::<_, Option<String>>(4)?.as_deref() {
                    Some("read") => Some(Status::Read),
                    Some("reading") => Some(Status::Reading),
                    Some("aside") => Some(Status::Aside),
                    _ => None,
                };
                // (the index does not have it, and few books are being read at once)
                let folder: String = r.get(9)?;
                let last = (read == Some(Status::Reading)).then(|| people::said_by(library, &whose, Card::read(&library.join(&folder)).ok()?).ok()).flatten();
                Ok(Owned {
                    id: r.get(0)?,
                    wanted: wanted.contains(&r.get::<_, String>(1)?),
                    uuid: r.get(1)?,
                    authors: r.get::<_, Option<String>>(3)?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
                    folder,
                    read,
                    last: last.and_then(|card| card.reading?.date?.get(..10).map(str::to_string)),
                    finished: r.get::<_, Option<String>>(8)?.map(|days| days.split(',').map(str::to_string).collect()).unwrap_or_default(),
                    rated: r.get::<_, Option<i64>>(5)?.filter(|stars| *stars > 0).map(|stars| stars as f64 / 2.0),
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
    fn among(&self, places: &[&Vec<usize>], theirs: &[BTreeSet<String>], part: Option<(u32, u32)>) -> Vec<usize> {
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
    fn nearly(&self, title: &str, theirs: &[BTreeSet<String>], part: Option<(u32, u32)>) -> Vec<usize> {
        let digits = |text: &str| text.chars().filter(char::is_ascii_digit).collect::<String>();
        let own = norm(title);
        if own.chars().count() < 8 {
            return Vec::new();
        }
        let places: Vec<&Vec<usize>> = theirs.iter().flatten().filter_map(|word| self.by_word.get(word)).collect();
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
    fn titled(&self, named: &Named, theirs: &[BTreeSet<String>], part: Option<(u32, u32)>) -> Option<(Vec<usize>, bool)> {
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

/// The same ISBN as ten characters, for the books that have it so.
fn short_isbn(isbn: &str) -> Option<String> {
    let body = isbn.strip_prefix("978")?.get(..9)?;
    let sum: u32 = body.bytes().zip((2..=10).rev()).map(|(b, weight)| u32::from(b - b'0') * weight).sum();
    Some(match (11 - sum % 11) % 11 {
        10 => format!("{body}X"),
        check => format!("{body}{check}"),
    })
}

/// The books that have this ISBN on their card.
pub(super) fn with_isbn(data: &Path, isbns: &[Option<String>]) -> AppResult<Vec<Vec<i64>>> {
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
    /// The place in the file of the first of them.
    first: Option<usize>,
    by: Option<By>,
    from: Vec<String>,
    /// The furthest of the lines that name the whole book.
    whole: Option<Status>,
    /// The days those say it was finished.
    days: BTreeSet<String>,
    /// The volumes of a work sold in several (of how many, which): how far each is, and the last day
    /// it was finished.
    parts: BTreeMap<(u32, u32), (Status, Option<String>)>,
    rating: Option<f64>,
    rounded: bool,
}

impl Said {
    fn add(&mut self, at: usize, line: &Line, by: By, part: Option<(u32, u32)>) {
        self.first = self.first.or(Some(at));
        self.by = Some(self.by.map_or(by, |known| known.min(by)));
        self.from.push(line.title.clone());
        if let Some(status) = line.status {
            match part {
                None => {
                    self.whole = self.whole.max(Some(status));
                    self.days.extend(line.finished.iter().cloned());
                }
                Some((at, of)) => {
                    let known = self.parts.entry((of, at)).or_insert((status, None));
                    known.0 = status.max(known.0);
                    known.1 = known.1.take().max(line.finished.iter().max().cloned());
                }
            }
        }
        // (two halves rated apart: the first said)
        if self.rating.is_none() {
            (self.rating, self.rounded) = (line.rating, line.rounded);
        }
    }

    /// How far the book is: a work sold in several volumes is read once they all are, and being
    /// read as soon as one was begun.
    fn status(&self) -> Option<Status> {
        let of_parts = self.parts.keys().map(|(of, _)| *of).collect::<BTreeSet<_>>().into_iter().filter_map(|of| {
            let known: Vec<Status> = self.parts.iter().filter(|((n, _), _)| *n == of).map(|(_, (status, _))| *status).collect();
            if known.len() == of as usize && known.iter().all(|s| *s == Status::Read) {
                Some(Status::Read)
            } else if known.iter().any(|s| *s >= Status::Reading) && !(known.contains(&Status::Aside) && !known.contains(&Status::Reading)) {
                Some(Status::Reading)
            } else if known.contains(&Status::Aside) {
                // (one volume read, the next given up: so is the work)
                Some(Status::Aside)
            } else {
                known.into_iter().max()
            }
        });
        of_parts.chain(self.whole).max()
    }

    /// The days the book was finished: a work sold in several volumes, the day the last of them was.
    fn finished(&self) -> Vec<String> {
        let of_parts = self.parts.keys().map(|(of, _)| *of).collect::<BTreeSet<_>>().into_iter().filter_map(|of| {
            let known: Vec<&(Status, Option<String>)> = self.parts.iter().filter(|((n, _), _)| *n == of).map(|(_, said)| said).collect();
            let whole = known.len() == of as usize && known.iter().all(|(status, day)| *status == Status::Read && day.is_some());
            whole.then(|| known.into_iter().filter_map(|(_, day)| day.clone()).max()).flatten()
        });
        of_parts.chain(self.days.iter().cloned()).collect()
    }
}

/// The books of the library a line names, how they were found, and whether that is sure.
type Match = (Vec<usize>, By, bool);

/// Looks for one line: by its ISBN, its title, then its original title.
fn matched(shelf: &Shelf, line: &Line, ids: &[i64], originals: &HashMap<String, Vec<String>>) -> Option<Match> {
    let (part, theirs) = (line.part, &line.people);
    let places: Vec<usize> = ids.iter().filter_map(|id| shelf.at.get(id).copied()).filter(|at| shelf.fits(*at, part)).collect();
    if !places.is_empty() {
        return Some((places, By::Isbn, true));
    }
    let own = shelf.titled(&line.named, theirs, part).map(|(places, sure)| (places, By::Title, sure));
    if own.as_ref().is_some_and(|(_, _, sure)| *sure) {
        return own;
    }
    // (the original title may be sure where the translated one was not)
    let titles = line.isbn.as_ref().and_then(|isbn| originals.get(isbn)).map(Vec::as_slice).unwrap_or_default();
    let original: Vec<Match> = titles.iter().filter_map(|t| shelf.titled(&named(t), theirs, part)).map(|(places, sure)| (places, By::Original, sure)).collect();
    let sure = original.iter().position(|(_, _, sure)| *sure);
    let near = || titles.iter().map(|t| shelf.nearly(t, theirs, part)).find(|places| !places.is_empty()).map(|places| (places, By::Original, false));
    match sure {
        Some(at) => original.into_iter().nth(at),
        None => own.or_else(|| original.into_iter().next()).or_else(near),
    }
}

/// Of each line, the books of the library it surely names: whole books, not the volumes of a work
/// sold in several.
pub(super) fn surely(shelf: &Shelf, lines: &[Line], by_isbn: &[Vec<i64>], originals: &HashMap<String, Vec<String>>) -> Vec<Vec<usize>> {
    let places = |(line, ids): (&Line, &Vec<i64>)| match matched(shelf, line, ids, originals) {
        Some((places, _, true)) if line.part.is_none() => places.into_iter().filter(|at| shelf.books[*at].whole()).collect(),
        _ => Vec::new(),
    };
    lines.iter().zip(by_isbn).map(places).collect()
}

/// Compares the lines with the library. `originals`: the original titles known of an ISBN.
pub(super) fn compare(shelf: &Shelf, kind: Service, lines: &[Line], by_isbn: &[Vec<i64>], originals: &HashMap<String, Vec<String>>, now: i64) -> Look {
    let mut matches: Vec<Option<Match>> = lines.iter().zip(by_isbn).map(|(line, ids)| matched(shelf, line, ids, originals)).collect();
    // A volume of a work sold in several is of the book its other volumes are of: the catalogue
    // often knows one half and not the other. (So is one found, but not surely, when another is.)
    let work = |line: &Line| {
        let volume = line.named.volume.as_ref().map(|(series, number)| (series.clone(), number.to_bits()));
        line.part.map(|(_, of)| (line.named.own.clone(), volume, line.people.clone(), of))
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
    let mut look = Look { kind, lines: lines.len(), ..Look::default() };
    for (n, (line, found)) in lines.iter().zip(matches).enumerate() {
        // (the original title may find the book, or say that it is another)
        if let Some(isbn) = line.isbn.as_ref().filter(|isbn| kind.asks_of(isbn) && !matches!(found, Some((_, _, true))) && !originals.contains_key(*isbn) && !look.to_ask.contains(isbn)) {
            look.to_ask.push(isbn.clone());
        }
        match found {
            Some((places, by, sure)) => {
                for at in places {
                    // a book that is that very volume is read when the volume is
                    let part = line.part.filter(|_| shelf.books[at].part.is_none() && !shelf.books[at].split);
                    let (sure_ones, all) = said.entry(at).or_default();
                    if sure {
                        sure_ones.add(n, line, by, part);
                    }
                    all.add(n, line, by, part);
                }
            }
            None => look.missing.push(Missing { title: line.title.clone(), author: line.author.clone() }),
        }
    }
    look.askable = look.to_ask.len();
    let mut found = Vec::new();
    for (at, (sure_ones, all)) in said {
        let book = &shelf.books[at];
        let news = |said: &Said| {
            let known = said.status();
            let finished = if known == Some(Status::Read) { marks::more_days(&book.finished, &said.finished(), now) } else { Vec::new() };
            // a book read years ago, and being read again here: the day is new, and it stays begun
            let again = book.last.as_ref().is_some_and(|last| marks::before(&said.finished(), last));
            let new = Found {
                id: book.id,
                uuid: book.uuid.clone(),
                title: book.title.clone(),
                authors: book.authors.clone(),
                status: known.filter(|s| match s {
                    Status::Read => book.read != Some(Status::Read) && !again,
                    Status::Reading => book.read.is_none(),
                    Status::Aside | Status::ToRead => false,
                }),
                aside: known == Some(Status::Aside) && matches!(book.read, None | Some(Status::Reading)),
                to_read: known == Some(Status::ToRead) && book.read.is_none() && !book.wanted,
                finished,
                rating: said.rating.filter(|_| book.rated.is_none()),
                by: said.by.unwrap_or(By::Title),
                sure: true,
                begun: known == Some(Status::Aside) && book.read == Some(Status::Reading),
                from: said.from.clone(),
            };
            (new.status.is_some() || new.aside || new.to_read || !new.finished.is_empty() || new.rating.is_some()).then_some(new)
        };
        // The sure lines first, and alone: a doubtful one adds nothing to what is proposed as
        // sure. (What it says more is proposed, to be checked, once the rest is in the library.)
        let (said, sure, new) = if let Some(new) = news(&sure_ones) {
            (sure_ones, true, new)
        } else if let Some(new) = news(&all) {
            (all, false, new)
        } else {
            look.same += 1;
            continue;
        };
        look.rounded += usize::from(new.rating.is_some() && said.rounded);
        // (whether it was given up before or after it was begun here, the file does not say)
        found.push((said.first, Found { sure: sure && !new.begun, ..new }));
    }
    found.sort_by_key(|(first, _)| *first);
    look.found = found.into_iter().map(|(_, found)| found).collect();
    look
}

#[cfg(test)]
mod tests {
    use super::super::babelio::tests::file;
    use super::super::{goodreads, parse, storygraph};
    use super::*;

    /// 2026-11-23, at 10:30.
    const NOW: i64 = 1_795_429_800;

    fn owned(id: i64, title: &str, author: &str, read: Option<Status>) -> Owned {
        let (plain, part) = part_of(title);
        Owned {
            id,
            uuid: format!("u{id}"),
            title: title.into(),
            authors: vec![author.into()],
            folder: String::new(),
            read,
            wanted: false,
            finished: Vec::new(),
            last: None,
            rated: None,
            series: None,
            own: norm(&plain),
            part,
            split: part.is_none() && split_edition_base(title).is_some(),
        }
    }

    fn looked(books: Vec<Owned>, bytes: &[u8], originals: &[(&str, &str)]) -> Look {
        let (kind, lines, _) = parse(bytes).unwrap();
        let known = originals.iter().map(|(isbn, title)| (isbn.to_string(), vec![title.to_string()])).collect();
        compare(&Shelf::new(books), kind, &lines, &vec![vec![]; lines.len()], &known, NOW)
    }

    #[test]
    fn writes_an_isbn_in_ten_characters() {
        assert_eq!(short_isbn("9782266080682").as_deref(), Some("2266080687"));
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
    fn an_author_named_with_two_characters_has_no_initials() {
        let text = "Title,Author,Exclusive Shelf\n静夜思,白 李,read\n";
        let look = looked(vec![owned(1, "静夜思", "李 白", None), owned(2, "静夜思", "杜 甫", None)], text.as_bytes(), &[]);
        assert_eq!(look.found.iter().map(|f| (f.id, f.sure)).collect::<Vec<_>>(), [(1, true)]);
        // the initials of the other scripts are still left out
        assert_eq!(words("J. R. R. Tolkien"), words("Tolkien"));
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
        // the line of the book itself says it is to be read: that alone is proposed, nothing of the other
        for lines in [[messiah, ("", "Dune", "Herbert Frank", "A lire", "0.0")], [("", "Dune", "Herbert Frank", "A lire", "0.0"), messiah]] {
            let found = looked(dune(), &file(&lines), &[]).found;
            assert_eq!(found.iter().map(|f| (f.to_read, f.status, f.rating, f.sure)).collect::<Vec<_>>(), [(true, None, None, true)]);
            // it is on that shelf already: what the other says is shown, to be checked
            let mut wanted = dune();
            wanted[0].wanted = true;
            let found = looked(wanted, &file(&lines), &[]).found;
            assert_eq!(found.iter().map(|f| (f.to_read, f.status, f.rating, f.sure)).collect::<Vec<_>>(), [(false, Some(Status::Read), Some(2.0), false)]);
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
        let found = dune(("A lire", "0.0"));
        assert_eq!(found.iter().map(|f| (f.to_read, f.status, f.rating)).collect::<Vec<_>>(), [(true, None, None)]);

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
        assert_eq!(look.found.iter().map(|f| (f.id, f.status, f.to_read)).collect::<Vec<_>>(), [(2, None, true), (1, Some(Status::Read), false)]);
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
        rated.rated = Some(4.0);
        let look = looked(
            vec![rated, owned(2, "Thud!", "Terry Pratchett", Some(Status::Read))],
            &file(&[("", "Mort", "Pratchett Terry", "En cours", "2.0"), ("", "Thud!", "Pratchett Terry", "A lire", "5.0")]),
            &[],
        );
        assert_eq!(look.same, 1);
        assert_eq!(look.found.iter().map(|f| (f.id, f.status, f.rating)).collect::<Vec<_>>(), [(2, None, Some(5.0))]);
    }

    fn goodreads_file(lines: &[[&str; 9]]) -> Vec<u8> {
        [goodreads::tests::HEAD.to_string()].into_iter().chain(lines.iter().map(|line| goodreads::tests::line(*line))).collect::<String>().into_bytes()
    }

    /// Every mark of a file on a book in every state here.
    #[test]
    fn a_mark_of_a_file_only_goes_forward() {
        // what is proposed, and whether it is chosen in advance
        let news = |here: Option<Status>, shelf: &str| {
            let look = looked(vec![owned(1, "Mort", "Terry Pratchett", here)], &goodreads_file(&[["Mort (Discworld, #4)", "Terry Pratchett", "", "", "0", "", "", shelf, ""]]), &[]);
            assert_eq!(look.found.len() + look.same, 1);
            let said = |f: &Found| match (f.status, f.aside, f.to_read) {
                (Some(Status::Read), false, false) => "read",
                (Some(Status::Reading), false, false) => "reading",
                (None, true, false) => "aside",
                (None, false, true) => "to read",
                other => panic!("{other:?}"),
            };
            look.found.first().map(|f| (said(f), f.sure))
        };
        let (none, aside, reading, read) = (None, Some(Status::Aside), Some(Status::Reading), Some(Status::Read));
        for (shelf, expected) in [
            ("to-read", [Some(("to read", true)), None, None, None]),
            // (being read here, and given up there: which came last, the file does not say)
            ("did-not-finish", [Some(("aside", true)), None, Some(("aside", false)), None]),
            ("currently-reading", [Some(("reading", true)), None, None, None]),
            ("read", [Some(("read", true)), Some(("read", true)), Some(("read", true)), None]),
            ("lent", [None, None, None, None]),
        ] {
            assert_eq!([none, aside, reading, read].map(|here| news(here, shelf)), expected, "{shelf}");
        }
    }

    #[test]
    fn a_title_of_goodreads_finds_its_book() {
        let numbered = |title: &str, number: f64| {
            let mut book = owned(1, title, "Terry Pratchett", None);
            book.series = Some((norm("Discworld"), number));
            book
        };
        let line = |isbn: &'static str| ["Mort (Discworld, #4; Death, #1)", "Terry Pratchett", "", isbn, "0", "", "", "read", ""];
        let found = |book: Owned| looked(vec![book], &goodreads_file(&[line("")]), &[]).found.iter().map(|f| (f.by, f.sure)).collect::<Vec<_>>();
        assert_eq!(found(owned(1, "Mort", "Terry Pratchett", None)), [(By::Title, true)]);
        assert_eq!(found(owned(1, "Mort", "Terry Brooks", None)), []);
        // by the number in the series, under another title: to be checked
        assert_eq!(found(numbered("Gevatter Tod", 4.0)), [(By::Title, false)]);
        assert_eq!(found(numbered("Sourcery", 5.0)), []);
        // a book of its second author alone
        let two = looked(vec![owned(1, "Good Omens", "Neil Gaiman", None)], &goodreads_file(&[["Good Omens", "Terry Pratchett", "Neil Gaiman", "", "0", "", "", "read", ""]]), &[]);
        assert_eq!(two.found.len(), 1);
        // the BnF is asked of the editions published in French only
        for (isbn, asked) in [("9780552131063", 0), ("9782266080682", 1), ("9791032102138", 1), ("", 0)] {
            assert_eq!(looked(vec![], &goodreads_file(&[line(isbn)]), &[]).askable, asked, "{isbn}");
        }
    }

    #[test]
    fn the_days_a_file_has_are_those_the_card_lacks() {
        let line = |stretches: &'static str| [storygraph::tests::HEAD.to_string(), storygraph::tests::line(["Mort", "Terry Pratchett", "", "read", "", stretches, "", "", ""])].concat();
        let news = |here: Option<Status>, finished: &[&str], stretches: &'static str| {
            let mut book = owned(1, "Mort", "Terry Pratchett", here);
            book.finished = finished.iter().map(|day| (*day).to_string()).collect();
            looked(vec![book], line(stretches).as_bytes(), &[]).found.into_iter().map(|f| (f.status, f.finished.join(" "))).collect::<Vec<_>>()
        };
        let read = Some(Status::Read);
        assert_eq!(news(None, &[], "2023/01/01-2023/01/08, 2020/02/03"), [(read, "2020-02-03 2023-01-08".into())]);
        // read already: its days alone are new
        assert_eq!(news(read, &[], "2023/01/01-2023/01/08"), [(None, "2023-01-08".into())]);
        // the same reading, noted there a few days later, is not a second one
        assert_eq!(news(read, &["2023-01-05"], "2023/01/01-2023/01/08"), []);
        assert_eq!(news(read, &["2023-01-05"], "2023/01/01-2023/01/08, 2024/01/08"), [(None, "2024-01-08".into())]);
        // after today: a slip
        assert_eq!(news(read, &[], "2026/11/24"), []);
        assert_eq!(news(None, &[], "2026/11/24"), [(read, String::new())]);
    }

    #[test]
    fn a_book_being_read_again_is_not_closed_by_an_older_reading() {
        let news = |last: Option<&str>, day: &'static str| {
            let mut book = owned(1, "Mort", "Terry Pratchett", Some(Status::Reading));
            book.last = last.map(str::to_string);
            let look = looked(vec![book], &goodreads_file(&[["Mort (Discworld, #4)", "Terry Pratchett", "", "", "0", day, "", "read", ""]]), &[]);
            look.found.into_iter().map(|f| (f.status, f.finished.join(" "), f.sure)).collect::<Vec<_>>()
        };
        let read = Some(Status::Read);
        assert_eq!(news(Some("2026-11-20"), "2015/03/14"), [(None, "2015-03-14".into(), true)]);
        // finished there since it was last read here, or the days just before; a day not known
        for (last, day, said) in [(Some("2026-11-10"), "2026/11/20", "2026-11-20"), (Some("2026-11-20"), "2026/11/18", "2026-11-18"), (None, "2015/03/14", "2015-03-14"), (Some("2026-11-20"), "", "")]
        {
            assert_eq!(news(last, day), [(read, said.into(), true)]);
        }
    }

    #[test]
    fn a_book_in_two_volumes_was_finished_the_day_the_last_was() {
        let look = |days: [&'static str; 2]| {
            let lines = [("Justicière (1/2)", days[0]), ("Justicière (2/2)", days[1])].map(|(title, day)| [title, "Brandon Sanderson", "", "", "0", day, "", "read", ""]);
            looked(vec![owned(1, "Justicière", "Brandon Sanderson", None)], &goodreads_file(&lines), &[]).found.remove(0)
        };
        for (days, expected) in [(["2023/01/08", "2023/02/03"], "2023-02-03"), (["2023/02/03", "2023/01/08"], "2023-02-03"), (["", "2023/01/08"], "")] {
            let found = look(days);
            assert_eq!((found.status, found.finished.join(" ").as_str()), (Some(Status::Read), expected));
        }
    }

    #[test]
    fn says_what_was_rounded_and_keeps_the_order_of_the_file() {
        let line = |title: &'static str, stars: &'static str| storygraph::tests::line([title, "Terry Pratchett", "", "read", "", "", stars, "", ""]);
        let text = [storygraph::tests::HEAD.to_string(), line("Thud!", "3.25"), line("Mort", "4.5"), line("Sourcery", "2.75")].concat();
        let mut rated = owned(3, "Sourcery", "Terry Pratchett", None);
        rated.rated = Some(4.0);
        let look = looked(vec![owned(1, "Mort", "Terry Pratchett", None), owned(2, "Thud!", "Terry Pratchett", None), rated], text.as_bytes(), &[]);
        assert_eq!(look.found.iter().map(|f| (f.id, f.rating)).collect::<Vec<_>>(), [(2, Some(3.5)), (1, Some(4.5)), (3, None)]);
        assert_eq!(look.rounded, 1, "of the stars that are brought alone");
    }
}
