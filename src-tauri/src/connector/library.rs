//! The four tools that read the library: what it holds, its books by pages, a book's card, a
//! book's first lines. They read as the window's commands read (the index, then the card), and
//! give nothing of the disk (no folder, no path), no key, and not where the reader is in a book.
//! A book is named by its card's own id, which holds whatever becomes of the index.
//!
//! Nothing is written: the index is not put in another order for a question (`Question::language`
//! is left out), and one that is not ready is waited for, never made here.

use super::caller::Caller;
use super::tools::{Effect, LONGEST_ANSWER, Tool, bad, fit, length, listed, text, tidied, tidy, tidy_lines, truth};
use super::{Answer, Area};
use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use crate::folder::card::Card;
use crate::folder::fields::{self, LIST_LENGTH, NAME_LENGTH, TEXT_LENGTH};
use crate::folder::find::{self, Filters, GroupQuestion, Question};
use crate::folder::index;
use crate::sorting::collect::file_excerpt;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Books a page.
const PAGE: usize = 25;
/// How long a call waits for an index being made ready (an opening after an update).
pub(super) const INDEX_READY: Duration = Duration::from_secs(10);
/// The most of a book's summary, of a title or a name, and of the items of a list.
const SUMMARY: usize = 4_000;
const TITLE: usize = 300;
const NAME: usize = 150;
const ITEMS: usize = 40;
/// The room the user's own fields take in a book's details, their longest values cut to fit it.
const FIELDS_ROOM: usize = 8_000;
/// The first lines of a book: decision 7 of docs/CONNECTOR.md, not to be raised here.
const FIRST_LINES: usize = 40;
const FIRST_LINES_LONG: usize = 2_500;

pub static TOOLS: [Tool; 4] = [
    Tool {
        name: "library_overview",
        title: "What the library holds",
        description: "Counts of the user's e-book library: books, books not yet organized, series, authors, books per language and per format.",
        area: Area::Library,
        effect: Effect::READS,
        takes: || json!({}),
        required: &[],
        ours: &["notShown.why"],
        run: overview,
    },
    Tool {
        name: "books_find",
        title: "Find books",
        description: "Lists books of the library, 25 a page, in short form (id, title, authors, series and number, cycle and number, date, languages, tags). \
                      All filters given must hold; with none, every book. When `next` is in the answer, there are more: call again with the same filters and `cursor` set to it.",
        area: Area::Library,
        effect: Effect::READS,
        takes: || {
            json!({
                "text": { "type": "string", "description": "Words searched in titles, authors, series, tags, summaries and the fields the user added; `pages:>300`, `bought:paris` search one of those by its name" },
                "organized": { "type": "boolean", "description": "false: only books the user has not organized yet" },
                "series": { "type": "string", "description": "Exact name of a series" },
                "cycle": { "type": "string", "description": "Exact name of a cycle (a saga above the series)" },
                "author": { "type": "string", "description": "Name of an author" },
                "tag": { "type": "string", "description": "Exact name of a tag" },
                "language": { "type": "string", "description": "Language code, such as en or fr; und for books with none" },
                "cursor": { "type": "string", "description": "`next` of the page before" }
            })
        },
        required: &[],
        ours: &["next", "books.sameId.why"],
        run: books_find,
    },
    Tool {
        name: "book_get",
        title: "Read a book's details",
        description: "Everything the library knows of one book: title, authors, series, cycle, tags, languages, dates, publisher, identifiers, summary, files, and where each value came from. \
                      `fields`: what the fields the user added hold for this book, by their names; not there while the user has not allowed it (Settings, Assistant).",
        area: Area::Library,
        effect: Effect::READS,
        takes: book_argument,
        required: &["book"],
        ours: &["leftOut", "sameId.why", "fields.kind"],
        run: book_get,
    },
    Tool {
        name: "book_first_lines",
        title: "Read a book's first lines",
        description: "The first lines of a book's file (title page, copyright page: 40 lines at most), with the ISBNs and languages found in it. \
                      Use it to check that the file is the book its details describe.",
        area: Area::FirstLines,
        effect: Effect::READS,
        takes: book_argument,
        required: &["book"],
        ours: &["note", "sameId.why"],
        run: book_first_lines,
    },
];

fn book_argument() -> Value {
    json!({ "book": { "type": "string", "description": "The book's `id`, as books_find gives it" } })
}

// ---------------------------------------------------------------- The library, ready to be read

/// Asks the index once it is ready, waiting for it a little: `searchNotReady` when it is still
/// not. One that is not there, or that an earlier version left, is not opened: opening it would
/// make it, and that is the application's to do.
pub(crate) fn of_the_index<T>(data: &Path, wait: Duration, ask: impl Fn() -> AppResult<T>) -> AppResult<T> {
    let until = Instant::now() + wait;
    loop {
        let ready = index::index_path(data).is_file() && !index::of_an_earlier_version(data) && !index::stale(data);
        let answer = if ready { ask() } else { Err(AppError::new("searchNotReady", "")) };
        match answer {
            Err(error) if error.code == "searchNotReady" && Instant::now() < until => std::thread::sleep(Duration::from_millis(200)),
            answer => return answer,
        }
    }
}

fn overview(shared: &Caller, _: &Map<String, Value>) -> AppResult<Answer> {
    let data = &shared.data;
    let library = crate::library_folder(data)?;
    let (facets, series, authors) = of_the_index(data, INDEX_READY, || {
        let all = GroupQuestion { order: "name".into(), count: Some(1), ..Default::default() };
        let now = crate::now_secs();
        Ok((find::facets(data)?, find::series_list(data, None, &all, now)?.total, find::author_list(data, None, &all, now)?.total))
    })?;
    let counts = |counts: &[find::Count]| -> Vec<Value> { counts.iter().take(100).map(|count| json!([tidy(&count.value, NAME), count.books])).collect() };
    let mut value = json!({
        "books": facets.books, "notOrganized": facets.books.saturating_sub(facets.organized), "series": series, "authors": authors,
        "languages": counts(&facets.languages), "formats": counts(&facets.formats),
    });
    let hidden = index::strays_found(data)?.copies.iter().filter(|copy| library.join(&copy.folder).join(crate::folder::card::CARD_FILE).is_file()).count();
    if hidden > 0 {
        value["notShown"] = json!({ "folders": hidden, "why": "These folders hold a book with the same id as one in another folder, and only that one is counted, listed and read here. Armarius names them to the user in Settings, My library." });
    }
    Ok(Answer { value, summary: String::new(), books: Some(facets.books) })
}

// ---------------------------------------------------------------- A list by pages

fn books_find(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    let data = &shared.data;
    let library = crate::library_folder(data)?;
    let (question, about) = question(given)?;
    let after = text(given, "cursor")?.map(|cursor| Place::read(cursor, &question)).transpose()?;
    let (ids, books) = of_the_index(data, INDEX_READY, || {
        let ids = find::ask(data, Some(&library), &question, crate::now_secs())?.ids;
        let from = after.as_ref().map_or(0, |place| place.next_in(&ids));
        let page: Vec<i64> = ids.iter().skip(from).take(PAGE).copied().collect();
        let mut found: HashMap<i64, Book> = index::books(data, &page)?.into_iter().map(|book| (book.id, book)).collect();
        // (a book gone from the index between the two questions is not in the page)
        let books: Vec<(usize, Book)> = page.iter().enumerate().filter_map(|(i, id)| Some((from + i, found.remove(id)?))).collect();
        Ok((ids, books))
    })?;
    let mut page: Vec<Value> = Vec::new();
    let same = same_ids(&library, data, &books.iter().filter_map(|(_, book)| book.uuid.as_deref()).collect::<Vec<_>>())?;
    // (room for what surrounds the books: the count and the cursor)
    let mut room = LONGEST_ANSWER - 200;
    let mut last = None;
    for (at, book) in &books {
        let mut short = short_card(book);
        set(&mut short, "sameId", book.uuid.as_deref().and_then(|id| same.get(id)).cloned());
        let long = length(&short) + 1;
        if long > room && !page.is_empty() {
            break;
        }
        room = room.saturating_sub(long);
        page.push(short);
        last = Some((*at, book.id));
    }
    let given = page.len();
    let mut value = json!({ "books": page, "total": ids.len() });
    if let Some((at, book)) = last.filter(|(at, _)| at + 1 < ids.len()) {
        value["next"] = Place { at, book }.write(&question).into();
    }
    Ok(Answer { value, summary: about, books: Some(given) })
}

/// The question put to the index, and what it is about, as Settings shows it.
fn question(given: &Map<String, Value>) -> AppResult<(Question, String)> {
    let owned = |name: &str| -> AppResult<Option<String>> { Ok(text(given, name)?.map(String::from)) };
    let words = owned("text")?.unwrap_or_default();
    let language = match text(given, "language")? {
        Some(raw) if raw.eq_ignore_ascii_case(find::NO_LANGUAGE) => Some(find::NO_LANGUAGE.to_string()),
        Some(raw) => Some(find::language_key(raw).ok_or_else(|| bad("`language` must be a code such as en or fr, or und"))?),
        None => None,
    };
    let filters = Filters {
        organized: truth(given, "organized")?,
        series: owned("series")?,
        cycle: owned("cycle")?,
        author: owned("author")?,
        tags: owned("tag")?.into_iter().collect(),
        languages: language.into_iter().collect(),
        ..Default::default()
    };
    let about = [
        Some(words.clone()).filter(|words| !words.is_empty()),
        filters.series.clone(),
        filters.cycle.clone(),
        filters.author.clone(),
        filters.tags.first().cloned(),
        filters.languages.first().cloned(),
    ];
    let about = about.into_iter().flatten().collect::<Vec<_>>().join(", ");
    // a saga in its order, a series in its own, and the rest as a shelf is: by author, then series
    let order = if filters.cycle.is_some() {
        "cycle"
    } else if filters.series.is_some() {
        "series"
    } else {
        "author"
    };
    let relevance = !words.is_empty();
    Ok((Question { query: words, filters, order: order.into(), relevance, ..Default::default() }, tidy(&about, NAME)))
}

/// Where a page ended: the book's place in the list and its number. The next one starts after that
/// book wherever it is by then, so that a book added or removed meanwhile makes none seen twice,
/// nor left out; at the same place when the book itself is gone.
struct Place {
    at: usize,
    book: i64,
}

impl Place {
    fn write(&self, question: &Question) -> String {
        format!("{:x}.{:x}.{}", self.at, self.book, mark(question))
    }

    fn read(cursor: &str, question: &Question) -> AppResult<Place> {
        let mut parts = cursor.split('.');
        let mut number = || i64::from_str_radix(parts.next().unwrap_or_default(), 16).ok().filter(|n| *n >= 0);
        let (Some(at), Some(book)) = (number(), number()) else { return Err(bad("`cursor` is not one that books_find gave")) };
        if parts.next() != Some(mark(question).as_str()) || parts.next().is_some() {
            return Err(bad("`cursor` goes with the filters of the call that gave it: pass the same ones"));
        }
        Ok(Place { at: at as usize, book })
    }

    fn next_in(&self, ids: &[i64]) -> usize {
        ids.iter().position(|id| *id == self.book).map_or(self.at, |at| at + 1)
    }
}

/// For each of these ids that a second folder's card has too: what is to be said of it, so that
/// the book shown is never taken for the only one. The titles alone: no folder is given.
pub(super) fn same_ids(library: &Path, data: &Path, ids: &[&str]) -> AppResult<HashMap<String, Value>> {
    let mut titles: HashMap<String, Vec<String>> = HashMap::new();
    for copy in crate::folder::found::copies(library, data, Some(ids))? {
        titles.entry(copy.id).or_default().push(tidy(&copy.title, TITLE));
    }
    Ok(titles.into_iter().map(|(id, titles)| (id, json!({ "folders": titles.len(), "titles": titles.iter().take(5).collect::<Vec<_>>(), "why": SAME_ID }))).collect())
}
const SAME_ID: &str = "Other folders of the library hold a book with this same id: most often a copy made by hand. This answer is about one of them only, the one Armarius shows; the others cannot be read here. Armarius names them to the user in Settings, My library.";

/// What tells a question from another, in a cursor.
fn mark(question: &Question) -> String {
    let said = serde_json::to_vec(question).unwrap_or_default();
    Sha256::digest(&said).iter().take(4).map(|byte| format!("{byte:02x}")).collect()
}

/// A book in short, as a list gives it (`ShortCard`).
fn short_card(book: &Book) -> Value {
    let mut out = json!({
        "id": book.uuid, "title": tidy(&book.title, TITLE), "authors": names(&book.authors),
        "languages": names(&book.languages), "tags": names(&book.tags), "organized": book.organized,
    });
    if let Some(series) = &book.series {
        out["series"] = tidy(series, TITLE).into();
        // (a book without a number has none here: finding it is what the assistant is there for)
        set(&mut out, "index", book.series_index);
    }
    if let Some(cycle) = book.custom_series.first() {
        out["cycle"] = tidy(&cycle.value, TITLE).into();
        set(&mut out, "cycleIndex", cycle.index);
    }
    set(&mut out, "published", book.pubdate.as_deref().map(|date| tidy(date, 30)));
    out
}

fn set(out: &mut Value, name: &str, value: Option<impl Into<Value>>) {
    if let Some(value) = value {
        out[name] = value.into();
    }
}

fn names(list: &[String]) -> Vec<String> {
    list.iter().take(ITEMS).map(|name| tidy(name, NAME)).collect()
}

// ---------------------------------------------------------------- One book

/// The book of this card's id: its folder within the library, and its card.
fn book_of(shared: &Caller, given: &Map<String, Value>) -> AppResult<(PathBuf, String, Card)> {
    let library = crate::library_folder(&shared.data)?;
    let id = text(given, "book")?.ok_or_else(|| bad("`book` must be the `id` of a book"))?;
    let place = of_the_index(&shared.data, INDEX_READY, || index::by_card_id(&shared.data, id))?.ok_or_else(|| AppError::new("bookNotInLibrary", ""))?;
    if !library.is_dir() {
        return Err(AppError::new("libraryUnreachable", library.display()));
    }
    let card = Card::read(&library.join(&place.folder))?;
    Ok((library, place.folder, card))
}

fn book_get(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    let (library, _, card) = book_of(shared, given)?;
    // (its stars are those of who is at the window, as `books_find` has them)
    let card = crate::folder::people::as_shown(&library, &shared.data, card)?;
    let own = if shared.allowed(Area::Fields).is_ok() { own_fields(&library, &card) } else { None };
    // (turned off while they were read: not given, as a tool's answer is not)
    let own = own.filter(|_| shared.allowed(Area::Fields).is_ok());
    let mut value = whole_card(&card, own);
    set(&mut value, "sameId", same_ids(&library, &shared.data, &[&card.id])?.remove(&card.id));
    Ok(Answer { value, summary: tidy(&card.title, TITLE), books: Some(1) })
}

/// What the user's own fields hold for this book, in their order: those the library has, and that
/// are filled. A list that cannot be read is no reason to refuse the book: null, which `whole_card`
/// says to be left out.
fn own_fields(library: &Path, card: &Card) -> Option<Value> {
    let known = match fields::list(library) {
        Ok(known) => known,
        Err(error) => {
            crate::faults::note_error("connector", &error);
            return Some(Value::Null);
        }
    };
    let within = |longest: usize| -> Value {
        let filled = known.iter().filter_map(|field| {
            let value = field_value(card.fields.get(&field.id)?, longest)?;
            Some(json!({ "name": tidy(&field.name, NAME_LENGTH), "kind": field.kind.name(), "value": value }))
        });
        filled.collect::<Vec<_>>().into()
    };
    let whole = within(TEXT_LENGTH);
    Some([500, 100].into_iter().fold(whole, |given, longest| if length(&given) > FIELDS_ROOM { within(longest) } else { given }))
}

/// A field's value, of so many characters at most, a list as a text: what is cut ends with "…".
/// None for what no field holds.
fn field_value(value: &Value, longest: usize) -> Option<Value> {
    match value {
        Value::String(text) => Some(tidy_lines(text, longest)).filter(|text| !text.is_empty()).map(Value::from),
        Value::Array(list) => {
            let mut room = longest;
            let mut given: Vec<String> = Vec::new();
            let mut all = list.iter().filter_map(Value::as_str).map(|one| tidy(one, longest)).filter(|one| !one.is_empty());
            for one in all.by_ref().take(LIST_LENGTH) {
                // (one longer than all the room was cut to it, and is given so)
                let long = one.chars().count().min(longest);
                if long > room {
                    given.push("…".into());
                    return Some(given.into());
                }
                room -= long;
                given.push(one);
            }
            if all.next().is_some() {
                given.push("…".into());
            }
            Some(given).filter(|given| !given.is_empty()).map(Value::from)
        }
        Value::Number(_) | Value::Bool(_) => Some(value.clone()),
        Value::Null | Value::Object(_) => None,
    }
}

/// The card as `book.json` has it, less what is the computer's (the files' checksums, the calibre
/// library it came from, the cover's file), where the reader is in it, and any field Armarius does
/// not know. Each field is named here: one added to the card is not given until it is chosen.
/// `own`: what `own_fields` says, when the user allows it.
fn whole_card(card: &Card, own: Option<Value>) -> Value {
    let part = |of: &crate::folder::card::SeriesRef| {
        let mut out = json!({ "name": tidy(&of.name, TITLE) });
        set(&mut out, "index", of.index);
        out
    };
    // (a name that is a path is no file of this book: it is not given, nor any part of it)
    let files = card.files.iter().filter(|file| crate::folder::card::plain_name(&file.name)).take(ITEMS).map(|file| {
        let mut out = json!({ "name": tidy(&file.name, TITLE), "format": tidy(&file.format, 20), "size": file.size });
        set(&mut out, "converted", file.converted.as_ref().map(|made| json!({ "from": tidy(&made.from, 20), "date": tidy(&made.date, 30) })));
        out
    });
    let mut out = json!({
        "id": card.id, "title": tidy(&card.title, TITLE), "authors": names(&card.authors), "tags": names(&card.tags), "languages": names(&card.languages),
        "files": files.collect::<Vec<_>>(), "hasCover": card.cover.is_some(),
    });
    let line = |value: &Option<String>| value.as_deref().map(|value| tidy(value, TITLE)).filter(|value| !value.is_empty());
    set(&mut out, "sortTitle", line(&card.sort_title));
    set(&mut out, "authorSort", line(&card.author_sort));
    set(&mut out, "series", card.series.as_ref().map(part));
    set(&mut out, "cycle", card.cycle.as_ref().map(part));
    set(&mut out, "published", line(&card.published));
    set(&mut out, "publisher", line(&card.publisher));
    set(&mut out, "rating", card.rating);
    set(&mut out, "added", line(&card.added));
    set(&mut out, "organized", line(&card.organized));
    let summary = card.description.as_deref().map(|html| tidy_lines(&crate::bookfile::plain(html), SUMMARY));
    set(&mut out, "description", summary.filter(|text| !text.is_empty()));
    // (what is a map in the card is a list here: its names are the card's words too)
    let few = |list: Value| Some(list).filter(|list| list.as_array().is_some_and(|list| !list.is_empty()));
    let said = |message: &crate::sorting::Message| {
        let mut out = json!({ "code": tidy(&message.code, NAME) });
        set(&mut out, "params", few(listed(message.params.iter().take(ITEMS).map(|(name, value)| (name, tidied(&plain_value(value)))), "name", "value")));
        out
    };
    set(&mut out, "identifiers", few(listed(card.identifiers.iter().take(ITEMS).map(|(kind, id)| (kind, tidy(id, NAME).into())), "kind", "id")));
    set(&mut out, "sources", few(listed(card.sources.iter().take(ITEMS).map(|(field, all)| (field, all.iter().take(ITEMS).map(said).collect::<Vec<_>>().into())), "field", "said")));
    set(&mut out, "changed", few(listed(card.changed.iter().take(ITEMS).map(|(field, when)| (field, tidy(when, 30).into())), "field", "when")));
    // a card of any size fits: what matters least is left out first, and said to be
    let unread = own.as_ref().is_some_and(Value::is_null);
    set(&mut out, "fields", own.filter(|own| !own.is_null()));
    fit(&mut out, &["changed", "sources", "files", "identifiers", "description", "fields", "tags"]);
    if unread {
        match out.get_mut("leftOut").and_then(Value::as_array_mut) {
            Some(left_out) => left_out.push("fields".into()),
            None => out["leftOut"] = json!(["fields"]),
        }
    }
    out
}

/// A value of a card, a map or a list within it given as the text it is written with.
fn plain_value(value: &Value) -> Value {
    if value.is_object() || value.is_array() { value.to_string().into() } else { value.clone() }
}

/// The first lines the engine of "To organize" reads (`file_excerpt`), and nothing further.
fn book_first_lines(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    let (library, folder, card) = book_of(shared, given)?;
    let summary = tidy(&card.title, TITLE);
    // (the file "To organize" would read; its number in the index is not given, so not needed)
    let (_, file) = crate::folder::gather::describe(&library, 0, &folder, &card, None);
    let read = file.and_then(|file| {
        let format = crate::bookfile::format_of(&file).map(|(format, _)| format).unwrap_or_default();
        // (its first pages alone: a book of 300 MB costs what forty lines cost)
        let beginning = crate::bookfile::beginning(&file)?;
        let text = beginning.text;
        // (line by line, where the engine has them in one: a title page is read by its lines)
        let first: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).take(FIRST_LINES).collect();
        let lines = tidy_lines(&first.join("\n"), FIRST_LINES_LONG);
        Some((lines, file_excerpt(&format, &text, &beginning.languages)))
    });
    let (first, read) = read.unzip();
    let texts = |name: &str| -> Vec<String> { read.as_ref().and_then(|read| read[name].as_array()).map(|list| list.iter().filter_map(|v| v.as_str()).map(String::from).collect()).unwrap_or_default() };
    let lines: Vec<String> = first.unwrap_or_default().lines().map(String::from).collect();
    // the languages the file says it is in, then the one its words are in
    let mut languages: Vec<String> = Vec::new();
    for language in texts("declared_languages").into_iter().chain(read.as_ref().and_then(|read| read["text_language"].as_str()).map(String::from)) {
        let language = tidy(&find::language_key(&language).unwrap_or(language), 20);
        if !language.is_empty() && !languages.contains(&language) {
            languages.push(language);
        }
    }
    let isbns: Vec<String> = texts("isbns").into_iter().take(ITEMS).collect();
    let mut value = json!({ "lines": lines, "isbns": isbns, "languages": languages });
    set(&mut value, "sameId", same_ids(&library, &shared.data, &[&card.id])?.remove(&card.id));
    if lines.is_empty() {
        value["note"] = "No text can be read from this book's files (a comic, a scanned PDF, a protected file, or no file at all).".into();
    }
    Ok(Answer { value, summary, books: Some(1) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::card::{BookFile, CalibreOrigin, Origin, Reading, SeriesRef};
    use crate::sorting::Message;

    #[test]
    fn a_cursor_goes_on_after_its_book_wherever_it_is() {
        let question = Question { query: "dragon".into(), ..Default::default() };
        let cursor = Place { at: 24, book: 7 }.write(&question);
        let place = Place::read(&cursor, &question).unwrap();
        assert_eq!((place.at, place.book), (24, 7));
        // a book added before it, one removed, itself removed
        assert_eq!((place.next_in(&[1, 2, 3, 7, 9]), place.next_in(&[7, 9]), place.next_in(&[1, 2])), (4, 1, 24));
        let other = Question { query: "dragons".into(), ..Default::default() };
        for (wrong, question) in [(cursor.as_str(), &other), ("24", &question), ("", &question), ("-1.7.00000000", &question), (&format!("{cursor}.1"), &question)] {
            assert_eq!(Place::read(wrong, question).err().map(|e| e.code), Some("connectorBadArgument"), "{wrong}");
        }
    }

    #[test]
    fn a_card_is_given_without_what_is_the_computers_or_the_readers() {
        let said = Message { code: "isfdb".into(), params: json!({ "url": "https://www.isfdb.org/x", "n": 3 }).as_object().unwrap().clone() };
        let card = Card {
            id: "the-id".into(),
            title: "A\u{202E} title".into(),
            authors: vec!["Ada Lune".into()],
            series: Some(SeriesRef { name: "The Lanterns".into(), index: None }),
            cycle: Some(SeriesRef { name: "The Estuary".into(), index: Some(2.5) }),
            description: Some("<p>One.</p><script>alert(1)</script><p>Two &amp; three.</p>".into()),
            files: vec![BookFile { name: "A title.epub".into(), format: "EPUB".into(), size: 12, sha256: Some("c0ffee".into()), converted: None }],
            cover: Some("cover.jpg".into()),
            sources: [("title".to_string(), vec![said])].into(),
            origin: Some(Origin { calibre: Some(CalibreOrigin { id: 3, library: Some(r"C:\Users\ada\Calibre".into()) }) }),
            reading: Some(Reading { status: "reading".into(), percent: Some(41), ..Default::default() }),
            renaming: [("new.epub".to_string(), "old.epub".to_string())].into(),
            extra: json!({ "ofTomorrow": "unknown" }).as_object().unwrap().clone(),
            ..Default::default()
        };
        assert_eq!(
            whole_card(&card, None),
            json!({
                "id": "the-id", "title": "A title", "authors": ["Ada Lune"], "tags": [], "languages": [], "hasCover": true,
                "series": { "name": "The Lanterns" }, "cycle": { "name": "The Estuary", "index": 2.5 }, "description": "One.\nTwo & three.",
                "files": [{ "name": "A title.epub", "format": "EPUB", "size": 12 }],
                "sources": [{ "field": "title", "said": [{ "code": "isfdb", "params": [{ "name": "n", "value": 3 }, { "name": "url", "value": "https://www.isfdb.org/x" }] }] }],
            })
        );
    }

    #[test]
    fn a_card_of_any_size_fits_in_an_answer() {
        let long = "\"".repeat(5_000);
        let many = |n: usize| (0..n).map(|i| format!("{i}{long}")).collect::<Vec<_>>();
        let card = Card {
            id: "big".into(),
            title: long.clone(),
            authors: many(200),
            tags: many(500),
            description: Some(long.repeat(20)),
            identifiers: many(100).into_iter().map(|id| (id.clone(), id)).collect(),
            changed: many(100).into_iter().map(|id| (id.clone(), id)).collect(),
            files: many(100).into_iter().map(|name| BookFile { name, ..Default::default() }).collect(),
            ..Default::default()
        };
        let value = whole_card(&card, None);
        assert!(length(&value) <= LONGEST_ANSWER, "{}", length(&value));
        assert!(value["leftOut"].as_array().is_some_and(|fields| fields.contains(&"changed".into())), "{:?}", value["leftOut"]);
        assert_eq!(value["id"], "big");
        // the user's own fields go before the tags only, and no answer is longer for them
        let own = json!([{ "name": "Note", "kind": "text", "value": long }, { "name": "More", "kind": "text", "value": long }]);
        let value = whole_card(&card, Some(own));
        assert!(length(&value) <= LONGEST_ANSWER && value["leftOut"].as_array().unwrap().contains(&"fields".into()), "{:?}", value["leftOut"]);
    }

    #[test]
    fn a_field_too_long_is_cut_where_it_is_seen() {
        assert_eq!(field_value(&json!("one\n\ntwo three"), 7), Some(json!("one\ntwo…")));
        assert_eq!(field_value(&json!(["one", " ", "two", "three"]), 7), Some(json!(["one", "two", "…"])));
        assert_eq!(field_value(&json!((0..60).map(|n| n.to_string()).collect::<Vec<_>>()), 2_000).unwrap().as_array().unwrap().len(), LIST_LENGTH + 1);
        assert_eq!((field_value(&json!(4.5), 7), field_value(&json!(false), 7)), (Some(json!(4.5)), Some(json!(false))));
        for nothing in [json!(null), json!({ "a": 1 }), json!(" "), json!([])] {
            assert_eq!(field_value(&nothing, 7), None, "{nothing}");
        }
    }

    #[test]
    fn fifty_long_fields_leave_room_for_the_book() {
        let library = std::env::temp_dir().join(format!("armarius-connector-fifty-fields-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&library);
        crate::folder::ensure_marker(&library, 0).unwrap();
        let mut card = Card { id: "a".into(), title: "A".into(), description: Some("word ".repeat(700)), ..Default::default() };
        for n in 0..fields::MOST_FIELDS {
            let field = fields::create(&library, &format!("Field {n}"), fields::Kind::Text, None, 0).unwrap().pop().unwrap();
            card.fields.insert(field.id, "word ".repeat(if n == 0 { 390 } else { 300 }).into());
        }
        let value = whole_card(&card, own_fields(&library, &card));
        let given = value["fields"].as_array().unwrap();
        assert!(given.len() == 50 && value.get("leftOut").is_none() && length(&value) <= LONGEST_ANSWER, "{value}");
        assert!(given.iter().all(|field| field["value"].as_str().unwrap().ends_with('…')));
        // one alone is given whole
        card.fields.retain(|_, text| text.as_str().unwrap().len() > 1_600);
        assert_eq!(own_fields(&library, &card).unwrap()[0]["value"], "word ".repeat(390).trim_end());
        let _ = std::fs::remove_dir_all(&library);
    }
}
