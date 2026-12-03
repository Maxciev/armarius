//! Writing AZW3 (Amazon's KF8), the format a Kindle opens best.
//!
//! An AZW3 is a Palm database: a first record with the book's details (the MOBI header and its
//! EXTH entries), the text of the book cut into compressed records of 4,096 bytes, indexes that
//! say where each page and each entry of the table of contents is, then the pictures and fonts.
//! The text is a single stream: each page as a "skeleton" (its markup without the body's
//! content) followed by "chunks" of the body of at most 8 KB, which the Kindle puts back
//! together; style sheets and SVG pictures follow as further "flows". Links between pages point
//! to a chunk and an offset in it, which is why every element that can be pointed at gets an
//! `aid` attribute.
//!
//! This follows calibre's KF8 writer (`ebooks/mobi/writer8/`, GPL v3, by Kovid Goyal), worked
//! out from what kindlegen makes, rewritten here around Armarius's `Book`.

use super::book::{self, Book, Toc};
use super::bounds;
use super::palm;
use crate::error::{AppError, AppResult};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::Path;

const RECORD_SIZE: usize = 4096;
const CHUNK_SIZE: usize = 8192;
const NULL: u32 = 0xFFFF_FFFF;
const XHTML_NS: &str = "http://www.w3.org/1999/xhtml";
const SVG_NS: &str = "http://www.w3.org/2000/svg";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
const MAX_THUMB: (u32, u32) = (180, 240);
const MAX_THUMB_BYTES: usize = 16 * 1024;

/// Elements kindlegen gives an `aid`: those a link or the table of contents can point at.
const AID_ABLE: &[&str] = &[
    "a", "abbr", "address", "article", "aside", "audio", "b", "bdo", "blockquote", "body", "button", "cite", "code", "dd", "del", "details", "dfn", "div", "dl", "dt", "em", "fieldset", "figcaption",
    "figure", "footer", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hgroup", "i", "ins", "kbd", "label", "legend", "li", "map", "mark", "meter", "nav", "ol", "output", "p", "pre", "progress", "q",
    "rp", "rt", "samp", "section", "select", "small", "span", "strong", "sub", "summary", "sup", "textarea", "time", "ul", "var", "video",
];

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::new("convertFailed", e)
}

// ---------------------------------------------------------------- small encodings

/// `n` in base 32 (digits 0-9 then A-V), at least `min` digits.
fn base32(mut n: u64, min: usize) -> String {
    const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUV";
    let mut out = Vec::new();
    while n > 0 {
        out.push(DIGITS[(n % 32) as usize]);
        n /= 32;
    }
    while out.len() < min.max(1) {
        out.push(b'0');
    }
    out.reverse();
    String::from_utf8(out).expect("ascii")
}

/// A variable-width integer: 7 bits a byte, the high bit set on the first byte (forward) or the
/// last one (backward).
fn encint(mut value: u64, forward: bool) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        out.push((value & 0x7F) as u8);
        value >>= 7;
        if value == 0 {
            break;
        }
    }
    // (`out` holds the lowest 7 bits first: forward marks the last byte written, backward the first)
    if forward {
        out[0] |= 0x80;
    } else {
        *out.last_mut().expect("a byte") |= 0x80;
    }
    out.reverse();
    out
}

/// `raw` followed by its own length (counting that length), backward-encoded: how trailing
/// entries of text records are written.
fn trailing_entry(raw: &[u8]) -> Vec<u8> {
    let mut size_len = 1;
    loop {
        let encoded = encint((raw.len() + size_len) as u64, false);
        if encoded.len() == size_len {
            let mut out = raw.to_vec();
            out.extend(encoded);
            return out;
        }
        size_len += 1;
    }
}

fn align4(mut v: Vec<u8>) -> Vec<u8> {
    while !v.len().is_multiple_of(4) {
        v.push(0);
    }
    v
}

fn be32(v: u32) -> [u8; 4] {
    v.to_be_bytes()
}

// ---------------------------------------------------------------- pages as trees

#[derive(Clone, Debug)]
enum Node {
    El(El),
    Text(String),
}

#[derive(Clone, Debug, Default)]
struct El {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
}

impl El {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
    fn set_attr(&mut self, name: &str, value: &str) {
        match self.attrs.iter_mut().find(|(k, _)| k == name) {
            Some((_, v)) => *v = value.to_string(),
            None => self.attrs.push((name.to_string(), value.to_string())),
        }
    }
    fn remove_attr(&mut self, name: &str) -> Option<String> {
        let at = self.attrs.iter().position(|(k, _)| k == name)?;
        Some(self.attrs.remove(at).1)
    }
}

fn escape_text(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

fn escape_attr(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            c => out.push(c),
        }
    }
}

/// Elements written with an end tag even when empty (a `<p/>` is not HTML).
fn never_self_closed(name: &str) -> bool {
    AID_ABLE.contains(&name) || matches!(name, "script" | "style" | "title" | "head" | "table" | "tbody" | "thead" | "tfoot" | "th" | "iframe" | "textarea" | "html")
}

fn write_el(el: &El, out: &mut String) {
    out.push('<');
    out.push_str(&el.name);
    for (k, v) in &el.attrs {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        escape_attr(v, out);
        out.push('"');
    }
    if el.children.is_empty() && !never_self_closed(&el.name) {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for child in &el.children {
        match child {
            Node::El(e) => write_el(e, out),
            Node::Text(t) => escape_text(t, out),
        }
    }
    out.push_str("</");
    out.push_str(&el.name);
    out.push('>');
}

fn serialize(el: &El) -> String {
    let mut out = String::new();
    write_el(el, &mut out);
    out
}

/// Writes an XML subtree (an inline SVG picture) with its namespaces, as a flow of its own.
fn write_foreign(node: roxmltree::Node, out: &mut String, root: bool, embed: &dyn Fn(&str) -> Option<String>) {
    if node.is_text() {
        escape_text(node.text().unwrap_or(""), out);
        return;
    }
    if !node.is_element() {
        return;
    }
    let name = node.tag_name().name();
    out.push('<');
    out.push_str(name);
    if root {
        out.push_str(&format!(" xmlns=\"{SVG_NS}\" xmlns:xlink=\"{XLINK_NS}\""));
    }
    for a in node.attributes() {
        let key = match a.namespace() {
            Some(XLINK_NS) => format!("xlink:{}", a.name()),
            Some("http://www.w3.org/XML/1998/namespace") => format!("xml:{}", a.name()),
            Some(_) => continue,
            None => a.name().to_string(),
        };
        let value = if name == "image" && a.name() == "href" { embed(a.value()).unwrap_or_else(|| a.value().to_string()) } else { a.value().to_string() };
        out.push_str(&format!(" {key}=\""));
        escape_attr(&value, out);
        out.push('"');
    }
    let children: Vec<_> = node.children().filter(|c| c.is_element() || c.is_text()).collect();
    if children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for c in children {
        write_foreign(c, out, false, embed);
    }
    out.push_str(&format!("</{name}>"));
}

/// A page read into a tree without namespaces (the Kindle's markup has none but the root's);
/// inline SVG pictures go to `svgs` and leave an `<img>` behind.
fn to_tree(node: roxmltree::Node, svgs: &mut Vec<String>, embed: &dyn Fn(&str) -> Option<String>) -> Option<Node> {
    if node.is_text() {
        return Some(Node::Text(node.text().unwrap_or("").to_string()));
    }
    if !node.is_element() {
        return None;
    }
    if node.tag_name().namespace() == Some(SVG_NS) {
        let mut flow = String::new();
        write_foreign(node, &mut flow, true, embed);
        svgs.push(flow);
        let mut img = El { name: "img".into(), ..El::default() };
        img.attrs.push(("src".into(), format!("\u{1}svg:{}", svgs.len() - 1)));
        for (k, v) in [("width", node.attribute("width")), ("height", node.attribute("height"))] {
            if let Some(v) = v.filter(|v| !v.ends_with('%')) {
                img.attrs.push((k.into(), v.into()));
            }
        }
        return Some(Node::El(img));
    }
    let name = node.tag_name().name().to_lowercase();
    let mut el = El { name: name.replace(':', "-"), ..El::default() };
    for a in node.attributes() {
        let key = a.name().to_string();
        if key.contains(':') || el.attrs.iter().any(|(k, _)| *k == key) || key.starts_with("on") {
            continue;
        }
        el.attrs.push((key, a.value().to_string()));
    }
    let mut text = String::new();
    for child in node.children() {
        match to_tree(child, svgs, embed) {
            Some(Node::Text(t)) => text.push_str(&t),
            Some(Node::El(e)) => {
                if !text.is_empty() {
                    el.children.push(Node::Text(std::mem::take(&mut text)));
                }
                el.children.push(Node::El(e));
            }
            None => {}
        }
    }
    if !text.is_empty() {
        el.children.push(Node::Text(text));
    }
    Some(Node::El(el))
}

fn walk_mut(el: &mut El, f: &mut dyn FnMut(&mut El, usize), depth: usize) {
    f(el, depth);
    for child in &mut el.children {
        if let Node::El(e) = child {
            walk_mut(e, f, depth + 1);
        }
    }
}

fn walk(el: &El, f: &mut dyn FnMut(&El)) {
    f(el);
    for child in &el.children {
        if let Node::El(e) = child {
            walk(e, f);
        }
    }
}

fn has_content(el: &El) -> bool {
    el.children.iter().any(|c| match c {
        Node::Text(t) => !t.trim().is_empty(),
        Node::El(e) => matches!(e.name.as_str(), "img" | "svg" | "hr" | "video" | "audio" | "object") || has_content(e),
    })
}

fn body_mut(root: &mut El) -> Option<&mut El> {
    root.children.iter_mut().find_map(|c| match c {
        Node::El(e) if e.name == "body" => Some(e),
        _ => None,
    })
}

fn body(root: &El) -> Option<&El> {
    root.children.iter().find_map(|c| match c {
        Node::El(e) if e.name == "body" => Some(e),
        _ => None,
    })
}

// ---------------------------------------------------------------- chunking

struct Chunk {
    raw: String,
    starts: Vec<String>,
    ends: Vec<String>,
    selector: String,
    insert_pos: usize,
}

struct Chunker {
    chunks: Vec<Chunk>,
    selector: String,
}

impl Chunker {
    fn text_chunks(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let mut escaped = String::new();
        escape_text(text, &mut escaped);
        let mut rest = escaped.as_str();
        let mut first = true;
        while !rest.is_empty() || first {
            let mut cut = rest.len().min(CHUNK_SIZE);
            while !rest.is_char_boundary(cut) {
                cut -= 1;
            }
            // between two words, so that no reader shows a word cut in two
            if cut < rest.len()
                && let Some(space) = rest[..cut].rfind([' ', '\n']).filter(|s| *s > CHUNK_SIZE / 2)
            {
                cut = space + 1;
            }
            let (piece, after) = rest.split_at(cut);
            let raw = if first { piece.to_string() } else { format!("<span class=\"AmznBigTextBlock\">{piece}</span>") };
            self.chunks.push(Chunk { raw, starts: Vec::new(), ends: Vec::new(), selector: self.selector.clone(), insert_pos: 0 });
            rest = after;
            first = false;
        }
    }

    /// Moves the content of `el` into chunks of at most 8 KB, stepping into children too large
    /// for one; what stays in `el` is its skeleton.
    fn step_into(&mut self, el: &mut El) {
        let aid = el.attr("aid").unwrap_or("").to_string();
        self.selector = format!("P-//*[@aid='{aid}']");
        let first = self.chunks.len();
        let children = std::mem::take(&mut el.children);
        let mut kept: Vec<Node> = Vec::new();
        let mut iter = children.into_iter().peekable();
        // the text before the first child
        if let Some(Node::Text(_)) = iter.peek()
            && let Some(Node::Text(t)) = iter.next()
        {
            if t.trim().is_empty() {
                kept.push(Node::Text(t));
            } else {
                self.text_chunks(&t);
            }
        }
        while let Some(node) = iter.next() {
            let Node::El(mut child) = node else { continue };
            let tail = match iter.peek() {
                Some(Node::Text(_)) => match iter.next() {
                    Some(Node::Text(t)) => Some(t),
                    _ => None,
                },
                _ => None,
            };
            let raw = serialize(&child);
            if raw.len() > CHUNK_SIZE && child.attr("aid").is_some() && has_content(&child) {
                self.step_into(&mut child);
                kept.push(Node::El(child));
                if let Some(t) = tail {
                    if t.trim().is_empty() {
                        kept.push(Node::Text(t));
                    } else {
                        self.text_chunks(&t);
                    }
                }
            } else {
                self.chunks.push(Chunk { raw, starts: Vec::new(), ends: Vec::new(), selector: self.selector.clone(), insert_pos: 0 });
                if let Some(t) = tail {
                    self.text_chunks(&t);
                }
            }
        }
        el.children = kept;
        if self.chunks.len() > first {
            self.chunks[first].starts.push(aid.clone());
            self.chunks.last_mut().expect("a chunk").ends.push(aid.clone());
        }
        self.selector = format!("S-//*[@aid='{aid}']");
    }
}

fn merge_small(chunks: Vec<Chunk>) -> Vec<Chunk> {
    let mut out: Vec<Chunk> = Vec::new();
    for chunk in chunks {
        match out.last_mut() {
            Some(prev) if chunk.starts.is_empty() && prev.ends.is_empty() && prev.raw.len() + chunk.raw.len() <= CHUNK_SIZE => {
                prev.raw.push_str(&chunk.raw);
                prev.ends = chunk.ends;
            }
            _ => out.push(chunk),
        }
    }
    out
}

/// For each element left in the skeleton with an aid: the bytes from its start tag to its first
/// chunk, and from its last chunk to the end of what follows it in the skeleton.
fn metrics(el: &El, out: &mut HashMap<String, (usize, usize)>, tail: &str) {
    if let Some(aid) = el.attr("aid") {
        let mut open = String::new();
        let mut empty = el.clone();
        empty.children.clear();
        // the start tag as written with children
        write_el(&El { children: vec![Node::Text(String::new())], ..empty }, &mut open);
        let open_len = open.find('>').map_or(0, |i| i + 1);
        let text_len = match el.children.first() {
            Some(Node::Text(t)) => {
                let mut e = String::new();
                escape_text(t, &mut e);
                e.len()
            }
            _ => 0,
        };
        let mut t = String::new();
        escape_text(tail, &mut t);
        out.insert(aid.to_string(), (open_len + text_len, el.name.len() + 3 + t.len()));
    }
    let mut iter = el.children.iter().peekable();
    while let Some(node) = iter.next() {
        if let Node::El(e) = node {
            let tail = match iter.peek() {
                Some(Node::Text(t)) => t.as_str(),
                _ => "",
            };
            metrics(e, out, tail);
        }
    }
}

struct Skeleton {
    skeleton: String,
    chunks: Vec<Chunk>,
    start_pos: usize,
}

impl Skeleton {
    fn len(&self) -> usize {
        self.skeleton.len() + self.chunks.iter().map(|c| c.raw.len()).sum::<usize>()
    }
    /// The page put back together (empty if a piece would not fall in place).
    fn rebuild(&self) -> String {
        let mut out = self.skeleton.clone();
        for c in &self.chunks {
            if c.insert_pos > out.len() || !out.is_char_boundary(c.insert_pos) {
                return String::new();
            }
            out.insert_str(c.insert_pos, &c.raw);
        }
        out
    }
}

/// Whether a page put back together from its skeleton and chunks is the page: the same bytes,
/// or (when a text too long for one chunk was cut into `AmznBigTextBlock` spans, as kindlegen
/// does) well-formed with the same text in the same order.
fn goes_back_together(rebuilt: &str, whole: &str) -> bool {
    if rebuilt == whole {
        return true;
    }
    if !rebuilt.contains("AmznBigTextBlock") {
        return false;
    }
    let text = |xml: &str| -> Option<String> {
        let doc = roxmltree::Document::parse(xml).ok()?;
        Some(doc.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect())
    };
    matches!((text(rebuilt), text(whole)), (Some(a), Some(b)) if a == b)
}

fn render_root(root: &El) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let mut rooted = root.clone();
    rooted.attrs.insert(0, ("xmlns".into(), XHTML_NS.into()));
    write_el(&rooted, &mut out);
    out.push('\n');
    out
}

fn make_skeleton(mut root: El) -> AppResult<(Skeleton, String)> {
    let whole = render_root(&root);
    let mut chunker = Chunker { chunks: Vec::new(), selector: String::new() };
    {
        let body = body_mut(&mut root).ok_or_else(|| failed("a page without a body"))?;
        chunker.step_into(body);
    }
    let mut chunks = merge_small(chunker.chunks);
    let skeleton = render_root(&root);
    let mut sizes = HashMap::new();
    metrics(&root, &mut sizes, "");
    let mut pos = skeleton.find("<body").ok_or_else(|| failed("no body"))?;
    for chunk in &mut chunks {
        for aid in &chunk.starts {
            pos += sizes.get(aid).map_or(0, |m| m.0);
        }
        chunk.insert_pos = pos;
        pos += chunk.raw.len();
        for aid in &chunk.ends {
            pos += sizes.get(aid).map_or(0, |m| m.1);
        }
    }
    let skel = Skeleton { skeleton, chunks, start_pos: 0 };
    Ok((skel, whole))
}

// ---------------------------------------------------------------- indexes

#[derive(Clone, Copy)]
struct Tag {
    number: u8,
    per_entry: u8,
    mask: u8,
    end: u8,
}

const END: Tag = Tag { number: 0, per_entry: 0, mask: 0, end: 1 };

fn shifts(mask: u8) -> u32 {
    mask.trailing_zeros()
}

/// An index entry: its name and the values of each of its tags.
type Entry = (Vec<u8>, HashMap<&'static str, Vec<u64>>);

/// An index: entries and its strings (CNCX).
struct Index {
    tags: Vec<(&'static str, Tag)>,
    entries: Vec<Entry>,
    cncx: Vec<Vec<u8>>,
}

fn cncx(strings: &[String]) -> (HashMap<String, u64>, Vec<Vec<u8>>) {
    const LIMIT: usize = 0x10000 - 1024;
    let mut offsets = HashMap::new();
    let mut records: Vec<Vec<u8>> = Vec::new();
    let mut buf: Vec<u8> = Vec::new();
    let mut offset = 0u64;
    for s in strings {
        if offsets.contains_key(s) {
            continue;
        }
        let text: String = s.chars().take(500).collect();
        let text = if text.trim().is_empty() { "Unknown".to_string() } else { text.trim().to_string() };
        let mut raw = encint(text.len() as u64, true);
        raw.extend_from_slice(text.as_bytes());
        if buf.len() + raw.len() > LIMIT {
            records.push(align4(std::mem::take(&mut buf)));
            offset = records.len() as u64 * 0x10000;
        }
        buf.extend_from_slice(&raw);
        offsets.insert(s.clone(), offset);
        offset += raw.len() as u64;
    }
    if !buf.is_empty() {
        records.push(align4(buf));
    }
    (offsets, records)
}

impl Index {
    fn records(&self) -> AppResult<Vec<Vec<u8>>> {
        const HEADER: usize = 192;
        const LIMIT: usize = 0x10000 - HEADER - 1048;
        let control_count = self.tags.iter().filter(|(_, t)| t.end == 1).count();
        // each record: its entries, their offsets, how many, the last entry's name
        type Block = (Vec<u8>, Vec<u8>, usize, Vec<u8>);
        let mut blocks: Vec<Block> = vec![(Vec::new(), Vec::new(), 0, Vec::new())];
        for (name, values) in &self.entries {
            let mut raw = vec![name.len() as u8];
            raw.extend_from_slice(name);
            let mut control = Vec::new();
            let mut byte = 0u8;
            for (tag_name, tag) in &self.tags {
                if tag.end == 1 {
                    control.push(byte);
                    byte = 0;
                    continue;
                }
                let n = values.get(tag_name).map_or(0, Vec::len) / tag.per_entry as usize;
                byte |= tag.mask & ((n as u8) << shifts(tag.mask));
            }
            raw.extend(control);
            for (tag_name, tag) in &self.tags {
                if tag.end == 1 {
                    continue;
                }
                for v in values.get(tag_name).into_iter().flatten() {
                    raw.extend(encint(*v, true));
                }
            }
            let last = blocks.last_mut().expect("a block");
            if last.0.len() + last.1.len() + raw.len() + 2 > LIMIT {
                blocks.push((Vec::new(), Vec::new(), 0, Vec::new()));
            }
            let last = blocks.last_mut().expect("a block");
            last.1.extend_from_slice(&((HEADER + last.0.len()) as u16).to_be_bytes());
            last.0.extend_from_slice(&raw);
            last.2 += 1;
            last.3 = name.clone();
        }
        let mut records = Vec::new();
        for (index_block, idxt, count, _) in &blocks {
            let index_block = align4(index_block.clone());
            let mut idxt_block = b"IDXT".to_vec();
            idxt_block.extend_from_slice(idxt);
            let idxt_block = align4(idxt_block);
            let mut rec = b"INDX".to_vec();
            rec.extend(be32(HEADER as u32));
            rec.extend([0; 4]);
            rec.extend(be32(1));
            rec.extend([0; 4]);
            rec.extend(be32((HEADER + index_block.len()) as u32));
            rec.extend(be32(*count as u32));
            rec.extend([0xFF; 8]);
            rec.extend([0; 156]);
            rec.extend(index_block);
            rec.extend(idxt_block);
            if rec.len() > 0x10000 {
                return Err(failed("an index too large for its record"));
            }
            records.push(rec);
        }
        // TAGX
        let mut tag_bytes = Vec::new();
        for (_, t) in &self.tags {
            tag_bytes.extend([t.number, t.per_entry, t.mask, t.end]);
        }
        let mut tagx = b"TAGX".to_vec();
        tagx.extend(be32(12 + tag_bytes.len() as u32));
        tagx.extend(be32(control_count as u32));
        tagx.extend(&tag_bytes);
        // where each index record ends, as entries pointed at by the header's IDXT
        let mut geometry = Vec::new();
        let mut idxt = b"IDXT".to_vec();
        let mut pos = HEADER + tagx.len();
        for (_, _, count, last) in &blocks {
            let start = geometry.len();
            idxt.extend_from_slice(&(pos as u16).to_be_bytes());
            geometry.push(last.len() as u8);
            geometry.extend_from_slice(last);
            geometry.extend_from_slice(&(*count as u16).to_be_bytes());
            pos += geometry.len() - start;
        }
        let tagx = align4(tagx);
        let geometry = align4(geometry);
        let idxt = align4(idxt);
        let mut header = b"INDX".to_vec();
        header.extend(be32(HEADER as u32));
        header.extend([0; 8]);
        header.extend(be32(2));
        let idxt_offset = HEADER + tagx.len() + geometry.len();
        header.extend(be32(idxt_offset as u32));
        header.extend(be32(records.len() as u32));
        header.extend(be32(65001));
        header.extend(be32(NULL));
        header.extend(be32(self.entries.len() as u32));
        header.extend(be32(0));
        header.extend(be32(0));
        header.extend(be32(0));
        header.extend(be32(self.cncx.len() as u32));
        header.extend([0; 124]);
        header.extend(be32(HEADER as u32));
        header.extend([0; 8]);
        debug_assert_eq!(header.len(), HEADER);
        header.extend(tagx);
        header.extend(geometry);
        header.extend(idxt);
        let mut out = vec![align4(header)];
        out.extend(records);
        out.extend(self.cncx.iter().cloned());
        Ok(out)
    }
}

// ---------------------------------------------------------------- trailing byte sequences

#[derive(Clone, Debug)]
struct TocEntry {
    index: usize,
    offset: usize,
    length: usize,
    depth: usize,
    parent: Option<usize>,
    first_child: Option<usize>,
    last_child: Option<usize>,
    label: String,
    pos_fid: (usize, usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Spans,
    Ends,
    Starts,
    Completes,
}

#[derive(Clone, Debug)]
struct Local {
    index: usize,
    depth: usize,
    parent: Option<usize>,
    action: Action,
}

fn populate_strand(parent: Local, entries: &mut Vec<Local>) -> Vec<Local> {
    let mut out = vec![parent.clone()];
    if let Some(at) = entries.iter().position(|c| c.parent == Some(parent.index)) {
        let child = entries.remove(at);
        out.extend(populate_strand(child, entries));
    } else {
        let mut current = parent.index;
        let mut siblings = Vec::new();
        let mut i = 0;
        while i < entries.len() {
            let e = &entries[i];
            if e.depth == parent.depth && e.parent == parent.parent && e.index == current + 1 {
                current += 1;
                let e = entries.remove(i);
                if entries.iter().any(|c| c.parent == Some(e.index)) {
                    siblings.extend(populate_strand(e, entries));
                    break;
                }
                siblings.push(e);
            } else {
                i += 1;
            }
        }
        out.extend(siblings);
    }
    out
}

/// For one text record: the strands of the table of contents that touch it, by depth.
fn strands(mut entries: Vec<Local>) -> Vec<BTreeMap<usize, Vec<Local>>> {
    let mut out = Vec::new();
    while !entries.is_empty() {
        let top = entries.remove(0);
        let strand = populate_strand(top, &mut entries);
        let mut layers: BTreeMap<usize, Vec<Local>> = BTreeMap::new();
        // (by depth, in the order met: depth only grows along a strand)
        for e in strand {
            layers.entry(e.depth).or_default().push(e);
        }
        out.push(layers);
    }
    out
}

fn encode_tbs(value: i64, extra: &BTreeMap<u8, u64>, flag_size: u32) -> Vec<u8> {
    let mut flags = 0u64;
    for k in extra.keys() {
        flags |= *k as u64;
    }
    let mut v = (value as u64) << flag_size;
    for i in 0..flag_size {
        v |= flags & (1 << i);
    }
    let mut out = encint(v, true);
    if let Some(x) = extra.get(&0b10) {
        out.extend(encint(*x, true));
    }
    if let Some(x) = extra.get(&0b100) {
        out.push(*x as u8);
    }
    if let Some(x) = extra.get(&0b1) {
        out.extend(encint(*x, true));
    }
    out
}

fn sequences(strands: &[BTreeMap<usize, Vec<Local>>], tbs_type: u64) -> Option<Vec<(i64, BTreeMap<u8, u64>)>> {
    let mut out: Vec<(i64, BTreeMap<u8, u64>)> = Vec::new();
    let first = strands.first().and_then(|s| s.values().next()).and_then(|v| v.first()).map(|e| e.index);
    let mut last_index: Option<usize> = None;
    for strand in strands {
        let mut seqs: Vec<(i64, BTreeMap<u8, u64>)> = Vec::new();
        for entries in strand.values() {
            let mut extra = BTreeMap::new();
            if entries.last().expect("an entry").action == Action::Spans {
                extra.insert(0b1, 0);
            }
            if Some(entries[0].index) == first && out.is_empty() && seqs.is_empty() {
                extra.insert(0b10, tbs_type);
            }
            if entries.len() > 1 {
                extra.insert(0b100, entries.len() as u64);
            }
            let mut index = entries[0].index as i64 - entries[0].parent.map_or(0, |p| p as i64);
            if !out.is_empty() && seqs.is_empty() {
                index = last_index.expect("a previous strand") as i64 - entries[0].index as i64;
                if index < 0 {
                    if tbs_type == 5 {
                        index = -index;
                    } else {
                        return None;
                    }
                } else {
                    extra.insert(0b1000, 1);
                }
            }
            last_index = Some(entries.last().expect("an entry").index);
            seqs.push((index, extra));
        }
        for i in 0..seqs.len().saturating_sub(1) {
            if seqs[i].1.contains_key(&0b1) && seqs[i + 1].1.contains_key(&0b1) {
                seqs[i].1.remove(&0b1);
            }
        }
        out.extend(seqs);
    }
    Some(out)
}

/// The trailing byte sequence of each text record, telling which entries of the table of
/// contents start, end or span it.
fn trailing_sequences(entries: &[TocEntry], record_lengths: &[usize]) -> Vec<Vec<u8>> {
    let mut sorted: Vec<&TocEntry> = entries.iter().collect();
    sorted.sort_by_key(|e| e.offset);
    let mut per_record = Vec::new();
    let mut start = 0usize;
    for &len in record_lengths {
        let next = start + len;
        let mut local = Vec::new();
        for e in &sorted {
            if e.offset >= next {
                break;
            }
            if e.offset + e.length <= start {
                continue;
            }
            let start_offset = e.offset as i64 - start as i64;
            let length_offset = start_offset + e.length as i64;
            let action = if start_offset < 0 {
                if length_offset > len as i64 { Action::Spans } else { Action::Ends }
            } else if length_offset > len as i64 {
                Action::Starts
            } else {
                Action::Completes
            };
            local.push(Local { index: e.index, depth: e.depth, parent: e.parent, action });
        }
        per_record.push(strands(local));
        start = next;
    }
    let encode = |tbs_type: u64| -> Option<Vec<Vec<u8>>> {
        per_record
            .iter()
            .map(|s| {
                let seqs = sequences(s, tbs_type)?;
                let mut out = Vec::new();
                for (n, (value, extra)) in seqs.iter().enumerate() {
                    out.extend(encode_tbs(*value, extra, if n == 0 { 3 } else { 4 }));
                }
                Some(out)
            })
            .collect()
    };
    encode(8).or_else(|| encode(5)).unwrap_or_else(|| vec![Vec::new(); record_lengths.len()])
}

// ---------------------------------------------------------------- pictures and fonts

/// The orientation an EXIF block (an APP1 body, "Exif\0\0" then TIFF) gives, if any.
fn exif_orientation(app1: &[u8]) -> Option<u16> {
    let tiff = app1.get(6..)?;
    let le = match tiff.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |o: usize| tiff.get(o..o + 2).map(|b| if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) });
    let u32_at = |o: usize| tiff.get(o..o + 4).map(|b| if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) });
    let ifd = u32_at(4)? as usize;
    let count = u16_at(ifd)? as usize;
    (0..count).find_map(|k| {
        let entry = ifd + 2 + k * 12;
        (u16_at(entry)? == 0x0112).then(|| u16_at(entry + 8)).flatten()
    })
}

/// The JFIF header the Kindle needs before it shows a JPEG.
const JFIF: [u8; 18] = [0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0];

/// A JPEG as the Kindle shows it, without decoding it when it can be helped: the JFIF header
/// added if missing, the EXIF block (which keeps covers from showing) taken out. Only a photo
/// that EXIF says to turn is decoded, turned and encoded again.
fn jpeg_for_kindle(data: &[u8]) -> Option<Vec<u8>> {
    let mut kept: Vec<&[u8]> = Vec::new();
    let (mut jfif, mut orientation) = (false, None);
    let mut i = 2;
    let whole = loop {
        if i + 4 > data.len() || data[i] != 0xFF {
            break false;
        }
        let marker = data[i + 1];
        if marker == 0xDA {
            break true;
        }
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) || marker == 0xFF {
            kept.push(&data[i..i + 2]);
            i += 2;
            continue;
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        if len < 2 || i + 2 + len > data.len() {
            break false;
        }
        let body = &data[i + 4..i + 2 + len];
        if marker == 0xE0 && body.starts_with(b"JFIF\0") {
            jfif = true;
        }
        if marker == 0xE1 && body.starts_with(b"Exif\0") {
            orientation = exif_orientation(body);
        } else {
            kept.push(&data[i..i + 2 + len]);
        }
        i += 2 + len;
    };
    if whole && orientation.is_none_or(|o| o <= 1) {
        let mut out = Vec::with_capacity(data.len() + JFIF.len());
        out.extend_from_slice(&data[..2]);
        if !jfif {
            out.extend_from_slice(&JFIF);
        }
        for segment in kept {
            out.extend_from_slice(segment);
        }
        out.extend_from_slice(&data[i..]);
        return Some(out);
    }
    // (decoded within the limits of a book's pictures, and turned upright)
    encode_jpeg(&bounds::picture(data).ok()?, 90)
}

fn encode_jpeg(img: &image::DynamicImage, quality: u8) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let rgb = img.to_rgb8();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&rgb).ok()?;
    Some(out)
}

/// A picture as the Kindle shows it: JPEGs with the JFIF header it needs and without the EXIF
/// that hides covers (turned upright first), WebP made into PNG. None for what it cannot show.
fn kindle_picture(data: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    match book::image_type(data)?.0 {
        "image/jpeg" => Some((jpeg_for_kindle(data)?, "image/jpeg")),
        "image/png" => Some((data.to_vec(), "image/png")),
        "image/gif" => Some((data.to_vec(), "image/gif")),
        "image/webp" => {
            let img = bounds::picture(data).ok()?;
            let mut out = Vec::new();
            img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).ok()?;
            Some((out, "image/png"))
        }
        _ => None,
    }
}

/// The small picture the Kindle shows in its library: at most 180 × 240 and 16 KB.
fn thumbnail(data: &[u8]) -> Option<Vec<u8>> {
    let img = bounds::picture(data).ok()?;
    let img = img.thumbnail(MAX_THUMB.0, MAX_THUMB.1);
    (1..=9).rev().map(|q| q * 10).find_map(|q| encode_jpeg(&img, q as u8).filter(|j| j.len() <= MAX_THUMB_BYTES))
}

/// A font record: the font compressed, its first 1,040 bytes scrambled with a key as the Kindle
/// expects.
fn font_record(data: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    let _ = z.write_all(data);
    let mut packed = z.finish().unwrap_or_default();
    let mut flags = 0b1u32;
    let mut key = Vec::new();
    if packed.len() >= 1040 {
        flags |= 0b10;
        key = uuid::Uuid::new_v4().as_bytes().iter().chain(uuid::Uuid::new_v4().as_bytes()).take(20).copied().collect();
        for i in 0..1040 {
            packed[i] ^= key[i % 20];
        }
    }
    let key_start = 24u32;
    let data_start = key_start + key.len() as u32;
    let mut out = b"FONT".to_vec();
    for v in [data.len() as u32, flags, data_start, key.len() as u32, key_start] {
        out.extend(be32(v));
    }
    out.extend(key);
    out.extend(packed);
    out
}

// ---------------------------------------------------------------- the book

/// The MOBI language code for a BCP 47 tag.
fn language_code(lang: Option<&str>) -> u32 {
    const CODES: [(&str, u32); 74] = [
        ("af", 54),
        ("ar", 1),
        ("as", 77),
        ("az", 44),
        ("be", 35),
        ("bg", 2),
        ("bn", 69),
        ("ca", 3),
        ("cs", 5),
        ("da", 6),
        ("de", 7),
        ("el", 8),
        ("en", 9),
        ("es", 10),
        ("et", 37),
        ("eu", 45),
        ("fa", 41),
        ("fi", 11),
        ("fo", 56),
        ("fr", 12),
        ("gu", 71),
        ("he", 13),
        ("hi", 57),
        ("hr", 26),
        ("hu", 14),
        ("hy", 43),
        ("id", 33),
        ("is", 15),
        ("it", 16),
        ("ja", 17),
        ("ka", 55),
        ("kk", 63),
        ("kn", 75),
        ("ko", 18),
        ("kok", 87),
        ("lt", 39),
        ("lv", 38),
        ("mk", 47),
        ("ml", 76),
        ("mr", 78),
        ("ms", 62),
        ("mt", 58),
        ("ne", 97),
        ("nl", 19),
        ("no", 20),
        ("nb", 20),
        ("nn", 20),
        ("or", 72),
        ("pa", 70),
        ("pl", 21),
        ("pt", 22),
        ("rm", 23),
        ("ro", 24),
        ("ru", 25),
        ("sa", 79),
        ("se", 59),
        ("sk", 27),
        ("sl", 36),
        ("sq", 28),
        ("sr", 26),
        ("st", 48),
        ("sv", 29),
        ("sw", 65),
        ("ta", 73),
        ("te", 74),
        ("th", 30),
        ("tn", 50),
        ("tr", 31),
        ("ts", 49),
        ("tt", 68),
        ("uk", 34),
        ("ur", 32),
        ("vi", 42),
        ("zh", 4),
    ];
    let primary = lang.unwrap_or("").split(['-', '_']).next().unwrap_or("").to_lowercase();
    // three-letter codes calibre writes for common languages
    let primary = match primary.as_str() {
        "eng" => "en",
        "fra" | "fre" => "fr",
        "deu" | "ger" => "de",
        "spa" => "es",
        "ita" => "it",
        "por" => "pt",
        "nld" | "dut" => "nl",
        "rus" => "ru",
        "jpn" => "ja",
        "zho" | "chi" => "zh",
        other => other,
    };
    CODES.iter().find(|(c, _)| *c == primary).map_or(0, |(_, n)| *n)
}

fn exth(book: &Book, cover: Option<u32>, thumb: Option<u32>, resources: Option<u32>, start: Option<u32>) -> Vec<u8> {
    let mut items: Vec<(u32, Vec<u8>)> = Vec::new();
    let collapse = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    for author in &book.meta.authors {
        items.push((100, collapse(author).into_bytes()));
    }
    if let Some(p) = book.meta.publisher.as_ref().filter(|p| !p.trim().is_empty()) {
        items.push((101, collapse(p).into_bytes()));
    }
    if let Some(d) = book.meta.description.as_ref().filter(|d| !d.trim().is_empty()) {
        items.push((103, d.trim().as_bytes().to_vec()));
    }
    if let Some(isbn) = &book.meta.isbn {
        items.push((104, isbn.clone().into_bytes()));
    }
    for tag in &book.meta.tags {
        items.push((105, collapse(tag).into_bytes()));
    }
    let date = book
        .meta
        .published
        .clone()
        .filter(|d| !d.trim().is_empty())
        .unwrap_or_else(|| crate::folder::card::iso(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)));
    items.push((106, date.into_bytes()));
    if let Some(lang) = book.meta.language.as_ref().filter(|l| *l != "und") {
        items.push((524, lang.split(['-', '_']).next().unwrap_or(lang).as_bytes().to_vec()));
    }
    let title = if book.meta.title.trim().is_empty() { "Unknown".to_string() } else { book.meta.title.trim().to_string() };
    items.push((503, title.into_bytes()));
    let uuid = book.meta.uuid.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    // the identifier as ASIN, and the type of document "e-book": the Kindle then shows the cover
    // and keeps the reading position in sync
    items.push((113, uuid.clone().into_bytes()));
    items.push((112, format!("armarius:{uuid}").into_bytes()));
    items.push((501, b"EBOK".to_vec()));
    // what kindlegen 2 writes about itself
    for (code, value) in [
        (
            204u32,
            if cfg!(windows) {
                200u32
            } else if cfg!(target_os = "macos") {
                202
            } else {
                201
            },
        ),
        (205, 2),
        (206, 9),
        (207, 0),
    ] {
        items.push((code, be32(value).to_vec()));
    }
    items.push((535, b"0730-890adc2".to_vec()));
    if let Some(c) = cover {
        items.push((201, be32(c).to_vec()));
        items.push((203, be32(0).to_vec()));
    }
    if let Some(t) = thumb {
        items.push((202, be32(t).to_vec()));
        items.push((129, format!("kindle:embed:{}", base32(t as u64, 4)).into_bytes()));
    }
    if let Some(s) = start {
        items.push((116, be32(s).to_vec()));
    }
    if let Some(n) = resources {
        items.push((125, be32(n).to_vec()));
        items.push((131, be32(0).to_vec()));
    }
    items.push((528, b"true".to_vec()));
    let mut body = Vec::new();
    for (code, data) in &items {
        body.extend(be32(*code));
        body.extend(be32(data.len() as u32 + 8));
        body.extend(data);
    }
    let mut out = b"EXTH".to_vec();
    out.extend(be32(body.len() as u32 + 12));
    out.extend(be32(items.len() as u32));
    out.extend(body);
    // always at least one byte of padding
    let pad = 4 - (out.len() % 4);
    out.extend(std::iter::repeat_n(0u8, pad));
    out
}

const FLIS: &[u8] = b"FLIS\0\0\0\x08\0\x41\0\0\0\0\0\0\xff\xff\xff\xff\0\x01\0\x03\0\0\0\x03\0\0\0\x01\xff\xff\xff\xff";

fn fcis(text_length: usize) -> Vec<u8> {
    let mut out = b"FCIS\x00\x00\x00\x14\x00\x00\x00\x10\x00\x00\x00\x02\x00\x00\x00\x00".to_vec();
    out.extend(be32(text_length as u32));
    out.extend_from_slice(b"\x00\x00\x00\x00\x00\x00\x00\x28\x00\x00\x00\x00\x00\x00\x00");
    out.extend_from_slice(b"\x28\x00\x00\x00\x08\x00\x01\x00\x01\x00\x00\x00\x00");
    out
}

/// Splits the text into records of 4,096 bytes; a character cut in two is finished in the
/// record's trailing "multibyte" entry. Returns the records (compressed) and their lengths.
fn text_records(text: &[u8]) -> (Vec<Vec<u8>>, Vec<usize>) {
    let mut records = Vec::new();
    let mut lengths = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let end = (at + RECORD_SIZE).min(text.len());
        // the bytes after `end` needed to finish the last character
        let mut overlap = 0;
        if end < text.len() {
            let mut start = end;
            while start > at && (text[start - 1] & 0xC0) == 0x80 {
                start -= 1;
            }
            if start > at && text[start - 1] >= 0xC0 {
                let lead = text[start - 1];
                let need = if lead >= 0xF0 {
                    4
                } else if lead >= 0xE0 {
                    3
                } else {
                    2
                };
                let have = end - (start - 1);
                if have < need {
                    overlap = need - have;
                }
            }
        }
        let data = &text[at..end];
        let mut record = palm::compress(data);
        record.extend_from_slice(&text[end..end + overlap]);
        record.push(overlap as u8);
        lengths.push(data.len());
        records.push(record);
        at = end;
    }
    (records, lengths)
}

struct Built {
    text: Vec<u8>,
    flows_len: Vec<usize>,
    skeletons: Vec<Skeleton>,
    chunk_table: Vec<(usize, String, usize, usize, usize, usize)>,
    aid_offsets: HashMap<String, (usize, usize, usize)>,
    id_map: HashMap<(String, String), String>,
}

/// The pages of the book prepared for the Kindle, chunked, with the text of every flow.
#[allow(clippy::type_complexity)]
fn build_text(book: &Book, embed: &dyn Fn(&str, &str) -> Option<String>, flows: &mut Vec<String>, svg_files: &HashMap<String, usize>, css_files: &HashMap<String, usize>) -> AppResult<Built> {
    let spine: Vec<&str> = book.spine.iter().map(String::as_str).filter(|h| book.item(h).is_some_and(|i| i.media_type == book::XHTML || i.media_type == "text/html")).collect();
    let mut pages: Vec<(String, El)> = Vec::new();
    // whether the first page names the cover picture (an <img> or an SVG wrapper around it)
    let mut first_names_cover = false;
    for href in &spine {
        let raw = String::from_utf8_lossy(&book.item(href).expect("in the spine").data).into_owned();
        if pages.is_empty()
            && let Some(cover) = &book.cover
        {
            let name = cover.rsplit('/').next().unwrap_or(cover);
            first_names_cover = raw.contains(name) || raw.contains(&book::percent_encode(name));
        }
        let parsed = roxmltree::Document::parse_with_options(&raw, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() })
            .ok()
            .map(|_| raw.clone())
            .unwrap_or_else(|| super::xhtml::to_xhtml(&raw, &book.meta.title, None));
        let doc = roxmltree::Document::parse_with_options(&parsed, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }).map_err(failed)?;
        let mut svgs = Vec::new();
        let page_embed = |link: &str| embed(href, link);
        let Some(Node::El(mut root)) = to_tree(doc.root_element(), &mut svgs, &page_embed) else { continue };
        root.name = "html".into();
        // inline SVG pictures become flows of their own
        let base = flows.len();
        flows.extend(svgs);
        walk_mut(
            &mut root,
            &mut |el, _| {
                if let Some(src) = el.attr("src").and_then(|s| s.strip_prefix("\u{1}svg:")).and_then(|n| n.parse::<usize>().ok()) {
                    el.set_attr("src", &format!("kindle:flow:{}?mime=image/svg+xml", base32((base + src) as u64, 4)));
                }
            },
            0,
        );
        pages.push((href.to_string(), root));
    }

    // the page that only shows the cover: the Kindle shows the cover by itself
    if let (true, Some((_, first))) = (first_names_cover, pages.first()) {
        let mut text = String::new();
        let mut pictures = Vec::new();
        if let Some(b) = body(first) {
            walk(b, &mut |el| {
                for child in &el.children {
                    if let Node::Text(t) = child {
                        text.push_str(t);
                    }
                }
                if let Some(src) = el.attr("src").or(el.attr("href")) {
                    pictures.push(src.to_string());
                }
            });
        }
        if pages.len() > 1 && text.trim().is_empty() && pictures.len() == 1 {
            pages.remove(0);
        }
    }
    if pages.is_empty() {
        return Err(failed("the book has no pages"));
    }

    // style sheets
    let mut inline_flows: HashMap<String, usize> = HashMap::new();
    for (href, root) in &mut pages {
        let head = root.children.iter_mut().find_map(|c| match c {
            Node::El(e) if e.name == "head" => Some(e),
            _ => None,
        });
        if let Some(head) = head {
            let mut kept = Vec::new();
            for child in std::mem::take(&mut head.children) {
                match child {
                    Node::El(mut e) if e.name == "link" && e.attr("rel").is_some_and(|r| r.to_lowercase().contains("stylesheet")) => {
                        let target = e.attr("href").and_then(|h| book::resolve(href, h)).map(|(t, _)| t);
                        if let Some(n) = target.and_then(|t| css_files.get(&t)) {
                            e.set_attr("href", &format!("kindle:flow:{}?mime=text/css", base32(*n as u64, 4)));
                            kept.push(Node::El(e));
                        }
                    }
                    Node::El(e) if e.name == "style" => {
                        let css: String = e.children.iter().filter_map(|c| if let Node::Text(t) = c { Some(t.as_str()) } else { None }).collect();
                        if css.trim().is_empty() {
                            continue;
                        }
                        let css = css_links(&css, href, embed, css_files);
                        let n = *inline_flows.entry(css.clone()).or_insert_with(|| {
                            flows.push(css.clone());
                            flows.len() - 1
                        });
                        kept.push(Node::El(El {
                            name: "link".into(),
                            attrs: vec![("type".into(), "text/css".into()), ("rel".into(), "stylesheet".into()), ("href".into(), format!("kindle:flow:{}?mime=text/css", base32(n as u64, 4)))],
                            children: Vec::new(),
                        }));
                    }
                    Node::El(e) if e.name == "script" => {}
                    other => kept.push(other),
                }
            }
            head.children = kept;
        }
    }

    // pictures, internal links, anchors
    let spine_set: HashSet<String> = pages.iter().map(|(h, _)| h.clone()).collect();
    let mut link_map: HashMap<String, (String, String)> = HashMap::new();
    let mut count = 0u64;
    for (href, root) in &mut pages {
        let mut seen: HashSet<String> = HashSet::new();
        walk_mut(
            root,
            &mut |el, _| {
                el.remove_attr("aid");
                el.remove_attr("cid");
                for attr in ["id", "name"] {
                    if let Some(v) = el.attr(attr).map(str::to_string)
                        && !seen.insert(v)
                    {
                        el.remove_attr(attr);
                    }
                }
                if el.name == "a"
                    && el.attr("id").is_none()
                    && let Some(name) = el.attr("name").map(str::to_string)
                {
                    el.set_attr("id", &name);
                }
                if el.name == "img"
                    && let Some(src) = el.attr("src").map(str::to_string)
                    && !src.starts_with("kindle:")
                {
                    let target = book::resolve(href, &src).map(|(t, _)| t);
                    if let Some(n) = target.as_ref().and_then(|t| svg_files.get(t)) {
                        el.set_attr("src", &format!("kindle:flow:{}?mime=image/svg+xml", base32(*n as u64, 4)));
                    } else if let Some(p) = embed(href, &src) {
                        el.set_attr("src", &p);
                    }
                }
                if el.name == "a"
                    && let Some(link) = el.attr("href").map(str::to_string)
                    && let Some((target, fragment)) = book::resolve(href, &link)
                    && spine_set.contains(&target)
                {
                    count += 1;
                    let placeholder = format!("kindle:pos:fid:0000:off:{}", base32(count, 10));
                    link_map.insert(placeholder.clone(), (target, fragment.unwrap_or_default()));
                    el.set_attr("href", &placeholder);
                }
                // a body with a set height shows black pages on some Kindles
                if el.name == "body"
                    && let Some(style) = el.attr("style").map(str::to_string)
                {
                    let kept: Vec<&str> = style.split(';').filter(|d| !d.trim().to_lowercase().starts_with("height")).collect();
                    el.set_attr("style", &kept.join(";"));
                }
            },
            0,
        );
    }

    // aids
    let mut id_map: HashMap<(String, String), String> = HashMap::new();
    let mut cid = 0u64;
    for (i, (href, root)) in pages.iter_mut().enumerate() {
        let base = i as u64 * 1_000_000;
        let mut j = 0u64;
        fn assign(el: &mut El, in_table: bool, href: &str, base: u64, j: &mut u64, cid: &mut u64, id_map: &mut HashMap<(String, String), String>) {
            let id = el.attr("id").map(str::to_string);
            let table = in_table || el.name == "table";
            if id.is_some() || AID_ABLE.contains(&el.name.as_str()) {
                if table {
                    if let Some(id) = &id {
                        *cid += 1;
                        let value = format!("c{cid}");
                        el.set_attr("cid", &value);
                        id_map.insert((href.to_string(), id.clone()), value);
                    }
                } else {
                    let value = base32(base + *j, 0);
                    el.attrs.push(("aid".into(), value.clone()));
                    if el.name == "body" {
                        id_map.insert((href.to_string(), String::new()), value.clone());
                    }
                    if let Some(id) = &id {
                        id_map.insert((href.to_string(), id.clone()), value);
                    }
                    *j += 1;
                }
            }
            for child in &mut el.children {
                if let Node::El(e) = child {
                    assign(e, table, href, base, j, cid, id_map);
                }
            }
        }
        // the root keeps only its language, class and style
        root.attrs.retain(|(k, _)| matches!(k.as_str(), "lang" | "class" | "style"));
        for child in &mut root.children {
            if let Node::El(e) = child {
                assign(e, false, href, base, &mut j, &mut cid, &mut id_map);
            }
        }
    }

    // chunks
    let mut skeletons = Vec::new();
    for (_, root) in pages {
        let (skel, whole) = make_skeleton(root)?;
        if !goes_back_together(&skel.rebuild(), &whole) {
            return Err(failed("a page could not be cut into pieces and put back together"));
        }
        skeletons.push(skel);
    }
    let mut start = 0;
    for s in &mut skeletons {
        s.start_pos = start;
        start += s.len();
    }
    let mut chunk_table = Vec::new();
    let mut seq = 0;
    for (file, s) in skeletons.iter().enumerate() {
        let mut cp = 0;
        for c in &s.chunks {
            chunk_table.push((c.insert_pos + s.start_pos, c.selector.clone(), file, seq, cp, c.raw.len()));
            cp += c.raw.len();
            seq += 1;
        }
    }
    if chunk_table.is_empty() {
        return Err(failed("the book has no text"));
    }

    // where each aid is: (chunk, offset in it, offset in the text)
    let rebuilt: String = skeletons.iter().map(Skeleton::rebuild).collect();
    let pattern = regex::Regex::new(r#"<[^>]+? [ac]id="([cA-Z0-9]+)""#).expect("a pattern");
    let mut aid_offsets = HashMap::new();
    let mut c = 0;
    for m in pattern.captures_iter(&rebuilt) {
        let offset = m.get(0).expect("a match").start();
        while c + 1 < chunk_table.len() && chunk_table[c].0 + chunk_table[c].5 <= offset && chunk_table[c + 1].0 <= offset {
            c += 1;
        }
        let (insert, _, _, seq, _, len) = chunk_table[c];
        let place = if insert <= offset && offset < insert + len {
            (seq, offset - insert, offset)
        } else if insert > offset {
            (seq, 0, offset)
        } else if c + 1 < chunk_table.len() {
            (chunk_table[c + 1].3, 0, offset)
        } else {
            (seq, offset - insert, offset)
        };
        aid_offsets.insert(m[1].to_string(), place);
    }

    // the links, now that every target has a place (same length: offsets do not move)
    let text: String = skeletons.iter().map(|s| format!("{}{}", s.skeleton, s.chunks.iter().map(|c| c.raw.as_str()).collect::<String>())).collect();
    let placeholders = regex::Regex::new("kindle:pos:fid:0000:off:[0-9A-V]{10}").expect("a pattern");
    let text = placeholders
        .replace_all(&text, |c: &regex::Captures| {
            let placeholder = &c[0];
            let place = link_map.get(placeholder).and_then(|(target, fragment)| {
                let aid = id_map.get(&(target.clone(), fragment.clone())).or_else(|| id_map.get(&(target.clone(), String::new())))?;
                aid_offsets.get(aid)
            });
            match place {
                Some((pos, fid, _)) => format!("kindle:pos:fid:{}:off:{}", base32(*pos as u64, 4), base32(*fid as u64, 10)),
                None => placeholder.to_string(),
            }
        })
        .into_owned();
    let flow0 = text.len();
    let mut all = text.into_bytes();
    let mut flows_len = vec![flow0];
    for f in flows.iter().skip(1) {
        all.extend_from_slice(f.as_bytes());
        flows_len.push(f.len());
    }
    Ok(Built { text: all, flows_len, skeletons, chunk_table, aid_offsets, id_map })
}

/// Links inside a style sheet (`url(…)`, `@import`) made into Kindle references.
fn css_links(css: &str, from: &str, embed: &dyn Fn(&str, &str) -> Option<String>, css_files: &HashMap<String, usize>) -> String {
    let import = regex::Regex::new(r#"@import\s+(?:url\(\s*)?['"]?([^'")\s;]+)['"]?\s*\)?"#).expect("a pattern");
    let css = import.replace_all(css, |c: &regex::Captures| match book::resolve(from, &c[1]).and_then(|(t, _)| css_files.get(&t)) {
        Some(n) => format!("@import url(kindle:flow:{}?mime=text/css)", base32(*n as u64, 4)),
        None => c[0].to_string(),
    });
    let url = regex::Regex::new(r#"url\(\s*['"]?([^'")]+?)['"]?\s*\)"#).expect("a pattern");
    url.replace_all(&css, |c: &regex::Captures| {
        if c[1].starts_with("kindle:") {
            return c[0].to_string();
        }
        match embed(from, &c[1]) {
            Some(p) => format!("url({p})"),
            None => c[0].to_string(),
        }
    })
    .into_owned()
}

/// Makes the AZW3 of `book`.
pub fn build(book: &Book) -> AppResult<Vec<u8>> {
    // pictures and fonts, numbered from 1 as the Kindle counts its resources
    let mut resources: Vec<Vec<u8>> = Vec::new();
    let mut by_href: HashMap<String, (usize, Option<&'static str>)> = HashMap::new();
    let mut has_fonts = false;
    let mut cover_offset = None;
    let mut thumb_offset = None;
    // what pages and style sheets point at, to leave the rest out
    let mut used: HashSet<String> = HashSet::new();
    let link = regex::Regex::new(r#"(?:src|href)\s*=\s*["']([^"']+)["']|url\(\s*['"]?([^'")]+?)['"]?\s*\)"#).expect("a pattern");
    for item in &book.items {
        if item.media_type == book::XHTML || item.media_type == "text/css" || item.media_type == "image/svg+xml" {
            let text = String::from_utf8_lossy(&item.data);
            for c in link.captures_iter(&text) {
                let l = c.get(1).or(c.get(2)).map(|m| m.as_str()).unwrap_or("");
                if let Some((t, _)) = book::resolve(&item.href, &html_escape::decode_html_entities(l)) {
                    used.insert(t);
                }
            }
        }
    }
    // (pictures are prepared side by side: a few of them may have to be decoded)
    use rayon::prelude::*;
    let pictures: Vec<(&book::Item, bool)> = book
        .items
        .iter()
        .map(|item| (item, book.cover.as_deref() == Some(item.href.as_str())))
        .filter(|(item, is_cover)| item.media_type.starts_with("image/") && item.media_type != "image/svg+xml" && (used.contains(&item.href) || *is_cover))
        .collect();
    let prepared: Vec<_> = pictures
        .par_iter()
        .map(|(item, is_cover)| {
            let picture = kindle_picture(&item.data);
            let thumb = if *is_cover { picture.as_ref().and_then(|(data, _)| thumbnail(data)) } else { None };
            (picture, thumb)
        })
        .collect();
    for ((item, is_cover), (picture, thumb)) in pictures.iter().zip(prepared) {
        let Some((data, mime)) = picture else { continue };
        resources.push(data);
        by_href.insert(item.href.clone(), (resources.len(), Some(mime)));
        if *is_cover {
            cover_offset = Some(resources.len() as u32 - 1);
            if let Some(t) = thumb {
                resources.push(t);
                thumb_offset = Some(resources.len() as u32 - 1);
            }
        }
    }
    for item in &book.items {
        let lower = item.href.to_lowercase();
        if (lower.ends_with(".ttf") || lower.ends_with(".otf")) && used.contains(&item.href) {
            resources.push(font_record(&item.data));
            by_href.insert(item.href.clone(), (resources.len(), None));
            has_fonts = true;
        }
    }
    let embed = |from: &str, link: &str| -> Option<String> {
        let (target, _) = book::resolve(from, &html_escape::decode_html_entities(link))?;
        let (n, mime) = by_href.get(&target)?;
        Some(match mime {
            Some(m) => format!("kindle:embed:{}?mime={m}", base32(*n as u64, 4)),
            None => format!("kindle:embed:{}", base32(*n as u64, 4)),
        })
    };

    // flows: 0 is the text; style sheets and SVG pictures follow
    let mut flows: Vec<String> = vec![String::new()];
    let mut css_files: HashMap<String, usize> = HashMap::new();
    for item in book.items.iter().filter(|i| i.media_type == "text/css") {
        css_files.insert(item.href.clone(), flows.len());
        flows.push(String::new());
    }
    for item in book.items.iter().filter(|i| i.media_type == "text/css") {
        let css = String::from_utf8_lossy(&item.data).into_owned();
        flows[css_files[&item.href]] = css_links(&css, &item.href, &embed, &css_files);
    }
    let mut svg_files: HashMap<String, usize> = HashMap::new();
    for item in book.items.iter().filter(|i| i.media_type == "image/svg+xml") {
        svg_files.insert(item.href.clone(), flows.len());
        flows.push(String::from_utf8_lossy(&item.data).into_owned());
    }
    let built = build_text(book, &embed, &mut flows, &svg_files, &css_files)?;

    // text records
    let mut records: Vec<Vec<u8>> = vec![Vec::new()];
    let (mut text_records, lengths) = text_records(&built.text);
    let last_text = text_records.len();

    // the table of contents
    let toc = book.toc_or_pages();
    let mut flat: Vec<(Toc, usize, Option<usize>, Vec<usize>)> = Vec::new();
    fn flatten(entries: &[Toc], depth: usize, parent: Option<usize>, out: &mut Vec<(Toc, usize, Option<usize>, Vec<usize>)>) {
        for e in entries {
            let me = out.len();
            out.push((Toc { children: Vec::new(), ..e.clone() }, depth, parent, Vec::new()));
            if let Some(p) = parent {
                out[p].3.push(me);
            }
            flatten(&e.children, depth + 1, Some(me), out);
        }
    }
    flatten(&toc, 0, None, &mut flat);
    let first_place = (built.chunk_table[0].3, 0usize, built.chunk_table[0].0);
    let places: Vec<(usize, usize, usize)> = flat
        .iter()
        .map(|(t, ..)| {
            let (href, fragment) = t.href.split_once('#').map_or((t.href.as_str(), ""), |(h, f)| (h, f));
            built
                .id_map
                .get(&(href.to_string(), fragment.to_string()))
                .or_else(|| built.id_map.get(&(href.to_string(), String::new())))
                .and_then(|a| built.aid_offsets.get(a))
                .copied()
                .unwrap_or(first_place)
        })
        .collect();
    // sorted by depth, then place in the text, as the Kindle needs
    let mut order: Vec<usize> = (0..flat.len()).collect();
    order.sort_by_key(|&i| (flat[i].1, places[i].2, i));
    let new_index: HashMap<usize, usize> = order.iter().enumerate().map(|(n, &i)| (i, n)).collect();
    let mut entries: Vec<TocEntry> = order
        .iter()
        .enumerate()
        .map(|(n, &i)| {
            let (t, depth, parent, children) = &flat[i];
            TocEntry {
                index: n,
                offset: places[i].2,
                length: 0,
                depth: *depth,
                parent: parent.map(|p| new_index[&p]),
                first_child: children.first().map(|c| new_index[c]),
                last_child: children.last().map(|c| new_index[c]),
                label: if t.title.trim().is_empty() { "Unknown".into() } else { t.title.clone() },
                pos_fid: (places[i].0, places[i].1),
            }
        })
        .collect();
    let flow0 = built.flows_len[0];
    let lengths_of: Vec<usize> = entries.iter().map(|e| entries.iter().filter(|o| o.depth <= e.depth && o.offset > e.offset).map(|o| o.offset).min().unwrap_or(flow0) - e.offset).collect();
    for (e, l) in entries.iter_mut().zip(lengths_of) {
        e.length = l;
    }
    let has_tbs = !entries.is_empty();
    if has_tbs {
        for (record, tbs) in text_records.iter_mut().zip(trailing_sequences(&entries, &lengths)) {
            record.extend(trailing_entry(&tbs));
        }
    }
    let text_size: usize = text_records.iter().map(Vec::len).sum();
    records.extend(text_records);
    if !text_size.is_multiple_of(4) {
        records.push(vec![0; text_size % 4]);
    }
    let first_non_text = records.len();

    // FDST: where each flow starts and ends
    let mut fdst = b"FDST".to_vec();
    fdst.extend(be32(12));
    fdst.extend(be32(built.flows_len.len() as u32));
    let mut at = 0u32;
    for len in &built.flows_len {
        fdst.extend(be32(at));
        at += *len as u32;
        fdst.extend(be32(at));
    }

    // indexes
    let (chunk_strings, chunk_cncx) = cncx(&built.chunk_table.iter().map(|c| c.1.clone()).collect::<Vec<_>>());
    let chunk_index = Index {
        tags: vec![
            ("cncx", Tag { number: 2, per_entry: 1, mask: 1, end: 0 }),
            ("file", Tag { number: 3, per_entry: 1, mask: 2, end: 0 }),
            ("seq", Tag { number: 4, per_entry: 1, mask: 4, end: 0 }),
            ("geometry", Tag { number: 6, per_entry: 2, mask: 8, end: 0 }),
            ("", END),
        ],
        entries: built
            .chunk_table
            .iter()
            .map(|(insert, selector, file, seq, start, len)| {
                let mut v = HashMap::new();
                v.insert("cncx", vec![chunk_strings[selector]]);
                v.insert("file", vec![*file as u64]);
                v.insert("seq", vec![*seq as u64]);
                v.insert("geometry", vec![*start as u64, *len as u64]);
                (format!("{insert:010}").into_bytes(), v)
            })
            .collect(),
        cncx: chunk_cncx,
    };
    let skel_index = Index {
        tags: vec![("count", Tag { number: 1, per_entry: 1, mask: 3, end: 0 }), ("geometry", Tag { number: 6, per_entry: 2, mask: 12, end: 0 }), ("", END)],
        entries: built
            .skeletons
            .iter()
            .enumerate()
            .map(|(n, s)| {
                let mut v = HashMap::new();
                // (written twice, as kindlegen does)
                v.insert("count", vec![s.chunks.len() as u64, s.chunks.len() as u64]);
                v.insert("geometry", vec![s.start_pos as u64, s.skeleton.len() as u64, s.start_pos as u64, s.skeleton.len() as u64]);
                (format!("SKEL{n:010}").into_bytes(), v)
            })
            .collect(),
        cncx: Vec::new(),
    };
    let chunk_at = records.len();
    records.extend(chunk_index.records()?);
    let skel_at = records.len();
    records.extend(skel_index.records()?);
    let mut ncx_at = NULL;
    if !entries.is_empty() {
        let (labels, ncx_cncx) = cncx(&entries.iter().map(|e| e.label.clone()).collect::<Vec<_>>());
        let width = format!("{:X}", entries.len().saturating_sub(1)).len().max(2);
        let ncx = Index {
            tags: vec![
                ("offset", Tag { number: 1, per_entry: 1, mask: 1, end: 0 }),
                ("length", Tag { number: 2, per_entry: 1, mask: 2, end: 0 }),
                ("label", Tag { number: 3, per_entry: 1, mask: 4, end: 0 }),
                ("depth", Tag { number: 4, per_entry: 1, mask: 8, end: 0 }),
                ("parent", Tag { number: 21, per_entry: 1, mask: 16, end: 0 }),
                ("first_child", Tag { number: 22, per_entry: 1, mask: 32, end: 0 }),
                ("last_child", Tag { number: 23, per_entry: 1, mask: 64, end: 0 }),
                ("pos_fid", Tag { number: 6, per_entry: 2, mask: 128, end: 0 }),
                ("", END),
            ],
            entries: entries
                .iter()
                .map(|e| {
                    let mut v = HashMap::new();
                    v.insert("offset", vec![e.offset as u64]);
                    v.insert("length", vec![e.length as u64]);
                    v.insert("label", vec![labels[&e.label]]);
                    v.insert("depth", vec![e.depth as u64]);
                    if let Some(p) = e.parent {
                        v.insert("parent", vec![p as u64]);
                    }
                    if let Some(c) = e.first_child {
                        v.insert("first_child", vec![c as u64]);
                    }
                    if let Some(c) = e.last_child {
                        v.insert("last_child", vec![c as u64]);
                    }
                    v.insert("pos_fid", vec![e.pos_fid.0 as u64, e.pos_fid.1 as u64]);
                    (format!("{:0width$X}", e.index).into_bytes(), v)
                })
                .collect(),
            cncx: ncx_cncx,
        };
        ncx_at = records.len() as u32;
        records.extend(ncx.records()?);
    }
    let mut first_resource = NULL;
    if !resources.is_empty() {
        first_resource = records.len() as u32;
        records.extend(resources.iter().cloned());
    }
    let fdst_at = records.len();
    records.push(fdst);
    let flis_at = records.len();
    records.push(FLIS.to_vec());
    let fcis_at = records.len();
    records.push(fcis(built.text.len()));
    records.push(b"\xe9\x8e\r\n".to_vec());

    // record 0: the PalmDoc and MOBI headers, the EXTH details, the full title
    let exth = exth(book, cover_offset, thumb_offset, (!resources.is_empty()).then_some(resources.len() as u32), None);
    let title = if book.meta.title.trim().is_empty() { "Unknown".to_string() } else { book.meta.title.trim().to_string() };
    let mut r0: Vec<u8> = Vec::new();
    r0.extend(2u16.to_be_bytes()); // PalmDoc compression
    r0.extend(0u16.to_be_bytes());
    r0.extend(be32(built.text.len() as u32));
    r0.extend((last_text as u16).to_be_bytes());
    r0.extend((RECORD_SIZE as u16).to_be_bytes());
    r0.extend(0u16.to_be_bytes()); // no encryption
    r0.extend(0u16.to_be_bytes());
    r0.extend_from_slice(b"MOBI");
    r0.extend(be32(264));
    r0.extend(be32(2)); // a book
    r0.extend(be32(65001)); // UTF-8
    r0.extend(be32(u32::from_be_bytes(uuid::Uuid::new_v4().as_bytes()[..4].try_into().expect("4 bytes"))));
    r0.extend(be32(8)); // KF8
    for _ in 0..10 {
        r0.extend(be32(NULL)); // orth, infl, extra indexes
    }
    r0.extend(be32(first_non_text as u32));
    let title_offset_at = r0.len();
    r0.extend(be32(0)); // title offset, set below
    r0.extend(be32(title.len() as u32));
    r0.extend(be32(language_code(book.meta.language.as_deref())));
    r0.extend(be32(0));
    r0.extend(be32(0));
    r0.extend(be32(8)); // min version
    r0.extend(be32(first_resource));
    r0.extend([0u8; 16]); // huff/cdic
    r0.extend(be32(0b101_0000 | if has_fonts { 0b1_0000_0000_0000 } else { 0 }));
    r0.extend([0u8; 32]);
    r0.extend(be32(NULL));
    r0.extend(be32(NULL)); // drm
    r0.extend([0u8; 12]);
    r0.extend([0u8; 8]);
    r0.extend(be32(fdst_at as u32));
    r0.extend(be32(built.flows_len.len() as u32));
    r0.extend(be32(fcis_at as u32));
    r0.extend(be32(1));
    r0.extend(be32(flis_at as u32));
    r0.extend(be32(1));
    r0.extend([0u8; 8]);
    r0.extend(be32(NULL)); // srcs
    r0.extend(be32(0));
    r0.extend([0xFFu8; 8]);
    r0.extend(be32(0b1 | if has_tbs { 0b10 } else { 0 }));
    r0.extend(be32(ncx_at));
    r0.extend(be32(chunk_at as u32));
    r0.extend(be32(skel_at as u32));
    r0.extend(be32(NULL)); // datp
    r0.extend(be32(NULL)); // guide
    r0.extend([0xFFu8; 4]);
    r0.extend([0u8; 4]);
    r0.extend([0xFFu8; 4]);
    r0.extend([0u8; 4]);
    debug_assert_eq!(r0.len(), 16 + 264);
    r0.extend(exth);
    let title_offset = r0.len() as u32;
    r0[title_offset_at..title_offset_at + 4].copy_from_slice(&be32(title_offset));
    r0.extend(title.as_bytes());
    r0.extend(std::iter::repeat_n(0u8, 8192));
    r0 = align4(r0);
    records[0] = r0;

    Ok(palm::write_pdb(&title, b"BOOKMOBI", &records))
}

/// Writes `book` as an AZW3 at `path`.
pub fn write(book: &Book, path: &Path) -> AppResult<()> {
    std::fs::write(path, build(book)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::book::{Meta, XHTML};

    #[test]
    fn encodes_numbers_as_the_kindle_reads_them() {
        assert_eq!(encint(0x11111, true), [0x04, 0x22, 0x91]);
        assert_eq!(encint(0x11111, false), [0x84, 0x22, 0x11]);
        assert_eq!(base32(0, 4), "0000");
        assert_eq!(base32(1_000_000, 0), "UGI0");
        assert_eq!(base32(31, 10), "000000000V");
        assert_eq!(trailing_entry(&[1, 2]), [1, 2, 0x83]);
    }

    fn page(body: &str) -> Vec<u8> {
        format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"en\"><head><title>T</title><style>p {{ margin: 0 }}</style></head><body>{body}</body></html>").into_bytes()
    }

    pub(crate) fn sample() -> Book {
        let mut book = Book { meta: Meta { title: "Mort".into(), authors: vec!["Terry Pratchett".into()], language: Some("en".into()), ..Meta::default() }, ..Book::default() };
        let long: String = (0..400).map(|n| format!("<p id=\"p{n}\">Death rode out of the morning mist, n° {n} — «again».</p>\n")).collect();
        book.add("text/one.xhtml", XHTML, page(&format!("<h1 id=\"c1\">One</h1><div>{long}</div><p><a href=\"two.xhtml#c2\">next</a> <img src=\"../images/pic.png\" alt=\"\"/></p>")));
        book.add("text/two.xhtml", XHTML, page("<h1 id=\"c2\">Two</h1><p>Mort <i>is</i> here.</p><table><tr><td id=\"t\">cell</td></tr></table><svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"><rect width=\"1\" height=\"1\"/></svg>"));
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(30, 40).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        book.add("images/pic.png", "image/png", png);
        book.spine = vec!["text/one.xhtml".into(), "text/two.xhtml".into()];
        book.toc = vec![
            Toc { title: "One".into(), href: "text/one.xhtml#c1".into(), children: vec![Toc { title: "Mid".into(), href: "text/one.xhtml#p200".into(), children: vec![] }] },
            Toc { title: "Two".into(), href: "text/two.xhtml#c2".into(), children: vec![] },
        ];
        book
    }

    #[test]
    fn cuts_pages_into_pieces_that_go_back_together() {
        let book = sample();
        let mut flows = vec![String::new()];
        let embed = |_: &str, _: &str| Some("kindle:embed:0001?mime=image/png".to_string());
        let built = build_text(&book, &embed, &mut flows, &HashMap::new(), &HashMap::new()).unwrap();
        assert_eq!(built.skeletons.len(), 2);
        assert!(built.skeletons[0].chunks.len() > 2, "the long page is cut");
        assert!(built.skeletons[0].chunks.iter().all(|c| c.raw.len() <= CHUNK_SIZE));
        let text = String::from_utf8(built.text.clone()).unwrap();
        assert!(!text.contains("kindle:pos:fid:0000:off:"), "every link has its place");
        assert!(text.contains("kindle:pos:fid:"));
        // the SVG picture of page two was met first, then the inline style sheet
        assert!(text.contains("kindle:flow:0001?mime=image/svg+xml"));
        assert!(text.contains("kindle:flow:0002?mime=text/css"));
        assert!(text.contains(" cid=\"c1\""), "a cell of a table gets a cid, not an aid");
        assert_eq!(built.flows_len.len(), 3);
    }

    #[test]
    fn makes_a_kindle_book() {
        let azw3 = build(&sample()).unwrap();
        let pdb = palm::Pdb::parse(&azw3).unwrap();
        assert_eq!(&pdb.kind, b"BOOKMOBI");
        let r0 = pdb.records[0];
        assert_eq!(&r0[16..20], b"MOBI");
        assert_eq!(u32::from_be_bytes(r0[36..40].try_into().unwrap()), 8);
        let text_len = u32::from_be_bytes(r0[4..8].try_into().unwrap()) as usize;
        let count = u16::from_be_bytes(r0[8..10].try_into().unwrap()) as usize;
        // the text comes back from the records
        let mut text = Vec::new();
        for record in &pdb.records[1..=count] {
            // trailing entries: TBS (size at the end), then the multibyte byte
            let mut end = record.len();
            let mut size = 0usize;
            let mut shift = 0;
            loop {
                let b = record[end - 1 - shift];
                size |= ((b & 0x7F) as usize) << (7 * shift);
                shift += 1;
                if b & 0x80 != 0 || shift == 4 {
                    break;
                }
            }
            end -= size;
            let multibyte = (record[end - 1] & 3) as usize + 1;
            end -= multibyte;
            text.extend(palm::decompress(&record[..end]));
        }
        assert_eq!(text.len(), text_len);
        let text = String::from_utf8(text).unwrap();
        assert!(text.contains("Death rode out of the morning mist, n° 399 — «again»."));
        assert!(pdb.records.iter().any(|r| r.starts_with(b"FDST")));
        assert!(pdb.records.iter().any(|r| r.starts_with(b"\x89PNG")));
        assert_eq!(*pdb.records.last().unwrap(), b"\xe9\x8e\r\n");
    }

    #[test]
    fn finishes_a_character_cut_by_a_record() {
        let mut text = vec![b'a'; RECORD_SIZE - 1];
        text.extend("é".as_bytes());
        text.extend(b"bc");
        let (records, lengths) = text_records(&text);
        assert_eq!(lengths, [RECORD_SIZE, 3]);
        let first = &records[0];
        assert_eq!(first[first.len() - 1], 1, "one byte of the é in the overlap");
        assert_eq!(first[first.len() - 2], "é".as_bytes()[1]);
    }

    /// With calibre installed (only as a test tool): calibre reads the AZW3 back, and the text
    /// and table of contents are all there.
    #[test]
    fn calibre_reads_it_back() {
        let program = std::path::PathBuf::from(r"C:\Program Files\Calibre2\ebook-convert.exe");
        if !program.is_file() {
            eprintln!("calibre is not installed here: skipped");
            return;
        }
        let dir = std::env::temp_dir().join(format!("armarius-kf8-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let azw3 = dir.join("mort.azw3");
        write(&sample(), &azw3).unwrap();
        let epub = dir.join("back.epub");
        let out = std::process::Command::new(&program).arg(&azw3).arg(&epub).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        let back = Book::read_epub(&epub).unwrap();
        let text = back.plain_text().split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(text.contains("n° 399 — «again»"), "{}", &text[..300.min(text.len())]);
        assert!(text.contains("Mort is here"));
        let titles: Vec<String> = back.toc.iter().map(|t| t.title.clone()).collect();
        assert_eq!(titles, ["One", "Two"]);
        assert_eq!(back.toc[0].children.len(), 1);
        assert_eq!(back.meta.title, "Mort");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod debug_one {
    use super::*;

    /// `ARMARIUS_KF8_DEBUG=<epub>`: says which page does not go back together, and where.
    #[test]
    #[ignore]
    fn where_a_page_breaks() {
        let Ok(path) = std::env::var("ARMARIUS_KF8_DEBUG") else { return };
        let book = Book::read_epub(Path::new(&path)).unwrap();
        for href in &book.spine {
            let raw = String::from_utf8_lossy(&book.item(href).unwrap().data).into_owned();
            let doc = roxmltree::Document::parse_with_options(&raw, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }).unwrap();
            let mut svgs = Vec::new();
            let Some(Node::El(mut root)) = to_tree(doc.root_element(), &mut svgs, &|_| None) else { continue };
            root.name = "html".into();
            let mut j = 0u64;
            walk_mut(
                &mut root,
                &mut |el, _| {
                    if AID_ABLE.contains(&el.name.as_str()) {
                        el.attrs.push(("aid".into(), base32(j, 0)));
                        j += 1;
                    }
                },
                0,
            );
            let (skel, whole) = make_skeleton(root).unwrap();
            let rebuilt = skel.rebuild();
            if rebuilt != whole {
                let at = rebuilt.bytes().zip(whole.bytes()).position(|(a, b)| a != b).unwrap_or(rebuilt.len().min(whole.len()));
                eprintln!("{href}: {} chunks, differs at {at} (rebuilt {} / whole {})", skel.chunks.len(), rebuilt.len(), whole.len());
                eprintln!("whole:   {:?}", &whole[at.saturating_sub(120)..(at + 120).min(whole.len())]);
                eprintln!("rebuilt: {:?}", &rebuilt[at.saturating_sub(120).min(rebuilt.len())..(at + 120).min(rebuilt.len())]);
                for c in skel.chunks.iter().take(6) {
                    eprintln!("chunk at {} len {} starts {:?} ends {:?}", c.insert_pos, c.raw.len(), c.starts, c.ends);
                }
                eprintln!("skeleton: {:?}", &skel.skeleton[..skel.skeleton.len().min(600)]);
            }
        }
    }
}
