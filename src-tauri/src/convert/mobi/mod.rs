//! Reading MOBI-family books into a `Book`: MOBI 6 (`BOOKMOBI`), the old PalmDOC `.prc`/`.pdb`
//! (`TEXtREAd`), AZW (a MOBI, refused when encrypted), AZW3 / KF8, and the joint files Amazon
//! made for a while, a MOBI 6 book and a KF8 book in one, after a `BOUNDARY` record (the KF8
//! one is read: it is the better of the two).
//!
//! A MOBI file is a Palm database. Record 0 holds the headers (`headers.rs`); then come the text
//! records, compressed with PalmDoc (`palm.rs`) or HUFF/CDIC (`huffcdic.rs`), each followed by
//! a few trailing entries that are not text; then pictures, fonts and indexes (`index.rs`).
//! MOBI 6 text is one long HTML page (`mobi6.rs`); KF8 text is XHTML pages cut into skeletons
//! and fragments, with style sheets and SVG pictures in other "flows" (`kf8.rs`).
//!
//! This follows calibre's MOBI reader (GPL v3, by Kovid Goyal), reworked for Rust.

mod headers;
mod huffcdic;
mod index;
mod inflate;
mod kf8;
mod mobi6;

use super::book::{Book, Meta};
use super::bounds;
use super::palm::{self, Pdb};
use crate::error::{AppError, AppResult};
use headers::Header;
pub use headers::check_isbn;
use std::collections::HashSet;
use std::path::Path;

fn failed(detail: impl std::fmt::Display) -> AppError {
    AppError::new("convertFailed", detail)
}

/// Reads a MOBI, AZW, AZW3, PRC or PalmDOC PDB file.
pub fn read(path: &Path) -> AppResult<Book> {
    let data = std::fs::read(path)?;
    // loose HTML can nest very deep; the page writers walk it recursively, so they get room
    std::thread::scope(|scope| {
        std::thread::Builder::new().name("mobi-read".into()).stack_size(256 << 20).spawn_scoped(scope, || read_bytes(&data)).map_err(failed)?.join().map_err(|_| failed("the MOBI reader stopped"))?
    })
}

/// Reads a MOBI-family book from its bytes.
pub fn read_bytes(data: &[u8]) -> AppResult<Book> {
    if data.starts_with(b"TPZ") {
        return Err(failed("an Amazon Topaz book, which cannot be converted"));
    }
    if data.starts_with(b"\xeaDRMION\xee") {
        return Err(AppError::new("convertDrm", ""));
    }
    let pdb = Pdb::parse(data)?;
    let kind = pdb.kind.to_ascii_uppercase();
    let textread = match kind.as_slice() {
        b"BOOKMOBI" => false,
        b"TEXTREAD" => true,
        other => return Err(failed(format!("not a MOBI book (type \"{}\")", other.escape_ascii()))),
    };
    let records = &pdb.records;
    if records.len() < 2 {
        return Err(failed("a MOBI file without text"));
    }
    let header = Header::parse(records[0], textread);
    if header.encryption != 0 {
        return Err(AppError::new("convertDrm", ""));
    }
    if header.is_kf8() {
        return kf8::read(records, 0, &header, None, &pdb.name);
    }
    // a joint file: the KF8 header follows a BOUNDARY record
    if let Some(k) = header.exth.as_ref().and_then(|e| e.kf8_header).map(|k| k as usize)
        && k >= 1
        && k < records.len()
        && records[k - 1] == b"BOUNDARY"
    {
        let kf8_header = Header::parse(records[k], false);
        if kf8_header.encryption != 0 {
            return Err(AppError::new("convertDrm", ""));
        }
        if kf8_header.is_kf8() {
            return kf8::read(records, k, &kf8_header, Some(&header), &pdb.name);
        }
    }
    mobi6::read(records, &header, &pdb.name)
}

/// What a MOBI-family file says about itself, read from its headers alone, without its text.
pub struct Details {
    pub meta: Meta,
    /// The ASIN of a book bought from Amazon (EXTH 113), when it looks like one.
    pub asin: Option<String>,
    /// The bytes of the cover picture, as they are in the file.
    pub cover: Option<Vec<u8>>,
}

/// What a Kindle wants to know of a MOBI, AZW or AZW3 file, besides the book itself.
pub struct KindleFacts {
    /// The Palm database's name.
    pub name: String,
    /// The length of the text without compression (record 0 says it).
    pub text_length: u32,
    /// The MOBI version of record 0: 8 for a KF8 book (AZW3), 6 for an older one.
    pub version: u32,
    /// The identifier in EXTH 113 (an ASIN, or the uuid calibre and Armarius write there).
    pub id: Option<String>,
    /// The kind of document in EXTH 501 ("EBOK", "PDOC").
    pub kind: Option<String>,
}

/// What a Kindle wants to know of a MOBI, AZW or AZW3 file; None for another file.
pub fn kindle_facts(data: &[u8]) -> Option<KindleFacts> {
    let pdb = Pdb::parse(data).ok()?;
    if !pdb.kind.eq_ignore_ascii_case(b"BOOKMOBI") {
        return None;
    }
    let records = &pdb.records;
    let record0 = records.first()?;
    let header = Header::parse(record0, false);
    let kf8 = header.exth.as_ref().and_then(|e| e.kf8_header).map(|k| k as usize).filter(|&k| k >= 1 && k < records.len() && records[k - 1] == b"BOUNDARY").map(|k| Header::parse(records[k], false));
    let exths = [header.exth.as_ref(), kf8.as_ref().and_then(|h| h.exth.as_ref())];
    Some(KindleFacts {
        name: pdb.name.clone(),
        text_length: headers::be32(record0, 4)?,
        version: header.version,
        id: exths.iter().flatten().find_map(|e| e.asin.clone()),
        kind: exths.iter().flatten().find_map(|e| e.cdetype.clone()),
    })
}

/// What a Kindle knows a MOBI, AZW or AZW3 file by: the identifier in its EXTH 113 and its kind
/// of document in 501. The Kindle names the cover thumbnail of the book after them. None for
/// another file, or one that does not say.
pub fn kindle_key(data: &[u8]) -> Option<(String, String)> {
    let facts = kindle_facts(data)?;
    Some((facts.id?, facts.kind?))
}

/// The details of a MOBI, AZW, AZW3 or PRC file: its EXTH block (title, authors, publisher,
/// summary, ISBN…) and its cover picture. These are not encrypted even in a book protected
/// against copying, so they are read from those too. None when the file is not a MOBI book.
pub fn details_of(data: &[u8]) -> Option<Details> {
    let pdb = Pdb::parse(data).ok()?;
    let textread = match pdb.kind.to_ascii_uppercase().as_slice() {
        b"BOOKMOBI" => false,
        b"TEXTREAD" => true,
        _ => return None,
    };
    let records = &pdb.records;
    let header = Header::parse(records.first()?, textread);
    // a joint file: its KF8 header, after a BOUNDARY record, may say more
    let kf8 = header.exth.as_ref().and_then(|e| e.kf8_header).map(|k| k as usize).filter(|&k| k >= 1 && k < records.len() && records[k - 1] == b"BOUNDARY").map(|k| Header::parse(records[k], false));
    // no name from the Palm database: "Mort-Terry_Pratchett" says less than the file's own name
    let meta = details(&header, kf8.as_ref(), "");
    let exth = header.exth.as_ref().or_else(|| kf8.as_ref()?.exth.as_ref());
    let asin = exth.and_then(|e| e.asin.clone()).filter(|a| a.len() == 10 && a.chars().all(|c| c.is_ascii_alphanumeric()));
    // the cover: the picture the EXTH names, counted from the first picture record in record 0's
    // numbering (which the two books of a joint file share), else the thumbnail
    let cover = (header.first_image != headers::NULL)
        .then(|| {
            let first = header.first_image as usize;
            let picture = |offset: Option<u32>| offset.and_then(|o| records.get(first.checked_add(o as usize)?)).filter(|r| !is_not_a_resource(r) && !r.starts_with(b"FONT"));
            picture(exth.and_then(|e| e.cover_offset)).or_else(|| picture(exth.and_then(|e| e.thumbnail_offset)))
        })
        .flatten()
        .map(|r| r.to_vec());
    Some(Details { meta, asin, cover })
}

/// The language a MOBI-family file says it is in, from its first record alone (`details_of` for the
/// rest).
pub fn language_of(first: &[u8]) -> Option<String> {
    details(&Header::parse(first, first.get(16..20) != Some(b"MOBI")), None, "").language
}

/// How many bytes at the end of a text record are trailing entries, not text: one entry for each
/// flag above the first, each ending with its size written backwards; then, with the first flag,
/// the bytes of a character cut by the end of the record.
fn trailing_size(data: &[u8], flags: u16) -> usize {
    fn backward_entry(data: &[u8], mut end: usize) -> usize {
        let (mut value, mut shift) = (0usize, 0);
        while end > 0 {
            let b = data[end - 1];
            value |= ((b & 0x7F) as usize) << shift;
            shift += 7;
            end -= 1;
            if b & 0x80 != 0 || shift >= 28 {
                break;
            }
        }
        value
    }
    let size = data.len();
    let mut num = 0;
    let mut f = flags >> 1;
    while f != 0 {
        if f & 1 != 0 {
            if num >= size {
                return 0;
            }
            num += backward_entry(data, size - num);
        }
        f >>= 1;
    }
    if num > size {
        // corrupted entries: the whole record is taken as text
        return 0;
    }
    if flags & 1 != 0 && num < size {
        num += (data[size - num - 1] & 0x3) as usize + 1;
    }
    num.min(size)
}

/// The text of a book: its text records after record `base` (the header), decompressed and put
/// end to end.
fn text(records: &[&[u8]], header: &Header, base: usize) -> AppResult<Vec<u8>> {
    let first = base + 1;
    let last = (first + header.text_records).min(records.len());
    let sections = records.get(first..last).unwrap_or_default();
    let body = |r: &&[u8]| -> usize { r.len() - trailing_size(r, header.extra_flags) };
    let mut out = Vec::with_capacity(sections.len() * 4096);
    // (a text record is some 4 KB once unpacked: a file made to harm can say otherwise)
    let most = bounds::PART_BYTES as usize;
    let too_long = || bounds::refused(format!("the text unpacks to more than {}", bounds::size(bounds::PART_BYTES)));
    match header.compression {
        1 => sections.iter().for_each(|r| out.extend_from_slice(&r[..body(r)])),
        2 => {
            for r in sections {
                out.extend_from_slice(&palm::decompress(&r[..body(r)]));
                if out.len() > most {
                    return Err(too_long());
                }
            }
        }
        0x4448 => {
            let (huff, count) = header.huff.ok_or_else(|| failed("HUFF/CDIC without its records"))?;
            let huffs = records.get(base + huff..(base + huff + count).min(records.len())).filter(|h| !h.is_empty()).ok_or_else(|| failed("HUFF/CDIC records missing"))?;
            let mut reader = huffcdic::Huff::new(huffs[0], &huffs[1..])?;
            for r in sections {
                out.extend_from_slice(&reader.unpack(&r[..body(r)]));
                if out.len() > most || reader.spent() {
                    return Err(too_long());
                }
            }
        }
        other => return Err(failed(format!("unknown MOBI compression {other:#x}"))),
    }
    Ok(out)
}

/// Records that are never pictures or fonts.
fn is_not_a_resource(data: &[u8]) -> bool {
    const KINDS: [&[u8; 4]; 12] = [b"FLIS", b"FCIS", b"SRCS", b"\xe9\x8e\r\n", b"RESC", b"BOUN", b"FDST", b"DATP", b"AUDI", b"VIDE", b"CMET", b"PAGE"];
    data.get(..4).is_some_and(|k| KINDS.iter().any(|kind| &k == kind))
}

/// The book's details, from its EXTH block, else its headers.
fn details(header: &Header, other: Option<&Header>, pdb_name: &str) -> Meta {
    let exth = header.exth.as_ref().or_else(|| other.and_then(|o| o.exth.as_ref()));
    let mut meta = Meta::default();
    if let Some(e) = exth {
        meta.title = e.title.clone().unwrap_or_default();
        meta.authors = e.authors.clone();
        meta.language = e.language.clone();
        meta.publisher = e.publisher.clone();
        meta.published = e.published.clone();
        meta.isbn = e.isbn.clone();
        meta.description = e.description.clone();
        meta.tags = e.subjects.clone();
        meta.uuid = e.uuid.clone();
    }
    if meta.title.is_empty() {
        meta.title = header.title.clone().or_else(|| other.and_then(|o| o.title.clone())).unwrap_or_else(|| pdb_name.replace('_', " ").trim().to_string());
    }
    if meta.language.is_none() {
        meta.language = header.language.clone().or_else(|| other.and_then(|o| o.language.clone()));
    }
    meta
}

/// Takes out pictures, fonts, style sheets and SVG files no page uses (as calibre's output does),
/// keeping the cover.
fn drop_unused(book: &mut Book) {
    let link = regex::Regex::new(r#"(?:images|fonts|styles)/[A-Za-z0-9_.-]+"#).expect("a pattern");
    let mut used: HashSet<String> = HashSet::new();
    if let Some(cover) = &book.cover {
        used.insert(cover.clone());
    }
    let is_text = |media: &str| media == super::book::XHTML;
    // pages first, then what they use (style sheets and SVG pictures use others in turn)
    let mut sources: Vec<usize> = book.items.iter().enumerate().filter(|(_, i)| is_text(&i.media_type)).map(|(n, _)| n).collect();
    let mut seen: HashSet<usize> = sources.iter().copied().collect();
    while let Some(n) = sources.pop() {
        let text = String::from_utf8_lossy(&book.items[n].data).into_owned();
        for m in link.find_iter(&text) {
            let href = m.as_str().to_string();
            if let Some(k) = book.items.iter().position(|i| i.href == href) {
                let media = &book.items[k].media_type;
                if (media == "text/css" || media == "image/svg+xml") && seen.insert(k) {
                    sources.push(k);
                }
            }
            used.insert(href);
        }
    }
    book.items.retain(|i| is_text(&i.media_type) || used.contains(&i.href));
}

#[cfg(test)]
mod tests;
