//! The catalogue a reading application browses: Atom feeds (OPDS 1.2), feeds that lead to feeds and
//! feeds of books, fifty lines a page. In English, as all a program reads is.
//!
//! What was read of the readers themselves (docs/NETWORK.md) is why: a search is said twice, by its
//! description and by an address to fill in; a file's kind is one KOReader and Librera both know; a
//! book's date is `dc:issued` alone (`published` is a catalogue's date for some, a book's for
//! others); and an entry's `updated` is that of its card and its cover, since a reader keeps a cover
//! until it changes.

use super::http::{Request, Response};
use super::{Shared, files, guard, not_there};
use crate::calibre::Book;
use crate::error::AppResult;
use crate::folder::card::{COVER_FILE, Card, SeriesRef, iso};
use crate::folder::find::{self, Filters, GroupQuestion, Question};
use crate::folder::{index, people, shelves};
use crate::oauth::percent_encode;
use std::fmt::Write;

/// Lines a page, books or names.
const PAGE: usize = 50;
/// Past so many authors, their letters come first.
const MANY_AUTHORS: usize = 100;
/// The most of a book's summary, of a name, and of the items of a list.
const SUMMARY: usize = 4_000;
const NAME: usize = 300;
const ITEMS: usize = 40;

const NAVIGATION: &str = "application/atom+xml;profile=opds-catalog;kind=navigation";
const ACQUISITION: &str = "application/atom+xml;profile=opds-catalog;kind=acquisition";
const SEARCH: &str = "application/opensearchdescription+xml";

/// `/opds/…`
pub fn answer(shared: &Shared, request: &Request) -> AppResult<Response> {
    let Some(page) = page_asked(request) else { return Ok(not_there()) };
    let parts = request.parts();
    match &parts[1..] {
        [] => home(shared),
        ["new"] => books(shared, page, "New books", "/opds/new", Question { order: "added".into(), descending: true, ..Default::default() }),
        ["authors"] => authors(shared, page, None),
        ["authors", letter] => authors(shared, page, Some(letter)),
        ["author", name] => {
            let filters = Filters { author: Some(name.to_string()), ..Default::default() };
            books(shared, page, name, &format!("/opds/author/{}", percent_encode(name)), Question { filters, order: "reading".into(), ..Default::default() })
        }
        ["series"] => series(shared, page),
        ["series", name] => {
            let filters = Filters { series: Some(name.to_string()), ..Default::default() };
            books(shared, page, name, &format!("/opds/series/{}", percent_encode(name)), Question { filters, order: "series".into(), ..Default::default() })
        }
        ["tags"] => tags(shared, page),
        ["tags", name] => {
            let filters = Filters { tags: vec![name.to_string()], ..Default::default() };
            books(shared, page, name, &format!("/opds/tags/{}", percent_encode(name)), Question { filters, order: "author".into(), ..Default::default() })
        }
        ["shelves"] => all_shelves(shared, request, page),
        ["shelves", id] => shelf(shared, request, page, id),
        ["search"] => {
            let Some(words) = searched(request) else { return Ok(Response::says(400, "This search is too long.")) };
            // (what the window's box asks, the best answers first, but for what no feed shows)
            let question = Question { query: words.into(), order: "author".into(), relevance: true, of_the_house: true, ..Default::default() };
            books(shared, page, &format!("Search: {words}"), &format!("/opds/search?q={}", percent_encode(words)), question)
        }
        ["opensearch.xml"] => Ok(described(request)),
        _ => Ok(not_there()),
    }
}

/// The page asked for, from 1; None when what is said is no page.
pub fn page_asked(request: &Request) -> Option<usize> {
    request.param("page").map_or(Some(1), |said| said.parse().ok().filter(|page| (1..=1_000_000).contains(page)))
}

/// The longest search, in characters: the assistant's door takes no longer one (`connector::tools`).
pub const LONGEST: usize = 500;

/// What is searched for; None when it is too long.
pub fn searched(request: &Request) -> Option<&str> {
    Some(request.param("q").unwrap_or_default()).filter(|words| words.chars().count() <= LONGEST)
}

// ---------------------------------------------------------------- Writing a feed

/// A text as XML holds it (and HTML), without the characters it cannot, cut at so many.
pub fn text(raw: &str, most: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(most) + 16);
    for c in raw.chars().filter(|c| matches!(c, '\t' | '\n' | ' '..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..) && !('\u{7F}'..='\u{9F}').contains(c)).take(most) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// A name, on one line.
pub fn line(raw: &str) -> String {
    text(raw.split_whitespace().collect::<Vec<_>>().join(" ").as_str(), NAME)
}

struct Feed {
    out: String,
    now: String,
}

impl Feed {
    /// A feed that begins: its title, its own address, its pages when it has several (`total` lines).
    fn begin(kind: &str, title: &str, at: &str, page: usize, total: Option<usize>) -> Feed {
        let now = iso(crate::now_secs());
        let mut out = String::with_capacity(32 * 1024);
        let title = if title.trim().is_empty() { "Armarius".into() } else { line(title) };
        let _ = write!(
            out,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<feed xmlns=\"http://www.w3.org/2005/Atom\" xmlns:dc=\"http://purl.org/dc/terms/\" \
             xmlns:opds=\"http://opds-spec.org/2010/catalog\" xmlns:opensearch=\"http://a9.com/-/spec/opensearch/1.1/\">\n\
             <id>urn:armarius:{}</id>\n<title>{title}</title>\n<updated>{now}</updated>\n<author><name>Armarius</name></author>\n",
            text(at, usize::MAX)
        );
        let mut feed = Feed { out, now };
        feed.link("self", &of_page(at, page), kind);
        feed.link("start", "/opds", NAVIGATION);
        feed.link("search", "/opds/opensearch.xml", SEARCH);
        feed.link("search", "/opds/search?q={searchTerms}", ACQUISITION);
        if let Some(total) = total {
            let last = total.div_ceil(PAGE).max(1);
            if last > 1 {
                feed.link("first", &of_page(at, 1), kind);
                feed.link("last", &of_page(at, last), kind);
            }
            if page > 1 {
                feed.link("previous", &of_page(at, (page - 1).min(last)), kind);
            }
            if page < last {
                feed.link("next", &of_page(at, page + 1), kind);
            }
            let from = (page - 1) * PAGE + 1;
            let _ = writeln!(
                feed.out,
                "<opensearch:totalResults>{total}</opensearch:totalResults>\n<opensearch:itemsPerPage>{PAGE}</opensearch:itemsPerPage>\n<opensearch:startIndex>{from}</opensearch:startIndex>"
            );
        }
        feed
    }

    fn link(&mut self, rel: &str, href: &str, kind: &str) {
        let _ = writeln!(self.out, "<link rel=\"{rel}\" href=\"{}\" type=\"{kind}\"/>", text(href, usize::MAX));
    }

    /// A line that leads to another feed.
    fn leads(&mut self, title: &str, says: &str, rel: &str, href: &str, kind: &str) {
        let href = text(href, usize::MAX);
        let _ = writeln!(
            self.out,
            "<entry>\n<title>{}</title>\n<id>urn:armarius:{href}</id>\n<updated>{}</updated>\n<content type=\"text\">{}</content>\n<link rel=\"{rel}\" href=\"{href}\" type=\"{kind}\"/>\n</entry>",
            line(title),
            self.now,
            line(says)
        );
    }

    fn end(mut self, kind: &str) -> Response {
        self.out.push_str("</feed>\n");
        Response::new(&format!("{kind};charset=utf-8"), self.out.into_bytes()).with("Cache-Control", "private, no-cache")
    }
}

/// The address of a page of a feed.
pub fn of_page(at: &str, page: usize) -> String {
    match page {
        1 => at.to_string(),
        _ => format!("{at}{}page={page}", if at.contains('?') { '&' } else { '?' }),
    }
}

fn so_many(books: i64) -> String {
    if books == 1 { "1 book".into() } else { format!("{books} books") }
}

// ---------------------------------------------------------------- Feeds that lead to feeds

fn home(shared: &Shared) -> AppResult<Response> {
    let data = &shared.data;
    let books = shared.of_the_index(|| Ok(find::facets(data)?.books as i64))?;
    let mut feed = Feed::begin(NAVIGATION, "Armarius", "/opds", 1, None);
    feed.leads("New books", &format!("{} in the library, the last added first", so_many(books)), "http://opds-spec.org/sort/new", "/opds/new", ACQUISITION);
    for (title, says, href) in [
        ("Authors", "The books by author", "/opds/authors"),
        ("Series", "The books by series, each in its order", "/opds/series"),
        ("Tags", "The books by tag", "/opds/tags"),
        ("Shelves", "The shelves of the library", "/opds/shelves"),
    ] {
        feed.leads(title, says, "subsection", href, NAVIGATION);
    }
    Ok(feed.end(NAVIGATION))
}

fn by_name(page: Option<usize>) -> GroupQuestion {
    GroupQuestion { order: "name".into(), from: page.map_or(0, |page| (page - 1) * PAGE), count: page.map(|_| PAGE), ..Default::default() }
}

/// The letter an author is found under: the first of the name they are ordered by, or "other".
fn letter_of(sort: &str) -> String {
    find::fold(sort).trim_start().chars().next().filter(|c| c.is_alphabetic()).map_or_else(|| "other".into(), |c| c.to_uppercase().collect())
}

fn authors(shared: &Shared, page: usize, letter: Option<&str>) -> AppResult<Response> {
    let ask = |page| shared.of_the_index(|| find::author_list(&shared.data, None, &by_name(page), crate::now_secs()));
    let first = ask(Some(page))?;
    let (rows, total, title, at) = match letter {
        None if first.total <= MANY_AUTHORS => (first.rows, first.total, "Authors".to_string(), "/opds/authors".to_string()),
        None => {
            let mut letters: Vec<(String, i64)> = Vec::new();
            for author in ask(None)?.rows {
                let letter = letter_of(&author.sort);
                match letters.iter_mut().find(|(known, _)| *known == letter) {
                    Some((_, authors)) => *authors += 1,
                    None => letters.push((letter, 1)),
                }
            }
            let mut feed = Feed::begin(NAVIGATION, "Authors", "/opds/authors", page, Some(letters.len()));
            for (letter, authors) in letters.into_iter().skip((page - 1) * PAGE).take(PAGE) {
                let says = if authors == 1 { "1 author".into() } else { format!("{authors} authors") };
                feed.leads(if letter == "other" { "Others" } else { &letter }, &says, "subsection", &format!("/opds/authors/{}", percent_encode(&letter)), NAVIGATION);
            }
            return Ok(feed.end(NAVIGATION));
        }
        Some(letter) => {
            let under: Vec<_> = ask(None)?.rows.into_iter().filter(|author| letter_of(&author.sort) == letter).collect();
            let total = under.len();
            let title = if letter == "other" { "Authors: others".into() } else { format!("Authors: {letter}") };
            (under.into_iter().skip((page - 1) * PAGE).take(PAGE).collect(), total, title, format!("/opds/authors/{}", percent_encode(letter)))
        }
    };
    let mut feed = Feed::begin(NAVIGATION, &title, &at, page, Some(total));
    for author in rows {
        feed.leads(&author.name, &so_many(author.books), "subsection", &format!("/opds/author/{}", percent_encode(&author.name)), ACQUISITION);
    }
    Ok(feed.end(NAVIGATION))
}

fn series(shared: &Shared, page: usize) -> AppResult<Response> {
    let listed = shared.of_the_index(|| find::series_list(&shared.data, None, &by_name(Some(page)), crate::now_secs()))?;
    let mut feed = Feed::begin(NAVIGATION, "Series", "/opds/series", page, Some(listed.total));
    for one in listed.rows {
        let says = [so_many(one.books)].into_iter().chain(one.authors).collect::<Vec<_>>().join(", ");
        feed.leads(&one.name, &says, "subsection", &format!("/opds/series/{}", percent_encode(&one.name)), ACQUISITION);
    }
    Ok(feed.end(NAVIGATION))
}

fn tags(shared: &Shared, page: usize) -> AppResult<Response> {
    let listed = shared.of_the_index(|| find::tag_list(&shared.data, None, &by_name(Some(page)), crate::now_secs()))?;
    let mut feed = Feed::begin(NAVIGATION, "Tags", "/opds/tags", page, Some(listed.total));
    for tag in listed.rows {
        feed.leads(&tag.name, &so_many(tag.books), "subsection", &format!("/opds/tags/{}", percent_encode(&tag.name)), ACQUISITION);
    }
    Ok(feed.end(NAVIGATION))
}

/// The shelves of the person whose name the caller gives with the password; everyone's alone, when
/// among several people it is nobody's there, or that cannot be known now.
fn the_shelves(shared: &Shared, request: &Request) -> AppResult<Vec<shelves::Shelf>> {
    let library = shared.library()?;
    let whose = people::named(&library, &guard::user(request)).unwrap_or(people::Whose::Nobody);
    shared.of_the_index(|| shelves::list_of(&library, &shared.data, &whose, crate::now_secs()))
}

fn all_shelves(shared: &Shared, request: &Request, page: usize) -> AppResult<Response> {
    let all = the_shelves(shared, request)?;
    let mut feed = Feed::begin(NAVIGATION, "Shelves", "/opds/shelves", page, Some(all.len()));
    for shelf in all.iter().skip((page - 1) * PAGE).take(PAGE) {
        feed.leads(&shelf.name, &so_many(shelf.books.len() as i64), "subsection", &format!("/opds/shelves/{}", percent_encode(&shelf.id)), ACQUISITION);
    }
    Ok(feed.end(NAVIGATION))
}

// ---------------------------------------------------------------- Feeds of books

fn shelf(shared: &Shared, request: &Request, page: usize, id: &str) -> AppResult<Response> {
    let Some(shelf) = the_shelves(shared, request)?.into_iter().find(|shelf| shelf.id == id) else { return Ok(not_there()) };
    page_of_books(shared, page, &shelf.name, &format!("/opds/shelves/{}", percent_encode(id)), &shelf.books)
}

fn books(shared: &Shared, page: usize, title: &str, at: &str, question: Question) -> AppResult<Response> {
    let ids = shared.of_the_index(|| find::ask(&shared.data, None, &question, crate::now_secs()))?.ids;
    page_of_books(shared, page, title, at, &ids)
}

fn page_of_books(shared: &Shared, page: usize, title: &str, at: &str, ids: &[i64]) -> AppResult<Response> {
    let library = shared.library()?;
    let wanted: Vec<i64> = ids.iter().skip((page - 1) * PAGE).take(PAGE).copied().collect();
    let mut feed = Feed::begin(ACQUISITION, title, at, page, Some(ids.len()));
    for book in shared.of_the_index(|| index::books(&shared.data, &wanted))? {
        let dir = library.join(&book.path);
        // (a card that cannot be read now is a book that cannot be given: its line is left out)
        if let Ok(card) = Card::read(&dir) {
            entry(&mut feed.out, &book, &card, &dir);
        }
    }
    Ok(feed.end(ACQUISITION))
}

/// A book's line. One without a file to give has none: a feed of books is of books to take.
fn entry(out: &mut String, book: &Book, card: &Card, dir: &std::path::Path) {
    let files = files::of_the_book(dir, card);
    if files.is_empty() {
        return;
    }
    let id = percent_encode(&card.id);
    let time = |name: &str| crate::folder::stat(&dir.join(name)).map_or(0, |(time, _)| time / 1000);
    let cover = files::has_cover(dir);
    let updated = time(crate::folder::card::CARD_FILE).max(if cover { time(COVER_FILE) } else { 0 });
    let _ = write!(out, "<entry>\n<title>{}</title>\n<id>urn:armarius:book:{id}</id>\n<updated>{}</updated>\n", line(&card.title), iso(updated));
    // (as the index has them: "A & B" of an old card is two authors)
    for author in book.authors.iter().take(ITEMS) {
        let _ = writeln!(out, "<author><name>{}</name></author>", line(author));
    }
    for language in card.languages.iter().filter_map(|raw| find::language_key(raw)).take(ITEMS) {
        let _ = writeln!(out, "<dc:language>{}</dc:language>", line(&language));
    }
    for (name, value) in [("publisher", &card.publisher), ("issued", &card.published)] {
        if let Some(value) = value.as_deref().map(line).filter(|value| !value.is_empty()) {
            let _ = writeln!(out, "<dc:{name}>{value}</dc:{name}>");
        }
    }
    if let Some(isbn) = card.identifiers.get("isbn").map(|isbn| line(isbn)).filter(|isbn| !isbn.is_empty()) {
        let _ = writeln!(out, "<dc:identifier>urn:isbn:{isbn}</dc:identifier>");
    }
    for tag in card.tags.iter().map(|tag| line(tag)).filter(|tag| !tag.is_empty()).take(ITEMS) {
        let _ = writeln!(out, "<category term=\"{tag}\" label=\"{tag}\"/>");
    }
    let summary = card.description.as_deref().map(crate::bookfile::plain).unwrap_or_default();
    // (there is no place for a series in a feed: it is said before the summary)
    let says: Vec<String> = [card.series.as_ref(), card.cycle.as_ref()].into_iter().flatten().map(numbered).chain([summary.trim().to_string()]).filter(|said| !said.is_empty()).collect();
    if !says.is_empty() {
        let _ = writeln!(out, "<content type=\"text\">{}</content>", text(&says.join("\n"), SUMMARY));
    }
    if cover {
        let _ = writeln!(out, "<link rel=\"http://opds-spec.org/image\" href=\"/cover/{id}\" type=\"image/jpeg\"/>");
        let _ = writeln!(out, "<link rel=\"http://opds-spec.org/image/thumbnail\" href=\"/thumb/{id}\" type=\"image/jpeg\"/>");
    }
    for file in files {
        let _ = writeln!(out, "<link rel=\"http://opds-spec.org/acquisition\" href=\"/file/{id}/{}\" type=\"{}\" length=\"{}\" title=\"{}\"/>", file.part, file.kind, file.size, file.format);
    }
    out.push_str("</entry>\n");
}

fn numbered(series: &SeriesRef) -> String {
    let name: String = series.name.trim().chars().take(NAME).collect();
    series.index.map_or(name.clone(), |number| format!("{name}, {number}"))
}

/// How the catalogue is searched. Its address is whole there, as OpenSearch asks: by the name the
/// caller called, which is one of this computer's (`guard::named`).
fn described(request: &Request) -> Response {
    let host = text(request.header("host").unwrap_or_default(), NAME);
    let out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<OpenSearchDescription xmlns=\"http://a9.com/-/spec/opensearch/1.1/\">\n<ShortName>Armarius</ShortName>\n\
         <Description>Search the library</Description>\n<InputEncoding>UTF-8</InputEncoding>\n<OutputEncoding>UTF-8</OutputEncoding>\n\
         <Url type=\"{ACQUISITION}\" template=\"http://{host}/opds/search?q={{searchTerms}}\"/>\n</OpenSearchDescription>\n"
    );
    Response::new(SEARCH, out.into_bytes()).with("Cache-Control", "private, no-cache")
}
