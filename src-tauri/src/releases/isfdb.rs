//! ISFDB (https://www.isfdb.org): the reference for science fiction, fantasy and horror. An
//! author's series, in series order, with each book's date and its other titles (translations,
//! American titles…); the series that holds the books owned is read from them. When the author is
//! not found, the series is looked for by its name.
//!
//! Nothing is asked of ISFDB: Armarius reads a file made from the backup it publishes of its
//! database (`file`; `backup` makes it).

pub mod backup;
pub mod books;
pub mod file;
#[cfg(test)]
mod pages;

use super::second;
use super::{Bundle, Catalog, FORTHCOMING, OwnedBook, RawVolume, search_names};
use crate::error::AppResult;
use crate::series_search::{ISFDB, List, Work, natural_order};
use crate::sorting::collect::same_person;
use crate::titles::{Omnibus, norm, omnibus, same_book, same_work, whole};
pub use file::Isfdb;
use file::{series_url, title_url};
use regex::Regex;
use std::sync::LazyLock;

/// Series read for one name, at most.
const MAX_NAMED: usize = 2;

macro_rules! re {
    ($pattern:expr) => {{
        static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).expect("regex"));
        &*RE
    }};
}

// ---------------------------------------------------------------- What it says of a series

/// When a title came out, as a list of ISFDB writes it.
#[derive(Clone, Debug, PartialEq)]
enum When {
    Year(i32),
    Unknown,
    /// Announced, no date yet.
    Forthcoming,
    /// Never published (a cancelled book).
    Unpublished,
}

#[derive(Clone, Debug)]
struct Entry {
    id: String,
    /// Its number in the series, when the series numbers it.
    number: Option<f64>,
    title: String,
    when: When,
    /// The month and the day it came out, 0 for what is not known.
    day: (u32, u32),
    /// "SF" short fiction, "C" collection, "O" omnibus… nothing for a novel.
    kind: Option<String>,
    /// For an omnibus, the works it holds, by their `id`; none when ISFDB does not say.
    holds: Vec<String>,
    /// Given with a whole series; an author's series are given with their own titles alone.
    authors: Vec<String>,
    /// The other titles of the work: (two-letter language, title), no language for a variant title.
    others: Vec<(Option<String>, String)>,
    /// The language of a book published only in translation, such as an omnibus of another country.
    language: Option<String>,
}

impl Entry {
    fn year(&self) -> Option<i32> {
        match self.when {
            When::Year(year) => Some(year),
            _ => None,
        }
    }

    fn titles(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.title.as_str()).chain(self.others.iter().map(|(_, t)| t.as_str()))
    }

    fn is(&self, book: &OwnedBook) -> bool {
        self.titles().any(|t| same_work(t, &book.title))
    }
}

#[derive(Clone, Debug, Default)]
struct Node {
    id: String,
    name: String,
    /// Its number in the series above it.
    number: Option<f64>,
    entries: Vec<Entry>,
    children: Vec<Node>,
}

impl Node {
    fn walk<'a>(&'a self, out: &mut Vec<&'a Node>) {
        out.push(self);
        for child in &self.children {
            child.walk(out);
        }
    }
}

// ---------------------------------------------------------------- Reading a series

/// Letters and digits of a series name, without what ISFDB adds in brackets ("Amber (Roger
/// Zelazny)") nor a leading article.
fn name_key(name: &str) -> String {
    let name = re!(r"\s*\([^)]*\)\s*$").replace(name, "");
    norm(&name).trim_start_matches("the ").chars().filter(|c| c.is_alphanumeric()).collect()
}

/// How well an ISFDB series name says the one asked for: 2 the same name ("Chronicles of Amber
/// (Corwin)" for "The Chronicles of Amber", "Blood Angels" for "Blood Angel"), 1 one holding the
/// other ("Amber (Roger Zelazny)", "Discworld Screenplays" for "Discworld"), 0 another name.
fn name_match(isfdb: &str, names: &[String]) -> u8 {
    let theirs = name_key(isfdb);
    names
        .iter()
        .map(|n| name_key(n))
        .map(|ours| {
            let (short, long) = if ours.len() < theirs.len() { (&ours, &theirs) } else { (&theirs, &ours) };
            let plural = short.len() >= 4 && long.len() == short.len() + 1 && long.starts_with(short.as_str()) && long.ends_with('s');
            if (ours == theirs && !ours.is_empty()) || plural { 2 } else { u8::from(short.len() >= 4 && long.contains(short.as_str())) }
        })
        .max()
        .unwrap_or(0)
}

/// Kinds that are not a book of the series: omnibus volumes, nonfiction, essays, poems, comics.
fn not_a_volume(kind: &str) -> bool {
    matches!(kind, "O" | "NF" | "ES" | "POEM" | "graphic format" | "INTERIORART" | "COVERART")
}

/// The omnibus volumes of a series and of its sub-series, each with those of `items` it holds; and
/// those ISFDB says nothing of the contents of.
fn omnibuses<'a>(node: &'a Node, items: &[(f64, &'a Entry)], keep: &dyn Fn(&Entry) -> bool) -> (Vec<(&'a Entry, Vec<usize>)>, Vec<&'a Entry>) {
    let mut all = Vec::new();
    node.walk(&mut all);
    let (mut found, mut unsaid) = (Vec::new(), Vec::new());
    for entry in all.iter().flat_map(|part| &part.entries).filter(|e| e.kind.as_deref() == Some("O") && keep(e) && !matches!(e.when, When::Unpublished | When::Forthcoming)) {
        let holds: Vec<usize> = (0..items.len()).filter(|i| entry.holds.contains(&items[*i].1.id)).collect();
        if entry.holds.is_empty() {
            unsaid.push(entry);
        } else if !holds.is_empty() {
            found.push((entry, holds));
        }
    }
    (found, unsaid)
}

/// The titles of an omnibus a reader of this language may own it under: its own, its variants, its
/// translations into that language.
fn titles_read<'a>(entry: &'a Entry, language: &str) -> Vec<&'a str> {
    let mut titles: Vec<&str> = vec![entry.title.as_str()];
    titles.extend(entry.others.iter().filter(|(lang, _)| lang.is_none() || lang.as_deref() == Some(language)).map(|(_, title)| title.as_str()));
    let mut seen = std::collections::HashSet::new();
    titles.retain(|title| !title.is_empty() && seen.insert(whole(title)));
    titles
}

/// The series' books with their positions. A series that numbers its titles gives its own
/// numbers; one whose sub-series are numbered ("The Book of the North", "The Book of the
/// South"…) lists them one after the other; one that numbers nothing lists its novels in the
/// order they came out, with those of its sub-series. Novels the series does not number come
/// after the last book out before them (2.5…). Short pieces, omnibus volumes and books about the
/// series are left out.
fn volumes<'a>(node: &'a Node, keep: &dyn Fn(&Entry) -> bool, nested: bool) -> Vec<(f64, &'a Entry)> {
    let usable = |e: &&Entry| keep(e) && e.when != When::Unpublished && !e.title.to_lowercase().contains("excerpt") && !e.kind.as_deref().is_some_and(not_a_volume);
    let mut items: Vec<(f64, &Entry)> = node.entries.iter().filter(usable).filter_map(|e| e.number.map(|n| (n, e))).collect();
    if items.is_empty() {
        let mut offset = 0.0;
        for child in node.children.iter().filter(|c| c.number.is_some()) {
            let part = volumes(child, keep, nested);
            // a sub-series that goes on with the numbers of the one before keeps its own (6 to 10)
            let first = part.iter().map(|(p, _)| *p).fold(f64::INFINITY, f64::min);
            let shift = if first > offset { 0.0 } else { offset };
            let last = part.iter().map(|(p, _)| p.floor() + shift).fold(offset, f64::max);
            items.extend(part.into_iter().map(|(p, e)| (p + shift, e)));
            offset = last;
        }
    }
    let mut loose: Vec<&Entry> = node.entries.iter().filter(usable).filter(|e| e.number.is_none() && e.kind.is_none()).collect();
    // a novel out before the first book, or the same year, is mostly its magazine serial
    // ("Dune World", "The Prophet of Dune")
    let first_year = items.iter().filter_map(|(_, e)| e.year()).min();
    loose.retain(|e| items.is_empty() || matches!((e.year(), first_year), (Some(y), Some(first)) if y > first));
    if items.is_empty() {
        // a series made of sub-series it does not number ("Dark Sun": "The Prism Pentad",
        // "Tribe of One"…) lists their books with its own, in the order they came out, when it
        // is the series asked for (`nested`), not the world around it
        if nested && node.children.iter().all(|c| c.number.is_none()) {
            for child in &node.children {
                // their novels: the novellas of "Yeowe and Werel" are not books of "Hainish"
                loose.extend(volumes(child, keep, nested).into_iter().map(|(_, e)| e).filter(|e| e.kind.is_none()));
            }
        }
        loose.sort_by_key(|e| e.year().unwrap_or(9999));
        return loose.into_iter().enumerate().map(|(i, e)| ((i + 1) as f64, e)).collect();
    }
    for entry in loose {
        let Some(year) = entry.year() else { continue };
        let after = items.iter().filter(|(p, e)| p.fract() == 0.0 && e.year().is_some_and(|y| y <= year)).map(|(p, _)| *p).fold(0.0, f64::max);
        let mut position = after + 0.5;
        while items.iter().any(|(p, _)| (p - position).abs() < 1e-6) {
            position += 0.1;
        }
        items.push((position, entry));
    }
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    items
}

/// The series read for the lists of a saga, at most: one holds its sub-series, the others are those
/// of its name that are not in it ("The Horus Heresy Primarchs", beside "The Horus Heresy").
const MAX_LISTS: usize = 3;
/// The titles kept of a work: its own, then its others, in every language.
const MAX_TITLES: usize = 40;

/// The works of a series as a list: its own, then those of its sub-series, each numbered by itself,
/// in ISFDB's order. A work announced or never published is not in it, nor a poem, an essay or
/// a picture; a short one that is not numbered is a minor one.
fn works(node: &Node, part: Option<&str>, out: &mut Vec<Work>) {
    for e in &node.entries {
        let kind = match e.kind.as_deref() {
            None => None,
            Some("SF") => Some("short"),
            Some("C") => Some("collection"),
            Some("A") => Some("anthology"),
            Some("ES" | "POEM" | "INTERIORART" | "COVERART") => continue,
            Some("O") => Some("omnibus"),
            Some(_) => Some("other"),
        };
        if matches!(e.when, When::Unpublished | When::Forthcoming) {
            continue;
        }
        let aside = matches!(kind, Some("short" | "other")) || e.language.is_some() || e.title.to_lowercase().contains("excerpt");
        out.push(Work {
            id: e.id.clone(),
            titles: titles_known(e),
            authors: e.authors.clone(),
            place: e.number,
            part: part.map(str::to_string),
            published: e.year().map(|year| year.to_string()),
            kind: kind.map(str::to_string),
            minor: aside && e.number.is_none(),
        });
    }
    for child in &node.children {
        works(child, Some(&child.name), out);
    }
}

/// The title shown for a book: the one the reader owns it under, else its title in the
/// language of the series' books, else its original title.
fn shown_title(entry: &Entry, language: &str, owned: &[OwnedBook]) -> String {
    if let Some(t) = entry.titles().find(|t| owned.iter().any(|o| same_work(t, &o.title))) {
        return t.to_string();
    }
    entry.others.iter().find(|(l, _)| l.as_deref() == Some(language)).map(|(_, t)| t.clone()).unwrap_or_else(|| entry.title.clone())
}

/// Books owned it holds, how well its name says the one asked for, fewer books listed (the
/// series itself rather than the world around it).
type PickKey = (usize, u8, std::cmp::Reverse<usize>);
/// A candidate series: its rank, its node, its books with their positions.
type Candidate<'a> = (PickKey, &'a Node, Vec<(f64, &'a Entry)>);

/// The series of these that holds the books owned, read as a catalog: the one holding the
/// most of them, then the one whose name says it best, then the shortest. One whose name is not
/// the one asked for must hold most of the books owned and not many more: the reader's
/// "Tiffany Aching" is not the whole of Discworld.
fn pick(roots: &[Node], names: &[String], authors: &[String], language: &str, owned: &[OwnedBook]) -> Option<Catalog> {
    choose(roots, names, authors, language, owned).map(|chosen| chosen.catalog(language, owned))
}

/// A series of ISFDB: its node, its books with their positions, its omnibus volumes with the
/// books each holds (by their place in `items`).
struct Chosen<'a> {
    node: &'a Node,
    items: Vec<(f64, &'a Entry)>,
    omnibuses: Vec<(&'a Entry, Vec<usize>)>,
    /// Its omnibus volumes ISFDB says nothing of the contents of.
    unsaid: Vec<&'a Entry>,
}

fn choose<'a>(roots: &'a [Node], names: &[String], authors: &[String], language: &str, owned: &[OwnedBook]) -> Option<Chosen<'a>> {
    let mut all = Vec::new();
    for root in roots {
        root.walk(&mut all);
    }
    // in a whole series, the books of somebody else (a sequel by another writer) are left out,
    // unless the reader's own books are by several hands ("Dark Sun")
    let authors: Vec<String> = authors.iter().map(|a| author_name(a)).collect();
    let theirs = |e: &Entry| e.authors.iter().any(|a| authors.iter().any(|ours| same_person(ours, a)));
    let shared_world = owned.iter().any(|o| o.authors.iter().any(|a| !authors.iter().any(|ours| same_person(ours, &author_name(a)))));
    let mine_listed = !shared_world && all.iter().any(|n| n.entries.iter().any(theirs));
    // a book published only in another language than the reader's is not one of the series'
    let readable = |e: &Entry| e.language.is_none() || e.language.as_deref() == Some(language);
    let keep = |e: &Entry| readable(e) && (e.authors.is_empty() || !mine_listed || theirs(e));
    // books holding several volumes ("Wool [1-5]") are not listed as such: the others are
    // looked for, then these count for a series that holds the volumes they say, and a
    // whole-series one for the series of its name
    let (bundles, singles): (Vec<&OwnedBook>, Vec<&OwnedBook>) = owned.iter().partition(|o| omnibus(&o.title).is_some());
    let mut best: Option<Candidate> = None;
    for node in all {
        // a list of shortened editions is not the series ("Crystal Singer (abridgements)")
        if node.name.to_lowercase().contains("abridg") {
            continue;
        }
        let named = name_match(&node.name, names);
        let items = volumes(node, &keep, named > 0);
        if items.is_empty() {
            continue;
        }
        // a book whose title says nothing may be one of the omnibus volumes ("Seasons of War")
        let (holding, _) = omnibuses(node, &items, &keep);
        let mut shared = singles.iter().filter(|o| items.iter().any(|(_, e)| e.is(o)) || holding.iter().any(|(e, _)| e.titles().any(|t| same_book(t, &o.title)))).count();
        if shared > 0 || named > 0 {
            let has = |p: u32| items.iter().any(|(q, _)| (*q - p as f64).abs() < 1e-6);
            shared += bundles
                .iter()
                .filter(|o| match omnibus(&o.title) {
                    Some(Omnibus::Whole) => named == 2,
                    Some(Omnibus::Range(from, to)) => (from as u32..=to as u32).all(has),
                    None => false,
                })
                .count();
        }
        if shared == 0 {
            continue;
        }
        if named == 0 && (shared * 2 < singles.len() || items.len() > owned.len() * 3 + 6) {
            continue;
        }
        let key = (shared, named, std::cmp::Reverse(items.len()));
        // on a tie the series inside wins over the one around it, read before it ("Silo" in
        // "Silo Universe")
        if best.as_ref().is_none_or(|(k, _, _)| key >= *k) {
            best = Some((key, node, items));
        }
    }
    let (_, node, items) = best?;
    let (omnibuses, unsaid) = omnibuses(node, &items, &keep);
    Some(Chosen { node, items, omnibuses, unsaid })
}

impl Chosen<'_> {
    fn volumes(&self, language: &str, owned: &[OwnedBook]) -> Vec<RawVolume> {
        let today = super::ymd(super::now());
        self.items
            .iter()
            .map(|(position, e)| RawVolume {
                position: *position,
                title: shown_title(e, language, owned),
                date: announced(e, &today),
                year: e.year(),
                readers: None,
                url: Some(title_url(&e.id)),
                publisher: None,
                isbn: None,
                authors: e.authors.clone(),
                other_titles: Vec::new(),
                added_by: None,
            })
            .collect()
    }

    fn catalog(&self, language: &str, owned: &[OwnedBook]) -> Catalog {
        let bundles = self
            .omnibuses
            .iter()
            .flat_map(|(e, holds)| {
                let positions: Vec<f64> = holds.iter().map(|i| self.items[*i].0).collect();
                titles_read(e, language).into_iter().map(move |title| Bundle { title: title.to_string(), positions: positions.clone(), authors: e.authors.clone(), added_by: None })
            })
            .collect();
        Catalog { source: "isfdb", name: self.node.name.clone(), url: series_url(&self.node.id), volumes: self.volumes(language, owned), min_readers: None, bundles: second::said_once(bundles) }
    }

    /// The same as a second source's list, to be compared with another's work by work.
    fn list(&self, language: &str, owned: &[OwnedBook]) -> second::List {
        second::List {
            source: "isfdb",
            name: self.node.name.clone(),
            url: series_url(&self.node.id),
            works: self
                .volumes(language, owned)
                .into_iter()
                .zip(&self.items)
                .map(|(volume, (_, e))| second::Work { volume, titles: titles_known(e), numbered: e.number.is_some(), short: e.kind.as_deref() == Some("SF") })
                .collect(),
            omnibuses: self
                .omnibuses
                .iter()
                .map(|(e, holds)| second::Holding { titles: titles_read(e, language).into_iter().map(str::to_string).collect(), holds: holds.clone(), authors: e.authors.clone() })
                .collect(),
            unsaid: self.unsaid.iter().map(|e| titles_read(e, language).into_iter().map(str::to_string).collect()).collect(),
        }
    }
}

/// The day a book of this year or of a later one comes out, so that one announced for next month is
/// told as coming; the day of the others is not shown. A month without a day still says "coming"
/// when it is after this one.
fn announced(entry: &Entry, today: &str) -> Option<String> {
    let year = match entry.when {
        When::Forthcoming => return Some(FORTHCOMING.to_string()),
        When::Year(year) => year,
        _ => return None,
    };
    let (this_year, this_month): (i32, u32) = (today[..4].parse().ok()?, today[5..7].parse().ok()?);
    match entry.day {
        _ if year < this_year => None,
        (month, day) if month > 0 && day > 0 => Some(format!("{year:04}-{month:02}-{day:02}")),
        (month, _) if year == this_year && month > this_month => Some(FORTHCOMING.to_string()),
        _ => None,
    }
}

/// The titles a work is known by, in every language, its own first.
fn titles_known(entry: &Entry) -> Vec<String> {
    let mut titles: Vec<String> = Vec::new();
    for title in entry.titles().filter(|title| !title.is_empty()) {
        if titles.len() < MAX_TITLES && !titles.iter().any(|known| known == title) {
            titles.push(title.to_string());
        }
    }
    titles
}

// ---------------------------------------------------------------- Looking in the file

/// An author's name as ISFDB writes it: first name first, and a space after each initial
/// ("Erikson, Steven" → "Steven Erikson", "R.A. Salvatore" → "R. A. Salvatore"), a hyphen where a
/// file name put an underscore ("Dembski_Bowden").
fn author_name(author: &str) -> String {
    re!(r"\.(\p{Lu})").replace_all(&natural_order(author), ". $1").replace('_', "-")
}

/// Letters and digits of a name: what two ways of writing one author have in common.
fn letters(name: &str) -> String {
    norm(name).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The reader owns books of this series by another writer than the one it was found under,
/// whose titles alone are in it.
fn by_others_left_out(catalog: &Catalog, author: &str, owned: &[OwnedBook]) -> bool {
    let author = author_name(author);
    owned.iter().filter(|o| omnibus(&o.title).is_none() && !catalog.volumes.iter().any(|v| same_work(&v.title, &o.title))).any(|o| o.authors.iter().any(|a| !same_person(&author, &author_name(a))))
}

/// The series of ISFDB that lists the works of another source's list (`reference`), as a second
/// opinion on it: looked for among its authors' alone.
pub(super) fn second(isfdb: &Isfdb, names: &[String], authors: &[String], language: &str, reference: &[OwnedBook], owned: &[OwnedBook]) -> AppResult<Option<second::List>> {
    for author in authors.iter().take(2) {
        let roots = isfdb.author(author)?;
        let Some(chosen) = choose(&roots, names, authors, language, reference) else { continue };
        let mut list = chosen.list(language, owned);
        if by_others_left_out(&chosen.catalog(language, reference), author, reference) {
            let roots = isfdb.series(&chosen.node.id)?;
            if let Some(whole) = choose(&roots, names, authors, language, reference) {
                list = whole.list(language, owned);
            }
        }
        for authors in list.works.iter_mut().map(|w| &mut w.volume.authors).chain(list.omnibuses.iter_mut().map(|o| &mut o.authors)).filter(|a| a.is_empty()) {
            *authors = vec![author.clone()];
        }
        return Ok(Some(list));
    }
    Ok(None)
}

/// Finds the ISFDB series holding the user's books (at least one shared title).
pub fn find(isfdb: &Isfdb, query: &str, authors: &[String], language: &str, owned: &[OwnedBook]) -> AppResult<Option<Catalog>> {
    let names = search_names(query);
    // the authors' own series
    for author in authors.iter().take(2) {
        let roots = isfdb.author(author)?;
        let Some(chosen) = choose(&roots, &names, authors, language, owned) else { continue };
        let mut catalog = chosen.catalog(language, owned);
        // a series of several writers has only this one's books here: when the reader has some of
        // the others', it is read whole
        if by_others_left_out(&catalog, author, owned)
            && let Some(whole) = pick(&isfdb.series(&chosen.node.id)?, &names, authors, language, owned)
        {
            catalog = whole;
        }
        for authors in catalog.volumes.iter_mut().map(|v| &mut v.authors).chain(catalog.bundles.iter_mut().map(|b| &mut b.authors)).filter(|a| a.is_empty()) {
            *authors = vec![author.clone()];
        }
        return Ok(Some(catalog));
    }
    // the series by its name
    for name in names.iter().take(2) {
        let mut found = isfdb.named(name)?;
        found.retain(|(_, n)| name_match(n, &names) > 0);
        // the same name first
        found.sort_by_key(|(_, n)| std::cmp::Reverse(name_match(n, &names)));
        for (id, _) in found.iter().take(MAX_NAMED) {
            if let Some(catalog) = pick(&isfdb.series(id)?, &names, authors, language, owned) {
                return Ok(Some(catalog));
            }
        }
    }
    Ok(None)
}

/// What ISFDB lists under a saga's name.
pub fn lists(isfdb: &Isfdb, name: &str) -> AppResult<Vec<List>> {
    let names = search_names(name);
    let mut roots: Vec<Node> = Vec::new();
    for asked in names.iter().take(2) {
        let mut found = isfdb.named(asked)?;
        found.retain(|(_, n)| name_match(n, &names) > 0 && !n.to_lowercase().contains("abridg"));
        // the same name first, then the shortest: the saga before its sub-series
        found.sort_by_key(|(_, n)| (std::cmp::Reverse(name_match(n, &names)), n.chars().count()));
        for (id, _) in found {
            let mut known = Vec::new();
            roots.iter().for_each(|root| root.walk(&mut known));
            if roots.len() < MAX_LISTS && known.iter().all(|node| node.id != id) {
                roots.extend(isfdb.series(&id)?);
            }
        }
        if !roots.is_empty() {
            break;
        }
    }
    let mut lists: Vec<List> = Vec::new();
    for root in roots {
        let mut listed = Vec::new();
        works(&root, None, &mut listed);
        if !listed.is_empty() {
            lists.push(List::new(ISFDB, root.name, series_url(&root.id), listed));
        }
    }
    Ok(lists)
}

#[cfg(test)]
mod tests {
    use super::pages::{decode, parse};
    use super::*;

    /// The numbers of an omnibus are those of the sub-series it stands in, and its other titles
    /// hold the same books.
    #[test]
    fn an_omnibus_holds_books_by_the_numbers_of_its_own_series() {
        let roots = parse(&page("cook"));
        let authors = vec!["Glen Cook".to_string()];
        let owned = vec![book(1, "The Black Company", 1.0), book(4, "Shadow Games", 4.0), book(9, "Soldiers Live", 9.0)];
        let catalog = pick(&roots, &names("The Chronicles of The Black Company"), &authors, "en", &owned).unwrap();
        let holds = |title: &str| {
            let positions = &catalog.bundles.iter().find(|b| b.title == title).unwrap_or_else(|| panic!("{title}: {:?}", catalog.bundles)).positions;
            positions.iter().map(|p| catalog.volumes.iter().find(|v| v.position == *p).unwrap().title.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(holds("Annals of the Black Company"), ["The Black Company", "Shadows Linger", "The White Rose"]);
        // a variant without numbers of its own
        assert_eq!(holds("Chronicles of the Black Company"), holds("Annals of the Black Company"));
        // [O/3,4] of "The Book of Glittering Stone"
        assert_eq!(holds("The Many Deaths of the Black Company"), ["Water Sleeps", "Soldiers Live"]);
        // a translation is a title of a reader of that language alone
        let french = "La compagnie noire: Les livres du nord";
        assert!(catalog.bundles.iter().all(|b| b.title != french));
        let catalog = pick(&roots, &names("The Chronicles of The Black Company"), &authors, "fr", &owned).unwrap();
        assert!(catalog.bundles.iter().any(|b| b.title == french && b.positions == [1.0, 2.0, 3.0]), "{:?}", catalog.bundles);
    }

    #[test]
    fn a_series_owned_as_omnibus_volumes_is_found() {
        let roots = parse(&page("counter"));
        let owned = vec![book(1, "Soul Drinkers: Annihilation", 1.0)];
        let catalog = pick(&roots, &names("Soul Drinkers"), &["Ben Counter".to_string()], "en", &owned).unwrap();
        let bundle = catalog.bundles.iter().find(|b| b.title == "Soul Drinkers: Annihilation").unwrap();
        assert_eq!(bundle.positions, [4.0, 5.0, 6.0]);
    }

    fn page(name: &str) -> String {
        let bytes: &[u8] = match name {
            "discworld" => include_bytes!("isfdb_pages/series_discworld.html"),
            "zelazny" => include_bytes!("isfdb_pages/author_zelazny.html"),
            "cook" => include_bytes!("isfdb_pages/author_cook.html"),
            "salvatore" => include_bytes!("isfdb_pages/author_salvatore.html"),
            "liu" => include_bytes!("isfdb_pages/author_liu.html"),
            "howey" => include_bytes!("isfdb_pages/author_howey.html"),
            "erikson" => include_bytes!("isfdb_pages/author_erikson.html"),
            "denning" => include_bytes!("isfdb_pages/author_denning.html"),
            "darksun" => include_bytes!("isfdb_pages/series_darksun.html"),
            "counter" => include_bytes!("isfdb_pages/author_counter.html"),
            _ => unreachable!(),
        };
        decode(bytes)
    }

    fn book(id: i64, title: &str, index: f64) -> OwnedBook {
        OwnedBook { id, title: title.into(), index: Some(index), year: None, authors: Vec::new() }
    }

    fn names(query: &str) -> Vec<String> {
        search_names(query)
    }

    fn summary(catalog: &Catalog) -> Vec<(f64, String)> {
        catalog.volumes.iter().map(|v| (v.position, v.title.clone())).collect()
    }

    #[test]
    fn a_saga_is_listed_with_its_sub_series() {
        let list = |name: &str| {
            let mut out = Vec::new();
            parse(&page(name)).iter().for_each(|root| works(root, None, &mut out));
            out
        };
        let discworld = list("discworld");
        let mort = discworld.iter().find(|w| w.titles[0] == "Mort").unwrap();
        assert_eq!((mort.place, mort.part.as_deref(), mort.published.as_deref(), mort.minor), (Some(4.0), None, Some("1987"), false));
        // its title in every language, so that a book is found under its own
        assert!(mort.titles.contains(&"Mortimer".to_string()));
        assert_eq!(discworld.iter().filter(|w| w.place.is_some() && w.part.is_none()).count(), 41);
        assert!(discworld.iter().any(|w| w.kind.as_deref() == Some("short") && w.minor));
        // a world that numbers nothing itself: each sub-series counts from one
        let darksun = list("darksun");
        let firsts: Vec<&Work> = darksun.iter().filter(|w| w.place == Some(1.0)).collect();
        assert!(firsts.len() > 1 && firsts.iter().all(|w| w.part.is_some()), "{firsts:?}");
        assert!(darksun.iter().any(|w| w.part.as_deref() == Some("The Prism Pentad")));
    }

    #[test]
    fn reads_a_series_page() {
        let roots = parse(&page("discworld"));
        assert_eq!(roots.len(), 1);
        let discworld = &roots[0];
        assert_eq!((discworld.id.as_str(), discworld.name.as_str()), ("186", "Discworld"));
        let numbered: Vec<&Entry> = discworld.entries.iter().filter(|e| e.number.is_some()).collect();
        assert_eq!(numbered.len(), 41);
        let mort = numbered.iter().find(|e| e.number == Some(4.0)).unwrap();
        assert_eq!((mort.title.as_str(), mort.when.clone(), mort.authors.clone()), ("Mort", When::Year(1987), vec!["Terry Pratchett".to_string()]));
        assert!(mort.others.contains(&(Some("fr".into()), "Mortimer".into())));
        // a variant title has no language; a serialization is not another title
        let colour = numbered.iter().find(|e| e.number == Some(1.0)).unwrap();
        assert!(colour.others.contains(&(None, "The Color of Magic".into())));
        let light = numbered.iter().find(|e| e.number == Some(2.0)).unwrap();
        assert!(light.others.iter().all(|(_, t)| !t.contains("Part 1 of 3")));
        // titles ISFDB has not published are marked so; sub-series are read under it
        assert!(discworld.entries.iter().any(|e| e.when == When::Unpublished));
        let mut all = Vec::new();
        discworld.walk(&mut all);
        assert!(discworld.children.iter().any(|c| c.name == "Discworld - Children's"));
        assert!(all.iter().any(|c| c.name == "Tiffany Aching"));
        assert_eq!(discworld.entries.iter().find(|e| e.title == "Death's Domain").and_then(|e| e.kind.clone()).as_deref(), Some("C"));
    }

    #[test]
    fn a_numbered_series_keeps_its_numbers_and_the_readers_language() {
        let roots = parse(&page("discworld"));
        let authors = vec!["Terry Pratchett".to_string()];
        let owned = vec![book(1, "The Colour of Magic", 1.0), book(2, "Mortimer", 4.0)];
        let catalog = pick(&roots, &names("Discworld"), &authors, "fr", &owned).unwrap();
        assert_eq!((catalog.source, catalog.name.as_str(), catalog.url.as_str()), ("isfdb", "Discworld", "https://www.isfdb.org/cgi-bin/pe.cgi?186"));
        let titles: Vec<(f64, String)> = summary(&catalog).into_iter().filter(|(p, _)| p.fract() == 0.0).collect();
        assert_eq!(titles.len(), 41, "{titles:?}");
        assert_eq!(titles[5], (6.0, "Trois sœurcières".into()));
        assert_eq!(titles[0], (1.0, "The Colour of Magic".into()));
        // owned under its French title, shown under it; the others in French when ISFDB knows it
        assert_eq!(titles[3], (4.0, "Mortimer".into()));
        assert_eq!(titles[1], (2.0, "Le huitième sortilège".into()));
        let last = catalog.volumes.last().unwrap();
        assert_eq!((last.position, last.year), (41.0, Some(2015)));
        assert_eq!(last.url.as_deref(), Some("https://www.isfdb.org/cgi-bin/title.cgi?1883521"));
        // an English reader gets the original titles
        let english = pick(&roots, &names("Discworld"), &authors, "en", &owned[..1]).unwrap();
        assert_eq!(english.volumes.get(1).map(|v| v.title.as_str()), Some("The Light Fantastic"), "{} {:?}", english.name, summary(&english));
    }

    #[test]
    fn numbered_sub_series_follow_one_another() {
        let roots = parse(&page("zelazny"));
        let authors = vec!["Roger Zelazny".to_string()];
        let titles = [
            "Nine Princes in Amber",
            "The Guns of Avalon",
            "Sign of the Unicorn",
            "The Hand of Oberon",
            "The Courts of Chaos",
            "Trumps of Doom",
            "Blood of Amber",
            "Sign of Chaos",
            "Knight of Shadows",
            "Prince of Chaos",
        ];
        let owned: Vec<OwnedBook> = titles.iter().enumerate().map(|(i, t)| book(i as i64, t, (i + 1) as f64)).collect();
        let catalog = pick(&roots, &names("The Chronicles of Amber"), &authors, "en", &owned).unwrap();
        assert_eq!(catalog.url, "https://www.isfdb.org/cgi-bin/pe.cgi?379");
        let list = summary(&catalog);
        for (i, title) in titles.iter().enumerate() {
            assert!(list.contains(&((i + 1) as f64, title.to_string())), "{title} at {}: {list:?}", i + 1);
        }
        // only the first five owned: the five of Corwin are the series asked for
        let corwin = pick(&roots, &names("The Chronicles of Amber"), &authors, "en", &owned[..5]).unwrap();
        assert_eq!(corwin.url, "https://www.isfdb.org/cgi-bin/pe.cgi?616");
        assert_eq!(corwin.volumes.iter().filter(|v| v.position.fract() == 0.0).count(), 5);
    }

    #[test]
    fn a_saga_in_books_and_a_novel_it_does_not_number() {
        let roots = parse(&page("cook"));
        let authors = vec!["Glen Cook".to_string()];
        let owned = vec![book(1, "BC1 - The Black Company", 1.0), book(4, "BC4- Shadow Games", 4.0), book(9, "BC9 - Soldiers Live", 9.0)];
        let catalog = pick(&roots, &names("The Chronicles of The Black Company"), &authors, "en", &owned).unwrap();
        assert_eq!(catalog.url, "https://www.isfdb.org/cgi-bin/pe.cgi?237");
        let list = summary(&catalog);
        let at = |p: f64| list.iter().find(|(q, _)| *q == p).map(|(_, t)| t.as_str());
        assert_eq!(at(1.0), Some("The Black Company"));
        assert_eq!(at(4.0), Some("Shadow Games"));
        assert_eq!(at(5.0), Some("The Silver Spike"));
        assert_eq!(at(10.0), Some("Soldiers Live"));
        assert_eq!(at(11.0), Some("Lies Weeping"));
        // "Port of Shadows" (2018), a novel ISFDB does not number, comes after the last book out before it
        assert_eq!(at(10.5), Some("Port of Shadows"));
        // short stories and omnibus volumes are not books of the series
        assert!(list.iter().all(|(_, t)| t != "Bone Candy" && !t.starts_with("Annals")));
    }

    #[test]
    fn another_series_of_the_author_is_not_taken_for_the_one_asked() {
        let roots = parse(&page("discworld"));
        let authors = vec!["Terry Pratchett".to_string()];
        // "Tiffany Aching" books are numbered in Discworld: the whole of Discworld is not their series
        let owned = vec![book(1, "The Wee Free Men", 1.0), book(2, "A Hat Full of Sky", 2.0)];
        assert!(pick(&roots, &names("Tiffany Aching"), &authors, "en", &owned).is_none());
        // nothing owned in common: nothing found
        assert!(pick(&roots, &names("Discworld"), &authors, "en", &[book(1, "Good Omens", 1.0)]).is_none());
    }

    #[test]
    fn library_titles_and_names_written_otherwise() {
        // a reading-order tag after the title, the author's initials without a space
        assert_eq!(author_name("R.A. Salvatore"), "R. A. Salvatore");
        assert_eq!(author_name("Erikson, Steven"), "Steven Erikson");
        assert_eq!(author_name("George R. R. Martin"), "George R. R. Martin");
        let roots = parse(&page("salvatore"));
        let authors = vec!["R.A. Salvatore".to_string()];
        let owned = vec![book(1, "Homeland [Drizzt1]", 1.0), book(2, "Exile [Drizzt2]", 2.0), book(3, "Sojourn [Drizzt3]", 3.0)];
        let catalog = pick(&roots, &names("Dark Elf Trilogy"), &authors, "en", &owned).unwrap();
        assert_eq!(catalog.name, "Forgotten Realms: The Dark Elf Trilogy");
        assert_eq!(summary(&catalog), vec![(1.0, "Homeland".into()), (2.0, "Exile".into()), (3.0, "Sojourn".into())]);
        // a series named in another script: its heading comes with a tooltip; the reader's
        // language gives the titles
        let roots = parse(&page("liu"));
        let owned = vec![book(1, "The Three-Body Problem [1]", 1.0), book(2, "The Dark Forest [2]", 2.0)];
        let catalog = pick(&roots, &names("The Remembrance of Earth's Past"), &["Cixin Liu".to_string()], "en", &owned).unwrap();
        assert!(catalog.name.ends_with("Remembrance of Earth's Past"), "{}", catalog.name);
        assert_eq!(catalog.volumes.get(2).map(|v| (v.position, v.title.as_str())), Some((3.0, "Death's End")));
    }

    #[test]
    fn books_holding_several_volumes() {
        use super::super::VolumeStatus::*;
        // owned as omnibus volumes ("Wool [1-5]", "Shift [6-8]") and one novel: Silo, the
        // series holding them, numbered through its parts
        let roots = parse(&page("howey"));
        let owned = vec![book(1, "Shift [6-8]", 0.0), book(2, "Wool [1-5]", 0.0), book(3, "Dust [9]", 0.0)];
        let catalog = pick(&roots, &names("The Wool Trilogy"), &["Hugh Howey".to_string()], "en", &owned).unwrap();
        assert_eq!(catalog.name, "Silo");
        let volumes = super::super::classify(&catalog, &owned, &[], &super::super::Shelf::default(), None, "2026-12-01", 100);
        let numbered: Vec<_> = volumes.iter().filter(|v| v.position.fract() == 0.0).map(|v| (v.position, v.status)).collect();
        assert_eq!(numbered, (1..=9).map(|p| (p as f64, Owned)).collect::<Vec<_>>(), "{:?}", summary(&catalog));
        // the whole series in one book: the series of that name
        let roots = parse(&page("erikson"));
        let owned = vec![book(1, "The Malazan Empire [Complete Malazan Book Of The Fallen Series]", 0.0)];
        let catalog = pick(&roots, &names("Malazan Book Of The Fallen"), &["Erikson, Steven".to_string()], "en", &owned).unwrap();
        assert_eq!((catalog.name.as_str(), catalog.volumes.len()), ("Malazan Book of the Fallen", 10));
        // nor does an omnibus alone pick a series of another name
        assert!(pick(&roots, &names("Malazan"), &["Erikson, Steven".to_string()], "en", &owned).is_none());
    }

    #[test]
    fn a_series_of_several_writers_is_read_from_its_own_page() {
        let books = [
            ("The Verdant Passage", "Denning, Troy"),
            ("The Crimson Legion", "Denning, Troy"),
            ("The Amber Enchantress", "Denning, Troy"),
            ("The Obsidian Oracle", "Denning, Troy"),
            ("The Cerulean Storm", "Denning, Troy"),
            ("The Outcast", "Simon Hawke"),
            ("The Seeker", "Simon Hawke"),
            ("The Nomad", "Simon Hawke"),
            ("The Broken Blade", "Simon Hawke"),
            ("The Brazen Gambit", "Lynn Abbey"),
            ("Cinnabar Shadows", "Lynn Abbey"),
            ("The Rise and Fall of a Dragon King", "Lynn Abbey"),
            ("The Darkness Before the Dawn", "Ryan Hughes"),
            ("City Under the Sand", "Jeff Mariotte"),
            ("Death Mark", "Robert J. Schwalb"),
            ("Untold Adventures", "John Shirley"),
        ];
        let owned: Vec<OwnedBook> = books.iter().enumerate().map(|(i, (t, a))| OwnedBook { authors: vec![a.to_string()], ..book(i as i64, t, 1.0) }).collect();
        let authors = vec!["Denning, Troy".to_string(), "Simon Hawke".to_string(), "Lynn Abbey".to_string()];
        // one writer's page: "Dark Sun" (not "Darksun") holds only his sub-series
        let part = pick(&parse(&page("denning")), &names("Darksun series"), &authors, "en", &owned).unwrap();
        assert_eq!((part.name.as_str(), part.url.as_str(), part.volumes.len()), ("Dark Sun", "https://www.isfdb.org/cgi-bin/pe.cgi?1391", 5));
        assert!(by_others_left_out(&part, "Denning, Troy", &owned));
        assert!(!by_others_left_out(&part, "Denning, Troy", &owned[..5]));
        // the series page: its sub-series one after the other, as they came out, by every writer
        let whole = pick(&parse(&page("darksun")), &names("Darksun series"), &authors, "en", &owned).unwrap();
        assert_eq!(whole.name, "Dark Sun");
        let list = summary(&whole);
        assert_eq!(list.len(), 15, "{list:?}");
        assert_eq!(list[0], (1.0, "The Verdant Passage".into()));
        assert_eq!(list[14], (15.0, "Death Mark".into()));
        assert!(list.iter().any(|(_, t)| t == "The Darkness Before the Dawn"));
        // a short story is not a book of it
        assert!(list.iter().all(|(_, t)| t != "Blood Oasis"));
    }

    #[test]
    fn omnibus_series_and_names_written_otherwise() {
        assert_eq!(author_name("Aaron Dembski_Bowden"), "Aaron Dembski-Bowden");
        assert_eq!(name_match("Blood Angels", &names("Warhammer 40k Blood Angel Omnibus")), 2);
        assert_eq!(name_match("Blood Angels", &names("Blood")), 1);
        // a series the library names after its omnibus, owned as that omnibus
        let owned = vec![book(1, "The Soul Drinker's Omnibus", 1.0)];
        let catalog = pick(&parse(&page("counter")), &names("Warhammer 40k Soul Drinkers Omnibus"), &["Ben Counter".to_string()], "en", &owned).unwrap();
        assert_eq!(catalog.name, "Soul Drinkers");
        assert_eq!(catalog.volumes.first().map(|v| v.title.as_str()), Some("Soul Drinker"));
    }

    #[test]
    fn the_world_around_a_book_and_shortened_editions() {
        let li = |id: u32, n: &str, title: &str, year: u32| {
            format!(
                "<li> {n}
 <a class = \"italic\" href=\"https://www.isfdb.org/cgi-bin/title.cgi?{id}\" dir=\"ltr\">{title}</a> (<b>{year}</b>)
"
            )
        };
        let series = |id: u32, name: &str| {
            format!(
                "<li>  <a href=\"https://www.isfdb.org/cgi-bin/pe.cgi?{id}\" dir=\"ltr\">{name}</a>
"
            )
        };
        let html = format!(
            "<b>Fiction Series</b>
<ul>
{}<ul>
{}{}<ul>
{}{}{}</ul>
{}<ul>
{}{}{}</ul>
</ul>
{}<ul>
{}{}</ul>
</ul>
",
            series(1, "Black Magician World"),
            li(10, "", "The Magician's Apprentice", 2009),
            series(2, "Black Magician"),
            li(11, "1", "The Magicians' Guild", 2001),
            li(12, "2", "The Novice", 2002),
            li(13, "3", "The High Lord", 2003),
            series(3, "Traitor Spy"),
            li(14, "1", "The Ambassador's Mission", 2010),
            li(15, "2", "The Rogue", 2011),
            li(16, "3", "The Traitor Queen", 2012),
            series(4, "Crystal Singer (abridgements)"),
            li(20, "1", "Crystal Singer", 1982),
            li(21, "2", "Killashandra", 1985),
        );
        let roots = parse(&html);
        // one book of the world, asked under its own name: the world is not flattened for it
        let owned = [book(1, "The Magician’s Apprentice", 1.0)];
        let found = pick(&roots, &names("The Magician’s Apprentice"), &[], "en", &owned).unwrap();
        assert_eq!((found.name.as_str(), found.volumes.len()), ("Black Magician World", 1));
        // asked under the world's name, its sub-series follow one another as they came out
        let world = pick(&roots, &names("Black Magician World"), &[], "en", &owned).unwrap();
        assert_eq!(world.volumes.len(), 7);
        assert_eq!(world.volumes[0].title, "The Magicians' Guild");
        assert_eq!((world.volumes[3].position, world.volumes[3].title.as_str()), (4.0, "The Magician's Apprentice"));
        assert!(pick(&roots, &names("Crystal Singer"), &[], "en", &[book(1, "Crystal Singer", 1.0)]).is_none());
    }

    #[test]
    fn short_pieces_a_series_of_novels_numbers_are_left_out() {
        let li = |n: usize, title: &str, kind: &str| format!("<li> {n}\n <a class = \"italic\" href=\"https://www.isfdb.org/cgi-bin/title.cgi?{n}\" dir=\"ltr\">{title}</a> (<b>1995</b>){kind}\n");
        let novels: String = ["Rocannon's World", "Planet of Exile", "City of Illusions"].iter().enumerate().map(|(i, t)| li(i + 1, t, "")).collect();
        let novellas: String = ["Betrayals", "Forgiveness Day"].iter().enumerate().map(|(i, t)| li(i + 11, t, " <b>[SF]</b>")).collect();
        // ISFDB's "Hainish": novels it does not number, and a sub-series of novellas
        let html = format!(
            "<b>Fiction Series</b>\n<ul>\n<li>  <a href=\"https://www.isfdb.org/cgi-bin/pe.cgi?1\" dir=\"ltr\">Hainish</a>\n<ul>\n{}<li>  <a href=\"https://www.isfdb.org/cgi-bin/pe.cgi?2\" dir=\"ltr\">Yeowe and Werel</a>\n<ul>\n{novellas}</ul>\n</ul>\n</ul>\n",
            novels.replace("<li> 1\n", "<li>\n").replace("<li> 2\n", "<li>\n").replace("<li> 3\n", "<li>\n"),
        );
        let catalog = pick(&parse(&html), &names("Hainish Cycle"), &[], "en", &[book(1, "Rocannon's World [1]", 1.0)]).unwrap();
        let titles: Vec<String> = catalog.volumes.iter().map(|v| v.title.clone()).collect();
        assert_eq!(titles, ["Rocannon's World", "Planet of Exile", "City of Illusions"]);
    }

    #[test]
    fn how_a_name_says_the_one_asked_for() {
        assert_eq!(name_match("Amber (Roger Zelazny)", &names("The Chronicles of Amber")), 1);
        assert_eq!(name_match("Chronicles of Amber (Corwin)", &names("The Chronicles of Amber")), 2);
        assert_eq!(name_match("Chronicles of the Black Company", &names("The Chronicles of The Black Company")), 2);
        assert_eq!(name_match("Dark Sun", &names("Darksun series")), 2);
        assert_eq!(name_match("Discworld Maps", &names("Malazan")), 0);
    }

    #[test]
    fn the_day_of_a_book_to_come() {
        let page = r#"<b>Fiction Series</b><ul><li> <a href="https://www.isfdb.org/cgi-bin/pe.cgi?1" dir="ltr">Saga</a><ul>
<li> 1 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?10" dir="ltr">A Book</a> (<b>2026</b>)</ul></ul>"#;
        let mut entry = parse(page)[0].entries[0].clone();
        let mut on = |when: When, day: (u32, u32)| {
            (entry.when, entry.day) = (when, day);
            announced(&entry, "2026-11-20")
        };
        use When::*;
        assert_eq!(on(Year(2026), (12, 1)).as_deref(), Some("2026-12-01"));
        assert_eq!(on(Year(2027), (1, 15)).as_deref(), Some("2027-01-15"));
        // a month alone says "coming" after this one; an earlier year is the year alone
        assert_eq!([on(Year(2026), (12, 0)).as_deref(), on(Forthcoming, (0, 0)).as_deref()], [Some(FORTHCOMING); 2]);
        assert_eq!([on(Year(2026), (11, 0)), on(Year(2026), (0, 0)), on(Year(2025), (3, 4)), on(Unknown, (0, 0)), on(Unpublished, (0, 0))], [None, None, None, None, None]);
    }

    /// The series by its name, when its author is not known; and as a list.
    #[test]
    fn a_series_found_by_its_name() {
        let isfdb = Isfdb::of_dump(include_str!("isfdb_pages/two_series.sql"));
        let owned = [book(1, "Bloodstorm", 2.0)];
        let found = find(&isfdb, "Malus Darkblade", &["Somebody Else".to_string()], "en", &owned).unwrap().unwrap();
        assert_eq!((found.name.as_str(), found.volumes.len()), ("The Chronicles of Malus Darkblade", 6));
        assert_eq!(found.url, "https://www.isfdb.org/cgi-bin/pe.cgi?12037");
        assert!(find(&isfdb, "Discworld", &["Terry Pratchett".to_string()], "en", &owned).unwrap().is_none());
        let lists = lists(&isfdb, "Warhammer").unwrap();
        assert_eq!(lists.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Warhammer", "Warhammer Universe"]);
        assert!(lists[0].works.iter().any(|w| w.titles[0] == "Deathblade" && w.part.as_deref() == Some("The Chronicles of Malus Darkblade") && w.place == Some(6.0)));
    }

    #[test]
    fn announced_books_are_coming() {
        let html = r#"<b>Fiction Series</b>
<ul>
<li>  <a href="https://www.isfdb.org/cgi-bin/pe.cgi?1" dir="ltr">Saga</a>
<ul>
<li> 1
 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?10" dir="ltr">Old Book</a> (<b>2019</b>)
<li> 2
 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?11" dir="ltr">Next Year</a> (<b>2027</b>)
<li> 3
 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?12" dir="ltr">Some Day</a> (<b>forthcoming</b>)
<li> 4
 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?13" dir="ltr">Never</a> (<b>unpublished</b>)
<li>
 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?14" dir="ltr">Old Book Serial</a> (<b>2018</b>)
<li>
 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?15" dir="ltr">Le livre et la suite</a> [French] (<b>2021</b>) <b>[O/1,2]</b>
<li>
 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?16" dir="ltr">Il libro</a> [Italian] (<b>2022</b>)
<li>
 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?17" dir="ltr">A Side Novel</a> (<b>2020</b>)
</ul>
</ul>
<b>Novels</b>
"#;
        let catalog = pick(&parse(html), &names("Saga"), &[], "en", &[book(1, "Old Book", 1.0)]).unwrap();
        let volumes = super::super::classify(&catalog, &[book(1, "Old Book", 1.0)], &[], &super::super::Shelf::default(), None, "2026-12-01", 100);
        let status: Vec<(f64, super::super::VolumeStatus, Option<String>)> = volumes.iter().map(|v| (v.position, v.status, v.date.clone())).collect();
        use super::super::VolumeStatus::*;
        // the serial before the first book, an omnibus and a book only in Italian are left out
        assert_eq!(status, vec![(1.0, Owned, None), (1.5, Missing, None), (2.0, Upcoming, None), (3.0, Upcoming, None)]);
        assert_eq!(volumes[1].title, "A Side Novel");
    }
}
