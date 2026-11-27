//! MOBI 6 books (and PalmDOC): one long page of old, loose HTML, made into XHTML pages.
//!
//! Links point to byte positions in the text (`filepos="0001234"`): an anchor is put at each of
//! those places first, while the positions still hold. The HTML is then cleaned of what only a
//! Kindle reads (`<mbp:…>` tags, the guide), made well-formed by html5ever (`xhtml::to_xhtml`),
//! and cut into pages at each `<mbp:pagebreak>` (and where a page grows too long), the elements
//! open at the cut being closed and opened again. Pictures are records found by their number
//! (`recindex="00012"`), and the table of contents is the list of links on the page the guide
//! names "toc", nested by how far each link is indented, as calibre does.

use super::headers::{Codec, Header, NULL};
use super::{details, drop_unused, index, is_not_a_resource, text};
use crate::convert::book::{image_type, Book, Meta, Toc, XHTML};
use crate::convert::xhtml::to_xhtml;
use crate::error::AppResult;
use regex::Regex;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

/// A page longer than this is cut at the next paragraph, so readers do not lay out a whole book
/// at once.
const PAGE_LIMIT: usize = 200_000;
const STYLESHEET: &str = "styles/mobi.css";
/// How a Kindle shows MOBI 6 text: paragraphs indented, without space between them.
const CSS: &str = "blockquote { margin: 0em 0em 0em 2em; }\np { margin: 0em; text-indent: 1.5em; }\n.mbp_pagebreak { page-break-after: always; margin: 0; display: block; }\n";
const MARKER: &str = "mbp_pagebreak";

static FILEPOS: LazyLock<regex::bytes::Regex> = LazyLock::new(|| regex::bytes::Regex::new(r#"(?i)<[^<>]+filepos=['"]?(\d+)[^<>]*>"#).expect("a pattern"));
static ANCHOR_IN_ENTITY: LazyLock<regex::bytes::Regex> =
    LazyLock::new(|| regex::bytes::Regex::new(r#"&([a-zA-Z0-9#]{0,10})(<a id="filepos\d+"></a>)([a-zA-Z0-9#]{0,10});"#).expect("a pattern"));
static PAGE_BREAK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)<\s*/?\s*mbp:pagebreak((?:\s+[^/>]*)?)/?\s*>\s*(?:<\s*/?\s*mbp:pagebreak\s*/?\s*>)*"#).expect("a pattern"));
static SPACED_PREFIX_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"</?[a-zA-Z]+:\s+[^>]*>"#).expect("a pattern"));
static PREFIX_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"</?\s*[a-zA-Z]+:[a-zA-Z0-9_.-]+(?:\s[^>]*)?/?>"#).expect("a pattern"));
static XML_DECL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<\?xml[^>]*>"#).expect("a pattern"));
static EMPTY_SPACER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<div height="0(?:pt|px|ex|em|%)?"></div>"#).expect("a pattern"));
static BROKEN_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"</([a-zA-Z]+)<"#).expect("a pattern"));
static GUIDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)<guide\b[^>]*>(.*?)</guide\s*>"#).expect("a pattern"));
static METADATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)<(?:x-)?metadata\b[^>]*>(.*?)</(?:x-)?metadata\s*>|<ncx\b.*?</ncx\s*>"#).expect("a pattern"));
static REFERENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)<reference\b([^>]*)>"#).expect("a pattern"));
static ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)([a-z_:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>"']+))"#).expect("a pattern"));
static HREF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#" href="([^"]*)""#).expect("a pattern"));
static UNIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^\s*(-?[0-9]*\.?[0-9]+)\s*(%|px|in|pt|em|ex|en|pc|mm|cm|rem|q)?"#).expect("a pattern"));

fn find(hay: &[u8], b: u8, from: usize) -> Option<usize> {
    hay.get(from..)?.iter().position(|&c| c == b).map(|p| p + from)
}

/// An anchor at each position links point to: an `<a id="fileposN">` there, or, when the position
/// falls inside a tag, that tag given a `filepos-id` (made its id later).
fn add_anchors(html: &[u8], positions: &BTreeSet<usize>) -> Vec<u8> {
    let mut out = Vec::with_capacity(html.len() + positions.len() * 32);
    let mut pos = 0;
    for &target in positions {
        if target == 0 {
            continue;
        }
        let mut end = target;
        let mut anchor = format!("<a id=\"filepos{target}\"></a>");
        let (l, r) = (find(html, b'<', end), find(html, b'>', end));
        if let Some(r) = r
            && l.is_none_or(|l| r < l || l == end) {
                let p = html[..(end + 1).min(html.len())].iter().rposition(|&c| c == b'<');
                let opening = p.is_some_and(|p| {
                    let tag = &html[p..r];
                    let closing = tag.get(1..).is_some_and(|t| t.iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'/'));
                    !closing && !html[p..=r].ends_with(b"/>")
                });
                if pos < end && opening {
                    anchor = format!(" filepos-id=\"filepos{target}\"");
                    end = r;
                } else {
                    end = r + 1;
                }
            }
        let end = end.clamp(pos, html.len().max(pos));
        out.extend_from_slice(&html[pos.min(html.len())..end.min(html.len())]);
        out.extend_from_slice(anchor.as_bytes());
        pos = end;
    }
    out.extend_from_slice(html.get(pos..).unwrap_or_default());
    // an anchor put inside an entity (`&am<a…></a>p;`) goes after it
    ANCHOR_IN_ENTITY.replace_all(&out, &b"&$1$3;$2"[..]).into_owned()
}

/// The attributes of a tag written in loose HTML.
fn loose_attrs(text: &str) -> HashMap<String, String> {
    ATTR.captures_iter(text)
        .map(|c| (c[1].to_lowercase(), c.get(2).or(c.get(3)).or(c.get(4)).map_or("", |m| m.as_str()).to_string()))
        .collect()
}

/// A length in points, the way calibre measures MOBI indents (a font of 500, 166 dpi).
fn points(value: &str) -> f64 {
    if let Ok(v) = value.trim().parse::<f64>() {
        return v * 72.0 / 166.0;
    }
    let Some(c) = UNIT.captures(value) else { return 0.0 };
    let v: f64 = c[1].parse().unwrap_or(0.0);
    match c.get(2).map_or("", |m| m.as_str()) {
        "%" => v / 100.0 * 12.0,
        "px" => v * 72.0 / 166.0,
        "in" => v * 72.0,
        "pt" => v,
        "em" => v * 500.0,
        "ex" | "en" => v * 250.0,
        "pc" => v * 12.0,
        "mm" => v * 2.834_645_669_3,
        "cm" => v * 28.346_456_693,
        "rem" => v * 12.0,
        "q" => v * 0.708_661_417_325,
        _ => 0.0,
    }
}

/// A start tag of well-formed XHTML, as `to_xhtml` writes it.
struct Tag {
    name: String,
    attrs: Vec<(String, String)>,
    closed: bool,
}

impl Tag {
    fn parse(raw: &str) -> Tag {
        let closed = raw.ends_with("/>");
        let inner = raw.trim_start_matches('<').trim_end_matches('>').trim_end_matches('/');
        let (name, mut rest) = inner.split_once(' ').unwrap_or((inner, ""));
        let mut attrs = Vec::new();
        while let Some(eq) = rest.find("=\"") {
            let key = rest[..eq].trim().to_string();
            let after = &rest[eq + 2..];
            let Some(close) = after.find('"') else { break };
            attrs.push((key, after[..close].to_string()));
            rest = &after[close + 1..];
        }
        Tag { name: name.to_string(), attrs, closed }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    fn take(&mut self, key: &str) -> Option<String> {
        let at = self.attrs.iter().position(|(k, _)| k == key)?;
        Some(self.attrs.remove(at).1)
    }

    fn set(&mut self, key: &str, value: String) {
        match self.attrs.iter_mut().find(|(k, _)| k == key) {
            Some(a) => a.1 = value,
            None => self.attrs.push((key.to_string(), value)),
        }
    }

    fn write(&self, out: &mut String, without_id: bool) {
        out.push('<');
        out.push_str(&self.name);
        for (k, v) in &self.attrs {
            if without_id && (k == "id" || k == "name") {
                continue;
            }
            out.push_str(&format!(" {k}=\"{v}\""));
        }
        out.push_str(if self.closed { "/>" } else { ">" });
    }
}

struct Open {
    /// The tag as it is opened again on the next page (without its id).
    reopen: String,
    name: String,
    /// The indent it gives, for the table of contents.
    indent: f64,
    marker: bool,
}

/// A link of the table of contents page, being read.
struct TocLink {
    href: String,
    text: String,
    indent: i64,
}

/// Cuts the body of the book into pages, and gathers what links and the contents need.
struct Pages<'a> {
    images: &'a HashMap<usize, String>,
    pages: Vec<String>,
    page: String,
    content: bool,
    stack: Vec<Open>,
    /// Ids, and the page each is on.
    ids: HashMap<String, usize>,
    fileposes: Vec<(usize, String)>,
    toc_target: Option<String>,
    toc_reached: bool,
    toc_done: bool,
    toc: Vec<TocLink>,
    link: Option<TocLink>,
}

const BLOCKS: [&str; 13] = ["p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "table", "ul", "ol", "dl"];

impl Pages<'_> {
    fn cut(&mut self) {
        if !self.content {
            return;
        }
        for open in self.stack.iter().rev().filter(|o| !o.marker) {
            self.page.push_str(&format!("</{}>", open.name));
        }
        self.pages.push(std::mem::take(&mut self.page));
        for open in self.stack.iter().filter(|o| !o.marker) {
            self.page.push_str(&open.reopen);
        }
        self.content = false;
    }

    fn text(&mut self, text: &str) {
        if !text.trim().is_empty() {
            self.content = true;
        }
        if let Some(link) = &mut self.link {
            link.text.push_str(text);
        }
        self.page.push_str(text);
    }

    fn end(&mut self, name: &str) {
        let Some(open) = self.stack.pop() else { return };
        if open.marker {
            return;
        }
        self.page.push_str(&format!("</{name}>"));
        if name == "a"
            && let Some(link) = self.link.take() {
                self.toc.push(link);
            }
    }

    fn start(&mut self, raw: &str) {
        let mut tag = Tag::parse(raw);
        if tag.name == "div" && tag.get("class") == Some(MARKER) {
            if self.toc_reached && !self.toc.is_empty() {
                self.toc_done = true;
            }
            self.cut();
            if !tag.closed {
                self.stack.push(Open { reopen: String::new(), name: tag.name, indent: 0.0, marker: true });
            }
            return;
        }
        let depth = self.stack.iter().filter(|o| !o.marker).count();
        if BLOCKS.contains(&tag.name.as_str()) && ((self.page.len() > PAGE_LIMIT && depth <= 1) || self.page.len() > 2 * PAGE_LIMIT) {
            self.cut();
        }

        // the indent this element gives, before its old attributes become styles
        let mut indent = match tag.name.as_str() {
            "p" => 750.0,
            "blockquote" => 1000.0,
            _ => 0.0,
        };
        let mut styles: Vec<String> = Vec::new();
        let boxy = matches!(tag.name.as_str(), "table" | "td" | "tr" | "th" | "img");
        if let Some(width) = tag.get("width").map(str::to_string).filter(|_| !boxy) {
            tag.take("width");
            let width = width.trim().to_string();
            if width.chars().any(|c| c.is_ascii_digit()) {
                let unit = if width.ends_with(|c: char| c.is_ascii_digit()) { format!("{width}px") } else { width.clone() };
                styles.push(format!("text-indent: {unit}"));
                let ti = points(&unit);
                let lm = if let Some(positive) = unit.strip_prefix('-') {
                    styles.push(format!("margin-left: {positive}"));
                    points(positive)
                } else if tag.name == "blockquote" {
                    1000.0
                } else {
                    0.0
                };
                indent = lm + ti;
            }
        }
        if let Some(height) = tag.get("height").map(str::to_string).filter(|_| !boxy) {
            tag.take("height");
            let height = height.trim();
            if height.chars().any(|c| c.is_ascii_digit()) {
                let unit = if height.ends_with(|c: char| c.is_ascii_digit()) { format!("{height}px") } else { height.to_string() };
                styles.push(format!("margin-top: {unit}"));
            }
        }
        if let Some(align) = tag.take("align").map(|a| a.trim().to_lowercase()).filter(|a| !a.is_empty()) {
            styles.push(if align == "baseline" { format!("vertical-align: {align}") } else { format!("text-align: {align}") });
        }
        if (!boxy || tag.name == "img")
            && let Some(color) = tag.take("color") {
                styles.push(format!("color: {color}"));
            }
        if let Some(color) = tag.take("bgcolor") {
            styles.push(format!("background-color: {color}"));
        }
        if !styles.is_empty() {
            let style = match tag.take("style").filter(|s| !s.trim().is_empty()) {
                Some(s) => format!("{}; {}", s.trim().trim_end_matches(';'), styles.join("; ")),
                None => styles.join("; "),
            };
            tag.set("style", style);
        }

        // anchors and links
        let mut extra_anchor: Option<String> = None;
        if let Some(id) = tag.take("filepos-id") {
            if tag.get("id").is_none() {
                tag.set("id", id);
            } else {
                extra_anchor = Some(id);
            }
        }
        if let Some(filepos) = tag.take("filepos")
            && let (Ok(n), None) = (filepos.trim().parse::<usize>(), tag.get("href")) {
                tag.set("href", format!("#filepos{n}"));
            }
        if tag.name == "a" && tag.get("id").is_none()
            && let Some(name) = tag.get("name").map(str::to_string) {
                tag.set("id", name);
            }
        if let Some(id) = tag.get("id").map(str::to_string) {
            if self.ids.contains_key(&id) {
                tag.take("id");
            } else {
                self.note_id(&id);
            }
            if self.toc_target.as_deref() == Some(id.as_str()) {
                self.toc_reached = true;
            }
        }
        if tag.get("name").is_some() {
            tag.take("name");
        }

        if tag.name == "img" {
            let mut recindex = None;
            for key in ["lowrecindex", "recindex", "hirecindex"] {
                if let Some(v) = tag.take(key).filter(|v| !v.trim().is_empty()) {
                    recindex = Some(v);
                }
            }
            let src = recindex.and_then(|r| r.trim().parse::<usize>().ok()).and_then(|n| self.images.get(&n));
            let Some(src) = src else {
                // a picture that is not in the book
                return;
            };
            tag.set("src", format!("../{src}"));
            if tag.get("alt").is_none() {
                tag.set("alt", String::new());
            }
            for key in ["width", "height"] {
                if let Some(v) = tag.get(key).map(str::to_string) {
                    if let Some(em) = v.to_lowercase().strip_suffix("em") {
                        match em.trim().parse::<f64>() {
                            Ok(n) => tag.set(key, format!("{}px", (n * 16.0 * (168.451 / 72.0)) as i64)),
                            Err(_) => drop(tag.take(key)),
                        }
                    } else if v.ends_with('%') {
                        tag.take(key);
                    }
                }
            }
            self.content = true;
        }
        if matches!(tag.name.as_str(), "img" | "hr" | "svg" | "table") {
            self.content = true;
        }

        if let Some(id) = &extra_anchor
            && tag.closed {
                self.page.push_str(&format!("<a id=\"{id}\"></a>"));
            }
        tag.write(&mut self.page, false);
        if let Some(id) = extra_anchor.filter(|_| !tag.closed) {
            self.page.push_str(&format!("<a id=\"{id}\"></a>"));
        }

        let indent_here = indent + self.stack.iter().map(|o| o.indent).sum::<f64>();
        if self.toc_reached && !self.toc_done && tag.name == "a" && !tag.closed
            && let Some(href) = tag.get("href").filter(|h| h.starts_with('#') && h.len() > 1) {
                self.link = Some(TocLink { href: href.to_string(), text: String::new(), indent: indent_here as i64 });
            }
        if !tag.closed {
            let mut reopen = String::new();
            tag.write(&mut reopen, true);
            self.stack.push(Open { reopen, name: tag.name, indent, marker: false });
        }
    }

    fn note_id(&mut self, id: &str) {
        let page = self.pages.len();
        self.ids.insert(id.to_string(), page);
        if let Some(n) = id.strip_prefix("filepos").and_then(|n| n.parse::<usize>().ok()) {
            self.fileposes.push((n, id.to_string()));
        }
    }

    /// Reads the body of the XHTML `to_xhtml` made.
    fn run(&mut self, body: &str) {
        let mut rest = body;
        while let Some(lt) = rest.find('<') {
            if lt > 0 {
                self.text(&rest[..lt]);
            }
            let Some(gt) = rest[lt..].find('>') else { break };
            let raw = &rest[lt..lt + gt + 1];
            if let Some(name) = raw.strip_prefix("</") {
                self.end(name.trim_end_matches('>').trim());
            } else {
                self.start(raw);
            }
            rest = &rest[lt + gt + 1..];
        }
        if !rest.is_empty() {
            self.text(rest);
        }
        while let Some(open) = self.stack.pop() {
            if !open.marker {
                self.page.push_str(&format!("</{}>", open.name));
            }
        }
        if self.content || self.pages.is_empty() {
            self.pages.push(std::mem::take(&mut self.page));
        }
    }
}

fn page_href(n: usize) -> String {
    format!("text/part{n:04}.xhtml")
}

/// Nests the contents page's links by their indent, when there are 2 to 6 indents (calibre's
/// rule).
fn nest(entries: Vec<(String, String, i64)>) -> Vec<Toc> {
    let mut indents: Vec<i64> = entries.iter().map(|e| e.2).collect::<BTreeSet<_>>().into_iter().collect();
    if indents.len() > 6 || indents.len() < 2 {
        indents = vec![];
    }
    // entries as a tree of indices: (level, parent)
    let mut toc: Vec<Toc> = Vec::new();
    // the path of indices to the last entry found at each level
    let mut last: Vec<Option<Vec<usize>>> = vec![None; indents.len().max(1)];
    for (title, href, indent) in entries {
        let entry = Toc { title, href, children: Vec::new() };
        let level = indents.iter().position(|&i| i == indent).unwrap_or(0);
        let parent = last[..level].iter().rev().find_map(|p| p.clone());
        let path = match parent {
            None => {
                toc.push(entry);
                vec![toc.len() - 1]
            }
            Some(path) => {
                let mut node = &mut toc[path[0]];
                for &i in &path[1..] {
                    node = &mut node.children[i];
                }
                node.children.push(entry);
                let mut p = path.clone();
                p.push(node.children.len() - 1);
                p
            }
        };
        last[level] = Some(path);
    }
    toc
}

/// Entries with their parent's index made a tree, as KF8 and MOBI indexes give them.
pub(super) fn tree(entries: Vec<(String, String, Option<usize>)>) -> Vec<Toc> {
    let n = entries.len();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut roots = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        match e.2 {
            Some(p) if p < n && p != i => children[p].push(i),
            _ => roots.push(i),
        }
    }
    fn build(i: usize, entries: &[(String, String, Option<usize>)], children: &[Vec<usize>], seen: &mut HashSet<usize>) -> Option<Toc> {
        if !seen.insert(i) {
            return None;
        }
        let kids = children[i].iter().filter_map(|&c| build(c, entries, children, seen)).collect();
        Some(Toc { title: entries[i].0.clone(), href: entries[i].1.clone(), children: kids })
    }
    let mut seen = HashSet::new();
    let mut toc: Vec<Toc> = roots.iter().filter_map(|&r| build(r, &entries, &children, &mut seen)).collect();
    // entries whose parents loop: kept at the top
    for i in 0..n {
        if !seen.contains(&i)
            && let Some(t) = build(i, &entries, &children, &mut seen) {
                toc.push(t);
            }
    }
    toc
}

pub fn read(records: &[&[u8]], header: &Header, pdb_name: &str) -> AppResult<Book> {
    let mut raw = text(records, header, 0)?;
    if raw.last() == Some(&b'#') {
        raw.pop();
    }
    let has_html = String::from_utf8_lossy(&raw[..raw.len().min(300)]).to_lowercase().contains("<html");
    if header.ancient && !has_html {
        let mut spaced = Vec::with_capacity(raw.len() + raw.len() / 50);
        let mut i = 0;
        while i < raw.len() {
            if raw[i] == b'\r' && raw.get(i + 1) == Some(&b' ') {
                spaced.extend_from_slice(b"\n\n");
            } else {
                spaced.push(raw[i]);
            }
            i += 1;
        }
        raw = spaced;
    }
    let cp1252 = header.codec == Codec::Cp1252;
    raw.retain(|&b| b != 0 && !(cp1252 && (b == 0x1E || b == 0x02)));

    // an anchor wherever a link or the index points
    let ncx = index::read_ncx(records, header.ncx, header.codec);
    let mut positions: BTreeSet<usize> = FILEPOS.captures_iter(&raw).filter_map(|c| std::str::from_utf8(&c[1]).ok()?.parse().ok()).collect();
    positions.extend(ncx.iter().filter_map(|e| e.pos).map(|p| p as usize));
    let anchored = add_anchors(&raw, &positions);
    drop(raw);

    let mut html = header.codec.decode(&anchored);
    drop(anchored);
    html.retain(|c| c != '\u{FFFD}' && c != '\u{FEFF}');
    let mut html = html.replace("</</", "</");
    html = BROKEN_END.replace_all(&html, "</$1><").into_owned();
    html = SPACED_PREFIX_TAG.replace_all(&html, "").into_owned();
    html = XML_DECL.replace_all(&html, "").into_owned();

    // the guide (where the contents are) and details written in the HTML, then taken out
    let mut toc_target: Option<String> = None;
    let mut cover_ref: Option<String> = None;
    for guide in GUIDE.captures_iter(&html) {
        for reference in REFERENCE.captures_iter(&guide[1]) {
            let attrs = loose_attrs(&reference[1]);
            let target = attrs.get("filepos").and_then(|f| f.trim().parse::<usize>().ok()).map(|n| format!("filepos{n}")).or_else(|| attrs.get("href").and_then(|h| h.strip_prefix('#')).map(str::to_string));
            let kind = attrs.get("type").map(|t| t.to_lowercase()).unwrap_or_default();
            if kind == "toc" && toc_target.is_none() {
                toc_target = target;
            } else if kind.contains("cover") {
                cover_ref = target;
            }
        }
    }
    let embedded = if header.exth.is_none() { METADATA.captures(&html).and_then(|c| c.get(1)).map(|m| m.as_str().to_string()) } else { None };
    html = GUIDE.replace_all(&html, "").into_owned();
    html = METADATA.replace_all(&html, "").into_owned();

    html = PAGE_BREAK
        .replace_all(&html, |c: &regex::Captures| {
            let anchor = loose_attrs(&c[1]).get("filepos-id").map(|id| format!("<a id=\"{id}\"></a>")).unwrap_or_default();
            format!("<div class=\"{MARKER}\"></div>{anchor}")
        })
        .into_owned();
    html = EMPTY_SPACER.replace_all(&html, "").into_owned();
    if header.ancient && !has_html {
        html = format!("<html><p>{}</html>", html.replace("\n\n", "<p>"));
    }
    html = html.replace("\r\n", "\n").replace("<mbp: ", "<mbp:");
    // what only a Kindle reads (<mbp:nu>, <mbp:section>, <o:p>…): the tags go, their text stays
    html = PREFIX_TAG.replace_all(&html, "").into_owned();

    // pictures: the records after the text, numbered from 1 as recindex counts them
    let mut book = Book::default();
    let mut images: HashMap<usize, String> = HashMap::new();
    let mut taken: HashSet<usize> = (0..=header.text_records).collect();
    if let Some((huff, count)) = header.huff {
        taken.extend(huff..huff + count);
    }
    let start = if header.first_image == NULL || header.first_image as usize > records.len() { 0 } else { header.first_image as usize };
    let mut number = 0;
    for (i, data) in records.iter().enumerate().skip(start) {
        if taken.contains(&i) {
            continue;
        }
        number += 1;
        if is_not_a_resource(data) {
            continue;
        }
        if let Some((media, ext)) = image_type(data).filter(|(m, _)| *m != "image/svg+xml" && *m != "image/webp") {
            let href = book.add(&format!("images/{number:05}.{ext}"), media, data.to_vec());
            images.insert(number, href);
        }
    }

    let mut meta = details(header, None, pdb_name);
    if let Some(embedded) = &embedded {
        read_embedded(embedded, &mut meta);
    }
    let lang = meta.language.clone();
    let xhtml = to_xhtml(&html, &meta.title, lang.as_deref());
    drop(html);
    let body_at = xhtml.find("<body").unwrap_or(0);
    let body_open_end = xhtml[body_at..].find('>').map_or(body_at, |e| body_at + e + 1);
    let body_close = xhtml.rfind("</body>").unwrap_or(xhtml.len()).max(body_open_end);
    let head = xhtml[..body_at].replacen("</head>", &format!("<link rel=\"stylesheet\" type=\"text/css\" href=\"../{STYLESHEET}\"/>\n</head>"), 1);
    let body_tag = &xhtml[body_at..body_open_end];

    let mut pages = Pages {
        images: &images,
        pages: Vec::new(),
        page: String::new(),
        content: false,
        stack: Vec::new(),
        ids: HashMap::new(),
        fileposes: Vec::new(),
        toc_target,
        toc_reached: false,
        toc_done: false,
        toc: Vec::new(),
        link: None,
    };
    pages.run(&xhtml[body_open_end..body_close]);
    let Pages { pages: bodies, ids, mut fileposes, toc: toc_links, .. } = pages;
    fileposes.sort();

    // where a link to a place lands: its page and anchor
    let target = |fragment: &str| -> Option<(usize, Option<String>)> {
        if let Some(&page) = ids.get(fragment) {
            return Some((page, Some(fragment.to_string())));
        }
        let n = fragment.strip_prefix("filepos")?.parse::<usize>().ok()?;
        // a place without its anchor: the last anchor before it, else the start
        match fileposes.iter().rev().find(|(p, _)| *p <= n) {
            Some((_, id)) => Some((ids[id], Some(id.clone()))),
            None => Some((0, None)),
        }
    };
    for (n, body) in bodies.iter().enumerate() {
        let body = HREF.replace_all(body, |c: &regex::Captures| {
            let href = &c[1];
            if href.contains("://") || href.starts_with("mailto:") {
                return c[0].to_string();
            }
            match href.strip_prefix('#').and_then(&target) {
                Some((page, fragment)) => {
                    let file = if page == n { String::new() } else { page_href(page).trim_start_matches("text/").to_string() };
                    match fragment {
                        Some(f) => format!(" href=\"{file}#{f}\""),
                        None => format!(" href=\"{}\"", &page_href(page)["text/".len()..]),
                    }
                }
                // a link to a file that is not in the book
                None => String::new(),
            }
        });
        let page = format!("{head}{body_tag}{body}</body>\n</html>\n");
        let href = book.add(&page_href(n), XHTML, page.into_bytes());
        book.spine.push(href);
    }
    book.add(STYLESHEET, "text/css", CSS.as_bytes().to_vec());

    // the table of contents: the links of the contents page, else the book's index
    let full = |fragment: &str| target(fragment).map(|(page, f)| f.map_or(page_href(page), |f| format!("{}#{f}", page_href(page))));
    let entries: Vec<(String, String, i64)> =
        toc_links.into_iter().filter_map(|l| Some((html_escape::decode_html_entities(&l.text.split_whitespace().collect::<Vec<_>>().join(" ")).into_owned(), full(&l.href[1..])?, l.indent))).collect();
    book.toc = nest(entries);
    if book.toc.is_empty() {
        let entries = ncx.iter().map(|e| (e.text.clone(), e.pos.and_then(|p| full(&format!("filepos{p}"))).unwrap_or_else(|| page_href(0)), e.parent)).collect();
        book.toc = tree(entries);
    }

    // the cover: the EXTH says which picture, else the guide's cover, else the first picture
    let exth_cover = header.exth.as_ref().and_then(|e| e.cover_offset).and_then(|c| images.get(&(c as usize + 1)));
    let guide_cover = cover_ref.and_then(|r| target(&r)).and_then(|(page, _)| {
        let text = String::from_utf8_lossy(&book.item(&page_href(page))?.data).into_owned();
        images.values().find(|h| text.contains(h.as_str())).cloned()
    });
    // (calibre takes the first picture only when it is a JPEG)
    book.cover = exth_cover.cloned().or(guide_cover).or_else(|| images.get(&1).filter(|h| h.ends_with(".jpg")).cloned());
    book.meta = meta;
    drop_unused(&mut book);
    Ok(book)
}

/// Details written in the HTML of old MOBI files without an EXTH block (`<dc:Title>`…).
fn read_embedded(metadata: &str, meta: &mut Meta) {
    let field = |name: &str| -> Vec<String> {
        Regex::new(&format!(r"(?is)<dc:{name}\b[^>]*>(.*?)</dc:{name}\s*>"))
            .map(|re| re.captures_iter(metadata).map(|c| html_escape::decode_html_entities(c[1].trim()).into_owned()).filter(|v| !v.is_empty()).collect())
            .unwrap_or_default()
    };
    if let Some(title) = field("title").into_iter().next() {
        meta.title = title;
    }
    let authors = field("creator");
    if !authors.is_empty() {
        meta.authors = authors;
    }
    meta.publisher = meta.publisher.take().or_else(|| field("publisher").into_iter().next());
    meta.description = meta.description.take().or_else(|| field("description").into_iter().next());
    meta.published = meta.published.take().or_else(|| field("date").into_iter().next());
    if meta.language.is_none() {
        meta.language = field("language").into_iter().next().and_then(|l| super::headers::canonical_language(&l));
    }
    if meta.isbn.is_none() {
        meta.isbn = field("identifier").iter().find_map(|i| super::headers::check_isbn(i));
    }
    let subjects = field("subject");
    if meta.tags.is_empty() {
        meta.tags = subjects;
    }
}
