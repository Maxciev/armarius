//! Word documents (`.docx`): a zip of XML parts, the text in `word/document.xml`, its styles in
//! `styles.xml`, its lists in `numbering.xml`, its notes in `footnotes.xml` and `endnotes.xml`,
//! its pictures under `word/media/`, the links between them in `_rels/*.rels`.
//!
//! Paragraphs keep their alignment and their runs' bold, italic, underline, strike-through,
//! raised and lowered text and small capitals (with styles followed through `basedOn`).
//! Paragraphs styled as headings (by name, "heading 1"…, or outline level) become the book's
//! headings and its table of contents; a document without them gives its own table of contents
//! (Word's TOC field), when it has one. Page and section breaks start new pages, lists become
//! lists, tables tables, and each footnote or endnote is reached from its number and leads back.

use super::{BASE_CSS, Block, EMPTY, Inline, Layout, Props, anchor, assemble, failed, finish_meta, from_page, hyperlink_of, join, parse_xml, text_of, unwrap_paragraph, unzip};
use crate::convert::book::{Book, dir_of, escape, image_type, normalize};
use crate::error::AppResult;
use regex::Regex;
use roxmltree::{Document, Node};
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

const CSS: &str = "span.smallcaps { font-variant: small-caps; }
div.note p { margin: 0.2em 0; }
";

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

static HEADING_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:heading|titre|überschrift|título|titulo|titolo|kop|nagłówek|заголовок|rubrik|otsikko|overskrift)\s*([1-6])$").expect("a pattern"));
static TOC_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:toc|table des matières|tdm|verzeichnis|inhaltsverzeichnis)\s*([1-9])$").expect("a pattern"));

/// Run formatting as a style or a run gives it: only what it says.
#[derive(Clone, Copy, Debug, Default)]
struct Partial {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    sup: Option<bool>,
    sub: Option<bool>,
    small_caps: Option<bool>,
    hidden: Option<bool>,
}

impl Partial {
    fn over(self, under: Partial) -> Partial {
        Partial {
            bold: self.bold.or(under.bold),
            italic: self.italic.or(under.italic),
            underline: self.underline.or(under.underline),
            strike: self.strike.or(under.strike),
            sup: self.sup.or(under.sup),
            sub: self.sub.or(under.sub),
            small_caps: self.small_caps.or(under.small_caps),
            hidden: self.hidden.or(under.hidden),
        }
    }

    fn props(self) -> Props {
        Props {
            bold: self.bold.unwrap_or(false),
            italic: self.italic.unwrap_or(false),
            underline: self.underline.unwrap_or(false),
            strike: self.strike.unwrap_or(false),
            sup: self.sup.unwrap_or(false),
            sub: self.sub.unwrap_or(false),
            small_caps: self.small_caps.unwrap_or(false),
            hidden: self.hidden.unwrap_or(false),
        }
    }
}

fn w<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| n.tag_name().name() == name)
}

/// An attribute of the Word namespace (`w:val`), or one without namespace.
fn val<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes().find(|a| a.name() == name && (a.namespace() == Some(W) || a.namespace().is_none())).map(|a| a.value())
}

/// A toggle such as `<w:b/>`, `<w:b w:val="0"/>`, `<w:b w:val="off"/>`.
fn on(node: Node) -> bool {
    !matches!(val(node, "val"), Some("0" | "false" | "off" | "none"))
}

fn read_rpr(rpr: Node) -> Partial {
    let mut p = Partial::default();
    for n in rpr.children().filter(|n| n.is_element()) {
        match n.tag_name().name() {
            "b" => p.bold = Some(on(n)),
            "i" => p.italic = Some(on(n)),
            "u" => p.underline = Some(on(n)),
            "strike" | "dstrike" => p.strike = Some(on(n)),
            "smallCaps" => p.small_caps = Some(on(n)),
            "vanish" => p.hidden = Some(on(n)),
            "vertAlign" => {
                let v = val(n, "val").unwrap_or("");
                p.sup = Some(v == "superscript");
                p.sub = Some(v == "subscript");
            }
            _ => {}
        }
    }
    p
}

#[derive(Clone, Debug, Default)]
struct Style {
    name: String,
    based_on: Option<String>,
    outline: Option<u8>,
    run: Partial,
    align: Option<String>,
    num: Option<(String, usize)>,
    page_break_before: Option<bool>,
}

/// A paragraph style followed through its `basedOn`s.
#[derive(Clone, Debug, Default)]
struct Resolved {
    heading: Option<u8>,
    toc_level: Option<u8>,
    run: Partial,
    align: Option<String>,
    num: Option<(String, usize)>,
    page_break_before: bool,
}

struct Styles {
    styles: HashMap<String, Style>,
    resolved: HashMap<String, Resolved>,
    default_run: Partial,
    language: Option<String>,
}

impl Styles {
    fn read(xml: Option<&str>) -> Styles {
        let mut styles = Styles { styles: HashMap::new(), resolved: HashMap::new(), default_run: Partial::default(), language: None };
        let Some(Ok(doc)) = xml.map(parse_xml) else { return styles };
        if let Some(defaults) = doc.descendants().find(|n| n.tag_name().name() == "rPrDefault")
            && let Some(rpr) = w(defaults, "rPr")
        {
            styles.default_run = read_rpr(rpr);
            styles.language = w(rpr, "lang").and_then(|l| val(l, "val")).map(str::to_string);
        }
        for s in doc.root_element().children().filter(|n| n.tag_name().name() == "style") {
            let Some(id) = val(s, "styleId") else { continue };
            let ppr = w(s, "pPr");
            let style = Style {
                name: w(s, "name").and_then(|n| val(n, "val")).unwrap_or("").to_string(),
                based_on: w(s, "basedOn").and_then(|n| val(n, "val")).map(str::to_string),
                outline: ppr.and_then(|p| w(p, "outlineLvl")).and_then(|o| val(o, "val")).and_then(|v| v.parse().ok()),
                run: w(s, "rPr").map(read_rpr).unwrap_or_default(),
                align: ppr.and_then(|p| w(p, "jc")).and_then(|j| val(j, "val")).map(str::to_string),
                num: ppr.and_then(|p| w(p, "numPr")).and_then(num_pr),
                page_break_before: ppr.and_then(|p| w(p, "pageBreakBefore")).map(on),
            };
            styles.styles.insert(id.to_string(), style);
        }
        styles
    }

    fn get(&mut self, id: &str) -> Resolved {
        if let Some(r) = self.resolved.get(id) {
            return r.clone();
        }
        let mut chain: Vec<Style> = Vec::new();
        let mut visited: Vec<String> = Vec::new();
        let mut at = Some(id.to_string());
        while let Some(i) = at.take() {
            // a style based on itself, through others, is followed once
            if visited.contains(&i) {
                break;
            }
            let Some(s) = self.styles.get(&i) else { break };
            at = s.based_on.clone();
            chain.push(s.clone());
            visited.push(i);
        }
        let mut r = Resolved::default();
        // the first in the chain says what it says; the ones it is based on fill the rest
        let mut outline = None;
        let mut page_break = None;
        for s in &chain {
            r.run = r.run.over(s.run);
            r.align = r.align.or_else(|| s.align.clone());
            r.num = r.num.or_else(|| s.num.clone());
            outline = outline.or(s.outline);
            page_break = page_break.or(s.page_break_before);
            if r.heading.is_none() {
                let name = s.name.trim();
                r.heading = HEADING_NAME.captures(name).and_then(|c| c[1].parse().ok()).or_else(|| name.eq_ignore_ascii_case("title").then_some(1));
            }
            if r.toc_level.is_none() {
                r.toc_level = TOC_NAME.captures(s.name.trim()).and_then(|c| c[1].parse().ok());
            }
        }
        if r.heading.is_none() {
            r.heading = outline.filter(|o| *o < 6).map(|o| o + 1);
        }
        r.page_break_before = page_break.unwrap_or(false);
        r.run = r.run.over(self.default_run);
        // a style without a name, known by its id only
        if let Some(n) = id.strip_prefix("Heading").and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=6).contains(n)) {
            r.heading = r.heading.or(Some(n));
        }
        self.resolved.insert(id.to_string(), r.clone());
        r
    }
}

fn num_pr(n: Node) -> Option<(String, usize)> {
    let id = w(n, "numId").and_then(|i| val(i, "val"))?.to_string();
    let level = w(n, "ilvl").and_then(|i| val(i, "val")).and_then(|v| v.parse().ok()).unwrap_or(0);
    (id != "0").then_some((id, level))
}

/// numId → for each level, whether its items are numbered (else bulleted).
fn read_numbering(xml: Option<&str>) -> HashMap<String, HashMap<usize, bool>> {
    let mut out = HashMap::new();
    let Some(Ok(doc)) = xml.map(parse_xml) else { return out };
    let mut abstracts: HashMap<String, HashMap<usize, bool>> = HashMap::new();
    for a in doc.root_element().children().filter(|n| n.tag_name().name() == "abstractNum") {
        let Some(id) = val(a, "abstractNumId") else { continue };
        let levels = a
            .children()
            .filter(|n| n.tag_name().name() == "lvl")
            .filter_map(|l| {
                let level: usize = val(l, "ilvl")?.parse().ok()?;
                let format = w(l, "numFmt").and_then(|f| val(f, "val")).unwrap_or("decimal");
                Some((level, !matches!(format, "bullet" | "none")))
            })
            .collect();
        abstracts.insert(id.to_string(), levels);
    }
    for n in doc.root_element().children().filter(|n| n.tag_name().name() == "num") {
        let (Some(id), Some(a)) = (val(n, "numId"), w(n, "abstractNumId").and_then(|a| val(a, "val"))) else { continue };
        if let Some(levels) = abstracts.get(a) {
            out.insert(id.to_string(), levels.clone());
        }
    }
    out
}

/// A part's relationships: id → (target path in the zip, or the URL when external).
fn read_rels(entries: &HashMap<String, Vec<u8>>, part: &str) -> HashMap<String, (String, bool)> {
    let name = part.rsplit('/').next().unwrap_or(part);
    let path = format!("{}_rels/{name}.rels", dir_of(part));
    let mut out = HashMap::new();
    let Some(text) = entries.get(&path).map(|d| String::from_utf8_lossy(d).into_owned()) else { return out };
    let Ok(doc) = parse_xml(&text) else { return out };
    for r in doc.descendants().filter(|n| n.tag_name().name() == "Relationship") {
        let (Some(id), Some(target)) = (r.attribute("Id"), r.attribute("Target")) else { continue };
        let external = r.attribute("TargetMode") == Some("External");
        let target = if external {
            target.to_string()
        } else if let Some(rooted) = target.strip_prefix('/') {
            rooted.to_string()
        } else {
            normalize(&format!("{}{target}", dir_of(part))).unwrap_or_default()
        };
        out.insert(id.to_string(), (target, external));
        if let Some(t) = r.attribute("Type") {
            out.insert(format!("type:{}", t.rsplit('/').next().unwrap_or(t)), (out[id].0.clone(), external));
        }
    }
    out
}

/// A complex field (`fldChar` begin … separate … end) being read.
struct Field {
    instr: String,
    result: bool,
    link: bool,
    toc: bool,
}

struct Reader<'d> {
    entries: &'d HashMap<String, Vec<u8>>,
    styles: Styles,
    numbering: HashMap<String, HashMap<usize, bool>>,
    rels: HashMap<String, HashMap<String, (String, bool)>>,
    part: String,
    book: &'d mut Book,
    images: HashMap<String, Option<String>>,
    fields: Vec<Field>,
    /// notes referred to, in order: (kind "fn"/"en", id, number shown)
    notes: Vec<(&'static str, String, usize)>,
    counters: (usize, usize),
    /// the note being written, whose own number leads back
    in_note: Option<(&'static str, String, usize)>,
    toc: Vec<(u8, String, String)>,
    /// text boxes met in a paragraph, put after it
    deferred: Vec<Block>,
}

/// Reads a Word document.
pub fn read(path: &Path) -> AppResult<Book> {
    let entries = unzip(path)?;
    let mut book = Book::default();
    from_entries(&mut book, &entries)?;
    finish_meta(&mut book, path);
    Ok(book)
}

fn text_entry(entries: &HashMap<String, Vec<u8>>, path: &str) -> Option<String> {
    entries.get(path).map(|d| String::from_utf8_lossy(d).trim_start_matches('\u{feff}').to_string())
}

fn from_entries(book: &mut Book, entries: &HashMap<String, Vec<u8>>) -> AppResult<()> {
    let root_rels = read_rels(entries, "");
    let main = root_rels.get("type:officeDocument").map(|r| r.0.clone()).filter(|p| entries.contains_key(p)).unwrap_or_else(|| "word/document.xml".to_string());
    let document = text_entry(entries, &main).ok_or_else(|| failed("no word/document.xml: not a Word document"))?;
    let doc_rels = read_rels(entries, &main);
    let part_of = |kind: &str| doc_rels.get(&format!("type:{kind}")).map(|r| r.0.clone());
    let styles = Styles::read(part_of("styles").and_then(|p| text_entry(entries, &p)).as_deref());
    let numbering = read_numbering(part_of("numbering").and_then(|p| text_entry(entries, &p)).as_deref());
    details(book, entries, &styles);

    let doc = parse_xml(&document).map_err(|e| failed(format!("word/document.xml: {e}")))?;
    let notes_xml: Vec<(&'static str, Option<String>, Option<String>)> =
        [("fn", "footnotes"), ("en", "endnotes")].iter().map(|(k, t)| (*k, part_of(t), part_of(t).and_then(|p| text_entry(entries, &p)))).collect();
    let notes_docs: Vec<(&'static str, String, Document)> = notes_xml.iter().filter_map(|(k, p, x)| Some((*k, p.clone()?, parse_xml(x.as_deref()?).ok()?))).collect();

    let mut rels = HashMap::new();
    rels.insert(main.clone(), doc_rels.clone());
    for (_, part, _) in &notes_docs {
        rels.insert(part.clone(), read_rels(entries, part));
    }
    let mut reader = Reader {
        entries,
        styles,
        numbering,
        rels,
        part: main.clone(),
        book,
        images: HashMap::new(),
        fields: Vec::new(),
        notes: Vec::new(),
        counters: (0, 0),
        in_note: None,
        toc: Vec::new(),
        deferred: Vec::new(),
    };
    let body = doc.root_element().children().find(|n| n.tag_name().name() == "body").ok_or_else(|| failed("word/document.xml has no body"))?;
    let mut blocks = reader.content(body);

    // the notes, in the order they are referred to, each leading back to its number
    if !reader.notes.is_empty() {
        let notes = std::mem::take(&mut reader.notes);
        let mut html = String::new();
        for (kind, id, number) in notes {
            let Some((_, part, ndoc)) = notes_docs.iter().find(|(k, _, _)| *k == kind) else { continue };
            let Some(note) = ndoc.root_element().children().find(|n| matches!(n.tag_name().name(), "footnote" | "endnote") && val(*n, "id") == Some(id.as_str())) else { continue };
            reader.part = part.clone();
            reader.in_note = Some((kind, id.clone(), number));
            let inner = join(reader.content(note));
            html.push_str(&format!("<div class=\"note\" id=\"{kind}-{}\">{inner}</div>\n", anchor(&id)));
        }
        reader.in_note = None;
        blocks.push(Block::Break);
        blocks.push(Block::Html(html));
    }
    let toc = std::mem::take(&mut reader.toc);
    let css = format!("{BASE_CSS}{CSS}");
    assemble(book, blocks, &Layout { css: Some(&css), toc, ..Layout::default() });
    Ok(())
}

/// The document's details: docProps/core.xml, the language of its default style.
fn details(book: &mut Book, entries: &HashMap<String, Vec<u8>>, styles: &Styles) {
    let meta = &mut book.meta;
    meta.language = styles.language.clone();
    let Some(core) = text_entry(entries, "docProps/core.xml") else { return };
    let Ok(doc) = parse_xml(&core) else { return };
    let get = |name: &str| doc.descendants().find(|n| n.tag_name().name() == name).and_then(|n| n.text()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    meta.title = get("title").unwrap_or_default();
    if let Some(creator) = get("creator") {
        meta.authors = creator.split([';', '&']).map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
    }
    if let Some(lang) = get("language") {
        meta.language = Some(lang);
    }
    meta.description = get("description");
    let mut tags: Vec<String> = get("keywords").map(|k| k.split([',', ';']).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect()).unwrap_or_default();
    if let Some(subject) = get("subject") {
        tags.insert(0, subject);
    }
    meta.tags = tags;
}

impl Reader<'_> {
    /// The blocks of a container of paragraphs and tables (the body, a cell, a note, a text box).
    fn content(&mut self, container: Node) -> Vec<Block> {
        let mut blocks = Vec::new();
        let mut list: Vec<(usize, bool, String)> = Vec::new();
        self.content_into(container, &mut blocks, &mut list);
        if !list.is_empty() {
            blocks.push(Block::Html(super::nest_lists(&list)));
        }
        blocks
    }

    fn content_into(&mut self, container: Node, blocks: &mut Vec<Block>, list: &mut Vec<(usize, bool, String)>) {
        for node in container.children().filter(|n| n.is_element()) {
            match node.tag_name().name() {
                "p" => {
                    let (out, item) = self.paragraph(node);
                    match item {
                        Some((depth, ordered, html)) => list.push((depth, ordered, html)),
                        None => {
                            if !list.is_empty() {
                                blocks.push(Block::Html(super::nest_lists(list)));
                                list.clear();
                            }
                        }
                    }
                    for b in out {
                        // two empty paragraphs in a row show as one
                        if matches!((&b, blocks.last()), (Block::Html(h), Some(Block::Html(last))) if h == EMPTY && last == EMPTY) {
                            continue;
                        }
                        blocks.push(b);
                    }
                    blocks.append(&mut self.deferred);
                }
                "tbl" => {
                    if !list.is_empty() {
                        blocks.push(Block::Html(super::nest_lists(list)));
                        list.clear();
                    }
                    let html = self.table(node);
                    blocks.push(Block::Html(html));
                }
                // containers whose content is the document's
                "sdt" | "sdtContent" | "customXml" | "ins" | "moveTo" | "smartTag" | "txbxContent" => self.content_into(node, blocks, list),
                "AlternateContent" => {
                    if let Some(choice) = node.children().find(|n| n.tag_name().name() == "Choice") {
                        self.content_into(choice, blocks, list);
                    }
                }
                "bookmarkStart" => {
                    if let Some(id) = bookmark(node) {
                        blocks.push(Block::Html(format!("<div id=\"{id}\"></div>")));
                    }
                }
                _ => {}
            }
        }
    }

    /// A paragraph: its blocks (a page break inside cuts it in two), or, for an item of a
    /// list, (depth, numbered, its XHTML).
    fn paragraph(&mut self, p: Node) -> (Vec<Block>, Option<(usize, bool, String)>) {
        let ppr = w(p, "pPr");
        let style_id = ppr.and_then(|n| w(n, "pStyle")).and_then(|s| val(s, "val")).unwrap_or("Normal").to_string();
        let style = self.styles.get(&style_id);
        let align = ppr.and_then(|n| w(n, "jc")).and_then(|j| val(j, "val")).map(str::to_string).or(style.align.clone());
        let outline = ppr.and_then(|n| w(n, "outlineLvl")).and_then(|o| val(o, "val")).and_then(|v| v.parse::<u8>().ok());
        let heading = match outline {
            Some(o) if o < 6 => Some(o + 1),
            Some(_) => None,
            None => style.heading,
        };
        let num = ppr.and_then(|n| w(n, "numPr")).and_then(num_pr).or(style.num.clone());
        let page_break_before = ppr.and_then(|n| w(n, "pageBreakBefore")).map(on).unwrap_or(style.page_break_before);
        let section_break = ppr.and_then(|n| w(n, "sectPr")).is_some_and(|s| w(s, "type").and_then(|t| val(t, "val")) != Some("continuous"));
        let base = style.run;

        let mut blocks = Vec::new();
        if page_break_before {
            blocks.push(Block::Break);
        }
        let mut inline = Inline::default();
        let mut first_bookmark: Option<String> = None;
        self.runs(p, &mut inline, base, &mut blocks, &mut first_bookmark, style.toc_level);
        let class = match align.as_deref() {
            Some("center") => " class=\"center\"",
            Some("right" | "end") => " class=\"right\"",
            Some("both" | "distribute") => " class=\"justify\"",
            _ => "",
        };
        let shown = inline.shown || inline.out.contains("<img");
        let html = inline.finish();
        let mut item = None;
        if let Some(level) = heading.filter(|_| shown) {
            blocks.push(Block::Heading { level, html, id: first_bookmark });
        } else if let Some((id, depth)) = num.filter(|_| shown && self.in_note.is_none()) {
            let ordered = self.numbering.get(&id).map(|l| l.get(&depth).copied().unwrap_or(true));
            match ordered {
                Some(ordered) => item = Some((depth, ordered, html)),
                None => blocks.push(Block::Html(format!("<p{class}>{html}</p>"))),
            }
        } else if shown || !html.trim().is_empty() {
            blocks.push(Block::Html(format!("<p{class}>{html}</p>")));
        } else if self.in_note.is_none() {
            blocks.push(Block::Html(EMPTY.to_string()));
        }
        if section_break {
            blocks.push(Block::Break);
        }
        (blocks, item)
    }

    /// The runs of a paragraph (or of a link, an insertion… inside it) into `inline`.
    fn runs(&mut self, parent: Node, inline: &mut Inline, base: Partial, blocks: &mut Vec<Block>, first_bookmark: &mut Option<String>, toc_level: Option<u8>) {
        for node in parent.children().filter(|n| n.is_element()) {
            match node.tag_name().name() {
                "r" => self.run(node, inline, base, blocks),
                "hyperlink" => {
                    let target = if let Some(a) = val(node, "anchor") {
                        Some(format!("#{}", anchor(a)))
                    } else {
                        node.attributes()
                            .find(|a| a.name() == "id" && a.namespace() == Some(R))
                            .and_then(|a| self.rels.get(&self.part).and_then(|r| r.get(a.value())))
                            .filter(|(_, external)| *external)
                            .map(|(t, _)| t.clone())
                    };
                    let start = inline.out.len();
                    if let Some(t) = &target {
                        inline.open_link(t);
                    }
                    self.runs(node, inline, base, blocks, first_bookmark, toc_level);
                    if target.is_some() {
                        inline.close_link();
                    }
                    if let (Some(a), true) = (val(node, "anchor"), self.in_toc() || toc_level.is_some()) {
                        let title = text_of(&inline.out[start.min(inline.out.len())..].replace('\t', "\u{1}"));
                        let title = title.split('\u{1}').next().unwrap_or("").trim().to_string();
                        self.toc.push((toc_level.unwrap_or(1), title, a.to_string()));
                    }
                }
                "ins" | "smartTag" | "customXml" | "moveTo" | "dir" | "bdo" | "fldSimple" | "sdtContent" => self.runs(node, inline, base, blocks, first_bookmark, toc_level),
                "sdt" => {
                    if let Some(c) = w(node, "sdtContent") {
                        self.runs(c, inline, base, blocks, first_bookmark, toc_level);
                    }
                }
                "AlternateContent" => {
                    if let Some(choice) = node.children().find(|n| n.tag_name().name() == "Choice") {
                        self.runs(choice, inline, base, blocks, first_bookmark, toc_level);
                    }
                }
                "bookmarkStart" => {
                    if let Some(id) = bookmark(node) {
                        first_bookmark.get_or_insert(id.clone());
                        inline.raw(&format!("<span id=\"{id}\"></span>"));
                    }
                }
                _ => {}
            }
        }
    }

    fn in_toc(&self) -> bool {
        self.fields.iter().any(|f| f.toc && f.result)
    }

    fn in_instruction(&self) -> bool {
        self.fields.iter().any(|f| !f.result)
    }

    fn run(&mut self, r: Node, inline: &mut Inline, base: Partial, blocks: &mut Vec<Block>) {
        let mut props = base;
        if let Some(rpr) = w(r, "rPr") {
            let mut direct = read_rpr(rpr);
            if let Some(style) = w(rpr, "rStyle").and_then(|s| val(s, "val")) {
                direct = direct.over(self.styles.get(style).run);
            }
            props = direct.over(base);
        }
        let props = props.props();
        for node in r.children().filter(|n| n.is_element()) {
            let name = node.tag_name().name();
            if self.in_instruction() && !matches!(name, "fldChar" | "instrText") {
                continue;
            }
            match name {
                "t" if !props.hidden => inline.text(props, node.text().unwrap_or("")),
                "tab" if !props.hidden => inline.text(props, "\t"),
                "noBreakHyphen" => inline.text(props, "\u{2011}"),
                "sym" => {
                    let code = val(node, "char").and_then(|c| u32::from_str_radix(c, 16).ok()).unwrap_or(0);
                    let code = if code >= 0xF000 { code - 0xF000 } else { code };
                    let c = if code == 0xB7 { Some('•') } else { char::from_u32(code).filter(|c| !c.is_control()) };
                    if let Some(c) = c {
                        inline.text(props, &c.to_string());
                    }
                }
                "br" | "cr" => match val(node, "type") {
                    Some("page") => {
                        let html = inline.finish();
                        if !text_of(&html).is_empty() || html.contains("<img") {
                            blocks.push(Block::Html(format!("<p>{html}</p>")));
                        }
                        blocks.push(Block::Break);
                    }
                    Some("column") => {}
                    _ => inline.raw("<br/>"),
                },
                "drawing" | "pict" | "object" => self.drawing(node, inline),
                "AlternateContent" => {
                    if let Some(choice) = node.children().find(|n| n.tag_name().name() == "Choice") {
                        for n in choice.children().filter(|n| matches!(n.tag_name().name(), "drawing" | "pict")) {
                            self.drawing(n, inline);
                        }
                    }
                }
                "footnoteReference" | "endnoteReference" => {
                    let kind = if name == "footnoteReference" { "fn" } else { "en" };
                    let Some(id) = val(node, "id") else { continue };
                    let number = if kind == "fn" {
                        self.counters.0 += 1;
                        self.counters.0
                    } else {
                        self.counters.1 += 1;
                        self.counters.1
                    };
                    let a = anchor(id);
                    inline.raw(&format!("<a class=\"noteref\" id=\"{kind}ref-{a}\" href=\"#{kind}-{a}\"><sup>{number}</sup></a>"));
                    self.notes.push((kind, id.to_string(), number));
                }
                "footnoteRef" | "endnoteRef" => {
                    if let Some((kind, id, number)) = self.in_note.clone() {
                        inline.raw(&format!("<a href=\"#{kind}ref-{}\">{number}</a> ", anchor(&id)));
                    }
                }
                "fldChar" => match val(node, "fldCharType") {
                    Some("begin") => self.fields.push(Field { instr: String::new(), result: false, link: false, toc: false }),
                    Some("separate") => {
                        if let Some(f) = self.fields.last_mut() {
                            f.result = true;
                            let instr = f.instr.trim().to_string();
                            f.toc = instr.starts_with("TOC");
                            if let Some(href) = hyperlink_of(&instr) {
                                inline.open_link(&href);
                                f.link = true;
                            }
                        }
                    }
                    Some("end") => {
                        if let Some(f) = self.fields.pop()
                            && f.link
                        {
                            inline.close_link();
                        }
                    }
                    _ => {}
                },
                "instrText" => {
                    if let Some(f) = self.fields.last_mut().filter(|f| !f.result) {
                        f.instr.push_str(node.text().unwrap_or(""));
                    }
                }
                _ => {}
            }
        }
    }

    /// The pictures of a drawing, and its text boxes put after the paragraph.
    fn drawing(&mut self, node: Node, inline: &mut Inline) {
        let alt = node.descendants().find(|n| n.tag_name().name() == "docPr").and_then(|d| d.attribute("descr")).unwrap_or("").to_string();
        for n in node.descendants() {
            let id = match n.tag_name().name() {
                "blip" => n.attributes().find(|a| a.name() == "embed" && a.namespace() == Some(R)),
                "imagedata" => n.attributes().find(|a| a.name() == "id" && a.namespace() == Some(R)),
                _ => None,
            };
            let Some(id) = id.map(|a| a.value().to_string()) else { continue };
            if let Some(href) = self.image(&id) {
                inline.raw(&format!("<img src=\"{}\" alt=\"{}\"/>", escape(&from_page(&href)), escape(&alt)));
                inline.shown = true;
            }
        }
        // text boxes: their paragraphs, once (a text box inside a text box is in the first)
        let boxes: Vec<Node> = node.descendants().filter(|n| n.tag_name().name() == "txbxContent").filter(|n| !n.ancestors().skip(1).any(|a| a.tag_name().name() == "txbxContent")).collect();
        for b in boxes {
            let mut found = self.content(b);
            self.deferred.append(&mut found);
        }
    }

    /// The picture a relationship names, added to the book once; None for the kinds a book
    /// cannot show (WMF, EMF, TIFF).
    fn image(&mut self, rel: &str) -> Option<String> {
        let (target, external) = self.rels.get(&self.part)?.get(rel)?.clone();
        if external {
            return None;
        }
        if let Some(done) = self.images.get(&target) {
            return done.clone();
        }
        let data = self.entries.get(&target)?.clone();
        let href = image_type(&data).filter(|(m, _)| *m != "image/bmp").map(|_| super::add_image(self.book, &target, data));
        self.images.insert(target, href.clone());
        href
    }

    fn table(&mut self, tbl: Node) -> String {
        // each row's cells: (column, span, vertical merge: None, Some(true) restart, Some(false) continue)
        let rows: Vec<Node> = tbl.children().filter(|n| n.tag_name().name() == "tr").collect();
        let mut grid: Vec<Vec<(usize, usize, Option<bool>)>> = Vec::new();
        for row in &rows {
            let mut col = 0;
            let mut cells = Vec::new();
            for cell in row.children().filter(|n| n.tag_name().name() == "tc") {
                let pr = w(cell, "tcPr");
                let span = pr.and_then(|p| w(p, "gridSpan")).and_then(|g| val(g, "val")).and_then(|v| v.parse().ok()).unwrap_or(1usize).max(1);
                let merge = pr.and_then(|p| w(p, "vMerge")).map(|m| val(m, "val") == Some("restart"));
                cells.push((col, span, merge));
                col += span;
            }
            grid.push(cells);
        }
        let mut html = String::from("<table>");
        for (r, row) in rows.iter().enumerate() {
            html.push_str("<tr>");
            for (c, cell) in row.children().filter(|n| n.tag_name().name() == "tc").enumerate() {
                let (col, span, merge) = grid[r][c];
                if merge == Some(false) {
                    continue;
                }
                let mut attrs = String::new();
                if span > 1 {
                    attrs.push_str(&format!(" colspan=\"{span}\""));
                }
                if merge == Some(true) {
                    let below = grid[r + 1..].iter().take_while(|cells| cells.iter().any(|(cc, _, m)| *cc == col && *m == Some(false))).count();
                    if below > 0 {
                        attrs.push_str(&format!(" rowspan=\"{}\"", below + 1));
                    }
                }
                let blocks = self.content(cell);
                let inner = unwrap_paragraph(join(blocks));
                html.push_str(&format!("<td{attrs}>{inner}</td>"));
            }
            html.push_str("</tr>");
        }
        html.push_str("</table>");
        html
    }
}

fn bookmark(node: Node) -> Option<String> {
    let name = val(node, "name")?;
    (name != "_GoBack" && !name.is_empty()).then(|| anchor(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::input::check_book;
    use std::io::Write;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";

    fn docx(parts: &[(&str, &str)], media: &[(&str, &[u8])]) -> HashMap<String, Vec<u8>> {
        let mut out: HashMap<String, Vec<u8>> = parts.iter().map(|(k, v)| (k.to_string(), v.as_bytes().to_vec())).collect();
        for (k, v) in media {
            out.insert(k.to_string(), v.to_vec());
        }
        out
    }

    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing""#;

    fn sample() -> HashMap<String, Vec<u8>> {
        let long: String = (0..60).map(|_| "<w:p><w:r><w:t>The quick brown fox jumps over the lazy dog again.</w:t></w:r></w:p>").collect();
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document {NS}><w:body>
<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>The Book</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="Titre1"/></w:pPr><w:bookmarkStart w:id="0" w:name="_Toc1"/><w:r><w:t>Chapter One</w:t></w:r><w:bookmarkEnd w:id="0"/></w:p>
<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">Bold </w:t></w:r><w:r><w:rPr><w:b/><w:i w:val="on"/></w:rPr><w:t>both</w:t></w:r><w:r><w:rPr><w:i w:val="0"/><w:vertAlign w:val="superscript"/></w:rPr><w:t>2</w:t></w:r><w:r><w:rPr><w:strike/></w:rPr><w:t>gone</w:t></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>HIDDEN</w:t></w:r><w:r><w:t xml:space="preserve"> and a note</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r><w:r><w:t>.</w:t></w:r></w:p>
<w:p><w:hyperlink r:id="rId9"><w:r><w:t>a site</w:t></w:r></w:hyperlink><w:r><w:t xml:space="preserve"> and </w:t></w:r><w:hyperlink w:anchor="_Toc2"><w:r><w:t>chapter two</w:t></w:r></w:hyperlink><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> HYPERLINK "http://example.org/x?a=1&amp;b=2" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>field link</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>First item</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Inner item</w:t></w:r></w:p>
<w:p><w:r><w:drawing><wp:inline><wp:docPr id="1" name="p" descr="A picture"/><a:graphic><a:graphicData><a:blip r:embed="rId5"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>
<w:tbl><w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Wide</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>Tall</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc><w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
{long}
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="Titre1"/></w:pPr><w:bookmarkStart w:id="1" w:name="_Toc2"/><w:r><w:t>Chapter Two</w:t></w:r></w:p>
{long}
<w:p><w:pPr><w:pStyle w:val="Quote"/></w:pPr><w:r><w:t>In italics by its style.</w:t></w:r></w:p>
<w:sectPr/></w:body></w:document>"#
        );
        let styles = format!(
            r#"<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr><w:lang w:val="fr-FR"/></w:rPr></w:rPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/></w:style>
<w:style w:type="paragraph" w:styleId="Titre1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:rPr><w:i/></w:rPr></w:style></w:styles>"#
        );
        let numbering = format!(
            r#"<w:numbering {NS}><w:abstractNum w:abstractNumId="7"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="7"/></w:num></w:numbering>"#
        );
        let footnotes = format!(
            r#"<w:footnotes {NS}><w:footnote w:type="separator" w:id="-1"><w:p/></w:footnote><w:footnote w:id="2"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> The footnote's text.</w:t></w:r></w:p></w:footnote></w:footnotes>"#
        );
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image1.jpeg"/><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.org/" TargetMode="External"/></Relationships>"#;
        let root = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
        let core = r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Le Livre</dc:title><dc:creator>Jeanne Autrice</dc:creator><cp:keywords>roman, aventure</cp:keywords></cp:coreProperties>"#;
        docx(
            &[
                ("_rels/.rels", root),
                ("word/document.xml", &document),
                ("word/styles.xml", &styles),
                ("word/numbering.xml", &numbering),
                ("word/footnotes.xml", &footnotes),
                ("word/_rels/document.xml.rels", rels),
                ("docProps/core.xml", core),
            ],
            &[("word/media/image1.jpeg", PNG)],
        )
    }

    #[test]
    fn reads_a_word_document() {
        let entries = sample();
        let mut book = Book::default();
        from_entries(&mut book, &entries).unwrap();
        check_book(&book);
        assert_eq!(book.meta.title, "Le Livre");
        assert_eq!(book.meta.authors, ["Jeanne Autrice"]);
        assert_eq!(book.meta.language.as_deref(), Some("fr-FR"));
        assert_eq!(book.meta.tags, ["roman", "aventure"]);
        let titles: Vec<&str> = book.toc.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["The Book", "Chapter One", "Chapter Two"]);
        let all: String = book.pages().map(|(_, p)| p).collect();
        assert!(all.contains("<p class=\"center\"><b>Bold <i>both</i></b><sup>2</sup><s>gone</s> and a note<a class=\"noteref\" id=\"fnref-x2\" href=\"part"), "{all}");
        assert!(!all.contains("HIDDEN"));
        assert!(all.contains("<a href=\"https://example.org/\">a site</a>"));
        assert!(all.contains("<a href=\"http://example.org/x?a=1&amp;b=2\">field link</a>"));
        assert!(all.contains("<ul><li>First item<ol><li>Inner item</li></ol></li></ul>"), "{all}");
        assert!(all.contains("alt=\"A picture\""));
        assert!(book.item("images/image1.png").is_some());
        assert!(all.contains("<td colspan=\"2\">Wide</td>") && all.contains("<td rowspan=\"2\">Tall</td><td>B</td></tr><tr><td>C</td>"), "{all}");
        assert!(all.contains("<p><i>In italics by its style.</i></p>"));
        assert!(all.contains("<div class=\"note\" id=\"fn-x2\"><p><a href=\"part"));
        assert!(all.contains("The footnote's text."));
        assert!(book.spine.len() >= 3);
    }

    #[test]
    fn takes_the_contents_of_a_toc_field_without_headings() {
        let long: String = (0..40).map(|_| "<w:p><w:r><w:t>Some words of text in a paragraph.</w:t></w:r></w:p>").collect();
        let document = format!(
            r#"<w:document {NS}><w:body>
<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> TOC \h </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:hyperlink w:anchor="one"><w:r><w:t>First</w:t></w:r><w:r><w:tab/><w:t>3</w:t></w:r></w:hyperlink></w:p>
<w:p><w:hyperlink w:anchor="two"><w:r><w:t>Second</w:t></w:r></w:hyperlink><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>
<w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:bookmarkStart w:id="1" w:name="one"/><w:r><w:t>FIRST</w:t></w:r></w:p>{long}
<w:p><w:pPr><w:pageBreakBefore w:val="on"/></w:pPr><w:bookmarkStart w:id="2" w:name="two"/><w:r><w:t>SECOND</w:t></w:r></w:p>{long}
</w:body></w:document>"#
        );
        let path = std::env::temp_dir().join(format!("armarius-docx-{}.docx", std::process::id()));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(document.as_bytes()).unwrap();
        zip.finish().unwrap();
        let book = read(&path).unwrap();
        check_book(&book);
        assert_eq!(book.toc.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["First", "Second"]);
        assert_eq!(book.spine.len(), 3);
        assert!(book.meta.title.starts_with("armarius-docx"));
        std::fs::remove_file(&path).unwrap();
    }
}
