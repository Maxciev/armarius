//! KF8 books (AZW3, and the KF8 half of joint files): XHTML pages stored cut up.
//!
//! The text is made of "flows" (the FDST record says where each starts): the first holds the
//! pages, the others style sheets and SVG pictures. Each page is a skeleton (its outer markup)
//! with fragments inserted at given places (the skeleton and fragment indexes say where).
//! Links name places as `kindle:pos:fid:F:off:O` (fragment F, offset O, in base 32): they become
//! the nearest id before that place. Pictures and fonts are `kindle:embed:N` (the N-th resource
//! record), style sheets and SVG pictures `kindle:flow:N`. The table of contents is the NCX
//! index.

use super::headers::{be32, Header, NULL};
use super::{details, drop_unused, failed, index, inflate, is_not_a_resource, mobi6::tree, text};
use crate::convert::book::{image_type, media_type_of, resolve, strip_doctype, Book, Toc, XHTML};
use crate::convert::xhtml::to_xhtml;
use crate::error::AppResult;
use regex::bytes::Regex as BytesRegex;
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

static TAG_BYTES: LazyLock<BytesRegex> = LazyLock::new(|| BytesRegex::new(r"<[^<>]*>").expect("a pattern"));
static ID: LazyLock<BytesRegex> = LazyLock::new(|| BytesRegex::new(r#"^<[^>]+\s(?:id|ID)\s*=\s*['"]([^'"]+)['"]"#).expect("a pattern"));
static NAME: LazyLock<BytesRegex> = LazyLock::new(|| BytesRegex::new(r#"^<\s*a\s*\s(?:name|NAME)\s*=\s*['"]([^'"]+)['"]"#).expect("a pattern"));
static AID: LazyLock<BytesRegex> = LazyLock::new(|| BytesRegex::new(r#"^<[^>]+\s(?:aid|AID)\s*=\s*['"]([^'"]+)['"]"#).expect("a pattern"));
static POS_FID: LazyLock<BytesRegex> = LazyLock::new(|| BytesRegex::new(r#"["']kindle:pos:fid:([0-9A-Va-v]+):off:([0-9A-Va-v]+)[^"']*["']"#).expect("a pattern"));
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^<>]*>").expect("a pattern"));
static KINDLE_ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\s([ac]id)\s*=\s*['"]([^'"]*)['"]|\sdata-Amzn[A-Za-z-]*\s*=\s*['"][^'"]*['"]"#).expect("a pattern"));
static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)url\(\s*["']?kindle:(embed|flow):([0-9A-V]+)[^)]*\)"#).expect("a pattern"));
static EMBED_ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)["']kindle:embed:([0-9A-V]+)[^"']*["']"#).expect("a pattern"));
static FLOW_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)<[^<>]*["']kindle:flow:([0-9A-V]+)\?mime=[^"']*["'][^<>]*>"#).expect("a pattern"));
static FLOW_ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)["']kindle:flow:([0-9A-V]+)\?mime=[^"']*["']"#).expect("a pattern"));
static SVG_IMAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<(?:svg:)?image[^>]*>").expect("a pattern"));
static SVG_OPEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<svg\b[^>]*>").expect("a pattern"));
static MISSING_IMG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<(?:img|image|svg:image)\b[^>]*#kindle-missing[^>]*>(?:\s*</(?:img|image|svg:image)>)?"#).expect("a pattern"));
static MISSING_ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r##"\s[A-Za-z:-]+\s*=\s*"#kindle-missing""##).expect("a pattern"));
static ENCODING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)<\?xml[^>]*\?>|<meta\s[^>]*charset[^>]*>"#).expect("a pattern"));

const MISSING: &str = "#kindle-missing";

fn base32(text: &[u8]) -> Option<usize> {
    usize::from_str_radix(std::str::from_utf8(text).ok()?, 32).ok()
}

struct Fragment {
    insert: usize,
    aid: String,
    file: usize,
    start: usize,
    len: usize,
}

/// A page: where it lies in the text, its name, its markup, and the tags in it with an id (the
/// end of the tag, the id, whether it is a Kindle `aid`).
struct Part {
    start: usize,
    end: usize,
    name: String,
    markup: Vec<u8>,
    anchors: Vec<(usize, Vec<u8>, bool)>,
}

/// A flow other than the text: a style sheet or an SVG picture, in a file of its own or put in
/// the pages where it is used.
struct Flow {
    text: String,
    inline: bool,
    href: Option<String>,
}

struct Reader {
    fragments: Vec<Fragment>,
    parts: Vec<Part>,
    /// Kindle `aid`s links point to, which become ids.
    linked: HashSet<Vec<u8>>,
}

impl Reader {
    fn part_at(&self, pos: usize) -> Option<usize> {
        self.parts.iter().position(|p| pos >= p.start && pos < p.end)
    }

    /// The id of the closest tag with one before `pos` in its page (empty: the top of the page).
    fn id_at(&mut self, pos: usize) -> Option<(usize, Vec<u8>)> {
        let n = self.part_at(pos)?;
        let part = &self.parts[n];
        let block = &part.markup;
        let npos = (pos - part.start) as i64;
        let find = |b: u8| block.get(npos as usize..).and_then(|r| r.iter().position(|&c| c == b)).map_or(-1, |p| p as i64 + npos);
        let (pgt, plt) = (find(b'>'), find(b'<'));
        // inside a tag: that tag counts
        let npos = if plt == npos || pgt < plt { pgt + 1 } else { npos };
        let limit = npos.max(0) as usize;
        let idx = part.anchors.partition_point(|a| a.0 < limit);
        let Some((_, id, aid)) = part.anchors[..idx].last() else { return Some((n, Vec::new())) };
        if *aid {
            self.linked.insert(id.clone());
            let mut named = b"aid-".to_vec();
            named.extend_from_slice(id);
            return Some((n, named));
        }
        Some((n, id.clone()))
    }

    fn id_at_fid(&mut self, fid: usize, offset: usize) -> Option<(usize, Vec<u8>)> {
        let pos = self.fragments.get(fid)?.insert + offset;
        self.id_at(pos)
    }
}

/// A FONT record: a font, perhaps XOR-obfuscated for its first 1040 bytes, perhaps zlib-packed.
fn font(data: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    let size = be32(data, 4)? as usize;
    let flags = be32(data, 8)?;
    let start = be32(data, 12)? as usize;
    let (key_len, key_at) = (be32(data, 16)? as usize, be32(data, 20)? as usize);
    let mut font = data.get(start..)?.to_vec();
    if flags & 0b10 != 0 {
        let key = data.get(key_at..key_at + key_len).filter(|k| !k.is_empty())?;
        for n in 0..font.len().min(1040) {
            font[n] ^= key[n % key.len()];
        }
    }
    if flags & 0b1 != 0 {
        // unpacked to the size it says, which is a part of a book's
        if size as u64 > crate::convert::bounds::PART_BYTES {
            return None;
        }
        font = inflate::zlib(&font, size)?;
        if font.len() != size {
            return None;
        }
    }
    let ext = match font.get(..4)? {
        b"\0\x01\0\0" | b"true" | b"ttcf" => "ttf",
        b"OTTO" => "otf",
        _ => "dat",
    };
    Some((font, ext))
}

/// Where resource records start: the first picture, else just after the text.
fn first_resource(first_image: u64, text_records: usize, first_text: usize) -> usize {
    if first_image == NULL as u64 { text_records + first_text } else { first_image.min(usize::MAX as u64) as usize }
}

/// The pictures and fonts of the book, in the order `kindle:embed` numbers them (from 1): each
/// record of the ranges is one, none when it is not a picture or font.
fn resources(records: &[&[u8]], ranges: &[(usize, usize)], book: &mut Book) -> Vec<Option<String>> {
    let mut map = Vec::new();
    // an HD picture container (CONT … CRES records … CONTBOUNDARY)
    let mut container: Option<bool> = None;
    for &(start, end) in ranges {
        for data in records.get(start..end.min(records.len())).unwrap_or_default() {
            let kind = data.get(..4).unwrap_or_default();
            let number = map.len() + 1;
            let mut href = None;
            if is_not_a_resource(data) {
            } else if kind == b"FONT" {
                if let Some((font, ext)) = font(data) {
                    let name = format!("fonts/{number:05}.{ext}");
                    href = Some(book.add(&name, media_type_of(&name), font));
                }
            } else if kind == b"CONT" {
                if *data == &b"CONTBOUNDARY"[..] {
                    container = None;
                    continue;
                }
                // an EXTH 539 of "application/image" says it holds pictures
                container = Some(data.len() > 60 && &data[48..52] == b"EXTH" && data.windows(17).any(|w| w == b"application/image"));
            } else if kind == b"CRES" {
                if container == Some(true)
                    && let Some((media, ext)) = data.get(12..).and_then(image_type) {
                        href = Some(book.add(&format!("images/{number:05}.{ext}"), media, data[12..].to_vec()));
                    }
            } else if container.is_none() && !(data.len() < 100 && data.windows(30).any(|w| w == b"calibre-placeholder-gif-for-az"))
                && let Some((media, ext)) = image_type(data) {
                    href = Some(book.add(&format!("images/{number:05}.{ext}"), media, data.to_vec()));
                }
            map.push(href);
        }
    }
    map
}

/// Puts the book's files in place of `kindle:embed` and `kindle:flow` references.
fn link_resources(text: &str, resources: &[Option<String>], flows: &[Flow], inline: bool) -> String {
    let resource = |n: &str| -> Option<&String> { usize::from_str_radix(n, 32).ok().and_then(|n| resources.get(n.checked_sub(1)?)).and_then(Option::as_ref) };
    let flow = |n: &str| -> Option<&Flow> { usize::from_str_radix(n, 32).ok().and_then(|n| flows.get(n)) };
    let mut text = if inline && text.contains("kindle:flow:") {
        FLOW_TAG
            .replace_all(text, |c: &regex::Captures| match flow(&c[1]) {
                Some(f) if f.inline => f.text.clone(),
                Some(Flow { href: Some(href), .. }) => FLOW_ATTR.replace(&c[0], format!("\"../{href}\"").as_str()).into_owned(),
                _ => FLOW_ATTR.replace(&c[0], format!("\"{MISSING}\"").as_str()).into_owned(),
            })
            .into_owned()
    } else {
        text.to_string()
    };
    if text.contains("kindle:") {
        text = URL
            .replace_all(&text, |c: &regex::Captures| {
                let href = if c[1].eq_ignore_ascii_case("embed") { resource(&c[2]).cloned() } else { flow(&c[2]).and_then(|f| f.href.clone()) };
                href.map_or("none".to_string(), |h| format!("url(\"../{h}\")"))
            })
            .into_owned();
        text = EMBED_ATTR.replace_all(&text, |c: &regex::Captures| resource(&c[1]).map_or(format!("\"{MISSING}\""), |h| format!("\"../{h}\""))).into_owned();
        text = FLOW_ATTR.replace_all(&text, |c: &regex::Captures| flow(&c[1]).and_then(|f| f.href.as_ref()).map_or(format!("\"{MISSING}\""), |h| format!("\"../{h}\""))).into_owned();
    }
    if text.contains(MISSING) {
        text = MISSING_IMG.replace_all(&text, "").into_owned();
        text = MISSING_ATTR.replace_all(&text, "").into_owned();
    }
    text
}

/// A page as well-formed XHTML: kept as it is when it is, else read again by html5ever.
fn finish_page(markup: &str, title: &str, lang: Option<&str>) -> String {
    let markup = ENCODING.replace_all(markup, "");
    let bare = strip_doctype(&markup);
    let good = roxmltree::Document::parse(&bare).is_ok_and(|d| d.root_element().tag_name().name() == "html" && d.root_element().tag_name().namespace() == Some("http://www.w3.org/1999/xhtml"));
    if good {
        format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n{}", bare.trim_start())
    } else {
        to_xhtml(&markup, title, lang)
    }
}

pub fn read(records: &[&[u8]], base: usize, header: &Header, mobi6: Option<&Header>, pdb_name: &str) -> AppResult<Book> {
    let kf8 = &records[base..];
    let raw = text(records, header, base)?;
    let codec = header.codec;

    // the flows
    let mut table: Vec<(usize, usize)> = Vec::new();
    if header.fdst != NULL {
        let record = kf8.get(header.fdst as usize).copied().unwrap_or_default();
        if record.get(..4) != Some(b"FDST") {
            return Err(failed("KF8 without a valid FDST record"));
        }
        let start = be32(record, 4).unwrap_or(0) as usize;
        let count = be32(record, 8).unwrap_or(0) as usize;
        for n in 0..count {
            let (Some(s), Some(e)) = (be32(record, start + 8 * n), be32(record, start + 8 * n + 4)) else { break };
            table.push((s as usize, e as usize));
        }
    }
    if table.is_empty() {
        table.push((0, raw.len()));
    }
    let piece = |(s, e): (usize, usize)| raw.get(s.min(raw.len())..e.clamp(s.min(raw.len()), raw.len())).unwrap_or_default();
    let flow_text = piece(table[0]);

    // the pages, from their skeletons and fragments
    let (skeletons, _) = index::read(kf8, header.skeletons, codec);
    let (frag_entries, frag_texts) = index::read(kf8, header.fragments, codec);
    let fragments: Vec<Fragment> = frag_entries
        .iter()
        .map(|e| {
            let pos = e.tags.get(&6).cloned().unwrap_or_default();
            Fragment {
                insert: e.name.trim().parse().unwrap_or(0),
                aid: e.first(2).and_then(|o| frag_texts.get(o)).unwrap_or("").to_string(),
                file: e.first(3).unwrap_or(0) as usize,
                start: pos.first().copied().unwrap_or(0) as usize,
                len: pos.get(1).copied().unwrap_or(0) as usize,
            }
        })
        .collect();
    let mut parts: Vec<Part> = Vec::new();
    let mut names: HashSet<String> = HashSet::new();
    let mut next = 0;
    for (n, skeleton) in skeletons.iter().enumerate() {
        let count = skeleton.first(1).unwrap_or(0) as usize;
        let pos = skeleton.tags.get(&6).cloned().unwrap_or_default();
        let (start, len) = (pos.first().copied().unwrap_or(0) as usize, pos.get(1).copied().unwrap_or(0) as usize);
        let mut base_ptr = start + len;
        let mut markup = flow_text.get(start.min(flow_text.len())..base_ptr.min(flow_text.len())).unwrap_or_default().to_vec();
        let mut name = format!("part{n:04}");
        for k in 0..count {
            let Some(f) = fragments.get(next) else { break };
            if k == 0 {
                name = format!("part{:04}", f.file);
            }
            let piece = flow_text.get(base_ptr.min(flow_text.len())..(base_ptr + f.len).min(flow_text.len())).unwrap_or_default();
            let mut at = f.insert.saturating_sub(start).min(markup.len());
            // a place inside a tag: badly made files; the tag of the fragment's aid is looked for
            let (head, tail) = markup.split_at(at);
            let pos_of = |hay: &[u8], b: u8, last: bool| -> i64 { (if last { hay.iter().rposition(|&c| c == b) } else { hay.iter().position(|&c| c == b) }).map_or(-1, |p| p as i64) };
            if pos_of(tail, b'>', false) < pos_of(tail, b'<', false) || pos_of(head, b'>', true) < pos_of(head, b'<', true) {
                let aid = f.aid.get(12..f.aid.len().saturating_sub(2)).unwrap_or("");
                if let Ok(re) = BytesRegex::new(&format!(r#"(?i)<[^>]*\said\s*=\s*['"]{}['"][^>]*>"#, regex::escape(aid)))
                    && let Some(m) = re.find(&markup)
                        && let Some(gt) = markup[m.start() + 1..].iter().position(|&c| c == b'>') {
                            at = (m.start() + 1 + gt + 1 + f.start).min(markup.len());
                        }
            }
            markup.splice(at..at, piece.iter().copied());
            base_ptr += f.len;
            next += 1;
        }
        let mut file = format!("{name}.xhtml");
        let mut k = 2;
        while !names.insert(file.clone()) {
            file = format!("{name}-{k}.xhtml");
            k += 1;
        }
        let anchors = TAG_BYTES
            .find_iter(&markup)
            .filter_map(|m| {
                let tag = m.as_bytes();
                if let Some(c) = ID.captures(tag).or_else(|| NAME.captures(tag)) {
                    return Some((m.end() - 1, c[1].to_vec(), false));
                }
                AID.captures(tag).map(|c| (m.end() - 1, c[1].to_vec(), true))
            })
            .collect();
        parts.push(Part { start, end: base_ptr, name: file, markup, anchors });
    }
    if parts.is_empty() {
        return Err(failed("a KF8 book without pages"));
    }
    let mut reader = Reader { fragments, parts, linked: HashSet::new() };

    // links to places, made links to pages and ids (before anything moves in the pages)
    let mut pages: Vec<String> = Vec::with_capacity(reader.parts.len());
    for n in 0..reader.parts.len() {
        let markup = reader.parts[n].markup.clone();
        let own = reader.parts[n].name.clone();
        let linked = POS_FID.replace_all(&markup, |c: &regex::bytes::Captures| {
            let target = base32(&c[1]).zip(base32(&c[2])).and_then(|(fid, off)| reader.id_at_fid(fid, off));
            let href = match target {
                Some((page, id)) if id.is_empty() => reader.parts[page].name.clone(),
                Some((page, id)) => format!("{}#{}", reader.parts[page].name, codec.decode(&id).replace('"', "&quot;")),
                // a link to nowhere: the top of its own page
                None => own.clone(),
            };
            format!("\"{href}\"").into_bytes()
        });
        pages.push(codec.decode(&linked));
    }

    // the places the table of contents points to, found now: an `aid` it names must become an id
    let ncx = index::read_ncx(kf8, header.ncx, codec);
    let toc_entries: Vec<(String, Option<String>, Option<usize>)> = ncx
        .iter()
        .map(|e| {
            let found = match e.pos_fid {
                Some((fid, off)) => reader.id_at_fid(fid as usize, off as usize),
                None => e.pos.and_then(|p| reader.id_at(p as usize)),
            };
            let href = found.map(|(page, id)| {
                let file = format!("text/{}", reader.parts[page].name);
                if id.is_empty() { file } else { format!("{file}#{}", codec.decode(&id)) }
            });
            (html_escape::decode_html_entities(&e.text).into_owned(), href, e.parent)
        })
        .collect();
    // without an index, the book's own contents page, named in the guide
    let toc_page = if toc_entries.len() < 2 {
        let (guide, _) = index::read(kf8, header.guide, codec);
        guide.iter().find(|g| g.name.eq_ignore_ascii_case("toc")).and_then(|g| {
            let pos = g.tags.get(&6).filter(|v| v.len() >= 2)?;
            reader.id_at_fid(pos[0] as usize, pos[1] as usize)
        })
    } else {
        None
    };

    // what kindlegen added: aid and cid attributes (ids when links point to them), page breaks
    let linked: HashSet<String> = reader.linked.iter().map(|a| codec.decode(a)).collect();
    for page in &mut pages {
        *page = TAG
            .replace_all(page, |c: &regex::Captures| {
                let tag = &c[0];
                if !(tag.contains("id") || tag.contains("data-Amzn")) {
                    return tag.to_string();
                }
                KINDLE_ATTR
                    .replace_all(tag, |a: &regex::Captures| match (a.get(1), a.get(2)) {
                        (Some(kind), Some(value)) if kind.as_str() == "aid" && linked.contains(value.as_str()) => format!(" id=\"aid-{}\"", value.as_str()),
                        _ => String::new(),
                    })
                    .into_owned()
            })
            .into_owned();
    }

    // the other flows: SVG pictures (inline when they use raster pictures, which readers do not
    // show from an <img>), style sheets
    let mut book = Book::default();
    let mut flows: Vec<Flow> = vec![Flow { text: String::new(), inline: false, href: None }];
    for (j, &range) in table.iter().enumerate().skip(1) {
        let mut text = codec.decode(piece(range));
        let flow = if let Some(svg) = SVG_OPEN.find(&text) {
            let from_svg = text[svg.start()..].to_string();
            if SVG_IMAGE.is_match(&from_svg) {
                Flow { text: from_svg, inline: true, href: None }
            } else {
                Flow { text, inline: false, href: Some(format!("images/svgimg{j:04}.svg")) }
            }
        } else if text.contains("[CDATA[") {
            text = format!("<style type=\"text/css\">\n{text}\n</style>\n");
            Flow { text, inline: true, href: None }
        } else {
            Flow { text, inline: false, href: Some(format!("styles/{j:04}.css")) }
        };
        flows.push(flow);
    }

    // pictures and fonts
    let ranges: Vec<(usize, usize)> = match mobi6 {
        Some(m6) => vec![
            (first_resource(m6.first_image as u64, m6.text_records, 1), base - 1),
            // (the KF8 header's first picture counts from its own record; none: no second range)
            (if header.first_image == NULL { records.len() } else { header.first_image as usize + base }, records.len()),
        ],
        None => vec![(first_resource(header.first_image as u64, header.text_records, 1), records.len())],
    };
    let resources = resources(records, &ranges, &mut book);

    let resolved: Vec<String> = flows.iter().map(|f| link_resources(&f.text, &resources, &flows, true)).collect();
    for (flow, text) in flows.iter_mut().zip(resolved) {
        flow.text = text;
    }
    for flow in &flows {
        if let Some(href) = &flow.href {
            book.add(href, media_type_of(href), flow.text.clone().into_bytes());
        }
    }

    let meta = details(header, mobi6, pdb_name);
    let lang = meta.language.clone();
    for (n, page) in pages.iter().enumerate() {
        let mut page = link_resources(page, &resources, &flows, true);
        page = SVG_OPEN.replace_all(&page, |c: &regex::Captures| c[0].replace("preserveaspectratio", "preserveAspectRatio").replace("viewbox", "viewBox")).into_owned();
        let page = finish_page(&page, &meta.title, lang.as_deref());
        let href = book.add(&format!("text/{}", reader.parts[n].name), XHTML, page.into_bytes());
        book.spine.push(href);
    }

    // the table of contents (made from the places found before, so links to `aid`s count)
    let first_page = format!("text/{}", reader.parts[0].name);
    book.toc = tree(toc_entries.into_iter().map(|(title, href, parent)| (title, href.unwrap_or_else(|| first_page.clone()), parent)).collect());
    if book.toc.len() < 2
        && let Some((page, id)) = toc_page {
            let href = format!("text/{}", reader.parts[page].name);
            let inline = inline_toc(&book, &href, &codec.decode(&id));
            if inline.len() > book.toc.len() {
                book.toc = inline;
            }
        }
    clean_links(&mut book);

    let cover_offset = header.exth.as_ref().and_then(|e| e.cover_offset).or_else(|| mobi6.and_then(|m| m.exth.as_ref()?.cover_offset));
    book.cover = cover_offset.and_then(|c| resources.get(c as usize).cloned().flatten()).filter(|h| book.item(h).is_some_and(|i| i.media_type.starts_with("image/")));
    book.meta = meta;
    drop_unused(&mut book);
    Ok(book)
}

/// The links of a contents page from `fragment` on, nested as their elements are.
fn inline_toc(book: &Book, page: &str, fragment: &str) -> Vec<Toc> {
    let Some(item) = book.item(page) else { return Vec::new() };
    let text = String::from_utf8_lossy(&item.data).into_owned();
    let bare = strip_doctype(&text);
    let Ok(doc) = roxmltree::Document::parse(&bare) else { return Vec::new() };
    let body = doc.descendants().find(|n| n.tag_name().name() == "body");
    let start = (!fragment.is_empty()).then(|| doc.descendants().find(|n| n.attribute("id") == Some(fragment))).flatten().or(body);
    let mut reached = start.is_none();
    let mut links: Vec<(String, String, usize)> = Vec::new();
    let mut seen = HashSet::new();
    for node in doc.descendants().filter(|n| n.is_element()) {
        if reached && node.tag_name().name() == "a" {
            let Some(href) = node.attribute("href").filter(|h| !h.is_empty()) else { continue };
            let Some((target, frag)) = resolve(page, href) else { continue };
            if book.item(&target).is_none() {
                continue;
            }
            let href = frag.map_or(target.clone(), |f| format!("{target}#{f}"));
            let title = node.descendants().filter_map(|n| n.text()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
            if seen.insert((title.clone(), href.clone())) {
                links.push((title, href, node.ancestors().count()));
            }
        } else if Some(node) == start {
            reached = true;
        }
    }
    let mut depths: Vec<usize> = links.iter().map(|l| l.2).collect();
    depths.sort_unstable();
    depths.dedup();
    let mut toc: Vec<Toc> = Vec::new();
    // the path to the entry new ones are added under
    let mut path: Vec<usize> = Vec::new();
    let mut current: Option<usize> = None;
    fn children<'a>(toc: &'a mut Vec<Toc>, path: &[usize]) -> &'a mut Vec<Toc> {
        let mut list = toc;
        for &i in path {
            list = &mut list[i].children;
        }
        list
    }
    for (title, href, depth) in links {
        let depth = depths.iter().position(|&d| d == depth).unwrap_or(0);
        let entry = Toc { title, href, children: Vec::new() };
        match current {
            Some(c) if c < depth => {
                let list = children(&mut toc, &path);
                if !list.is_empty() {
                    path.push(list.len() - 1);
                }
                current = Some(c + 1);
            }
            Some(c) if c > depth => {
                for _ in 0..(c - depth) {
                    path.pop();
                }
                current = Some(depth);
            }
            None => current = Some(0),
            _ => {}
        }
        children(&mut toc, &path).push(entry);
    }
    toc
}

#[cfg(test)]
pub(super) fn resources_for_tests(records: &[&[u8]], book: &mut Book) -> Vec<Option<String>> {
    resources(records, &[(0, records.len())], book)
}

static LINK_ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\s(href|src|xlink:href)\s*=\s*(?:"([^"]*)"|'([^']*)')"#).expect("a pattern"));
static ID_ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\sid\s*=\s*(?:"([^"]*)"|'([^']*)')"#).expect("a pattern"));

/// Links that kindlegen left pointing to files of the book it was made from (`cover.html`, an
/// Adobe page template…) lead nowhere: a `<link>` to such a file is taken out, another link
/// loses its target; a link to an id a page does not have leads to the page.
fn clean_links(book: &mut Book) {
    let ids: std::collections::HashMap<String, HashSet<String>> = book
        .items
        .iter()
        .filter(|i| i.media_type == XHTML)
        .map(|i| (i.href.clone(), ID_ATTR.captures_iter(&String::from_utf8_lossy(&i.data)).map(|c| c.get(1).or(c.get(2)).map_or("", |m| m.as_str()).to_string()).collect()))
        .collect();
    let hrefs: HashSet<String> = book.items.iter().map(|i| i.href.clone()).collect();
    // what a link becomes: None when it leads nowhere
    let fix = |page: &str, link: &str| -> Option<Option<String>> {
        let decoded = html_escape::decode_html_entities(link);
        let (target, fragment) = resolve(page, &decoded)?;
        if !hrefs.contains(&target) {
            return Some(None);
        }
        match (fragment, ids.get(&target)) {
            (Some(f), Some(known)) if !f.is_empty() && !known.contains(&f) => {
                let file = crate::convert::book::relative(page, &target);
                Some(Some(file))
            }
            _ => None,
        }
    };
    for n in 0..book.items.len() {
        if book.items[n].media_type != XHTML {
            continue;
        }
        let page = book.items[n].href.clone();
        let text = String::from_utf8_lossy(&book.items[n].data).into_owned();
        let mut changed = false;
        let cleaned = TAG.replace_all(&text, |c: &regex::Captures| {
            let tag = &c[0];
            if !(tag.contains("href") || tag.contains("src")) || tag.starts_with("</") {
                return tag.to_string();
            }
            let mut gone = false;
            let fixed = LINK_ATTR.replace_all(tag, |a: &regex::Captures| {
                let value = a.get(2).or(a.get(3)).map_or("", |m| m.as_str());
                match fix(&page, value) {
                    None => a[0].to_string(),
                    Some(Some(file)) => {
                        changed = true;
                        format!(" {}=\"{}\"", &a[1], crate::convert::book::escape(&file))
                    }
                    Some(None) => {
                        changed = true;
                        gone = true;
                        String::new()
                    }
                }
            });
            if gone && tag.to_ascii_lowercase().starts_with("<link") {
                return String::new();
            }
            fixed.into_owned()
        });
        if changed {
            book.items[n].data = cleaned.into_owned().into_bytes();
        }
    }
    // the table of contents, the same way
    fn walk(toc: &mut [Toc], ids: &std::collections::HashMap<String, HashSet<String>>) {
        for entry in toc {
            if let Some((file, fragment)) = entry.href.split_once('#')
                && ids.get(file).is_some_and(|known| !known.contains(fragment)) {
                    entry.href = file.to_string();
                }
            walk(&mut entry.children, ids);
        }
    }
    walk(&mut book.toc, &ids);
}
