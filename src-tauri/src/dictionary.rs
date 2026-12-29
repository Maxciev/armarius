//! A word of a book, looked up in Wiktionary (docs/READER.md, decision 9): asked only once the
//! user turned the dictionary on, and told the word alone, never the book nor the sentence.
//!
//! Each language has a Wiktionary of its own, which says the words of its language in that
//! language: the one of the book's language is asked first (`EDITIONS`). They share one way of
//! giving a page (the "extract" of `api.php`: HTML with nothing but headings, paragraphs and
//! lists) and no way of laying it out: where the meanings are is written here for each. The
//! English one says the words of every language, in English, and gives them sorted
//! (`page/definition`): it is asked for a book in English, for a language with no edition read
//! here, and when the language's own does not know the word.
//!
//! What comes back is plain text: of the page's markup nothing is kept.
//!
//! Wikimedia's terms: 200 requests a minute for a program that says who it is (`User-Agent`), ten
//! for one that does not; the text is under CC BY-SA 4.0, whose source is to be named: each
//! definition carries the address of its page.

use crate::bookfile::{language_code, language_short};
use crate::error::{AppError, AppResult};
use crate::net::{Client, Failure, Reply, Retry, USER_AGENT, read_body, retry_after};
use crate::oauth::percent_encode;
use dom_query::{Document, NodeRef};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

/// A word as one part of speech, in the sense of one page.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    /// The word as the page writes it: "lamp" for "Lamp".
    pub word: String,
    /// The language of the word, and the one its meanings are said in.
    pub language: String,
    pub said_in: String,
    /// "Noun", "Nom commun": in the words of the page, when it says it.
    pub kind: Option<String>,
    /// In plain text.
    pub meanings: Vec<String>,
    /// The address of the page.
    pub source: String,
}

/// The most words looked up at once ("give in", "pomme de terre"), and the most letters.
const MOST_WORDS: usize = 3;
const MOST_LETTERS: usize = 80;
/// What is kept of an answer: the English page of "set" says more than a hundred meanings.
const MOST_MEANINGS: usize = 20;
const MOST_DEFINITIONS: usize = 12;
const MEANING_LETTERS: usize = 600;

/// The most an answer may weigh: the longest pages are some hundreds of kilobytes.
const ANSWER_BYTES: u64 = 4 << 20;
/// 200 requests a minute.
const PAUSE: Duration = Duration::from_millis(300);
/// Somebody waits, with the book open: one more try, soon.
const RETRY: Retry = Retry { after_error: 2, after_status: 2, error_wait: |_| Duration::from_secs(1), status_wait: |_, asked| Duration::from_secs(asked.unwrap_or(2).min(5)) };

/// How one language's Wiktionary lays its pages out.
struct Edition {
    /// The language, and the name of the site.
    code: &'static str,
    /// What its pages call the language, at the head of the part about its words: the pages also
    /// have the words of others written alike. Empty: the page has no such part, and is read whole.
    own: &'static [&'static str],
    /// The headings its meanings are under. Empty: they are the numbered lists, wherever they are
    /// but under `besides`.
    under: &'static [&'static str],
    /// The headings of numbered lists that are no meanings.
    besides: &'static [&'static str],
}

/// (the Arabic one gives the headings of its pages and none of their words: the English one is asked)
const EDITIONS: &[Edition] = &[
    Edition { code: "de", own: &["Deutsch"], under: &["Bedeutungen", "Grammatische Merkmale"], besides: &[] },
    Edition { code: "es", own: &["Español"], under: &[], besides: &[] },
    Edition { code: "fr", own: &["Français"], under: &[], besides: &[] },
    Edition { code: "he", own: &[], under: &[], besides: &[] },
    Edition { code: "it", own: &["Italiano"], under: &[], besides: &[] },
    Edition { code: "ja", own: &["日本語"], under: &[], besides: &["語源", "発音", "翻訳", "関連語", "参考文献"] },
    Edition { code: "ko", own: &["한국어"], under: &[], besides: &["독음"] },
    Edition { code: "nl", own: &["Nederlands"], under: &[], besides: &["Opmerkingen"] },
    Edition { code: "pl", own: &["język polski"], under: &["znaczenia"], besides: &[] },
    Edition { code: "pt", own: &["Português"], under: &[], besides: &["Anagramas"] },
    Edition { code: "ru", own: &["Русский"], under: &["Значение"], besides: &[] },
    Edition { code: "tr", own: &["Türkçe"], under: &[], besides: &[] },
    Edition { code: "uk", own: &[], under: &["Значення"], besides: &[] },
    Edition { code: "zh", own: &["漢語", "汉语", "中文", "官話", "官话"], under: &[], besides: &[] },
];

/// Headings over meanings that name no part of speech.
const NO_KIND: &[&str] = &["Семантические свойства", "Семантичні властивості", "釋義", "释义"];

/// Headings over more meanings of the same part of speech (in Korean, "related words").
const MORE_OF_THE_SAME: &[&str] = &["관련 어휘"];

pub struct Dictionary {
    client: Client<&'static str>,
}

impl Default for Dictionary {
    fn default() -> Self {
        Dictionary { client: Client::new(Duration::from_secs(15), None) }
    }
}

impl Dictionary {
    /// What Wiktionary says of a word met in a book in `language` ("fr", "fra", "fr-CA").
    pub fn define(&self, word: &str, language: &str) -> AppResult<Vec<Definition>> {
        let nothing = || AppError::new("dictionaryNothing", "");
        let script = script_of(language);
        let language = language_short(language).or_else(|| language_code(language)).ok_or_else(nothing)?;
        let word = tidy(word, &language).ok_or_else(nothing)?;
        if let Some(edition) = EDITIONS.iter().find(|edition| edition.code == language) {
            let found = self.first_of(&word, &language, |form| self.own(edition, form, script))?;
            if !found.is_empty() {
                return Ok(found);
            }
        }
        let found = self.first_of(&word, &language, |form| self.in_english(form, &language))?;
        if found.is_empty() { Err(nothing()) } else { Ok(found) }
    }

    /// Asks for the word as it is written, then without the capital a sentence may have given it;
    /// then, when neither is known, without what is joined to it ("l’ampoule").
    fn first_of(&self, word: &str, language: &str, ask: impl Fn(&str) -> AppResult<Vec<Definition>>) -> AppResult<Vec<Definition>> {
        for form in std::iter::once(word.to_string()).chain(without_its_article(word)) {
            let mut found = ask(&form)?;
            let small = small_letters(&form, language);
            // (in German a capital says something: "Lampe" is not looked for as "lampe" too)
            if small != form && (found.is_empty() || language != "de") {
                for one in ask(&small)? {
                    if !found.contains(&one) {
                        found.push(one);
                    }
                }
            }
            if !found.is_empty() {
                found.truncate(MOST_DEFINITIONS);
                return Ok(found);
            }
        }
        Ok(Vec::new())
    }

    /// The word in its own language's Wiktionary; nothing when it has no page there.
    fn own(&self, edition: &Edition, word: &str, script: &str) -> AppResult<Vec<Definition>> {
        #[derive(Deserialize)]
        struct Answer {
            query: Option<Query>,
        }
        #[derive(Deserialize)]
        struct Query {
            #[serde(default)]
            pages: Vec<Page>,
        }
        #[derive(Deserialize)]
        struct Page {
            #[serde(default)]
            title: String,
            #[serde(default)]
            extract: String,
        }
        let site = edition.code;
        let url = format!("https://{site}.wiktionary.org/w/api.php?action=query&prop=extracts&format=json&formatversion=2&redirects=1{script}&titles={}", percent_encode(word));
        let Some(body) = self.ask(&url)? else { return Ok(Vec::new()) };
        let answer: Answer = serde_json::from_slice(&body).map_err(not_read)?;
        let Some(page) = answer.query.and_then(|query| query.pages.into_iter().next()) else { return Ok(Vec::new()) };
        // a Japanese word written with its characters may say no more than how it is read: its
        // meanings are on the page of its reading
        let found = meanings_of(edition, &page.title, &page.extract);
        if let ("ja", [(_, only)]) = (site, found.as_slice())
            && let [only] = only.as_slice()
            && let Some(reading) = only.trim_end_matches('。').strip_suffix("の漢字表記").filter(|reading| *reading != word)
        {
            let read = self.own(edition, reading, script)?;
            if !read.is_empty() {
                return Ok(read);
            }
        }
        let of = |(kind, meanings)| Definition { word: page.title.clone(), language: site.into(), said_in: site.into(), kind, meanings, source: page_of(site, &page.title) };
        Ok(found.into_iter().map(of).collect())
    }

    /// The word in the English Wiktionary, as a word of `language`.
    fn in_english(&self, word: &str, language: &str) -> AppResult<Vec<Definition>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Kind {
            #[serde(default)]
            part_of_speech: String,
            #[serde(default)]
            definitions: Vec<Said>,
        }
        #[derive(Deserialize)]
        struct Said {
            #[serde(default)]
            definition: String,
        }
        let url = format!("https://en.wiktionary.org/api/rest_v1/page/definition/{}", percent_encode(&word.replace(' ', "_")));
        let Some(body) = self.ask(&url)? else { return Ok(Vec::new()) };
        let mut answer: BTreeMap<String, Vec<Kind>> = serde_json::from_slice(&body).map_err(not_read)?;
        let kinds = answer.remove(language).unwrap_or_default();
        Ok(kinds
            .into_iter()
            .filter_map(|kind| {
                let meanings: Vec<String> = kind.definitions.iter().filter_map(|said| meaning(&body_of(&Document::from(said.definition.as_str()))?)).take(MOST_MEANINGS).collect();
                let kind = Some(kind.part_of_speech).filter(|kind| !kind.is_empty());
                (!meanings.is_empty()).then(|| Definition { word: word.into(), language: language.into(), said_in: "en".into(), kind, meanings, source: page_of("en", word) })
            })
            .collect())
    }

    /// One answer; none when there is no such page. An error never says the word: errors are
    /// written in the journal of faults.
    fn ask(&self, url: &str) -> AppResult<Option<Vec<u8>>> {
        let asked = self.client.ask("wiktionary", PAUSE, &RETRY, |agent| -> Result<_, String> {
            let mut response = agent.get(url).header("User-Agent", USER_AGENT).call().map_err(|e| e.to_string())?;
            let body = read_body(&mut response, ANSWER_BYTES).map_err(|e| e.to_string())?;
            Ok(Reply { status: response.status().as_u16(), retry_after: retry_after(&response), body })
        });
        match asked {
            Ok(Reply { status: 200, body, .. }) => Ok(Some(body)),
            Ok(Reply { status: 404, .. }) => Ok(None),
            Ok(Reply { status, .. }) => Err(AppError::new("source", format!("Wiktionary: HTTP {status}"))),
            Err(Failure::Failed(e)) => Err(AppError::new("network", format!("Wiktionary: {e}"))),
            Err(Failure::Stopped) => Err(AppError::new("cancelled", "")),
        }
    }
}

fn not_read(e: serde_json::Error) -> AppError {
    AppError::new("source", format!("Wiktionary: {e}"))
}

fn page_of(site: &str, title: &str) -> String {
    format!("https://{site}.wiktionary.org/wiki/{}", percent_encode(&title.replace(' ', "_")))
}

/// Chinese has two scripts, and a page for a word written in either: it is asked for in the one the
/// book's language names ("zh-TW").
fn script_of(language: &str) -> &'static str {
    let language = language.to_lowercase().replace('_', "-");
    let mut parts = language.split('-');
    if !matches!(parts.next(), Some("zh" | "zho" | "chi")) {
        return "";
    }
    match parts.next() {
        Some("hant" | "tw" | "hk" | "mo") => "&converttitles=1&variant=zh-hant",
        Some("hans" | "cn" | "sg") => "&converttitles=1&variant=zh-hans",
        _ => "&converttitles=1",
    }
}

/// The word as it is asked: without what a selection takes with it (spaces, stops, quotes, the
/// hyphens a page may cut a word at); none when it is no word, or one no page can be named after.
fn tidy(word: &str, language: &str) -> Option<String> {
    let word: String = word.chars().filter(|c| !matches!(c, '\u{ad}' | '\u{200b}' | '\u{feff}')).collect();
    let word = word.split_whitespace().collect::<Vec<_>>().join(" ");
    // (only the French pages are named with the apostrophe of a printed book)
    let word = if language == "fr" { word } else { word.replace('’', "'") };
    // (an accent written apart from its letter is at the end of the word, not after it)
    let word = word.trim_matches(|c: char| !c.is_alphanumeric() && !unicode_normalization::char::is_combining_mark(c));
    let fits = !word.is_empty() && word.split(' ').count() <= MOST_WORDS && word.chars().count() <= MOST_LETTERS;
    (fits && !word.contains(['#', '<', '>', '[', ']', '|', '{', '}', '_', ':', '/'])).then(|| unicode_normalization::UnicodeNormalization::nfc(word).collect())
}

fn small_letters(word: &str, language: &str) -> String {
    if language == "tr" { word.replace('İ', "i").replace('I', "ı").to_lowercase() } else { word.to_lowercase() }
}

/// "ampoule" for "l’ampoule", "lamp" for "lamp’s": the longer side of the apostrophe.
fn without_its_article(word: &str) -> Option<String> {
    let (before, after) = word.split_once(['\'', '’'])?;
    let longer = if after.chars().count() >= before.chars().count() { after } else { before };
    (longer.chars().count() > 1).then(|| longer.trim().to_string())
}

/// The heading, without what goes with it: "Bedeutungen:", "Nom commun 1".
fn name_of(heading: &str) -> &str {
    heading.trim().trim_end_matches([':', ' '])
}

/// The part about the language's own words begins here: "Français", "lief (Deutsch)", "dom (język polski)".
fn names_the_language(heading: &str, own: &[&str]) -> bool {
    own.iter().any(|name| heading == *name || heading.strip_suffix(')').is_some_and(|rest| rest.ends_with(&format!("({name}"))))
}

fn body_of(page: &Document) -> Option<NodeRef<'_>> {
    page.select("body").nodes().first().copied()
}

/// The meanings of a page named `title`, with the part of speech each list of them is of.
fn meanings_of(edition: &Edition, title: &str, html: &str) -> Vec<(Option<String>, Vec<String>)> {
    let page = Document::from(html);
    let Some(body) = body_of(&page) else { return Vec::new() };
    let mut found: Vec<(Option<String>, Vec<String>)> = Vec::new();
    // the level of the heading that began the language's part, once in it
    let mut part = edition.own.is_empty().then_some(0u32);
    // the part of speech, and the name of what follows: a heading's, or that of a line of its own
    let mut kind: Option<String> = None;
    let mut under = String::new();
    for top in body.children() {
        let Some(name) = top.node_name().map(|name| name.to_lowercase()) else { continue };
        let said = plain(&top, false);
        match name.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = u32::from(name.as_bytes()[1] - b'0');
                if names_the_language(&said, edition.own) {
                    part = Some(level);
                    kind = None;
                } else if !edition.own.is_empty() && part.is_some_and(|began| level <= began) {
                    part = None;
                } else if NO_KIND.contains(&said.as_str()) {
                    kind = None;
                } else if !said.is_empty() && !edition.under.contains(&name_of(&said)) && !MORE_OF_THE_SAME.contains(&said.as_str()) {
                    kind = Some(said.clone());
                }
                under = said;
            }
            _ if part.is_none() => {}
            "p" => {
                if said.ends_with(':') {
                    under = said;
                } else if !said.is_empty() && edition.code == "pl" {
                    kind = Some(said);
                }
            }
            "ol" | "ul" | "dl" => {
                let label = top.children().into_iter().find(|child| child.has_name("dt")).map(|dt| plain(&dt, false)).unwrap_or_default();
                if edition.code == "pl" && label.ends_with(':') {
                    under = label;
                    continue;
                }
                let named = name_of(&under);
                let here = if edition.under.is_empty() { !edition.besides.iter().any(|heading| named.starts_with(heading)) } else { edition.under.contains(&named) };
                if !here {
                    continue;
                }
                let meanings = match name.as_str() {
                    // (in Italian, the first line may be the word itself, and its meanings a list inside it)
                    "ol" if edition.code == "it" => top.children().into_iter().flat_map(|line| of_the_word(&line, title)).collect(),
                    "ol" => listed(&top),
                    // (in German, what a form of a word is: "3. Person Singular … des Verbs laufen")
                    "ul" if edition.code == "de" => listed(&top),
                    "dl" if matches!(edition.code, "de" | "pl") || label.starts_with(|c: char| c.is_ascii_digit()) => listed(&top),
                    _ => continue,
                };
                if meanings.is_empty() {
                    continue;
                }
                match found.last_mut() {
                    Some((of, already)) if *of == kind => already.extend(meanings),
                    _ => found.push((kind.clone(), meanings)),
                }
            }
            _ => {}
        }
    }
    for (_, meanings) in &mut found {
        meanings.truncate(MOST_MEANINGS);
    }
    found
}

fn of_the_word(line: &NodeRef, title: &str) -> Vec<String> {
    let inside = line.children().into_iter().find(|child| child.has_name("ul"));
    match inside {
        Some(inside) if plain(line, true).starts_with(title) => listed(&inside),
        _ => meaning(line).into_iter().collect(),
    }
}

/// What each line of a list says, and the lines of the numbered lists inside it.
fn listed(list: &NodeRef) -> Vec<String> {
    let mut said = Vec::new();
    for line in list.children().into_iter().filter(|child| child.has_name("li") || child.has_name("dd")) {
        said.extend(meaning(&line));
        for inside in line.children().into_iter().filter(|child| child.has_name("ol")) {
            said.extend(listed(&inside));
        }
    }
    said
}

/// A meaning in plain text, without its number, its examples and its synonyms.
fn meaning(line: &NodeRef) -> Option<String> {
    let said = plain(line, true);
    // (in Russian and in Ukrainian, an example follows its meaning on the line)
    let said = said.split('◆').next().unwrap_or_default().trim();
    // "[1] ", "(1.1) "
    let said = match said.strip_prefix(['[', '(']).and_then(|rest| rest.split_once([']', ')'])) {
        Some((number, rest)) if number.starts_with(|c: char| c.is_ascii_digit()) && number.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '–' | ' ' | 'a'..='z')) => rest.trim(),
        _ => said,
    };
    // (what the French pages say where nobody wrote the meaning yet)
    if !said.chars().any(char::is_alphanumeric) || said.contains("Définition manquante") {
        return None;
    }
    let cut = said.char_indices().nth(MEANING_LETTERS).map(|(at, _)| at);
    Some(cut.map_or_else(|| said.to_string(), |at| format!("{}…", said[..at].trim_end())))
}

/// The words of an element on one line. `alone`: without the lists inside it.
fn plain(node: &NodeRef, alone: bool) -> String {
    fn gather(node: &NodeRef, alone: bool, depth: usize, out: &mut String) {
        for child in node.children() {
            if child.is_text() {
                out.push_str(&child.text());
                continue;
            }
            let name = child.node_name().map(|name| name.to_lowercase()).unwrap_or_default();
            match name.as_str() {
                // (the readings over Japanese characters, the numbers of notes)
                "style" | "script" | "rt" | "rp" | "sup" => {}
                "ul" | "ol" | "dl" if alone => {}
                "br" => out.push(' '),
                _ if depth < 40 => gather(&child, alone, depth + 1, out),
                _ => {}
            }
        }
    }
    let mut out = String::new();
    gather(node, alone, 0, &mut out);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::testing::stand_in_for_the_internet;
    use serde_json::json;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    type Asked = Arc<Mutex<Vec<(String, String)>>>;

    /// A made-up Wiktionary: `answer` gives the status and the body for the address asked, decoded
    /// ("/fr.wiktionary.org/w/api.php?…"). Its address, and what it was asked: the address and who asked.
    fn wiktionary(answer: impl Fn(&str) -> (u16, String) + Send + 'static) -> (String, Asked) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok).take_while(|line| !line.is_empty());
                let path = crate::convert::book::percent_decode(lines.next().unwrap_or_default().split(' ').nth(1).unwrap_or_default());
                let head: Vec<String> = lines.collect();
                seen.lock().unwrap().push((path.clone(), head.join("\n")));
                let (status, body) = answer(&path);
                let _ = write!(stream, "HTTP/1.1 {status} Answer\r\nRetry-After: 0\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (at, asked)
    }

    /// The answer of `api.php` for a page; with no text, there is no such page.
    fn page(title: &str, html: &str) -> (u16, String) {
        let page = if html.is_empty() { json!({ "title": title, "missing": true }) } else { json!({ "title": title, "extract": html }) };
        (200, json!({ "query": { "pages": [page] } }).to_string())
    }
    fn unknown(path: &str) -> (u16, String) {
        if path.contains("/api/rest_v1/") { (404, "{}".into()) } else { page("?", "") }
    }
    fn paths(asked: &Mutex<Vec<(String, String)>>) -> Vec<String> {
        let named = |path: &str| {
            let (host, rest) = path.trim_start_matches('/').split_once('/').unwrap();
            format!("{} {}", &host[..2], rest.rsplit(['=', '/']).next().unwrap())
        };
        asked.lock().unwrap().iter().map(|(path, _)| named(path)).collect()
    }

    const LAMPE: &str = r#"<h2><span id="fr">Français</span></h2><h3>Étymologie</h3><dl><dd>D’un mot inventé.</dd></dl>
        <h3><span>Nom commun</span></h3><p><b>lampe</b> \\lɑ̃p\\</p>
        <ol><li><i>(Maison)</i> Ce qui éclaire<sup>1</sup> une <b>pièce</b>.<ul><li>Il posa la lampe. — (Un livre)</li></ul></li><li>Définition manquante ou à compléter. (Ajouter)</li><li>Ce qui&nbsp;chauffe.</li></ol>
        <h3>Forme de verbe</h3><ol><li>Première personne de <i>lamper</i>.</li></ol>
        <h2>Ancien français</h2><h3>Nom commun</h3><ol><li>Une autre langue.</li></ol>"#;

    #[test]
    fn a_word_is_defined_in_the_language_of_its_book() {
        let (at, asked) = wiktionary(|_| page("lampe", LAMPE));
        let _standing = stand_in_for_the_internet(&at);
        let found = Dictionary::default().define(" lam\u{ad}pe, ", "fra").unwrap();
        let of = |kind: &str, meanings: &[&str]| Definition {
            word: "lampe".into(),
            language: "fr".into(),
            said_in: "fr".into(),
            kind: Some(kind.into()),
            meanings: meanings.iter().map(|m| m.to_string()).collect(),
            source: "https://fr.wiktionary.org/wiki/lampe".into(),
        };
        assert_eq!(found, [of("Nom commun", &["(Maison) Ce qui éclaire une pièce.", "Ce qui chauffe."]), of("Forme de verbe", &["Première personne de lamper."])]);
        // one asking, of the word alone, by a program that says who it is
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].0, "/fr.wiktionary.org/w/api.php?action=query&prop=extracts&format=json&formatversion=2&redirects=1&titles=lampe");
        assert!(asked[0].1.to_lowercase().contains(&format!("user-agent: {}", USER_AGENT.to_lowercase())), "{}", asked[0].1);
    }

    #[test]
    fn each_edition_is_read_as_it_lays_its_pages_out() {
        let read = |code: &str, title: &str, html: &str| {
            let edition = EDITIONS.iter().find(|edition| edition.code == code).unwrap();
            meanings_of(edition, title, html).into_iter().map(|(kind, meanings)| format!("{}: {}", kind.unwrap_or_default(), meanings.join(" / "))).collect::<Vec<_>>()
        };
        let german = "<h2>Lampe (Deutsch)</h2><h3>Substantiv, <em>f</em></h3><p>Worttrennung:</p><dl><dd>Lam·pe</dd></dl><p>Bedeutungen:</p><dl><dd>[1] <i>Haus:</i> Gerät für [2] Licht</dd><dd>[2, 3] Licht</dd></dl><p>Beispiele:</p><dl><dd>[1] Die Lampe brennt.</dd></dl>
            <h3>Konjugierte Form</h3><p>Grammatische Merkmale:</p><ul><li>3. Person des Verbs lampen</li></ul><h2>Lampe (Niederländisch)</h2><p>Bedeutungen:</p><dl><dd>[1] nichts</dd></dl>";
        assert_eq!(read("de", "Lampe", german), ["Substantiv, f: Haus: Gerät für [2] Licht / Licht", "Konjugierte Form: 3. Person des Verbs lampen"]);
        let spanish = "<h2>Español</h2><h4>Sustantivo femenino</h4><p>lámpara</p><dl><dt>1 Casa</dt><dd>Lo que alumbra.<ul><li><b>Uso:</b> coloquial</li></ul></dd></dl><dl><dt>2</dt><dd>Una mancha.</dd></dl><dl><dt>Sinónimos</dt><dd>luz</dd></dl>";
        assert_eq!(read("es", "lámpara", spanish), ["Sustantivo femenino: Lo que alumbra. / Una mancha."]);
        let polish = "<h2>lampa (<span>język polski</span>)</h2><dl><dt>wymowa:</dt><dd>IPA</dd></dl><dl><dt>znaczenia:</dt><dd></dd></dl><p><i>rzeczownik, rodzaj żeński</i></p><dl><dd>(1.1) źródło światła</dd><dd>(1.2) oczy wilka</dd></dl><dl><dt>przykłady:</dt><dd>(1.1) Lampa świeci.</dd></dl>";
        assert_eq!(read("pl", "lampa", polish), ["rzeczownik, rodzaj żeński: źródło światła / oczy wilka"]);
        let russian = "<h1>Русский</h1><h3>Семантические свойства</h3><h4>Значение</h4><ol><li>прибор ◆ Горела лампа.</li><li></li></ol><h4>Синонимы</h4><ol><li>светильник</li></ol><h1>Болгарский</h1><h4>Значение</h4><ol><li>другое</li></ol>";
        assert_eq!(read("ru", "лампа", russian), [": прибор"]);
        let italian = "<h2> Italiano</h2><h3><i>Sostantivo</i></h3><ol><li><b>casa</b> (<b>citazioni</b>)<ul><li>un edificio<ul><li>la casa è grande</li></ul></li><li>una dimora</li></ul></li></ol>";
        assert_eq!(read("it", "casa", italian), ["Sostantivo: un edificio / una dimora"]);
        let japanese = "<h2>漢字</h2><h3>意義</h3><ol><li>根</li></ol><h2>日本語</h2><h3>名詞</h3><ol><li>（ホン）<ruby>書<rp>（</rp><rt>しょ</rt><rp>）</rp></ruby>物。</li></ol><h4>語源</h4><ol><li>昔の話</li></ol>";
        assert_eq!(read("ja", "本", japanese), ["名詞: （ホン）書物。"]);
        let korean = "<h2>한국어</h2><h3>명사</h3><ol><li>건물.</li></ol><h4>관련 어휘</h4><ol><li>집안.</li></ol>";
        assert_eq!(read("ko", "집", korean), ["명사: 건물. / 집안."]);
        let chinese = "<h2>跨语言</h2><ol><li>字</li></ol><h2>汉语</h2><h3>释义</h3><ol><li>书籍。</li></ol>";
        assert_eq!(read("zh", "书", chinese), [": 书籍。"]);
        // (a page in Hebrew has no part for the language: each of its headings is the word, with its vowels)
        assert_eq!(read("he", "ספר", "<h2>סֵפֶר</h2><ol><li>דפים.<dl><dd>דוגמה</dd></dl></li></ol><h2>סַפָּר</h2><ol><li>אדם.</li></ol>"), ["סֵפֶר: דפים.", "סַפָּר: אדם."]);
        // the numbered lists inside a meaning are meanings; no more than twenty are kept, none very long
        let long = format!("<h2>Nederlands</h2><h4>Werkwoord</h4><ol><li>gaan<ol><li>snel</li></ol></li><li>{}</li>{}</ol>", "a".repeat(900), "<li>stap</li>".repeat(40));
        let kept = meanings_of(EDITIONS.iter().find(|edition| edition.code == "nl").unwrap(), "lopen", &long).remove(0).1;
        assert_eq!((kept.len(), &kept[0][..], &kept[1][..], kept[2].chars().count()), (MOST_MEANINGS, "gaan", "snel", MEANING_LETTERS + 1));
    }

    #[test]
    fn a_capital_or_an_article_does_not_hide_a_word() {
        let (at, asked) = wiktionary(|path| match path.rsplit('=').next().unwrap() {
            word @ ("lampe" | "Lampe") => page(word, &LAMPE.replace("Ce qui chauffe", word)),
            word => page(word, ""),
        });
        let _standing = stand_in_for_the_internet(&at);
        let dictionary = Dictionary::default();
        let words = |found: Vec<Definition>| found.iter().map(|one| one.word.clone()).collect::<Vec<_>>();
        // at the head of a sentence, or a name: both are said, the one written first
        assert_eq!(words(dictionary.define("Lampe", "fr").unwrap()), ["Lampe", "Lampe", "lampe", "lampe"]);
        assert_eq!(words(dictionary.define("l’Lampe", "fr").unwrap())[0], "Lampe");
        assert_eq!(paths(&asked), ["fr Lampe", "fr lampe", "fr l’Lampe", "fr l’lampe", "fr Lampe", "fr lampe"]);
    }

    #[test]
    fn the_english_one_is_asked_when_the_books_own_does_not_know() {
        let said = json!({ "uk": [{ "partOfSpeech": "Noun", "language": "Ukrainian", "definitions": [{ "definition": "" }, { "definition": "a <a href=\"/wiki/house\">house</a><ol><li>inside</li></ol>" }] }],
            "la": [{ "partOfSpeech": "Verb", "definitions": [{ "definition": "to <script>run()</script>build" }] }], "en": [{ "partOfSpeech": "Noun", "definitions": [{ "definition": "another word" }] }] });
        let (at, asked) = wiktionary(move |path| if path.contains("/api/rest_v1/page/definition/") { (200, said.to_string()) } else { page("дім", "") });
        let _standing = stand_in_for_the_internet(&at);
        let dictionary = Dictionary::default();
        let found = dictionary.define("дім", "uk").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((&found[0].language[..], &found[0].said_in[..], found[0].kind.as_deref(), &found[0].meanings[..]), ("uk", "en", Some("Noun"), &["a house".to_string()][..]));
        assert_eq!(found[0].source, "https://en.wiktionary.org/wiki/%D0%B4%D1%96%D0%BC");
        // a language with no edition read here, and English itself: one asking
        assert_eq!(dictionary.define("domo", "la").unwrap()[0].meanings, ["to build"]);
        assert_eq!(dictionary.define("give in", "en-GB").unwrap()[0].meanings, ["another word"]);
        assert_eq!(paths(&asked), ["uk дім", "en дім", "en domo", "en give_in"]);
    }

    #[test]
    fn a_japanese_word_is_followed_to_its_reading() {
        let (at, asked) = wiktionary(|path| match path.rsplit('=').next().unwrap() {
            "赤い" => page("赤い", "<h2>日本語</h2><h3>和語の漢字表記</h3><ol><li>あかいの漢字表記。</li></ol>"),
            word => page(word, "<h2>日本語</h2><h3>形容詞</h3><ol><li>血のような色の。</li></ol>"),
        });
        let _standing = stand_in_for_the_internet(&at);
        let found = Dictionary::default().define("赤い", "jpn").unwrap();
        assert_eq!((&found[0].word[..], &found[0].meanings[0][..]), ("あかい", "血のような色の。"));
        assert_eq!(paths(&asked), ["ja 赤い", "ja あかい"]);
    }

    #[test]
    fn a_word_nobody_knows_is_said_and_no_error_names_it() {
        let (at, asked) = wiktionary(unknown);
        let standing = stand_in_for_the_internet(&at);
        let dictionary = Dictionary::default();
        let error = dictionary.define("Zzqxv", "fr").unwrap_err();
        assert_eq!((error.code, &error.detail[..]), ("dictionaryNothing", ""));
        assert_eq!(paths(&asked), ["fr Zzqxv", "fr zzqxv", "en Zzqxv", "en zzqxv"]);
        // what is no word is not asked at all, nor what would be another page than a word's
        for no_word in ["", " … ", "one two three four", "Talk:lamp", "lamp|rose", "a/b", "a[x]b", &"a".repeat(81)] {
            assert_eq!(dictionary.define(no_word, "fr").unwrap_err().code, "dictionaryNothing", "{no_word}");
        }
        assert_eq!(dictionary.define("lampe", "").unwrap_err().code, "dictionaryNothing");
        assert_eq!(asked.lock().unwrap().len(), 4);
        drop(standing);

        // busy twice, then an answer that is none, then nobody there
        for (status, body, code) in [(503, "", "source"), (200, "<html>Back soon</html>", "source"), (429, "", "source")] {
            let (at, asked) = wiktionary(move |_| (status, body.into()));
            let _standing = stand_in_for_the_internet(&at);
            let error = Dictionary::default().define("lampe", "fr").unwrap_err();
            assert_eq!(error.code, code);
            assert!(error.detail.starts_with("Wiktionary: ") && !error.detail.contains("lampe"), "{}", error.detail);
            assert_eq!(asked.lock().unwrap().len(), if status == 200 { 1 } else { 2 }, "a busy one is asked once more");
        }
        let nobody = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap();
        let _standing = stand_in_for_the_internet(&format!("http://{nobody}"));
        let error = Dictionary::default().define("lampe", "fr").unwrap_err();
        assert_eq!(error.code, "network");
        assert!(!error.detail.contains("lampe"), "{}", error.detail);
    }

    #[test]
    fn chinese_is_asked_in_the_script_of_the_book() {
        assert_eq!([script_of("zh-TW"), script_of("zh_Hans"), script_of("zho"), script_of("fr")], ["&converttitles=1&variant=zh-hant", "&converttitles=1&variant=zh-hans", "&converttitles=1", ""]);
    }
}
