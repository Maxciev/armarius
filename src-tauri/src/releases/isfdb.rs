//! ISFDB (https://www.isfdb.org): free and without an account, the reference for science
//! fiction, fantasy and horror. An author's bibliography holds all their series in one page,
//! in series order, with each book's year of first publication and its other titles
//! (translations, American titles…); the series that holds the books owned is read from it.
//! When the author is not found there, the series is looked for by its name.
//!
//! ISFDB is asked as the organizing asks it (`sorting::collect`): one request at a time, a
//! pause between two, Armarius's User-Agent and nothing about the reader.

use super::http::Http;
use super::second;
use super::{Bundle, Catalog, FORTHCOMING, OwnedBook, RawVolume, search_names};
use crate::error::{AppError, AppResult};
use crate::series_search::{ISFDB, List, Work, natural_order};
use crate::sorting::collect::{cell_text, encode, same_person};
use crate::titles::{Omnibus, norm, omnibus, same_book, same_work, whole};
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

const BASE: &str = "https://www.isfdb.org/cgi-bin/";
const SERVICE: &str = "isfdb";
/// The pause the organizing keeps between two ISFDB requests.
const INTERVAL: Duration = Duration::from_millis(1200);
/// An author's page is kept this long, on disk too: their other series need it again in the
/// same check, or in one started again; less than a day, so that a daily check still sees a
/// book just announced.
const KEEP: Duration = Duration::from_secs(20 * 3600);
/// Authors' pages kept in memory, at most.
const MAX_KEPT: usize = 64;
/// After a failure ISFDB is left alone this long; the other sources go on answering.
const REST: Duration = Duration::from_secs(3 * 60);
/// ISFDB is slow: a prolific author's page can take a minute to come.
const TIMEOUT: Duration = Duration::from_secs(120);
/// Pages of this year's books read for their release day, at most, per series.
const MAX_DATES: usize = 4;
/// Series pages read for one name, at most.
const MAX_SERIES_PAGES: usize = 2;

macro_rules! re {
    ($pattern:expr) => {{
        static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).expect("regex"));
        &*RE
    }};
}

// ---------------------------------------------------------------- Pages

/// ISFDB says its pages are ISO-8859-1 but writes them in Windows-1252: 0x97 is a dash, 0x9C
/// an "œ" ("Trois sœurcières").
fn decode(bytes: &[u8]) -> String {
    const HIGH: [char; 32] =
        ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ'];
    bytes.iter().map(|&b| if (0x80..0xA0).contains(&b) { HIGH[(b - 0x80) as usize] } else { b as char }).collect()
}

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
    /// "[SF]" short fiction, "[C]" collection, "[O/1-3]" omnibus… nothing for a novel.
    kind: Option<String>,
    /// Given on a series page; an author's page lists only their own titles.
    authors: Vec<String>,
    /// The other titles of the work: (language, title), no language for a variant title.
    others: Vec<(Option<String>, String)>,
    /// A title listed in its own language ("[Italian]"): a book published only in translation,
    /// such as an omnibus of another country.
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

/// The part of a page that lists series: an author page's "Fiction Series", or a series page
/// from its first heading.
fn series_part(html: &str) -> &str {
    if let Some(start) = html.find("<b>Fiction Series</b>") {
        let rest = &html[start..];
        // the next section ("Novels", "Collections"…) ends it
        let end = re!(r"\n<b>[A-Za-z ]+</b>\s*\n").find_at(rest, 1).map(|m| m.start()).unwrap_or(rest.len());
        return &rest[..end];
    }
    let Some(start) = re!(r#"<li>\s*(?:[\d.]+\s*)?(?:<div[^>]*>)?<a href="[^"]*pe\.cgi\?\d+""#).find(html).map(|m| m.start()) else {
        return "";
    };
    let end = html[start..].find(r#"<div id="bottom">"#).map(|e| start + e).unwrap_or(html.len());
    &html[start..end]
}

fn number(text: Option<regex::Match>) -> Option<f64> {
    text.and_then(|m| m.as_str().trim().parse::<f64>().ok()).filter(|n| n.is_finite() && *n >= 0.0)
}

fn when(text: &str) -> When {
    match text.trim() {
        "forthcoming" => When::Forthcoming,
        "unpublished" => When::Unpublished,
        year => year.parse::<i32>().ok().filter(|y| *y > 0 && *y < 8888).map(When::Year).unwrap_or(When::Unknown),
    }
}

/// The series of a page, as a tree: each with its titles in the page's order and its
/// sub-series. The page is read through its lists: a title at the level of a series belongs
/// to it, a title one level below to the title before (its other titles).
fn parse(html: &str) -> Vec<Node> {
    let text = series_part(html);
    // a name in another script comes with its reading in a tooltip ("三体系列 / Santi / …")
    let heading = re!(r#"(?s)^\s*([\d.]+)?\s*(?:<div[^>]*>)?<a href="[^"]*pe\.cgi\?(\d+)"[^>]*>(.*?)</a>"#);
    let title = re!(r#"(?s)^\s*([\d.]+)?\s*(?:<div[^>]*>)?<a class\s*=\s*"italic" href="[^"]*title\.cgi\?(\d+)"[^>]*>(.*?)</a>(.*)$"#);
    let other = re!(r#"(?s)^\s*<b>(Variant|Translation):</b>\s*(?:<div[^>]*>)?<a class\s*=\s*"italic" href="[^"]*title\.cgi\?\d+"[^>]*>(.*?)</a>(.*)$"#);
    let year = re!(r"\(<b>([^<]*)</b>\)");
    let kind = re!(r"\(<b>[^<]*</b>\)\s*<b>\[([^\]]+)\]</b>");
    let own_language = re!(r"(?s)^(?:\s*<sup.*?</div>)?\s*\[([A-Za-z ]+)\]\s*\(<b>");
    let person = re!(r#"ea\.cgi\?[^"]*"[^>]*>([^<]+)</a>"#);
    let language = re!(r"\[([A-Za-z ]+)\]\s*\(<b>");

    // series as they are read, with the series they belong to
    let mut nodes: Vec<(Option<Node>, Option<usize>)> = Vec::new();
    // the series still open, with the list depth of their titles
    let mut open: Vec<(usize, i32)> = Vec::new();
    let mut last: Option<(usize, usize, i32)> = None;
    let mut serializations: Option<i32> = None;
    let mut depth = 0i32;
    let tokens: Vec<regex::Match> = re!(r"(?i)<ul[^>]*>|</ul>|<li[^>]*>").find_iter(text).collect();
    for (i, token) in tokens.iter().enumerate() {
        let tag = token.as_str().to_ascii_lowercase();
        // a series' list may close and open again (its titles, then its sub-series): a series
        // ends only at the next item above its titles
        if tag.starts_with("</ul") {
            depth -= 1;
            if serializations.is_some_and(|d| depth < d) {
                serializations = None;
            }
            continue;
        }
        if tag.starts_with("<ul") {
            depth += 1;
            continue;
        }
        let end = tokens.get(i + 1).map(|t| t.start()).unwrap_or(text.len());
        let chunk = &text[token.end()..end];
        // a work published in parts ("Part 1 of 3") is not another title of it
        if chunk.contains("<b>Serializations:</b>") {
            serializations = Some(depth);
            continue;
        }
        if serializations.is_some_and(|d| depth >= d) {
            continue;
        }
        while open.last().is_some_and(|(_, d)| *d > depth) {
            open.pop();
        }
        let here = open.last().filter(|(_, d)| *d == depth).map(|(n, _)| *n);
        if let Some(m) = heading.captures(chunk) {
            let node = Node { id: m[2].to_string(), name: cell_text(&m[3]), number: number(m.get(1)), ..Default::default() };
            nodes.push((Some(node), here));
            open.push((nodes.len() - 1, depth + 1));
            last = None;
        } else if let Some(m) = title.captures(chunk) {
            let Some(n) = here else { continue };
            let rest = &m[4];
            let before_by = rest.split("<b>by</b>").next().unwrap_or("");
            let entry = Entry {
                id: m[2].to_string(),
                number: number(m.get(1)),
                title: cell_text(&m[3]),
                when: year.captures(before_by).map(|y| when(&y[1])).unwrap_or(When::Unknown),
                kind: kind.captures(before_by).map(|k| k[1].trim().to_string()),
                authors: rest.split_once("<b>by</b>").map(|(_, by)| person.captures_iter(by).map(|p| cell_text(&p[1])).collect()).unwrap_or_default(),
                others: Vec::new(),
                language: own_language.captures(rest).map(|l| l[1].trim().to_string()),
            };
            let entries = &mut nodes[n].0.as_mut().expect("open series").entries;
            entries.push(entry);
            last = Some((n, entries.len() - 1, depth));
        } else if let Some(m) = other.captures(chunk)
            && let Some((n, e, _)) = last.filter(|(_, _, d)| d + 1 == depth)
        {
            let lang = if &m[1] == "Translation" { language.captures(&m[3]).map(|l| l[1].trim().to_string()) } else { None };
            let entry = &mut nodes[n].0.as_mut().expect("series").entries[e];
            entry.others.push((lang, cell_text(&m[2])));
            // an omnibus that does not say what it holds, when one of its other titles does ("The
            // Legend of Drizzt Collector's Edition, Book III" [O], "… Book III" [O/1-4])
            if entry.kind.as_deref() == Some("O")
                && let Some(told) = kind.captures(&m[3]).map(|k| k[1].trim().to_string()).filter(|k| held(k).is_some())
            {
                entry.kind = Some(told);
            }
        }
    }
    // put each series under the one it belongs to (the last read first, so the order holds)
    let mut roots = Vec::new();
    for i in (0..nodes.len()).rev() {
        let node = nodes[i].0.take().expect("series");
        match nodes[i].1 {
            Some(parent) => nodes[parent].0.as_mut().expect("parent").children.insert(0, node),
            None => roots.insert(0, node),
        }
    }
    roots
}

/// The series a search by name lists: (number, name).
fn search_results(html: &str) -> Vec<(String, String)> {
    re!(r#"<tr[^>]*>\s*<td><a href="[^"]*pe\.cgi\?(\d+)"[^>]*>(.*?)</a></td>"#).captures_iter(html).map(|m| (m[1].to_string(), cell_text(&m[2]))).collect()
}

/// A title page's date: (year, month, day), 0 when unknown.
fn title_date(html: &str) -> Option<(i32, u32, u32)> {
    let m = re!(r"<b>Date:</b>\s*(\d{4})-(\d{2})-(\d{2})").captures(html)?;
    Some((m[1].parse().ok()?, m[2].parse().ok()?, m[3].parse().ok()?))
}

// ---------------------------------------------------------------- Reading a series

/// The ISFDB name of a language, from its two-letter code.
fn language_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "en" => "English",
        "fr" => "French",
        "de" => "German",
        "es" => "Spanish",
        "it" => "Italian",
        "pt" => "Portuguese",
        "ru" => "Russian",
        "ja" => "Japanese",
        "zh" => "Chinese",
        _ => return None,
    })
}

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
    kind.starts_with('O') || matches!(kind, "NF" | "ES" | "POEM" | "graphic format" | "INTERIORART" | "COVERART")
}

/// The numbers of the volumes an omnibus holds, as ISFDB writes them after its title: "O/1-3"
/// (1 to 3), "O/1,2,4", "O/1,2,3+stories". Nothing for "O" alone, nor for a count ("O/10N", ten
/// novels): neither says which.
fn held(kind: &str) -> Option<Vec<(f64, f64)>> {
    let said = kind.strip_prefix("O/")?;
    let numbers = said.split('+').next().unwrap_or_default();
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

/// The omnibus volumes of a series and of its sub-series, each with the books it holds, looked
/// for among `items`. Its numbers are those of the very series it stands in: "[O/1,2,3]" in "The
/// Book of the South" is the fourth, fifth and sixth of "Chronicles of the Black Company". One in
/// a series that numbers nothing itself is left out: what its numbers name is not said.
fn omnibuses<'a>(node: &'a Node, items: &[(f64, &'a Entry)], keep: &dyn Fn(&Entry) -> bool) -> Vec<(&'a Entry, Vec<usize>)> {
    let mut all = Vec::new();
    node.walk(&mut all);
    let mut found = Vec::new();
    for part in all {
        for entry in part.entries.iter().filter(|e| keep(e) && !matches!(e.when, When::Unpublished | When::Forthcoming)) {
            let Some(ranges) = entry.kind.as_deref().and_then(held) else { continue };
            let within = |n: f64| ranges.iter().any(|(from, to)| n >= from - 1e-6 && n <= to + 1e-6 && (n.fract() == 0.0 || n == *from || n == *to));
            let holds: Vec<usize> = part.entries.iter().filter(|e| e.number.is_some_and(within)).filter_map(|e| items.iter().position(|(_, item)| item.id == e.id)).collect();
            if !holds.is_empty() {
                found.push((entry, holds));
            }
        }
    }
    found
}

/// The titles of an omnibus a reader of this language may own it under: its own, its variants, its
/// translations into that language.
fn titles_read<'a>(entry: &'a Entry, language: &str) -> Vec<&'a str> {
    let theirs = language_name(language);
    let mut titles: Vec<&str> = vec![entry.title.as_str()];
    titles.extend(entry.others.iter().filter(|(lang, _)| lang.is_none() || lang.as_deref() == theirs).map(|(_, title)| title.as_str()));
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

/// The pages of a saga read for its lists, at most: one holds its sub-series, the others are those
/// of its name that are not in it ("The Horus Heresy Primarchs", beside "The Horus Heresy").
const MAX_LIST_PAGES: usize = 3;
/// The titles kept of a work: its own, then its others, in every language.
const MAX_TITLES: usize = 40;

/// The works of a series as a list: its own, then those of its sub-series, each numbered by itself,
/// in the page's order. A work announced or never published is not in it, nor a poem, an essay or
/// a picture; a short one that is not numbered is a minor one.
fn works(node: &Node, part: Option<&str>, out: &mut Vec<Work>) {
    for e in &node.entries {
        let kind = match e.kind.as_deref() {
            None => None,
            Some("SF") => Some("short"),
            Some("C") => Some("collection"),
            Some("A") => Some("anthology"),
            Some("ES" | "POEM" | "INTERIORART" | "COVERART") => continue,
            Some(kind) if kind.starts_with('O') => Some("omnibus"),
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
    language_name(language).and_then(|lang| entry.others.iter().find(|(l, _)| l.as_deref() == Some(lang)).map(|(_, t)| t.clone())).unwrap_or_else(|| entry.title.clone())
}

/// Books owned it holds, how well its name says the one asked for, fewer books listed (the
/// series itself rather than the world around it).
type PickKey = (usize, u8, std::cmp::Reverse<usize>);
/// A candidate series: its rank, its node, its books with their positions.
type Candidate<'a> = (PickKey, &'a Node, Vec<(f64, &'a Entry)>);

/// The series of these pages that holds the books owned, read as a catalog: the one holding the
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
}

fn choose<'a>(roots: &'a [Node], names: &[String], authors: &[String], language: &str, owned: &[OwnedBook]) -> Option<Chosen<'a>> {
    let mut all = Vec::new();
    for root in roots {
        root.walk(&mut all);
    }
    // on a series page, the books of somebody else (a sequel by another writer) are left out,
    // unless the reader's own books are by several hands ("Dark Sun")
    let authors: Vec<String> = authors.iter().map(|a| author_name(a)).collect();
    let theirs = |e: &Entry| e.authors.iter().any(|a| authors.iter().any(|ours| same_person(ours, a)));
    let shared_world = owned.iter().any(|o| o.authors.iter().any(|a| !authors.iter().any(|ours| same_person(ours, &author_name(a)))));
    let mine_listed = !shared_world && all.iter().any(|n| n.entries.iter().any(theirs));
    // a book published only in another language than the reader's is not one of the series'
    let readable = |e: &Entry| e.language.is_none() || e.language.as_deref() == language_name(language);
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
        let holding = omnibuses(node, &items, &keep);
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
    let omnibuses = omnibuses(node, &items, &keep);
    Some(Chosen { node, items, omnibuses })
}

impl Chosen<'_> {
    fn url(&self) -> String {
        format!("{BASE}pe.cgi?{}", self.node.id)
    }

    fn volumes(&self, language: &str, owned: &[OwnedBook]) -> Vec<RawVolume> {
        self.items
            .iter()
            .map(|(position, e)| RawVolume {
                position: *position,
                title: shown_title(e, language, owned),
                date: (e.when == When::Forthcoming).then(|| FORTHCOMING.to_string()),
                year: e.year(),
                readers: None,
                url: Some(format!("{BASE}title.cgi?{}", e.id)),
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
        Catalog { source: "isfdb", name: self.node.name.clone(), url: self.url(), volumes: self.volumes(language, owned), min_readers: None, bundles: second::said_once(bundles) }
    }

    /// The same as a second source's list, to be compared with another's work by work.
    fn list(&self, language: &str, owned: &[OwnedBook]) -> second::List {
        second::List {
            source: "isfdb",
            name: self.node.name.clone(),
            url: self.url(),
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
        }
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

/// This year's books not owned: their day from their own page, so that one announced for
/// next month comes out as coming. A month without a day still says "coming" when it is
/// after this one.
pub(super) fn fill_dates(http: &Http, volumes: &mut [RawVolume], owned: &[OwnedBook]) {
    if resting() {
        return;
    }
    let today = super::ymd(super::now());
    let (year, month): (i32, u32) = (today[..4].parse().unwrap_or(0), today[5..7].parse().unwrap_or(0));
    let mut asked = 0;
    // (a list of another source holds those ISFDB added to it: they alone have an ISFDB page)
    for volume in volumes.iter_mut().filter(|v| v.year == Some(year) && v.date.is_none() && v.url.as_deref().is_some_and(|url| url.starts_with(BASE))) {
        if asked >= MAX_DATES || owned.iter().any(|o| same_work(&volume.title, &o.title)) {
            continue;
        }
        let Some(url) = volume.url.clone() else { continue };
        asked += 1;
        // without its page the book keeps its year
        let Ok(bytes) = http.bytes(SERVICE, INTERVAL, TIMEOUT, &url) else { break };
        match title_date(&decode(&bytes)) {
            Some((y, m, d)) if m > 0 && d > 0 => volume.date = Some(format!("{y:04}-{m:02}-{d:02}")),
            Some((y, m, _)) if (y, m) > (year, month) => volume.date = Some(FORTHCOMING.to_string()),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- Asking ISFDB

/// Pages kept, by address: when they were read, and their text.
type Pages = HashMap<String, (Instant, Arc<String>)>;

static PAGES: LazyLock<Mutex<Pages>> = LazyLock::new(Default::default);
static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);
static RESTING: Mutex<Option<Instant>> = Mutex::new(None);

/// Keeps the authors' pages in this folder too, and throws away the ones too old.
pub fn keep_pages_in(folder: PathBuf) {
    if let Ok(files) = std::fs::read_dir(&folder) {
        for file in files.flatten() {
            if file.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|age| age >= KEEP) {
                let _ = std::fs::remove_file(file.path());
            }
        }
    }
    *FOLDER.lock().expect("isfdb folder") = Some(folder);
}

/// What is kept of an author's page: its series, or for a pen name the writer it sends to.
/// 15 to 60 KB, a quarter to three quarters of the page.
fn kept_part(html: &str) -> String {
    if html.contains("<b>Fiction Series</b>") {
        series_part(html).to_string()
    } else if let Some(id) = writer_behind(html) {
        format!(r#"<b>Used As Alternate Name By:</b> <a href="{BASE}ea.cgi?{id}">"#)
    } else {
        String::new()
    }
}

/// The file a page is kept in: a name made from its address.
fn file_for(folder: &Path, url: &str) -> PathBuf {
    // FNV-1a: the same name from one version of Armarius to the next
    let hash = url.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    folder.join(format!("author-{hash:016x}.html"))
}

fn from_disk(folder: &Path, url: &str) -> Option<String> {
    let file = file_for(folder, url);
    let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?.elapsed().ok()?;
    (age < KEEP).then(|| std::fs::read_to_string(&file).ok()).flatten()
}

fn to_disk(folder: &Path, url: &str, text: &str) {
    // a page not written is asked again next time
    let _ = std::fs::create_dir_all(folder).and_then(|_| std::fs::write(file_for(folder, url), text));
}

/// A page of ISFDB. An author's page (`keep`) is kept, in memory and on disk, for the
/// author's other series.
fn page(http: &Http, url: &str, keep: bool) -> Result<Arc<String>, crate::error::AppError> {
    // (a page kept is read all the same)
    let awake = || if resting() { Err(AppError::new("source", "isfdb: failed a moment ago")) } else { Ok(()) };
    if !keep {
        awake()?;
        return Ok(Arc::new(decode(&http.bytes(SERVICE, INTERVAL, TIMEOUT, url)?)));
    }
    if let Some((at, html)) = PAGES.lock().expect("isfdb pages").get(url)
        && at.elapsed() < KEEP
    {
        return Ok(html.clone());
    }
    let folder = FOLDER.lock().expect("isfdb folder").clone();
    let html = match folder.as_deref().and_then(|f| from_disk(f, url)) {
        Some(text) => Arc::new(text),
        None => {
            awake()?;
            let text = match http.bytes(SERVICE, INTERVAL, TIMEOUT, url) {
                Ok(bytes) => kept_part(&decode(&bytes)),
                // an author ISFDB does not know is an answer, not a failure of ISFDB's
                Err(error) if error.detail == format!("{SERVICE}: HTTP 404") => String::new(),
                Err(error) => return Err(error),
            };
            if let Some(folder) = &folder {
                to_disk(folder, url, &text);
            }
            Arc::new(text)
        }
    };
    let mut pages = PAGES.lock().expect("isfdb pages");
    pages.retain(|_, (at, _)| at.elapsed() < KEEP);
    if pages.len() >= MAX_KEPT {
        pages.clear();
    }
    pages.insert(url.to_string(), (Instant::now(), html.clone()));
    Ok(html)
}

/// An author's name as ISFDB writes it, which finds their page only so: first name first, and
/// a space after each initial ("Erikson, Steven" → "Steven Erikson", "R.A. Salvatore" → "R. A.
/// Salvatore"), a hyphen where a file name put an underscore ("Dembski_Bowden").
fn author_name(author: &str) -> String {
    re!(r"\.(\p{Lu})").replace_all(&natural_order(author), ". $1").replace('_', "-")
}

/// For the page of a pen name without series of its own, the number of the writer's page.
fn writer_behind(html: &str) -> Option<String> {
    if html.contains("<b>Fiction Series</b>") {
        return None;
    }
    re!(r#"Used As Alternate Name By:</b>\s*<a href="[^"]*ea\.cgi\?(\d+)""#).captures(html).map(|m| m[1].to_string())
}

/// The reader owns books of this series by another writer than the one whose page gave it, and
/// the page left them out.
fn by_others_left_out(catalog: &Catalog, author: &str, owned: &[OwnedBook]) -> bool {
    let author = author_name(author);
    owned.iter().filter(|o| omnibus(&o.title).is_none() && !catalog.volumes.iter().any(|v| same_work(&v.title, &o.title))).any(|o| o.authors.iter().any(|a| !same_person(&author, &author_name(a))))
}

/// An author's page: that of the writer behind a pen name ("Sandy Mitchell", "Alex Stewart").
fn bibliography(http: &Http, author: &str) -> AppResult<Arc<String>> {
    let html = page(http, &format!("{BASE}ea.cgi?{}", encode(&author_name(author))), true)?;
    match writer_behind(&html) {
        Some(id) => page(http, &format!("{BASE}ea.cgi?{id}"), true),
        None => Ok(html),
    }
}

/// The series of ISFDB that lists the works of another source's list (`reference`), as a second
/// opinion on it. Only the authors' own pages are read, which are kept for their other series: a
/// series ISFDB does not know (it is asked about every kind of book here, and holds science
/// fiction, fantasy and horror) costs one request an author, once a day. That ISFDB could not be
/// asked is said: what it answered an earlier day then stays.
pub(super) fn second(http: &Http, names: &[String], authors: &[String], language: &str, reference: &[OwnedBook], owned: &[OwnedBook]) -> AppResult<Option<second::List>> {
    ask_second(http, names, authors, language, reference, owned).inspect_err(rest)
}

fn ask_second(http: &Http, names: &[String], authors: &[String], language: &str, reference: &[OwnedBook], owned: &[OwnedBook]) -> AppResult<Option<second::List>> {
    for author in authors.iter().take(2) {
        let roots = parse(&bibliography(http, author)?);
        let Some(chosen) = choose(&roots, names, authors, language, reference) else { continue };
        let mut list = chosen.list(language, owned);
        if by_others_left_out(&chosen.catalog(language, reference), author, reference) {
            let roots = parse(&page(http, &list.url, false)?);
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

fn ask(http: &Http, query: &str, authors: &[String], language: &str, owned: &[OwnedBook]) -> Result<Option<Catalog>, crate::error::AppError> {
    let names = search_names(query);
    // the authors' bibliographies: one page for all their series
    for author in authors.iter().take(2) {
        let html = bibliography(http, author)?;
        if let Some(mut catalog) = pick(&parse(&html), &names, authors, language, owned) {
            // a series of several writers shows only this one's books here: when the reader has
            // some of the others', its own page lists them all
            if by_others_left_out(&catalog, author, owned)
                && let Some(whole) = pick(&parse(&page(http, &catalog.url, false)?), &names, authors, language, owned)
            {
                catalog = whole;
            }
            // an author's page lists their own books
            for authors in catalog.volumes.iter_mut().map(|v| &mut v.authors).chain(catalog.bundles.iter_mut().map(|b| &mut b.authors)).filter(|a| a.is_empty()) {
                *authors = vec![author.clone()];
            }
            fill_dates(http, &mut catalog.volumes, owned);
            return Ok(Some(catalog));
        }
    }
    // the series by its name
    for name in names.iter().take(2) {
        let html = page(http, &format!("{BASE}se.cgi?arg={}&type=Series", encode(name)), false)?;
        // a search that finds one series answers with its page
        let pages: Vec<Arc<String>> = if html.contains("<title>Series:") {
            vec![html]
        } else {
            let mut found = search_results(&html);
            found.retain(|(_, n)| name_match(n, &names) > 0);
            // the same name first
            found.sort_by_key(|(_, n)| std::cmp::Reverse(name_match(n, &names)));
            let mut pages = Vec::new();
            for (id, _) in found.iter().take(MAX_SERIES_PAGES) {
                pages.push(page(http, &format!("{BASE}pe.cgi?{id}"), false)?);
            }
            pages
        };
        for html in pages {
            if let Some(mut catalog) = pick(&parse(&html), &names, authors, language, owned) {
                fill_dates(http, &mut catalog.volumes, owned);
                return Ok(Some(catalog));
            }
        }
    }
    Ok(None)
}

fn ask_lists(http: &Http, name: &str) -> AppResult<Vec<List>> {
    let names = search_names(name);
    let mut roots: Vec<Node> = Vec::new();
    for asked in names.iter().take(2) {
        let html = page(http, &format!("{BASE}se.cgi?arg={}&type=Series", encode(asked)), false)?;
        // a search that finds one series answers with its page
        if html.contains("<title>Series:") {
            roots.extend(parse(&html));
        } else {
            let mut found = search_results(&html);
            found.retain(|(_, n)| name_match(n, &names) > 0 && !n.to_lowercase().contains("abridg"));
            // the same name first, then the shortest: the saga before its sub-series
            found.sort_by_key(|(_, n)| (std::cmp::Reverse(name_match(n, &names)), n.chars().count()));
            let mut read = 0;
            for (id, _) in found {
                let mut known = Vec::new();
                roots.iter().for_each(|root| root.walk(&mut known));
                if read == MAX_LIST_PAGES || known.iter().any(|node| node.id == id) {
                    continue;
                }
                read += 1;
                let more = parse(&page(http, &format!("{BASE}pe.cgi?{id}"), false)?);
                roots.extend(more);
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
            lists.push(List::new(ISFDB, root.name, format!("{BASE}pe.cgi?{}", root.id), listed));
        }
    }
    Ok(lists)
}

/// What ISFDB lists under a saga's name. That it could not be asked is said, unlike in a check:
/// whoever asked is told that a list is missing.
pub fn lists(http: &Http, name: &str) -> AppResult<Vec<List>> {
    if resting() {
        return Err(AppError::new("source", "isfdb: failed a moment ago"));
    }
    ask_lists(http, name).inspect_err(rest)
}

/// ISFDB failed: it is left alone a while. (A check stopped by the reader says nothing about it.)
fn rest(error: &AppError) {
    if error.code != "cancelled" && !resting() {
        *RESTING.lock().expect("isfdb rest") = Some(Instant::now());
    }
}

/// ISFDB failed a moment ago and is left alone for now.
pub fn resting() -> bool {
    RESTING.lock().expect("isfdb rest").is_some_and(|since| since.elapsed() < REST)
}

/// Finds the ISFDB series holding the user's books (at least one shared title). ISFDB being
/// down is not an error of the check: the next source is asked, and ISFDB is left alone a
/// while.
pub fn find(http: &Http, query: &str, authors: &[String], language: &str, owned: &[OwnedBook]) -> Option<Catalog> {
    if resting() {
        return None;
    }
    ask(http, query, authors, language, owned).inspect_err(rest).unwrap_or_default()
}

/// Puts an author's page where a check finds it, so that a test asks nothing.
#[cfg(test)]
pub(super) fn known_page(author: &str, html: &[u8]) {
    PAGES.lock().unwrap().insert(format!("{BASE}ea.cgi?{}", encode(&author_name(author))), (Instant::now(), Arc::new(kept_part(&decode(html)))));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_omnibus_holds_as_isfdb_writes_it() {
        assert_eq!(held("O/1-3"), Some(vec![(1.0, 3.0)]));
        assert_eq!(held("O/1,2,4"), Some(vec![(1.0, 1.0), (2.0, 2.0), (4.0, 4.0)]));
        assert_eq!(held("O/1,2,3+stories"), held("O/1,2,3"));
        // not said, a count, one number, another kind
        for kind in ["O", "O/10N", "O/3", "O/3-1", "O/1-900", "C", "SF"] {
            assert_eq!(held(kind), None, "{kind}");
        }
    }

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
            "search" => include_bytes!("isfdb_pages/search_discworld.html"),
            "salvatore" => include_bytes!("isfdb_pages/author_salvatore.html"),
            "liu" => include_bytes!("isfdb_pages/author_liu.html"),
            "howey" => include_bytes!("isfdb_pages/author_howey.html"),
            "erikson" => include_bytes!("isfdb_pages/author_erikson.html"),
            "denning" => include_bytes!("isfdb_pages/author_denning.html"),
            "darksun" => include_bytes!("isfdb_pages/series_darksun.html"),
            "mitchell" => include_bytes!("isfdb_pages/author_mitchell.html"),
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
        assert!(mort.others.contains(&(Some("French".into()), "Mortimer".into())));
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
    fn pen_names_omnibus_series_and_names_written_otherwise() {
        assert_eq!(writer_behind(&page("mitchell")), Some("10630".to_string()));
        assert_eq!(writer_behind(&page("denning")), None);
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
    fn authors_pages_are_kept_short_and_on_disk() {
        // the part kept reads as the whole page
        for name in ["salvatore", "liu", "howey"] {
            let whole = page(name);
            let kept = kept_part(&whole);
            assert!(kept.len() < whole.len());
            let titles = |html: &str| parse(html).iter().map(|n| (n.name.clone(), n.entries.len(), n.children.len())).collect::<Vec<_>>();
            assert_eq!(titles(&kept), titles(&whole), "{name}");
        }
        let pen_name = kept_part(&page("mitchell"));
        assert_eq!(writer_behind(&pen_name), Some("10630".to_string()));
        // written, read back, and named after the address alone
        let folder = std::env::temp_dir().join(format!("armarius-isfdb-test-{}", std::process::id()));
        let url = format!("{BASE}ea.cgi?R.%20A.%20Salvatore");
        assert_eq!(from_disk(&folder, &url), None);
        to_disk(&folder, &url, "<b>Fiction Series</b>");
        assert_eq!(from_disk(&folder, &url).as_deref(), Some("<b>Fiction Series</b>"));
        assert_ne!(file_for(&folder, &url), file_for(&folder, &format!("{BASE}ea.cgi?Ed%20Greenwood")));
        // a fresh page stays when the folder is opened; it is not the one being read here
        keep_pages_in(folder.clone());
        assert!(file_for(&folder, &url).exists());
        *FOLDER.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(&folder);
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
    fn reads_a_search_and_a_title_page() {
        let found = search_results(&page("search"));
        assert_eq!(found.len(), 13);
        assert_eq!(found[0], ("186".to_string(), "Discworld".to_string()));
        assert_eq!(name_match("Amber (Roger Zelazny)", &names("The Chronicles of Amber")), 1);
        assert_eq!(name_match("Chronicles of Amber (Corwin)", &names("The Chronicles of Amber")), 2);
        assert_eq!(name_match("Chronicles of the Black Company", &names("The Chronicles of The Black Company")), 2);
        assert_eq!(name_match("Dark Sun", &names("Darksun series")), 2);
        assert_eq!(name_match("Discworld Maps", &names("Malazan")), 0);
        assert_eq!(title_date("<b>Date:</b>  2026-09-15<br>"), Some((2026, 9, 15)));
        assert_eq!(title_date("<b>Date:</b> 2027-03-00"), Some((2027, 3, 0)));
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
