//! Reading the formats books are written in other than EPUB and MOBI: FB2, plain text, HTML,
//! Word (DOCX), OpenDocument (ODT) and RTF, each into a `Book` that the EPUB writer takes.
//!
//! Every reader turns its file into a run of `Block`s (headings, paragraphs and other pieces of
//! XHTML, breaks between pages) and gives them to `assemble`, which cuts them into pages at the
//! chapters, gives every heading an anchor, builds the table of contents from the headings and
//! makes the links between pages point to the page where their target ended up. So each reader
//! only has to know its own format, and the books they make all look alike.

pub mod docx;
pub mod fb2;
pub mod html;
pub mod odt;
pub mod rtf;
pub mod txt;

use super::book::{Book, Toc, XHTML, escape, image_type, media_type_of, relative};
use crate::error::{AppError, AppResult};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

/// Reads the book at `path`, written in `format` ("FB2", "TXT", "HTML", "HTMLZ", "DOCX", "ODT",
/// "RTF").
pub fn read(path: &Path, format: &str) -> AppResult<Book> {
    match format.to_uppercase().as_str() {
        "FB2" | "FBZ" => fb2::read(path),
        "TXT" | "TEXT" => txt::read(path),
        "HTML" | "HTM" | "XHTML" | "HTMLZ" => html::read(path),
        "DOCX" => docx::read(path),
        "ODT" => odt::read(path),
        "RTF" => rtf::read(path),
        other => Err(failed(format!("Armarius cannot read {other} files"))),
    }
}

pub(crate) fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::new("convertFailed", e)
}

/// Where the pages of the books made from blocks are kept, and their pictures.
pub(crate) const PAGE_DIR: &str = "text/";
pub(crate) const IMAGE_DIR: &str = "images/";

/// One piece of a book's text, in reading order, before it is cut into pages.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Block {
    /// A heading of `level` 1 to 6. `html` is its content (inline XHTML); `id` an anchor links
    /// may point to.
    Heading { level: u8, html: String, id: Option<String> },
    /// Any well-formed XHTML that can stand in a page's body: a paragraph, a table, a poem…
    Html(String),
    /// Where the source starts a new page (a page or section break).
    Break,
}

/// How the pages are written.
pub(crate) struct Layout<'a> {
    /// Folder of the pages inside the book (`text/`, or "" for the root), with its `/`.
    pub dir: &'a str,
    /// Style sheet of the book, written as `style.css` and linked from every page.
    pub css: Option<&'a str>,
    /// More of each page's head (the source's own style sheets), as XHTML.
    pub head: String,
    /// The elements every page's body is wrapped in, outermost first (open tags, close tags).
    pub wrap: (String, String),
    /// Contents the source gives itself (level, title, anchor), used when the book has fewer
    /// than two headings (a Word document whose chapters are not styled as headings).
    pub toc: Vec<(u8, String, String)>,
}

impl Default for Layout<'_> {
    fn default() -> Self {
        Layout { dir: PAGE_DIR, css: Some(BASE_CSS), head: String::new(), wrap: (String::new(), String::new()), toc: Vec::new() }
    }
}

/// What every book made from blocks is shown with; readers add their own rules after it.
pub(crate) const BASE_CSS: &str = "body { margin: 0 1%; }
p { margin: 0.25em 0; }
h1, h2, h3, h4, h5, h6 { text-align: center; page-break-after: avoid; }
.center { text-align: center; }
.right { text-align: right; }
.justify { text-align: justify; }
.empty { margin: 0; }
img { max-width: 100%; }
div.image, div.cover { text-align: center; }
div.cover img { max-height: 100%; }
table { border-collapse: collapse; margin: 0.5em 0; }
td, th { border: 1px solid #999; padding: 0.2em 0.4em; vertical-align: top; }
blockquote { margin: 0.5em 1.5em; }
a.noteref { text-decoration: none; }
div.note { margin: 0.5em 0; }
";

/// A page is cut before a chapter only once it holds this much (a part's title stays with its
/// first chapter), and at the next block once it holds `MAX_PAGE` (readers are slow with long
/// pages; calibre cuts at 260 KB).
const MIN_PAGE: usize = 1200;
const MAX_PAGE: usize = 200_000;

static ID_ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\sid="([^"]*)""#).expect("a pattern"));
static LOCAL_LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r##"\shref="#([^"]*)""##).expect("a pattern"));
static HEADING_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<h([1-6])((?:\s[^>]*)?)>(.*?)</h[1-6]>").expect("a pattern"));
static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").expect("a pattern"));

/// The text of a piece of XHTML, tags left out and spaces made single.
pub(crate) fn text_of(html: &str) -> String {
    let text = html.replace("<br/>", " ");
    let text = TAGS.replace_all(&text, "");
    html_escape::decode_html_entities(&text).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A name made fit to be an XML id (letters, digits, `-_.`, not starting with a digit).
pub(crate) fn anchor(raw: &str) -> String {
    let mut out: String = raw.trim().chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' }).collect();
    if !out.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') {
        out.insert(0, 'x');
    }
    out
}

/// Adds a picture to the book under `images/`, named after `name`, its type read from its bytes
/// (the name's own extension is often wrong). Returns its href.
pub(crate) fn add_image(book: &mut Book, name: &str, data: Vec<u8>) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = match base.rfind('.') {
        Some(i) if i > 0 => &base[..i],
        _ => base,
    };
    let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' }).collect();
    let stem = if stem.is_empty() { "image".to_string() } else { stem };
    let (media, ext) = match image_type(&data) {
        Some(t) => t,
        None => {
            let ext = base.rsplit('.').next().unwrap_or("bin").to_lowercase();
            let media = media_type_of(base);
            return book.add(&format!("{IMAGE_DIR}{stem}.{ext}"), media, data);
        }
    };
    book.add(&format!("{IMAGE_DIR}{stem}.{ext}"), media, data)
}

/// The link from a page under `PAGE_DIR` to `href`.
pub(crate) fn from_page(href: &str) -> String {
    relative(&format!("{PAGE_DIR}x.xhtml"), href)
}

/// Fills what a book must have: a title (the file's name when it has none).
pub(crate) fn finish_meta(book: &mut Book, path: &Path) {
    let title = book.meta.title.split_whitespace().collect::<Vec<_>>().join(" ");
    book.meta.title = if title.is_empty() { file_title(path) } else { title };
    book.meta.authors.retain(|a| !a.trim().is_empty());
    if let Some(lang) = &book.meta.language {
        let lang = lang.trim().replace('_', "-");
        book.meta.language = (!lang.is_empty()).then_some(lang);
    }
}

/// A file's name without its extensions (`Book.fb2.zip` → `Book`).
pub(crate) fn file_title(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let lower = name.to_lowercase();
    let cut =
        [".fb2.zip", ".fbz", ".fb2", ".txt", ".text", ".htmlz", ".html", ".htm", ".xhtml", ".docx", ".odt", ".rtf"].iter().find(|e| lower.ends_with(*e)).map_or(name.len(), |e| name.len() - e.len());
    let title = name[..cut].trim().to_string();
    if title.is_empty() { "Unknown".to_string() } else { title }
}

/// Text from the bytes of a file that may say its encoding (`declared`), else UTF-8 when it is
/// valid, else the most likely single-byte code page.
pub(crate) fn decode(bytes: &[u8], declared: Option<&str>) -> String {
    if let Some((encoding, bom)) = encoding_rs::Encoding::for_bom(bytes) {
        return encoding.decode_without_bom_handling(&bytes[bom..]).0.into_owned();
    }
    let utf8 = std::str::from_utf8(bytes).ok();
    if let Some(enc) = declared.and_then(|d| encoding_rs::Encoding::for_label(d.trim().as_bytes())) {
        // a file that says a code page but is valid UTF-8 with letters beyond ASCII was saved
        // as UTF-8 without its declaration being changed: no code page text looks like that
        let mislabelled = enc != encoding_rs::UTF_8 && utf8.is_some_and(|t| !t.is_ascii());
        if !mislabelled && (enc != encoding_rs::UTF_8 || utf8.is_some()) {
            return enc.decode_without_bom_handling(bytes).0.into_owned();
        }
    }
    if let Some(text) = utf8 {
        return text.to_string();
    }
    guess_single_byte(bytes).decode_without_bom_handling(bytes).0.into_owned()
}

/// Between the Western and the Cyrillic code pages of Windows: Russian text is mostly letters
/// above 0xC0, Western text mostly ASCII letters with a few accented ones.
pub(crate) fn guess_single_byte(bytes: &[u8]) -> &'static encoding_rs::Encoding {
    let ascii_letters = bytes.iter().filter(|b| b.is_ascii_alphabetic()).count();
    let high = bytes.iter().filter(|b| **b >= 0xC0).count();
    if high > ascii_letters { encoding_rs::WINDOWS_1251 } else { encoding_rs::WINDOWS_1252 }
}

/// Parses XML the way the readers need it: DTDs allowed (entities defined inside are used).
pub(crate) fn parse_xml(text: &str) -> Result<roxmltree::Document<'_>, roxmltree::Error> {
    roxmltree::Document::parse_with_options(text, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() })
}

/// XML a careless program wrote, mended so a strict parser takes it: HTML entities (`&nbsp;`)
/// written as characters and lone `&` escaped.
pub(crate) fn mend_xml(text: &str) -> String {
    static AMP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&(#[0-9]+;|#[xX][0-9a-fA-F]+;|[A-Za-z][A-Za-z0-9]*;)?").expect("a pattern"));
    AMP.replace_all(text, |c: &regex::Captures| match c.get(1).map(|m| m.as_str()) {
        None => "&amp;".to_string(),
        Some(e) if e.starts_with('#') || matches!(e, "amp;" | "lt;" | "gt;" | "quot;" | "apos;") => format!("&{e}"),
        Some(e) => {
            let decoded = html_escape::decode_html_entities(&format!("&{e}")).into_owned();
            if decoded.starts_with('&') { format!("&amp;{e}") } else { escape(&decoded) }
        }
    })
    .into_owned()
}

/// A local name's attribute, whatever its namespace (`l:href`, `xlink:href`, `href`).
pub(crate) fn attr<'a>(node: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes().find(|a| a.name() == name).map(|a| a.value())
}

/// The level of the heading a piece of HTML opens with, no text before it.
fn leading_heading(html: &str) -> Option<u8> {
    let start = html.find("<h")?;
    if start > 400 {
        return None;
    }
    let found = HEADING_TAG.captures(&html[start..])?;
    let at = found.get(0)?.start() + start;
    (at < 400 && text_of(&html[..at]).is_empty()).then(|| found[1].parse().unwrap_or(6))
}

struct Draft {
    body: String,
    title: Option<String>,
}

/// Cuts `blocks` into pages, adds them to `book` in reading order and makes its table of
/// contents from the headings.
pub(crate) fn assemble(book: &mut Book, blocks: Vec<Block>, layout: &Layout) {
    // the level chapters are at: the highest that comes more than once (a book's own title,
    // alone at the top, is not a chapter)
    let mut counts = [0usize; 7];
    for block in &blocks {
        match block {
            Block::Heading { level, .. } => counts[(*level).clamp(1, 6) as usize] += 1,
            Block::Html(html) if html.contains("<h") => {
                for c in HEADING_TAG.captures_iter(html) {
                    counts[c[1].parse::<usize>().unwrap_or(6)] += 1;
                }
            }
            _ => {}
        }
    }
    let split_level = (1..=6).find(|l| counts[*l] >= 2).or_else(|| (1..=6).find(|l| counts[*l] >= 1)).unwrap_or(0) as u8;

    let mut drafts: Vec<Draft> = vec![Draft { body: String::new(), title: None }];
    // (level, title, page, id, first thing of its page)
    let mut headings: Vec<(u8, String, usize, String, bool)> = Vec::new();
    let mut used_ids: HashSet<String> = HashSet::new();
    let mut counter = 0usize;
    let mut fresh_id = |used: &mut HashSet<String>| loop {
        counter += 1;
        let id = format!("h{counter}");
        if used.insert(id.clone()) {
            return id;
        }
    };
    for block in blocks {
        let current = drafts.last().expect("a page").body.len();
        let new_page = match &block {
            Block::Break => current > 0,
            Block::Heading { level, .. } => (*level <= split_level && current >= MIN_PAGE) || current >= MAX_PAGE,
            // a piece of HTML that opens with a heading (a chapter's <div>) is a chapter too
            Block::Html(html) => current >= MAX_PAGE || leading_heading(html).is_some_and(|l| l <= split_level && current >= MIN_PAGE),
        };
        if new_page {
            drafts.push(Draft { body: String::new(), title: None });
        }
        let page = drafts.len() - 1;
        match block {
            Block::Break => {}
            Block::Heading { level, html, id } => {
                let level = level.clamp(1, 6);
                let text = text_of(&html);
                let id = match id.map(|i| anchor(&i)) {
                    Some(id) if used_ids.insert(id.clone()) => id,
                    _ => fresh_id(&mut used_ids),
                };
                let draft = drafts.last_mut().expect("a page");
                if !text.is_empty() {
                    headings.push((level, text.clone(), page, id.clone(), draft.body.is_empty()));
                    draft.title.get_or_insert(text);
                }
                draft.body.push_str(&format!("<h{level} id=\"{id}\">{html}</h{level}>\n"));
            }
            Block::Html(html) => {
                let draft = drafts.last_mut().expect("a page");
                if html.contains("<h") {
                    // headings inside a piece of HTML (a chapter's <div>) join the contents too
                    let html = HEADING_TAG.replace_all(&html, |c: &regex::Captures| {
                        let level: u8 = c[1].parse().unwrap_or(6);
                        let attrs = &c[2];
                        let text = text_of(&c[3]);
                        let (id, attrs) = match ID_ATTR.captures(attrs) {
                            Some(found) if !found[1].is_empty() => (found[1].to_string(), attrs.to_string()),
                            _ => {
                                let id = fresh_id(&mut used_ids);
                                (id.clone(), format!(" id=\"{id}\"{attrs}"))
                            }
                        };
                        if !text.is_empty() {
                            headings.push((level, text.clone(), page, id, false));
                            draft.title.get_or_insert(text);
                        }
                        format!("<h{level}{attrs}>{}</h{level}>", &c[3])
                    });
                    draft.body.push_str(&html);
                } else {
                    draft.body.push_str(&html);
                }
                draft.body.push('\n');
            }
        }
    }
    drafts.retain(|d| !d.body.trim().is_empty());
    if drafts.is_empty() {
        drafts.push(Draft { body: "<p></p>".into(), title: None });
    }

    let count = drafts.len();
    let names: Vec<String> = (0..count).map(|n| book.free_href(&format!("{}part{:04}.xhtml", layout.dir, n + 1))).collect();
    // the page each anchor is on; an id given twice is kept only the first time
    let mut seen: HashSet<String> = HashSet::new();
    let mut where_id: HashMap<String, usize> = HashMap::new();
    for (n, draft) in drafts.iter_mut().enumerate() {
        if !draft.body.contains(" id=\"") {
            continue;
        }
        draft.body = ID_ATTR
            .replace_all(&draft.body, |c: &regex::Captures| {
                if seen.insert(c[1].to_string()) {
                    where_id.insert(c[1].to_string(), n);
                    c[0].to_string()
                } else {
                    String::new()
                }
            })
            .into_owned();
    }
    // the page of each heading once empty pages are left out
    let kept: Vec<usize> = headings.iter().map(|h| where_id.get(&h.3).copied().unwrap_or(h.2.min(count - 1))).collect();

    let css_href = layout.css.map(|css| book.add("style.css", "text/css", css.as_bytes().to_vec()));
    let lang = book.meta.language.clone();
    for (n, draft) in drafts.into_iter().enumerate() {
        let href = &names[n];
        let body = if draft.body.contains("href=\"#") {
            LOCAL_LINK
                .replace_all(&draft.body, |c: &regex::Captures| match where_id.get(&c[1]) {
                    Some(&p) if p == n => c[0].to_string(),
                    Some(&p) => format!(" href=\"{}#{}\"", relative(href, &names[p]), &c[1]),
                    // a link to nothing: left as text
                    None => String::new(),
                })
                .into_owned()
        } else {
            draft.body
        };
        let mut head = String::new();
        if let Some(css) = &css_href {
            head.push_str(&format!("<link rel=\"stylesheet\" type=\"text/css\" href=\"{}\"/>\n", relative(href, css)));
        }
        head.push_str(&layout.head);
        let title = draft.title.unwrap_or_else(|| book.meta.title.clone());
        let page = page_xhtml(&title, lang.as_deref(), &head, &format!("{}{}{}", layout.wrap.0, body, layout.wrap.1));
        let href = book.add(href, XHTML, page.into_bytes());
        book.spine.push(href);
    }

    // the table of contents, nested by level
    let mut entries: Vec<(u8, String, String)> = headings
        .into_iter()
        .zip(kept)
        .map(|((level, title, _, id, first), page)| {
            let href = if first && where_id.get(&id) == Some(&page) { names[page].clone() } else { format!("{}#{id}", names[page]) };
            (level, title, href)
        })
        .collect();
    if entries.len() < 2 && !layout.toc.is_empty() {
        entries = layout
            .toc
            .iter()
            .filter_map(|(level, title, id)| {
                let id = anchor(id);
                let page = *where_id.get(&id)?;
                Some((*level, title.clone(), format!("{}#{id}", names[page])))
            })
            .filter(|e| !e.1.trim().is_empty())
            .collect();
    }
    fn nest(entries: &[(u8, String, String)], i: &mut usize, parent: u8) -> Vec<Toc> {
        let mut out = Vec::new();
        while *i < entries.len() && entries[*i].0 > parent {
            let (level, title, href) = entries[*i].clone();
            *i += 1;
            let children = nest(entries, i, level);
            out.push(Toc { title, href, children });
        }
        out
    }
    let mut i = 0;
    book.toc = nest(&entries, &mut i, 0);

    add_cover_page(book, layout);
}

/// A page showing the cover first, when the book has a cover picture its pages do not show.
fn add_cover_page(book: &mut Book, layout: &Layout) {
    let Some(cover) = book.cover.clone() else { return };
    let name = cover.rsplit('/').next().unwrap_or(&cover).to_string();
    if book.pages().take(1).any(|(_, page)| page.contains(&name)) {
        return;
    }
    let href = book.free_href(&format!("{}cover.xhtml", layout.dir));
    let css = book.item("style.css").map(|_| format!("<link rel=\"stylesheet\" type=\"text/css\" href=\"{}\"/>\n", relative(&href, "style.css"))).unwrap_or_default();
    let body = format!("<div class=\"cover\"><img src=\"{}\" alt=\"\"/></div>", escape(&relative(&href, &cover)));
    let page = page_xhtml(&book.meta.title.clone(), book.meta.language.clone().as_deref(), &css, &body);
    let href = book.add(&href, XHTML, page.into_bytes());
    book.spine.insert(0, href);
}

pub(crate) fn page_xhtml(title: &str, lang: Option<&str>, head: &str, body: &str) -> String {
    let lang = lang.map(|l| format!(" xml:lang=\"{0}\" lang=\"{0}\"", escape(l))).unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<html xmlns=\"http://www.w3.org/1999/xhtml\"{lang}>\n<head>\n<meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\"/>\n<title>{}</title>\n{head}</head>\n<body>\n{body}</body>\n</html>\n",
        escape(title)
    )
}

/// An empty paragraph of the source, kept for the space it makes (one for several in a row).
pub(crate) const EMPTY: &str = "<p class=\"empty\">\u{a0}</p>";

/// Blocks as one piece of XHTML, for a table's cell or a note: headings as bold paragraphs.
pub(crate) fn join(blocks: Vec<Block>) -> String {
    blocks
        .into_iter()
        .map(|b| match b {
            Block::Heading { html, id, .. } => format!("<p{}><b>{html}</b></p>", id.map(|i| format!(" id=\"{}\"", anchor(&i))).unwrap_or_default()),
            Block::Html(html) if html == EMPTY => String::new(),
            Block::Html(html) => html,
            Block::Break => String::new(),
        })
        .collect()
}

/// The content of a cell or a list item: one plain paragraph is its text alone.
pub(crate) fn unwrap_paragraph(html: String) -> String {
    match html.strip_prefix("<p>").and_then(|i| i.strip_suffix("</p>")) {
        Some(text) if !text.contains("<p") => text.to_string(),
        _ => html,
    }
}

/// Nested lists from items `(depth, ordered, html)`: an item deeper than the one before opens a
/// list inside it.
pub(crate) fn nest_lists(items: &[(usize, bool, String)]) -> String {
    let mut out = String::new();
    // (depth, tag) of the open lists, each with an open <li>
    let mut open: Vec<(usize, &str)> = Vec::new();
    for (depth, ordered, html) in items {
        let tag = if *ordered { "ol" } else { "ul" };
        while open.last().is_some_and(|(d, _)| d > depth) {
            let (_, t) = open.pop().expect("a list");
            out.push_str(&format!("</li></{t}>"));
        }
        match open.last() {
            Some((d, t)) if d == depth => {
                if *t == tag {
                    out.push_str("</li>");
                } else {
                    out.push_str(&format!("</li></{t}>"));
                    open.pop();
                    out.push_str(&format!("<{tag}>"));
                    open.push((*depth, tag));
                }
            }
            _ => {
                out.push_str(&format!("<{tag}>"));
                open.push((*depth, tag));
            }
        }
        out.push_str("<li>");
        out.push_str(html);
    }
    while let Some((_, t)) = open.pop() {
        out.push_str(&format!("</li></{t}>"));
    }
    out
}

/// Run formatting, as it is in force.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Props {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub sup: bool,
    pub sub: bool,
    pub small_caps: bool,
    pub hidden: bool,
}

/// What the current paragraph's runs are written into: tags opened only when formatting
/// changes, so that consecutive runs with the same formatting make no tag soup.
#[derive(Default)]
pub(crate) struct Inline {
    pub out: String,
    open: Props,
    link: bool,
    /// whether it holds anything shown (text or a picture)
    pub shown: bool,
}

const FORMATS: [(&str, &str); 7] = [("b", "b"), ("i", "i"), ("u", "u"), ("s", "s"), ("sup", "sup"), ("sub", "sub"), ("span class=\"smallcaps\"", "span")];

fn flags(p: Props) -> [bool; 7] {
    [p.bold, p.italic, p.underline, p.strike, p.sup, p.sub, p.small_caps]
}

impl Inline {
    pub fn set(&mut self, props: Props) {
        let props = Props { hidden: false, ..props };
        if props == self.open {
            return;
        }
        // the tags nest in a fixed order: those before the first change stay open
        let (was, now) = (flags(self.open), flags(props));
        let keep = (0..FORMATS.len()).find(|i| was[*i] != now[*i]).unwrap_or(FORMATS.len());
        for i in (keep..FORMATS.len()).rev() {
            if was[i] {
                self.out.push_str(&format!("</{}>", FORMATS[i].1));
            }
        }
        for i in keep..FORMATS.len() {
            if now[i] {
                self.out.push_str(&format!("<{}>", FORMATS[i].0));
            }
        }
        self.open = props;
    }

    pub fn text(&mut self, props: Props, text: &str) {
        if text.is_empty() {
            return;
        }
        self.set(props);
        self.out.push_str(&escape(text));
        if !text.trim().is_empty() {
            self.shown = true;
        }
    }

    pub fn raw(&mut self, html: &str) {
        self.set(Props::default());
        self.out.push_str(html);
    }

    pub fn open_link(&mut self, href: &str) {
        if self.link {
            self.close_link();
        }
        self.raw(&format!("<a href=\"{}\">", escape(href)));
        self.link = true;
    }

    pub fn close_link(&mut self) {
        if self.link {
            self.raw("</a>");
            self.link = false;
        }
    }

    pub fn finish(&mut self) -> String {
        self.close_link();
        self.set(Props::default());
        self.shown = false;
        std::mem::take(&mut self.out)
    }
}

/// The link a HYPERLINK field makes: `HYPERLINK "http://…"` or `HYPERLINK \l "bookmark"`.
pub(crate) fn hyperlink_of(instr: &str) -> Option<String> {
    let rest = instr.strip_prefix("HYPERLINK")?.trim();
    let local = rest.contains("\\l");
    let quoted = rest.split('"').nth(1).map(str::to_string).or_else(|| rest.split_whitespace().find(|w| !w.starts_with('\\')).map(str::to_string))?;
    if local {
        Some(format!("#{}", anchor(&quoted)))
    } else if quoted.contains("://") || quoted.starts_with("mailto:") {
        Some(quoted)
    } else {
        None
    }
}

/// Bytes from base64 text (spaces and line breaks inside are skipped).
pub(crate) fn base64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for b in text.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => continue,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

/// Reads a zip into memory: entry name → bytes, within the limits of `convert::bounds`.
pub(crate) fn unzip(path: &Path) -> AppResult<HashMap<String, Vec<u8>>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?).map_err(failed)?;
    let mut unpacking = crate::convert::bounds::Unpacking::of(&mut zip, |_| true)?;
    let mut entries = HashMap::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(failed)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(failed)?.replace('\\', "/");
        entries.insert(name, unpacking.read(&mut entry)?);
    }
    Ok(entries)
}

/// Checks shared by the readers' tests: every page is well-formed XHTML and every link inside
/// the book reaches a file and an anchor that exist.
#[cfg(test)]
pub(crate) fn check_book(book: &Book) {
    use super::book::resolve;
    assert!(!book.meta.title.is_empty());
    let mut ids: HashMap<String, HashSet<String>> = HashMap::new();
    let mut docs = Vec::new();
    for href in &book.spine {
        let item = book.item(href).unwrap_or_else(|| panic!("{href} in the spine is missing"));
        let text = String::from_utf8(item.data.clone()).expect("UTF-8");
        let doc = roxmltree::Document::parse(&text).unwrap_or_else(|e| panic!("{href}: {e}\n{text}"));
        ids.insert(href.clone(), doc.descendants().filter_map(|n| n.attribute("id").map(str::to_string)).collect());
        docs.push((href.clone(), text));
    }
    for (href, text) in &docs {
        let doc = roxmltree::Document::parse(text).expect("parsed above");
        for node in doc.descendants().filter(|n| n.is_element()) {
            for name in ["href", "src"] {
                let Some(link) = node.attribute(name) else { continue };
                let Some((target, fragment)) = resolve(href, link) else { continue };
                assert!(book.item(&target).is_some(), "{href}: {link} leads nowhere");
                if let Some(f) = fragment {
                    assert!(ids.get(&target).is_some_and(|s| s.contains(&f)), "{href}: {link} has no anchor");
                }
            }
        }
    }
    fn toc(book: &Book, entries: &[Toc], ids: &HashMap<String, HashSet<String>>) {
        for e in entries {
            let (page, fragment) = e.href.split_once('#').map_or((e.href.as_str(), None), |(p, f)| (p, Some(f)));
            assert!(book.item(page).is_some(), "contents: {} leads nowhere", e.href);
            if let Some(f) = fragment {
                assert!(ids.get(page).is_some_and(|s| s.contains(f)), "contents: {} has no anchor", e.href);
            }
            toc(book, &e.children, ids);
        }
    }
    toc(book, &book.toc, &ids);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heading(level: u8, text: &str) -> Block {
        Block::Heading { level, html: escape(text), id: None }
    }

    #[test]
    fn cuts_pages_at_chapters_and_nests_the_contents() {
        let long = format!("<p>{}</p>", "word ".repeat(400));
        let blocks = vec![
            heading(1, "The Book"),
            heading(2, "Part One"),
            heading(3, "Chapter 1"),
            Block::Html(long.clone()),
            Block::Html("<p>See <a href=\"#n1\">the note</a> and <a href=\"#nowhere\">this</a>.</p>".into()),
            heading(3, "Chapter 2"),
            Block::Html(long.clone()),
            Block::Break,
            Block::Html("<div class=\"note\" id=\"n1\"><p>A note.</p></div>".into()),
        ];
        let mut book = Book::default();
        book.meta.title = "T".into();
        assemble(&mut book, blocks, &Layout::default());
        check_book(&book);
        assert_eq!(book.spine.len(), 3, "{:?}", book.spine);
        assert_eq!(book.toc.len(), 1);
        assert_eq!(book.toc[0].title, "The Book");
        assert_eq!(book.toc[0].children[0].title, "Part One");
        let chapters: Vec<&str> = book.toc[0].children[0].children.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(chapters, ["Chapter 1", "Chapter 2"]);
        assert_eq!(book.toc[0].children[0].children[1].href, "text/part0002.xhtml");
        let first = String::from_utf8(book.items.iter().find(|i| i.href == "text/part0001.xhtml").unwrap().data.clone()).unwrap();
        assert!(first.contains("href=\"part0003.xhtml#n1\""), "{first}");
        assert!(!first.contains("nowhere"));
    }

    #[test]
    fn finds_headings_inside_html_and_nests_lists() {
        let mut book = Book::default();
        book.meta.title = "T".into();
        assemble(&mut book, vec![Block::Html("<div><h2 class=\"c\">One</h2><p>a</p></div>".into()), Block::Html("<div><h2 id=\"two\">Two</h2></div>".into())], &Layout::default());
        check_book(&book);
        assert_eq!(book.toc.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
        let list = nest_lists(&[(0, false, "a".into()), (1, true, "b".into()), (1, true, "c".into()), (0, false, "d".into())]);
        assert_eq!(list, "<ul><li>a<ol><li>b</li><li>c</li></ol></li><li>d</li></ul>");
        assert!(roxmltree::Document::parse(&format!("<x>{list}</x>")).is_ok());
    }

    #[test]
    fn decodes_text_and_base64() {
        assert_eq!(base64("SGVs\nbG8="), b"Hello");
        assert_eq!(decode(b"caf\xe9", None), "café");
        assert_eq!(decode(&[0xcf, 0xf0, 0xe8, 0xe2, 0xe5, 0xf2], None), "Привет");
        assert_eq!(decode("\u{feff}é".as_bytes(), None), "é");
        assert_eq!(mend_xml("a & b&nbsp;c &amp; &foo;"), "a &amp; b\u{a0}c &amp; &amp;foo;");
        assert_eq!(anchor("12 a:b"), "x12_a_b");
    }
}
