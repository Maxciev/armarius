//! The library in a browser: its covers, a search, a book's page with its files, and a page to read
//! a book on. All but the last need no script. What a book or its card says is written as text,
//! never as markup, and in the browser's language: the words are the window's, taken from its own
//! at the build (`build.rs`).
//!
//! The page to read on holds the engine the window reads with, its files given as they are
//! (`GIVEN`). A book is content from anywhere, shown on a page of this server's, that has the
//! password: its scripts are taken out by the window's own guard (`src/bookGuard.js`), its pages are
//! in a frame that runs none, and `READS` lets none run nor anything be asked of the network.

use super::files::{self, Given};
use super::http::{Request, Response};
use super::opds::{line, text};
use super::{Shared, failed};
use crate::calibre::Book;
use crate::error::AppResult;
use crate::folder::card::{Card, SeriesRef};
use crate::folder::find::{self, Question};
use crate::folder::index;
use crate::oauth::percent_encode;
use std::collections::HashMap;
use std::fmt::Write;
use std::hash::{Hash, Hasher};
use std::sync::LazyLock;

/// Covers a page: whole rows of two to six.
const PAGE: usize = 60;
/// The most of a book's summary, and of the items of a list.
const SUMMARY: usize = 20_000;
const ITEMS: usize = 40;

/// What a page may load: this server's own pictures and style, no script.
const SHOWS: &str = "default-src 'none'; img-src 'self'; style-src 'self'; form-action 'self'; base-uri 'none'";
/// The page a book is read on: this server's scripts and the book's file; the book's own pages,
/// styles, pictures and typefaces, which the engine makes "blob:" addresses of. A book's page has
/// this policy too, being made by that one: no script of its own, nothing from the network.
const READS: &str = "default-src 'none'; script-src 'self'; connect-src 'self' blob: data:; img-src 'self' blob: data:; style-src 'self' 'unsafe-inline' blob:; \
                     font-src blob: data:; media-src blob: data:; frame-src blob:; form-action 'none'; base-uri 'none'";

/// The formats read in the browser, the most comfortable first (`READABLE_FORMATS` of the window).
/// Not the CBR, which the engine does not open; the PDF is the browser's own to show.
const READABLE: [&str; 10] = ["EPUB", "KEPUB", "AZW3", "MOBI", "AZW", "PRC", "FB2", "FBZ", "CBZ", "PDF"];

macro_rules! engine {
    ($($name:literal),*) => { [$((concat!("engine/", $name), include_bytes!(concat!("../../../src/vendor/foliate-js/", $name)).as_slice())),*] };
}
/// The engine's files (foliate-js, `src/vendor/foliate-js`), but for those a browser has no use for:
/// the PDF's, the search's and the voice's, which `view.js` asks for only when they are used.
const ENGINE: [(&str, &[u8]); 14] = engine!(
    "comic-book.js",
    "epub.js",
    "epubcfi.js",
    "fb2.js",
    "fixed-layout.js",
    "mobi.js",
    "overlayer.js",
    "paginator.js",
    "progress.js",
    "text-walker.js",
    "view.js",
    "vendor/fflate.js",
    "vendor/zip.js",
    "LICENSE"
);
const OWN: [(&str, &[u8]); 4] = [
    ("style.css", include_bytes!("read/style.css")),
    ("read.js", include_bytes!("read/read.js")),
    ("bookGuard.js", include_bytes!("../../../src/bookGuard.js")),
    ("icon.png", include_bytes!("../../icons/64x64.png")),
];

/// `/`, `/search`, `/book/<card>`, `/read/<card>[/<file>]`, `/web/<file>`
pub fn answer(shared: &Shared, request: &Request) -> Response {
    let words = Words::of(request);
    let answered = match request.parts().as_slice() {
        [] => home(shared, request, &words),
        ["search"] => search(shared, request, &words),
        ["book", card] => book(shared, card, &words),
        ["read", card] => read(shared, request, card, None, &words),
        ["read", card, part] => read(shared, request, card, Some(part), &words),
        ["web", name @ ..] => return own_file(request, &name.join("/")).unwrap_or_else(|| gone(&words)),
        _ => Ok(gone(&words)),
    };
    answered.unwrap_or_else(|error| {
        let said = match error.code {
            "searchNotReady" => "errors.searchNotReady",
            "noLibrary" | "noLibraryFolder" | "libraryUnreachable" => "errors.noLibrary",
            _ => "served.web.failed",
        };
        sentence(&words, failed(&error).status, said)
    })
}

// ---------------------------------------------------------------- The words

/// Language → word → what it says.
static WORDS: LazyLock<HashMap<String, HashMap<String, String>>> = LazyLock::new(|| serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/words.json"))).expect("made by build.rs"));

struct Words {
    language: &'static str,
    said: &'static HashMap<String, String>,
}

impl Words {
    /// Those of the language the browser asks for first, among the window's; else English.
    fn of(request: &Request) -> Words {
        let asked = request.header("accept-language").unwrap_or_default();
        let mut tags: Vec<(&str, f32)> = asked
            .split(',')
            .take(ITEMS)
            .filter_map(|one| {
                let (tag, weight) = one.split_once(';').unwrap_or((one, "q=1"));
                Some((tag.trim(), weight.trim().strip_prefix("q=")?.parse().ok()?))
            })
            .filter(|(_, weight)| *weight > 0.0)
            .collect();
        tags.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (language, said) = tags.iter().find_map(|(tag, _)| WORDS.get_key_value(&known(tag))).unwrap_or_else(|| WORDS.get_key_value("en").expect("English is there"));
        Words { language, said }
    }

    fn say(&self, word: &str) -> &'static str {
        self.said.get(word).or_else(|| WORDS["en"].get(word)).map_or("", String::as_str)
    }

    /// A word, as a page holds it.
    fn text(&self, word: &str) -> String {
        text(self.say(word), usize::MAX)
    }

    /// A word with its places filled (`{{page}}`), as a page holds it.
    fn filled(&self, word: &str, with: &[(&str, &str)]) -> String {
        text(&with.iter().fold(self.say(word).to_string(), |said, (name, value)| said.replace(&format!("{{{{{name}}}}}"), value)), usize::MAX)
    }

    fn direction(&self) -> &'static str {
        if matches!(self.language, "ar" | "he") { "rtl" } else { "ltr" }
    }

    /// A number with one figure after its point at most, as the language writes it.
    fn number(&self, number: f64) -> String {
        let said = if number < 10.0 { format!("{number:.1}").trim_end_matches(".0").to_string() } else { format!("{number:.0}") };
        if matches!(self.language, "en" | "zh-Hans" | "zh-Hant" | "ja" | "ko" | "ar" | "he") { said } else { said.replace('.', ",") }
    }
}

/// The language of the window a tag is of ("zh-TW", "pt-PT", "fr-BE"), as `matchLanguage` has it.
fn known(tag: &str) -> String {
    let lower = tag.to_ascii_lowercase();
    let mut parts = lower.split('-');
    match parts.next().unwrap_or_default() {
        "zh" => if parts.any(|part| matches!(part, "hant" | "tw" | "hk" | "mo")) { "zh-Hant" } else { "zh-Hans" }.into(),
        "pt" => "pt-BR".into(),
        "iw" => "he".into(),
        base => base.into(),
    }
}

// ---------------------------------------------------------------- A page

/// A page: its head, then what it holds. (Written so that it is XML too: a test reads it as that.)
fn whole(words: &Words, title: &str, policy: &str, body: &str) -> Response {
    let title = line(title);
    let title = if title.is_empty() { "Armarius".into() } else { format!("{title} · Armarius") };
    let out = format!(
        "<!DOCTYPE html>\n<html lang=\"{}\" dir=\"{}\">\n<head>\n<meta charset=\"utf-8\"/>\n<title>{title}</title>\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"/>\n<meta name=\"robots\" content=\"noindex\"/>\n\
         <link rel=\"stylesheet\" href=\"/web/style.css\"/>\n<link rel=\"icon\" href=\"/web/icon.png\"/>\n</head>\n{body}\n</html>\n",
        words.language,
        words.direction()
    );
    Response::new("text/html; charset=utf-8", out.into_bytes())
        .with("Content-Security-Policy", policy)
        .with("X-Frame-Options", "DENY")
        .with("Vary", "Accept-Language")
        .with("Cache-Control", "private, no-cache")
}

/// A page of the library: the way back to all of it, the search (with what was searched), the rest.
fn page(words: &Words, title: &str, searched: &str, main: &str) -> Response {
    let (library, label, hint) = (words.text("nav.library"), words.text("search.label"), words.text("search.placeholder"));
    let (searched, longest) = (text(searched, usize::MAX), super::opds::LONGEST);
    let body = format!(
        "<body>\n<header class=\"top\">\n<a class=\"home\" href=\"/\" title=\"{library}\">Armarius</a>\n<form action=\"/search\" role=\"search\">\n\
         <input type=\"search\" name=\"q\" value=\"{searched}\" placeholder=\"{hint}\" aria-label=\"{label}\" maxlength=\"{longest}\" dir=\"auto\"/>\n<button type=\"submit\">{label}</button>\n</form>\n</header>\n\
         <main>\n{main}\n</main>\n</body>"
    );
    whole(words, title, SHOWS, &body)
}

/// A page that says one thing.
fn sentence(words: &Words, status: u16, word: &str) -> Response {
    let mut answer = page(words, "", "", &format!("<p class=\"says\">{}</p>", words.text(word)));
    answer.status = status;
    answer
}

fn gone(words: &Words) -> Response {
    sentence(words, 404, "served.web.gone")
}

/// One of the pages' own files, asked for again only once it is another (after an update).
fn own_file(request: &Request, name: &str) -> Option<Response> {
    let (name, bytes) = OWN.iter().chain(&ENGINE).find(|(own, _)| *own == name)?;
    let kind = match name.rsplit_once('.').map(|(_, ext)| ext) {
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("png") => "image/png",
        _ => "text/plain; charset=utf-8",
    };
    let mut hasher = std::hash::DefaultHasher::new();
    bytes.hash(&mut hasher);
    let tag = format!("\"{:x}\"", hasher.finish());
    let known = request.header("if-none-match").is_some_and(|known| known.trim_start_matches("W/") == tag);
    let mut answer = Response::new(kind, if known { Vec::new() } else { bytes.to_vec() }).with("ETag", tag).with("Cache-Control", "private, no-cache");
    if known {
        answer.status = 304;
    }
    Some(answer)
}

// ---------------------------------------------------------------- The covers

/// The orders the library is shown in: what the address says, the index's order, its word.
const ORDERS: [(&str, &str); 3] = [("added", "library.sort.added"), ("title", "library.sort.title"), ("author", "library.sort.author")];

fn home(shared: &Shared, request: &Request, words: &Words) -> AppResult<Response> {
    let asked = request.param("by").unwrap_or("added");
    let Some((by, _)) = ORDERS.iter().find(|(name, _)| *name == asked) else { return Ok(gone(words)) };
    let question = Question { order: (*by).into(), descending: *by == "added", ..Default::default() };
    let mut head = format!("<h1>{}</h1>\n<nav class=\"orders\">", words.text("nav.library"));
    for (name, word) in ORDERS {
        let here = if name == *by { " aria-current=\"true\"" } else { "" };
        let _ = write!(head, "<a href=\"/?by={name}\"{here}>{}</a>", words.text(word));
    }
    head.push_str("</nav>\n");
    covers(shared, request, words, &question, (words.say("nav.library"), &head, &format!("/?by={by}")), "served.web.empty")
}

/// What the window's search box finds, the best answers first, but for what no page shows.
fn search(shared: &Shared, request: &Request, words: &Words) -> AppResult<Response> {
    let Some(asked) = super::opds::searched(request) else { return Ok(sentence(words, 400, "library.noMatch")) };
    let question = Question { query: asked.into(), order: "author".into(), relevance: true, of_the_house: true, ..Default::default() };
    let head = format!("<h1>{}</h1>\n", words.text("search.label"));
    covers(shared, request, words, &question, (asked, &head, &format!("/search?q={}", percent_encode(asked))), "library.noMatch")
}

/// A page of covers: its title, what comes above them, its address; `none` is said when there are none.
fn covers(shared: &Shared, request: &Request, words: &Words, question: &Question, (title, head, at): (&str, &str, &str), none: &str) -> AppResult<Response> {
    let Some(number) = super::opds::page_asked(request) else { return Ok(gone(words)) };
    let ids = shared.of_the_index(|| find::ask(&shared.data, None, question, crate::now_secs()))?.ids;
    let wanted: Vec<i64> = ids.iter().skip((number - 1) * PAGE).take(PAGE).copied().collect();
    let mut main = head.to_string();
    if ids.is_empty() {
        let _ = writeln!(main, "<p class=\"says\">{}</p>", words.text(none));
    } else {
        main.push_str("<ul class=\"books\">\n");
        for book in shared.of_the_index(|| index::books(&shared.data, &wanted))? {
            cover(&mut main, &book, words);
        }
        main.push_str("</ul>\n");
        turns(&mut main, words, at, number, ids.len().div_ceil(PAGE));
    }
    Ok(page(words, title, &question.query, &main))
}

fn cover(out: &mut String, book: &Book, words: &Words) {
    let Some(id) = book.uuid.as_deref().map(percent_encode) else { return };
    let title = line(&book.title);
    let picture = if book.has_cover { format!("<img src=\"/thumb/{id}\" alt=\"\" loading=\"lazy\"/>") } else { format!("<span class=\"bare\" dir=\"auto\" aria-hidden=\"true\">{title}</span>") };
    let _ = write!(out, "<li><a href=\"/book/{id}\"><span class=\"cover\">{picture}</span><span class=\"title\" dir=\"auto\">{title}</span>");
    let authors = line(&book.authors.join(", "));
    let series = book.series.as_ref().map(|name| numbered(words, &SeriesRef { name: name.clone(), index: book.series_index }));
    for said in [Some(authors), series].into_iter().flatten().filter(|said| !said.is_empty()) {
        let _ = write!(out, "<span class=\"by\" dir=\"auto\">{said}</span>");
    }
    out.push_str("</a></li>\n");
}

/// The pages before and after this one, when there are any.
fn turns(out: &mut String, words: &Words, at: &str, number: usize, last: usize) {
    if last < 2 {
        return;
    }
    out.push_str("<nav class=\"turns\">\n");
    let of = |page: usize| text(&super::opds::of_page(at, page), usize::MAX);
    if number > 1 {
        let _ = writeln!(out, "<a rel=\"prev\" href=\"{}\">{}</a>", of((number - 1).min(last)), words.text("reading.previousPage"));
    }
    let _ = writeln!(out, "<span>{}</span>", words.filled("reading.pageOf", &[("page", &number.to_string()), ("total", &last.to_string())]));
    if number < last {
        let _ = writeln!(out, "<a rel=\"next\" href=\"{}\">{}</a>", of(number + 1), words.text("reading.nextPage"));
    }
    out.push_str("</nav>\n");
}

/// A series and the book's number in it, as a page holds them.
fn numbered(words: &Words, series: &SeriesRef) -> String {
    match series.index {
        Some(number) => line(&words.say("sort.seriesNumber").replace("{{index}}", &number.to_string()).replace("{{series}}", &series.name)),
        None => line(&series.name),
    }
}

// ---------------------------------------------------------------- A book

/// The card of the book and its files that can be given, None when there is no such book.
fn of_the_card(shared: &Shared, card: &str) -> AppResult<Option<(Card, Vec<Given>, bool)>> {
    let Some(dir) = files::folder_of(shared, card)? else { return Ok(None) };
    let read = Card::read(&dir)?;
    let given = files::of_the_book(&dir, &read);
    Ok(Some((read, given, files::has_cover(&dir))))
}

/// The file a book is read from in the browser: the one asked for, else the most comfortable.
fn to_read<'a>(given: &'a [Given], part: Option<&str>) -> Option<&'a Given> {
    let read = |file: &&Given| READABLE.contains(&file.format.as_str());
    match part {
        Some(part) => given.iter().filter(read).find(|file| file.part.eq_ignore_ascii_case(part)),
        None => given.iter().filter(read).min_by_key(|file| READABLE.iter().position(|format| *format == file.format)),
    }
}

/// A link to what the search finds under a name.
fn finds(field: &str, name: &str) -> String {
    let asked = format!("{field}:\"{}\"", name.replace('"', " "));
    format!("<a href=\"/search?q={}\" dir=\"auto\">{}</a>", percent_encode(&asked), line(name))
}

fn book(shared: &Shared, id: &str, words: &Words) -> AppResult<Response> {
    let Some((card, given, cover)) = of_the_card(shared, id)? else { return Ok(gone(words)) };
    let id = percent_encode(&card.id);
    let mut main = String::from("<article>\n");
    if cover {
        let _ = writeln!(main, "<img class=\"whole\" src=\"/cover/{id}\" alt=\"\"/>");
    }
    let _ = writeln!(main, "<div>\n<h1 dir=\"auto\">{}</h1>", line(&card.title));
    let authors: Vec<String> = card.authors.iter().filter(|name| !name.trim().is_empty()).take(ITEMS).map(|name| finds("author", name)).collect();
    if !authors.is_empty() {
        let _ = writeln!(main, "<p class=\"authors\">{}</p>", authors.join(", "));
    }
    for series in [card.series.as_ref(), card.cycle.as_ref()].into_iter().flatten().filter(|series| !series.name.trim().is_empty()) {
        let asked = format!("series:\"{}\"", series.name.replace('"', " "));
        let _ = writeln!(main, "<p class=\"by\"><a href=\"/search?q={}\" dir=\"auto\">{}</a></p>", percent_encode(&asked), numbered(words, series));
    }
    if let Some(file) = to_read(&given, None) {
        let _ = writeln!(main, "<p><a class=\"act\" href=\"/read/{id}/{}\">{}</a></p>", file.part, words.text("reading.read"));
    }
    let _ = writeln!(main, "<h2>{}</h2>", words.text("book.files"));
    if given.is_empty() {
        let _ = writeln!(main, "<p>{}</p>", words.text("served.web.noFile"));
    } else {
        main.push_str("<ul class=\"files\">\n");
        for file in &given {
            let size = words.filled("served.web.size", &[("size", &words.number((file.size as f64 / 1e6).max(0.1)))]);
            let _ = writeln!(main, "<li><a href=\"/file/{id}/{}\" download=\"\">{}</a> <span>{size}</span></li>", file.part, file.format);
        }
        main.push_str("</ul>\n");
    }
    let summary: Vec<String> = card
        .description
        .as_deref()
        .map(crate::bookfile::plain)
        .map(|summary| text(&summary, SUMMARY).lines().map(str::trim).filter(|line| !line.is_empty()).map(|line| format!("<p dir=\"auto\">{line}</p>")).collect())
        .unwrap_or_default();
    if !summary.is_empty() {
        let _ = writeln!(main, "<h2>{}</h2>\n<div class=\"summary\">\n{}\n</div>", words.text("book.formSummary"), summary.join("\n"));
    }
    let tags: Vec<String> = card.tags.iter().filter(|tag| !tag.trim().is_empty()).take(ITEMS).map(|tag| finds("tag", tag)).collect();
    // (the year alone: a day is written another way in each language)
    let year = card.published.as_deref().and_then(|day| day.get(..4)).filter(|year| year.bytes().all(|b| b.is_ascii_digit())).unwrap_or_default();
    let publisher = card.publisher.as_deref().map(line).filter(|name| !name.is_empty()).map(|name| format!("<bdi>{name}</bdi>")).unwrap_or_default();
    let facts: Vec<String> = [("nav.tags", tags.join(", ")), ("book.publisher", publisher), ("book.formPublished", year.to_string())]
        .into_iter()
        .filter(|(_, said)| !said.is_empty())
        .map(|(word, said)| format!("<dt>{}</dt>\n<dd>{said}</dd>", words.text(word)))
        .collect();
    if !facts.is_empty() {
        let _ = writeln!(main, "<dl>\n{}\n</dl>", facts.join("\n"));
    }
    main.push_str("</div>\n</article>");
    Ok(page(words, &card.title, "", &main))
}

// ---------------------------------------------------------------- Reading

/// The page a book is read on. A PDF is given to the browser, which has its own reader.
fn read(shared: &Shared, request: &Request, id: &str, part: Option<&str>, words: &Words) -> AppResult<Response> {
    let Some((card, given, _)) = of_the_card(shared, id)? else { return Ok(gone(words)) };
    let Some(file) = to_read(&given, part) else { return Ok(gone(words)) };
    if file.format == "PDF" {
        return files::shown(file, request);
    }
    let id = percent_encode(&card.id);
    // (the name the engine knows a format by: `readingFileName` of the window)
    let ext = match file.format.as_str() {
        "KEPUB" => "kepub.epub".into(),
        "FBZ" => "fb2.zip".into(),
        "AZW" | "PRC" => "mobi".into(),
        other => other.to_lowercase(),
    };
    let button = |name: &str, word: &str, sign: &str| {
        let said = words.text(word);
        format!("<button type=\"button\" id=\"{name}\" aria-label=\"{said}\" title=\"{said}\" disabled=\"disabled\">{sign}</button>")
    };
    let back = words.text("served.web.back");
    let papers: String = ["eink", "cream", "night"].into_iter().map(|paper| format!("<option value=\"{paper}\">{}</option>", words.text(&format!("reading.papers.{paper}")))).collect();
    let body = format!(
        "<body class=\"reads\" data-paper=\"eink\" data-file=\"/file/{id}/{part}\" data-name=\"book.{ext}\" data-place=\"{id}/{part}\">\n\
         <header>\n<a href=\"/book/{id}\" aria-label=\"{back}\" title=\"{back}\">✕</a>\n<h1 dir=\"auto\">{title}</h1>\n{went}\n{contents}\n{smaller}\n{larger}\n\
         <select id=\"paper\" aria-label=\"{paper}\">{papers}</select>\n</header>\n\
         <main id=\"stage\">\n<div id=\"page\"></div>\n<p id=\"opening\" class=\"note\" role=\"status\" hidden=\"hidden\">{opening}</p>\n\
         <div id=\"failed\" class=\"note\" role=\"alert\" hidden=\"hidden\"><p>{failed}</p><p>{hint}</p><p><a href=\"/book/{id}\">{back}</a></p></div>\n\
         <noscript><div class=\"note\"><p>{script}</p><p><a href=\"/book/{id}\">{back}</a></p></div></noscript>\n{left}\n{right}\n\
         <nav id=\"toc\" aria-label=\"{toc}\" tabindex=\"-1\" hidden=\"hidden\"><h2>{toc}</h2><p hidden=\"hidden\">{no_toc}</p><ul></ul></nav>\n</main>\n\
         <footer><span id=\"chapter\" dir=\"auto\"></span><span id=\"part\"></span></footer>\n<script type=\"module\" src=\"/web/read.js\"></script>\n</body>",
        part = file.part,
        title = line(&card.title),
        went = button("back", "reading.back", "↩"),
        contents = button("contents", "reading.contents", "☰"),
        smaller = button("smaller", "reading.smaller", "A−"),
        larger = button("larger", "reading.larger", "A+"),
        paper = words.text("reading.paper"),
        opening = words.text("reading.opening"),
        failed = words.text("reading.failed"),
        hint = words.text("reading.failedHint"),
        script = words.text("served.web.needsScript"),
        left = button("left", "reading.previousPage", "‹"),
        right = button("right", "reading.nextPage", "›"),
        toc = words.text("reading.contents"),
        no_toc = words.text("reading.noContents"),
    );
    Ok(whole(words, &card.title, READS, &body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_the_first_the_window_has() {
        let of = |asked: &str| Words::of(&Request::with_headers(&[("accept-language", asked)])).language;
        for (asked, language) in [
            ("fr-BE,fr;q=0.9,en;q=0.8", "fr"),
            ("en;q=0.5, de-AT;q=0.9", "de"),
            ("sv-SE,sv;q=0.9,nl;q=0.4", "nl"),
            ("zh-TW", "zh-Hant"),
            ("zh-CN", "zh-Hans"),
            ("zh", "zh-Hans"),
            ("pt-PT", "pt-BR"),
            ("iw", "he"),
            ("fr;q=0, es", "es"),
            ("sv", "en"),
            ("*", "en"),
            ("../../en;q=x,;;,", "en"),
            ("", "en"),
        ] {
            assert_eq!(of(asked), language, "{asked}");
        }
        assert_eq!(Words::of(&Request::default()).language, "en");
    }

    #[test]
    fn every_word_said_is_there_in_every_language() {
        assert_eq!(WORDS.len(), 17);
        let own = include_str!("pages.rs").split("mod tests {").next().unwrap();
        let said = regex::Regex::new(r#""((?:book|errors|library|nav|reading|search|served|sort)\.[\w.]+)""#).unwrap();
        let mut words: Vec<&str> = said.captures_iter(own).map(|word| word.get(1).unwrap().as_str()).collect();
        words.extend(["reading.papers.eink", "reading.papers.cream", "reading.papers.night"]);
        assert!(words.len() > 40, "{words:?}");
        for (language, all) in WORDS.iter() {
            for word in &words {
                assert!(all.get(*word).is_some_and(|said| !said.trim().is_empty()), "{language}: {word}");
            }
        }
    }

    #[test]
    fn a_number_is_written_as_the_language_does() {
        let of = |language: &str, number| Words::of(&Request::with_headers(&[("accept-language", language)])).number(number);
        assert_eq!([of("en", 1.25), of("fr", 1.25), of("de", 0.1), of("en", 3.0), of("fr", 123.4)], ["1.2", "1,2", "0,1", "3", "123"]);
    }
}
