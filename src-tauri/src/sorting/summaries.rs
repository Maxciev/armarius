//! The summaries the sources gave of a book, each by a key, so that an assistant can say which one
//! is the book's (`Override::summary`). It names one, never writes one: the text stays the source's
//! own (the maintainer's word, 2026-12-25).
//!
//! They are those the engine itself could take: in the book's language, and long enough to be a
//! summary. A key says who the source and the record are, not a place in a list: asked again, the
//! sources may answer in another order.

use super::arbitrate::{book_languages, is_foreign};
use super::evidence::{AppleEntry, Evidence};
use super::text::{char_len, clean_html, paragraphs, text_len};
use super::{Message, Source, catalogue, collect, proposal};

/// A text shorter than this is no summary, as the engine has it.
const LEAST: usize = 150;
const KEY: usize = 100;

/// Which of the sources' answers a summary is from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At {
    Apple(usize),
    Catalogue(usize),
    GoogleBooks(usize),
    Hardcover,
    Wookieepedia,
}

#[derive(Clone, Debug)]
pub struct Summary {
    pub key: String,
    pub at: At,
    /// Cleaned as the engine cleans what it takes itself.
    pub html: String,
    pub source: Source,
}

fn words(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or("")
}

/// The summaries of a book the sources gave, no two by the same key.
pub fn given(c: &Evidence) -> Vec<Summary> {
    let languages = book_languages(c);
    let foreign = is_foreign(&languages);
    let language = languages.first().map_or("eng", String::as_str);
    let two = collect::two_letters(language);
    let mut out: Vec<Summary> = Vec::new();
    let mut add = |key: String, at: At, html: String, source: Message| {
        let key = proposal::cut(&key, KEY);
        if text_len(&html) >= LEAST && !out.iter().any(|known| known.key == key) {
            out.push(Summary { key, at, html, source: vec![source] });
        }
    };
    let isbns = c.file.as_ref().map(|file| file.isbns.as_slice()).unwrap_or_default();
    let mine = |a: &AppleEntry| a.isbn_in_art.as_ref().is_some_and(|isbn| !isbn.is_empty() && isbns.contains(isbn));
    let sold = |store: &str| if foreign { collect::apple_stores(language).contains(&store) } else { matches!(store, "us" | "gb") };
    for (n, a) in c.apple.iter().enumerate().filter(|(_, a)| mine(a) || sold(&a.store)) {
        add(format!("apple:{}:{}", a.store, a.track_id), At::Apple(n), clean_html(words(&a.description)), Message::new("apple").with("store", a.store.to_uppercase()));
    }
    for found in c.catalogue.iter().filter(|_| foreign) {
        let from = catalogue::of_answer(&found.catalogue);
        for (n, e) in found.editions.iter().enumerate() {
            let key = e.id.as_deref().filter(|id| !id.is_empty()).map_or_else(|| format!("{}:{n}", from.id), |id| format!("{}:{id}", from.id));
            add(key, At::Catalogue(n), paragraphs(words(&e.summary)), from.source(false));
        }
    }
    let in_language = |of: Option<&str>| if foreign { of == Some(two) } else { matches!(of, None | Some("en")) };
    for (n, g) in c.gbooks.iter().enumerate().filter(|(_, g)| in_language(g.language.as_deref())) {
        add(format!("gbooks:{}", g.id), At::GoogleBooks(n), clean_html(words(&g.description)), Message::new("googleBooks"));
    }
    if !foreign {
        if let Some(h) = c.hardcover.as_ref().filter(|h| h.error.is_none() && char_len(words(&h.description)) >= LEAST) {
            add("hardcover".into(), At::Hardcover, paragraphs(words(&h.description)), Message::new("hardcover"));
        }
        if let Some(w) = c.wook.as_ref().filter(|w| w.error.is_none()) {
            let text = html_escape::decode_html_entities(words(&w.publisher_summary)).into_owned();
            add("wookieepedia".into(), At::Wookieepedia, paragraphs(&text), Message::new("wookSummary"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn keys(language: &str, answers: Value) -> Vec<String> {
        let mut book = json!({ "id": 1, "current": { "id": 1, "languages": [language] } });
        book.as_object_mut().unwrap().extend(answers.as_object().unwrap().clone());
        given(&serde_json::from_value(book).unwrap()).into_iter().map(|summary| summary.key).collect()
    }

    #[test]
    fn only_what_the_engine_could_take_itself_has_a_key() {
        let long = "The keeper went down to the estuary. ".repeat(6);
        let answers = json!({
            "file": { "isbns": ["9780306406157"] },
            "apple": [
                { "store": "us", "trackId": 3, "description": long }, { "store": "us", "trackId": 3, "description": format!("Twice. {long}") },
                { "store": "gb", "trackId": 4, "description": "Too short." }, { "store": "fr", "trackId": 5, "description": long },
                { "store": "de", "trackId": 6, "description": long, "isbn_in_art": "9780306406157" },
            ],
            "bnf": { "editions": [{ "ark": "ark:/12148/cb1", "summary": long }, { "summary": long }] },
            "gbooks": [{ "id": "a", "language": "en", "description": long }, { "id": "b", "language": "fr", "description": long }, { "id": "c", "description": long }],
            "hardcover": { "description": long },
            "wook": { "publisher_summary": long },
        });
        assert_eq!(keys("eng", answers.clone()), ["apple:us:3", "apple:de:6", "gbooks:a", "gbooks:c", "hardcover", "wookieepedia"]);
        // a book in another language: never a summary in English
        assert_eq!(keys("fra", answers), ["apple:fr:5", "apple:de:6", "bnf:ark:/12148/cb1", "bnf:1", "gbooks:b"]);
        let italian = json!({ "catalogue": { "catalogue": "sbn", "editions": [{ "id": "UBO3843412", "summary": long }] } });
        assert_eq!(keys("ita", italian), ["sbn:UBO3843412"]);
        assert_eq!(keys("eng", json!({ "hardcover": { "error": "HTTP 500", "description": long } })), [""; 0]);
    }
}
