//! The text of a book file in the formats other than EPUB: Kindle (MOBI, AZW, AZW3, PRC),
//! FictionBook (FB2), Word (DOCX), OpenDocument (ODT), RTF and plain text.
//!
//! Only the words matter here (they are compared between books, and searched for an ISBN), so
//! the layout is dropped: a paragraph gives a line. Nothing here fails loudly: a file that
//! cannot be understood, or one protected against copying (DRM), gives no text.
//!
//! `beginning` reads the first words only, for the first lines an assistant asks for: a file of
//! 300 MB must not cost 300 MB. It reads the file by its parts, and stops.
//!
//! PDF is read by the converter's engine (see `bookfile::text`). Not read: comics (CBZ, CBR:
//! pictures), DjVu, LIT and KFX.

use super::{plain, unmarked};
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

/// A book file larger than this is not read (a text format never is).
const MAX_FILE: u64 = 400 << 20;
/// Text kept at most from one book.
const MAX_TEXT: usize = 20 << 20;
/// What `beginning` takes of a file's own bytes, or of its XML once unpacked: with the marks
/// around the words, several times `super::BEGINNING`.
const HEAD: usize = 2 << 20;
/// How far it goes into an RTF, whose pictures may come before its words: they are passed over,
/// not kept.
const RTF_HEAD: u64 = 64 << 20;
/// A record of a Kindle file larger than this is not one of its text.
const MAX_RECORD: u64 = 4 << 20;
/// All the phrases of a Kindle file's dictionary together: a file made to harm says each of them
/// is the whole record.
const MAX_PHRASES: usize = 16 << 20;
/// How many phrases may be looked up for each byte of text they give, and how many before the
/// first. A book's own phrases give a letter each at least, or are made of some that do; in a file
/// made to harm, phrases made of phrases double at each level and say nothing.
const STEPS_A_BYTE: usize = 4;
const FREE_STEPS: usize = 100_000;

fn read_file(path: &Path) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_FILE {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// One file of a zip archive, as bytes, `most` of them at most.
fn zipped<R: Read + Seek>(archive: R, most: usize, pick: impl Fn(&str) -> bool) -> Option<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(archive).ok()?;
    let name = archive.file_names().filter_map(|name| name.ok().map(|name| name.to_string())).find(|name| pick(name))?;
    let mut out = Vec::new();
    archive.by_name(&name).ok()?.take(most as u64).read_to_end(&mut out).ok()?;
    Some(out)
}

/// Bytes → text: what a byte-order mark or the file itself says, UTF-8 when it is, else the
/// encoding given (Windows-1252 for most old files).
fn decode(bytes: &[u8], declared: Option<&str>, otherwise: &'static encoding_rs::Encoding) -> String {
    if let Some((encoding, skip)) = encoding_rs::Encoding::for_bom(bytes) {
        return encoding.decode_without_bom_handling(&bytes[skip..]).0.into_owned();
    }
    if let Some(encoding) = declared.and_then(|label| encoding_rs::Encoding::for_label(label.trim().as_bytes())) {
        return encoding.decode_without_bom_handling(bytes).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => otherwise.decode_without_bom_handling(bytes).0.into_owned(),
    }
}

/// The text of the file at `path`, of the given format (as `format_of` names it).
pub(super) fn read(path: &Path, format: &str) -> Option<String> {
    let bytes = read_file(path)?;
    let mut text = match format {
        "MOBI" | "AZW" | "AZW3" | "PRC" => mobi(&bytes),
        "FB2" => fb2(&bytes),
        "DOCX" | "ODT" => office(Cursor::new(&bytes), format, MAX_TEXT * 4),
        "RTF" => Some(rtf(&bytes[..], usize::MAX)),
        "TXT" => Some(unwrapped(&decode(&bytes, None, encoding_rs::WINDOWS_1252))),
        _ => None,
    }?;
    super::cut_at(&mut text, MAX_TEXT);
    (!text.trim().is_empty()).then_some(text)
}

/// The first words of the file at `path` (`super::BEGINNING`, somewhat more), and what a Kindle file
/// says of its language: `read`, of a part of the file. The end of a Kindle file comes too, where a
/// copyright page may be.
pub(super) fn beginning(path: &Path, format: &str) -> Option<(String, Option<String>)> {
    let mut file = File::open(path).ok()?;
    let head = |file: File| -> Option<(Vec<u8>, bool)> {
        let mut bytes = Vec::new();
        file.take(HEAD as u64 + 1).read_to_end(&mut bytes).ok()?;
        let cut = bytes.len() > HEAD;
        bytes.truncate(HEAD);
        Some((bytes, cut))
    };
    let mut language = None;
    let mut text = match format {
        "MOBI" | "AZW" | "AZW3" | "PRC" => {
            let mut book = Kindle::open(BufReader::new(file))?;
            language = crate::convert::mobi::language_of(&book.first);
            book.beginning()?
        }
        "FB2" => {
            let mut mark = [0u8; 2];
            let zip = file.read_exact(&mut mark).is_ok() && &mark == b"PK";
            file.seek(SeekFrom::Start(0)).ok()?;
            let (bytes, cut) = if zip { (zipped(BufReader::new(file), HEAD, is_fb2)?, true) } else { head(file)? };
            fb2_words(&bytes, cut)
        }
        "DOCX" | "ODT" => office(BufReader::new(file), format, HEAD)?,
        "RTF" => rtf(BufReader::new(file).take(RTF_HEAD), super::BEGINNING),
        "TXT" => {
            let (mut bytes, cut) = head(file)?;
            if cut {
                whole_characters(&mut bytes);
            }
            unwrapped(&decode(&bytes, None, encoding_rs::WINDOWS_1252))
        }
        _ => return None,
    };
    super::cut_at(&mut text, super::BEGINNING * 2);
    (!text.trim().is_empty()).then_some((text, language))
}

/// Takes away the start of a character at the end of UTF-8 cut anywhere: without it, the bytes
/// would be taken for those of an older encoding.
fn whole_characters(bytes: &mut Vec<u8>) {
    if let Err(e) = std::str::from_utf8(bytes)
        && e.error_len().is_none()
    {
        bytes.truncate(e.valid_up_to());
    }
}

/// The words of a DOCX or an ODT, from `most` bytes of its XML.
fn office<R: Read + Seek>(archive: R, format: &str, most: usize) -> Option<String> {
    let (inner, paragraphs, spaces): (&str, &[&str], &[&str]) = match format {
        "DOCX" => ("word/document.xml", &["w:p"], &["w:tab", "w:br", "w:cr"]),
        _ => ("content.xml", &["text:p", "text:h"], &["text:tab", "text:line-break", "text:s"]),
    };
    let mut xml = zipped(archive, most, |name| name == inner)?;
    whole_marks(&mut xml);
    Some(unmarked(&String::from_utf8_lossy(&xml), paragraphs, spaces))
}

/// Takes away a mark that begins and does not end, at the end of a text cut anywhere.
fn whole_marks(xml: &mut Vec<u8>) {
    if let Some(open) = xml.iter().rposition(|b| *b == b'<')
        && !xml[open..].contains(&b'>')
    {
        xml.truncate(open);
    }
}

/// Plain text whose lines were cut at a fixed width: a paragraph ends at an empty line, not at
/// each line.
fn unwrapped(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let long = lines.iter().filter(|line| line.chars().count() > 100).count();
    // (lines of any length: every line is a paragraph already)
    if long * 20 > lines.len() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    for line in lines {
        if line.trim().is_empty() {
            out.push('\n');
        } else {
            out.push_str(line.trim());
            out.push(' ');
        }
    }
    out
}

// ---------------------------------------------------------------- FictionBook

fn is_fb2(name: &str) -> bool {
    name.to_lowercase().ends_with(".fb2")
}

fn fb2(bytes: &[u8]) -> Option<String> {
    // an .fb2 file is sometimes a zip holding the book
    if bytes.starts_with(b"PK") { zipped(Cursor::new(bytes), MAX_TEXT * 4, is_fb2).map(|inner| fb2_words(&inner, false)) } else { Some(fb2_words(bytes, false)) }
}

/// The words of a FictionBook's XML; `cut`: it may stop anywhere.
fn fb2_words(bytes: &[u8], cut: bool) -> String {
    fb2_plain(&fb2_xml(bytes, cut))
}

/// A FictionBook's XML without its pictures nor its record.
fn fb2_xml(bytes: &[u8], cut: bool) -> String {
    static DECLARED: std::sync::LazyLock<regex::bytes::Regex> = std::sync::LazyLock::new(|| regex::bytes::Regex::new(r#"(?i)^[^>]{0,200}encoding\s*=\s*["']([A-Za-z0-9._-]+)["']"#).expect("regex"));
    static PICTURES: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?is)<binary\b.*?</binary>|<description\b.*?</description>").expect("regex"));
    let declared = DECLARED.captures(bytes).and_then(|found| std::str::from_utf8(found.get(1)?.as_bytes()).ok().map(str::to_string));
    let mut bytes = std::borrow::Cow::Borrowed(bytes);
    if cut {
        whole_characters(bytes.to_mut());
        whole_marks(bytes.to_mut());
    }
    let xml = decode(&bytes, declared.as_deref(), encoding_rs::WINDOWS_1251);
    let mut text = PICTURES.replace_all(&xml, "").into_owned();
    // (a picture whose end is further on)
    if let Some(open) = text.find("<binary").filter(|_| cut) {
        text.truncate(open);
    }
    text
}

/// The words of that XML, or of a piece of it.
fn fb2_plain(xml: &str) -> String {
    unmarked(xml, &["v", "subtitle", "text-author", "stanza"], &[])
}

/// A piece of a book: where it starts in the whole (0 to 1), its title, its words.
pub(super) type Piece = (f64, Option<String>, String);

/// A FictionBook cut where a section with a title begins, whatever sections it is in.
pub(super) fn fb2_parts(path: &Path) -> Option<Vec<Piece>> {
    static TITLED: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?is)<section\b[^>]*>\s*<title\b[^>]*>(.*?)</title>").expect("regex"));
    let bytes = read_file(path)?;
    let bytes = if bytes.starts_with(b"PK") { zipped(Cursor::new(&bytes), MAX_TEXT * 4, is_fb2)? } else { bytes };
    let xml = fb2_xml(&bytes, false);
    let mut cuts: Vec<(usize, Option<String>)> = vec![(0, None)];
    cuts.extend(TITLED.captures_iter(&xml).map(|found| (found.get(0).map_or(0, |whole| whole.start()), super::parts::name_of(&fb2_plain(&found[1])))));
    Some(pieces(&xml, &cuts, fb2_plain))
}

/// What stands between each cut and the next, made into words by `words`.
fn pieces(whole: &str, cuts: &[(usize, Option<String>)], words: impl Fn(&str) -> String) -> Vec<Piece> {
    let ends = cuts.iter().skip(1).map(|(at, _)| *at).chain([whole.len()]);
    cuts.iter().zip(ends).map(|((at, name), end)| (*at as f64 / whole.len().max(1) as f64, name.clone(), words(&whole[*at..end]))).collect()
}

// ---------------------------------------------------------------- RTF

/// Bytes taken one after the other, the next one seen before it is taken.
struct Ahead<R: Read> {
    bytes: std::io::Bytes<BufReader<R>>,
    seen: Option<u8>,
}

impl<R: Read> Ahead<R> {
    fn new(from: R) -> Ahead<R> {
        Ahead { bytes: BufReader::new(from).bytes(), seen: None }
    }

    fn peek(&mut self) -> Option<u8> {
        if self.seen.is_none() {
            self.seen = self.bytes.next()?.ok();
        }
        self.seen
    }

    fn take(&mut self) -> Option<u8> {
        self.peek()?;
        self.seen.take()
    }

    /// The letters of a word, or the digits of a number: as many as there are, the first 40 kept.
    fn run(&mut self, of: fn(&u8) -> bool) -> String {
        let mut word = String::new();
        while let Some(byte) = self.peek().filter(of) {
            self.take();
            if word.len() < 40 {
                word.push(byte as char);
            }
        }
        word
    }
}

/// The words of an RTF file: its commands are dropped, its paragraphs kept. Stops once it has
/// `most` of them.
fn rtf(from: impl Read, most: usize) -> String {
    // groups that hold no text of the book: fonts, colours, styles, pictures, properties
    const SILENT: [&str; 14] =
        ["fonttbl", "colortbl", "stylesheet", "info", "pict", "object", "header", "footer", "footnote", "themedata", "colorschememapping", "datastore", "latentstyles", "generator"];
    let mut bytes = Ahead::new(from);
    let mut out = String::new();
    let mut silent_from: Option<usize> = None;
    let mut depth = 0usize;
    let mut skip_after_unicode = 0usize;
    while out.len() < most
        && let Some(byte) = bytes.take()
    {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                if silent_from.is_some_and(|from| depth <= from) {
                    silent_from = None;
                }
                depth = depth.saturating_sub(1);
            }
            b'\\' => {
                let Some(next) = bytes.peek() else { break };
                if next.is_ascii_alphabetic() {
                    let word = bytes.run(u8::is_ascii_alphabetic);
                    let minus = bytes.peek() == Some(b'-');
                    if minus {
                        bytes.take();
                    }
                    let digits = bytes.run(u8::is_ascii_digit);
                    let number: Option<i32> = digits.parse().ok().map(|n: i32| if minus { -n } else { n });
                    if bytes.peek() == Some(b' ') {
                        bytes.take();
                    }
                    if SILENT.contains(&word.as_str()) && silent_from.is_none() {
                        silent_from = Some(depth);
                    } else if silent_from.is_none() {
                        match word.as_str() {
                            "par" | "line" | "sect" | "page" | "row" => out.push('\n'),
                            "tab" | "cell" => out.push(' '),
                            "u" => {
                                // \u8217?: a character by its number, followed by a stand-in
                                if let Some(ch) = number.map(|n| if n < 0 { n.saturating_add(65536) } else { n }).and_then(|n| char::from_u32(n as u32)) {
                                    out.push(ch);
                                }
                                skip_after_unicode = 1;
                            }
                            _ => {}
                        }
                    }
                    continue;
                }
                bytes.take();
                if next == b'\'' {
                    // \'e9: one byte of the Windows character set
                    let hex: Vec<u8> = [bytes.take(), bytes.take()].into_iter().flatten().collect();
                    let code = std::str::from_utf8(&hex).ok().filter(|h| h.len() == 2).and_then(|h| u8::from_str_radix(h, 16).ok());
                    if skip_after_unicode > 0 {
                        skip_after_unicode -= 1;
                    } else if let (Some(code), None) = (code, silent_from) {
                        out.push_str(&encoding_rs::WINDOWS_1252.decode_without_bom_handling(&[code]).0);
                    }
                } else if next == b'*' {
                    // {\*\something …}: a group readers may leave out
                    if silent_from.is_none() {
                        silent_from = Some(depth);
                    }
                } else if silent_from.is_none() {
                    match next {
                        b'\\' | b'{' | b'}' => out.push(next as char),
                        b'~' => out.push(' '),
                        b'\n' | b'\r' => out.push('\n'),
                        _ => {}
                    }
                }
            }
            b'\r' | b'\n' => {}
            _ if silent_from.is_some() => {}
            _ if skip_after_unicode > 0 => skip_after_unicode -= 1,
            _ => out.push(byte as char),
        }
    }
    out
}

// ---------------------------------------------------------------- Kindle

fn be16(bytes: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?)))
}

fn be32(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// The text of a Kindle file. A file protected against copying gives nothing. A file that holds
/// the book twice (the old format and the new one, as calibre and Amazon make them) is read in its
/// first form.
fn mobi(bytes: &[u8]) -> Option<String> {
    let mut book = Kindle::open(Cursor::new(bytes))?;
    let mut raw = book.unpacked(1, book.records, MAX_TEXT * 2)?.0;
    raw.truncate(book.length.max(1).min(raw.len()));
    Some(book.words(&raw))
}

/// A Kindle file cut as the book cuts itself, which is as the reader does: a book of the new format
/// (KF8, AZW3) holds a page of HTML for each part, one of the old format marks where a page breaks.
/// A book that is not cut gives one piece.
pub(super) fn mobi_parts(path: &Path) -> Option<Vec<Piece>> {
    static PAGE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)<html\b").expect("regex"));
    static BREAK: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)<mbp:pagebreak\b").expect("regex"));
    let bytes = read_file(path)?;
    let mut book = Kindle::open(Cursor::new(&bytes[..]))?;
    let mut raw = book.unpacked(1, book.records, MAX_TEXT * 2)?.0;
    let length = book.length.max(1).min(book.pages_end().unwrap_or(usize::MAX));
    raw.truncate(length.min(raw.len()));
    let html = book.html(&raw);
    let found = |mark: &regex::Regex| mark.find_iter(&html).map(|found| found.start()).collect::<Vec<_>>();
    let mut starts = Some(found(&PAGE)).filter(|pages| pages.len() > 1).unwrap_or_else(|| found(&BREAK));
    // (what comes before the first cut is a piece as well)
    if starts.first().is_none_or(|first| *first > 0) {
        starts.insert(0, 0);
    }
    let ends = starts.iter().skip(1).copied().chain([html.len()]);
    let cuts: Vec<(usize, Option<String>)> = starts.iter().zip(ends).map(|(at, end)| (*at, super::parts::heading(&html[*at..end]))).collect();
    Some(pieces(&html, &cuts, plain))
}

/// A Kindle file: a Palm database holding the book as compressed HTML, its records read one by
/// one.
struct Kindle<R> {
    file: R,
    starts: Vec<u64>,
    end: u64,
    /// Record 0, the headers.
    first: Vec<u8>,
    compression: usize,
    /// The length of the text once unpacked, and the records it is in, from 1.
    length: usize,
    records: usize,
    utf8: bool,
    /// What follows the text in each record (indexes, the end of a character cut in two).
    extra: usize,
    huff: Option<Huff>,
}

impl<R: Read + Seek> Kindle<R> {
    fn open(mut file: R) -> Option<Kindle<R>> {
        let end = file.seek(SeekFrom::End(0)).ok()?;
        file.seek(SeekFrom::Start(0)).ok()?;
        let mut header = [0u8; 78];
        file.read_exact(&mut header).ok()?;
        if &header[60..68] != b"BOOKMOBI" && &header[60..68] != b"TEXtREAd" {
            return None;
        }
        let count = be16(&header, 76)?;
        let mut list = vec![0u8; 8 * count];
        file.read_exact(&mut list).ok()?;
        let starts = (0..count).map(|n| be32(&list, 8 * n).map(|at| at as u64)).collect::<Option<_>>()?;
        let mut book = Kindle { file, starts, end, first: Vec::new(), compression: 0, length: 0, records: 0, utf8: false, extra: 0, huff: None };
        let first = book.record(0)?;
        (book.compression, book.length, book.records) = (be16(&first, 0)?, be32(&first, 4)?, be16(&first, 8)?);
        if be16(&first, 12)? != 0 {
            return None;
        }
        let named = first.get(16..20) == Some(b"MOBI");
        let header = if named { be32(&first, 20)? } else { 0 };
        book.utf8 = named && be32(&first, 28) == Some(65001);
        let version = if named { be32(&first, 36).unwrap_or(0) } else { 0 };
        book.extra = if header >= 0xE4 && version >= 5 { be16(&first, 0xF2).unwrap_or(0) } else { 0 };
        if book.compression == 17480 {
            let (at, count) = (be32(&first, 0x70)?, be32(&first, 0x74)?);
            book.huff = Some(Huff::read(&mut |n| book.record(n), at, count)?);
        }
        book.first = first;
        Some(book)
    }

    fn record(&mut self, n: usize) -> Option<Vec<u8>> {
        let start = *self.starts.get(n)?;
        let end = self.starts.get(n + 1).copied().unwrap_or(self.end);
        if start > end || end > self.end || end - start > MAX_RECORD {
            return None;
        }
        self.file.seek(SeekFrom::Start(start)).ok()?;
        let mut data = vec![0u8; (end - start) as usize];
        self.file.read_exact(&mut data).ok()?;
        Some(data)
    }

    /// The text of the records `from` to `to`, unpacked, until there is more than `most` of it;
    /// and the last record read.
    fn unpacked(&mut self, from: usize, to: usize, most: usize) -> Option<(Vec<u8>, usize)> {
        let mut raw: Vec<u8> = Vec::new();
        let mut last = from.saturating_sub(1);
        let mut steps = 0;
        for n in from..=to {
            let Some(data) = self.record(n) else { break };
            let data = &data[..data.len().saturating_sub(trailing(&data, self.extra))];
            match (self.compression, &self.huff) {
                (1, _) => raw.extend_from_slice(data),
                (2, _) => palmdoc(data, &mut raw),
                (17480, Some(huff)) => huff.unpack(data, &mut raw, 0, most, &mut steps)?,
                _ => return None,
            }
            last = n;
            if raw.len() > most {
                break;
            }
        }
        Some((raw, last))
    }

    fn html(&self, raw: &[u8]) -> String {
        if self.utf8 { String::from_utf8_lossy(raw).into_owned() } else { encoding_rs::WINDOWS_1252.decode_without_bom_handling(raw).0.into_owned() }
    }

    fn words(&self, raw: &[u8]) -> String {
        plain(&self.html(raw))
    }

    /// Where the pages of a book of the new format end: its styles and drawings follow them, in the
    /// same text. The record that says so ("FDST") is named by the headers.
    fn pages_end(&mut self) -> Option<usize> {
        if be32(&self.first, 0x24)? != 8 {
            return None;
        }
        let table = self.record(be32(&self.first, 0xC0)?)?;
        // (its first pair: where the pages start, where they end)
        if table.get(..4) != Some(b"FDST") {
            return None;
        }
        be32(&table, 16).filter(|end| *end > 0)
    }

    /// The first words, and those of the last records (some 4 KB each).
    fn beginning(&mut self) -> Option<String> {
        let most = HEAD / 2;
        let (mut raw, last) = self.unpacked(1, self.records, most)?;
        let whole = raw.len().min(self.length.max(1));
        raw.truncate(whole);
        whole_marks(&mut raw);
        let mut text = self.words(&raw);
        super::cut_at(&mut text, super::BEGINNING);
        if last < self.records {
            let end = self.unpacked((last + 1).max(self.records.saturating_sub(9)), self.records, most)?.0;
            // (the first of them begins anywhere, in a mark or not)
            let from = end.iter().position(|b| *b == b'>').map_or(0, |at| at + 1);
            text.push('\n');
            text.push_str(&self.words(&end[from..]));
        }
        Some(text)
    }
}

/// How many bytes at the end of a text record are not text.
fn trailing(data: &[u8], flags: usize) -> usize {
    let entry = |size: usize| -> usize {
        let (mut size, mut result, mut shift) = (size, 0usize, 0u32);
        while size > 0 {
            let byte = usize::from(data[size - 1]);
            result |= (byte & 0x7F) << shift;
            shift += 7;
            size -= 1;
            if byte & 0x80 != 0 || shift >= 28 {
                break;
            }
        }
        result
    };
    let mut extra = 0usize;
    let mut flag = flags >> 1;
    while flag != 0 {
        if flag & 1 != 0 {
            extra += entry(data.len().saturating_sub(extra));
        }
        flag >>= 1;
    }
    if flags & 1 != 0 && extra < data.len() {
        extra += usize::from(data[data.len() - extra - 1] & 3) + 1;
    }
    extra.min(data.len())
}

/// PalmDOC compression: letters as they are, a space and a letter in one byte, and repeats
/// given as "so many bytes back, so many bytes long".
fn palmdoc(data: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < data.len() {
        let byte = data[i];
        i += 1;
        match byte {
            1..=8 => {
                let end = (i + usize::from(byte)).min(data.len());
                out.extend_from_slice(&data[i..end]);
                i = end;
            }
            0 | 9..=0x7F => out.push(byte),
            0xC0..=0xFF => {
                out.push(b' ');
                out.push(byte ^ 0x80);
            }
            0x80..=0xBF => {
                let Some(&next) = data.get(i) else { break };
                i += 1;
                let pair = (usize::from(byte) << 8) | usize::from(next);
                let (back, length) = ((pair >> 3) & 0x7FF, (pair & 7) + 3);
                if back == 0 || back > out.len() {
                    continue;
                }
                for _ in 0..length {
                    out.push(out[out.len() - back]);
                }
            }
        }
    }
}

/// Huffman compression with a dictionary of phrases ("HUFF/CDIC"), which some Kindle files use
/// instead of PalmDOC.
struct Huff {
    /// For each first byte of a code: its length, whether that ends it, the largest code.
    first: Vec<(u32, bool, u32)>,
    smallest: [u32; 33],
    largest: [u32; 33],
    /// The phrases: their bytes, and whether they are text as they are (else compressed too).
    phrases: Vec<(Vec<u8>, bool)>,
}

impl Huff {
    fn read(record: &mut dyn FnMut(usize) -> Option<Vec<u8>>, at: usize, count: usize) -> Option<Huff> {
        let huff = &record(at)?;
        if huff.get(..4) != Some(b"HUFF") {
            return None;
        }
        let (table, limits) = (be32(huff, 8)?, be32(huff, 12)?);
        let mut first = Vec::with_capacity(256);
        for n in 0..256 {
            let value = be32(huff, table + 4 * n)? as u32;
            let (length, ends, mut largest) = (value & 0x1F, value & 0x80 != 0, value >> 8);
            if length == 0 || (length <= 8 && !ends) {
                return None;
            }
            largest = ((u64::from(largest) + 1) << (32 - length)).wrapping_sub(1) as u32;
            first.push((length, ends, largest));
        }
        let (mut smallest, mut largest) = ([0u32; 33], [u32::MAX; 33]);
        for length in 1..=32usize {
            let (low, high) = (be32(huff, limits + 8 * (length - 1))? as u64, be32(huff, limits + 8 * (length - 1) + 4)? as u64);
            smallest[length] = (low << (32 - length)) as u32;
            largest[length] = ((high + 1) << (32 - length)).wrapping_sub(1) as u32;
        }
        let mut phrases: Vec<(Vec<u8>, bool)> = Vec::new();
        let mut held = 0;
        for n in 1..count {
            let cdic = &record(at.checked_add(n)?)?;
            if cdic.get(..4) != Some(b"CDIC") {
                return None;
            }
            let (total, bits) = (be32(cdic, 8)?, be32(cdic, 12)?);
            let here = (1usize << bits.min(20)).min(total.saturating_sub(phrases.len()));
            for k in 0..here {
                let offset = be16(cdic, 16 + 2 * k)?;
                let length = be16(cdic, 16 + offset)?;
                let slice = cdic.get(18 + offset..18 + offset + (length & 0x7FFF))?;
                held += slice.len();
                if held > MAX_PHRASES {
                    return None;
                }
                phrases.push((slice.to_vec(), length & 0x8000 != 0));
            }
        }
        Some(Huff { first, smallest, largest, phrases })
    }

    /// Unpacks `data` after what `out` holds, until there is more than `most` in it. `steps` counts
    /// the phrases looked up since `out` was empty: None past what its length allows.
    fn unpack(&self, data: &[u8], out: &mut Vec<u8>, depth: usize, most: usize, steps: &mut usize) -> Option<()> {
        // (a phrase may be made of phrases; a file that goes round in circles is given up)
        if depth > 32 {
            return None;
        }
        let mut left = data.len() as i64 * 8;
        let mut padded = data.to_vec();
        padded.extend_from_slice(&[0u8; 8]);
        let word = |at: usize| -> u64 { u64::from_be_bytes(padded[at..at + 8].try_into().expect("eight bytes")) };
        let (mut at, mut bits, mut n) = (0usize, word(0), 32i64);
        loop {
            if n <= 0 {
                at += 4;
                if at + 8 > padded.len() {
                    break;
                }
                bits = word(at);
                n += 32;
            }
            let code = ((bits >> n) & 0xFFFF_FFFF) as u32;
            let (mut length, ends, mut largest) = self.first[(code >> 24) as usize];
            if !ends {
                while length < 32 && code < self.smallest[length as usize] {
                    length += 1;
                }
                largest = self.largest[length as usize];
            }
            n -= i64::from(length);
            left -= i64::from(length);
            if left < 0 {
                break;
            }
            *steps += 1;
            if *steps > FREE_STEPS + STEPS_A_BYTE * out.len() {
                return None;
            }
            let index = (largest.wrapping_sub(code) >> (32 - length)) as usize;
            let (phrase, plain) = self.phrases.get(index)?;
            if *plain {
                out.extend_from_slice(phrase);
            } else {
                self.unpack(phrase, out, depth + 1, most, steps)?;
            }
            if out.len() > most {
                break;
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("armarius-text-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A Kindle file holding `records` as its text, compressed the given way.
    fn kindle(compression: u16, records: &[Vec<u8>], length: u32, codepage: u32, encryption: u16) -> Vec<u8> {
        let mut first = Vec::new();
        first.extend_from_slice(&compression.to_be_bytes());
        first.extend_from_slice(&[0, 0]);
        first.extend_from_slice(&length.to_be_bytes());
        first.extend_from_slice(&(records.len() as u16).to_be_bytes());
        first.extend_from_slice(&4096u16.to_be_bytes());
        first.extend_from_slice(&encryption.to_be_bytes());
        first.extend_from_slice(&[0, 0]);
        first.extend_from_slice(b"MOBI");
        first.extend_from_slice(&232u32.to_be_bytes());
        first.extend_from_slice(&2u32.to_be_bytes());
        first.extend_from_slice(&codepage.to_be_bytes());
        first.extend_from_slice(&[0; 4]);
        first.extend_from_slice(&6u32.to_be_bytes());
        first.resize(0xF2, 0);
        // every record ends with one byte that is not text: how many bytes of a cut character follow
        first.extend_from_slice(&1u16.to_be_bytes());
        first.resize(0x100, 0);
        let all: Vec<&[u8]> = std::iter::once(&first[..]).chain(records.iter().map(|r| &r[..])).collect();
        let mut file = vec![0u8; 78 + 8 * all.len()];
        file[60..68].copy_from_slice(b"BOOKMOBI");
        file[76..78].copy_from_slice(&(all.len() as u16).to_be_bytes());
        for (n, data) in all.iter().enumerate() {
            let at = file.len() as u32;
            file[78 + 8 * n..82 + 8 * n].copy_from_slice(&at.to_be_bytes());
            file.extend_from_slice(data);
        }
        file
    }

    #[test]
    fn reads_kindle_files() {
        // as it is: two records, each followed by its one byte that is not text
        let plain_text = kindle(1, &[b"<p>Death comes to us all.</p>\x00".to_vec(), b"<p>When he came to Mort, he offered him a job.</p>\x00".to_vec()], 79, 65001, 0);
        assert_eq!(mobi(&plain_text).unwrap().trim(), "Death comes to us all.\nWhen he came to Mort, he offered him a job.");

        // PalmDOC: letters, "space and letter" in one byte, and a repeat (three bytes back, six long)
        let mut packed = b"<p>abc".to_vec();
        packed.extend_from_slice(&[0x80, 0x1B]);
        packed.push(b'd' | 0x80);
        packed.extend_from_slice(&[2, 0xC3, 0xA9]);
        packed.extend_from_slice(b"</p>\x00");
        let palm = kindle(2, &[packed], 100, 65001, 0);
        assert_eq!(mobi(&palm).unwrap().trim(), "abcabcabc d\u{e9}");

        // an old file in the Windows character set
        let old = kindle(1, &[b"<p>Caf\xe9 \x93noir\x94</p>\x00".to_vec()], 100, 1252, 0);
        assert_eq!(mobi(&old).unwrap().trim(), "Caf\u{e9} \u{201c}noir\u{201d}");

        // protected against copying, or not a Kindle file at all: nothing
        assert_eq!(mobi(&kindle(1, &[b"<p>Secret</p>\x00".to_vec()], 100, 65001, 2)), None);
        assert_eq!(mobi(b"PK\x03\x04 not a kindle file, however long it is, and it is long enough to hold a header"), None);
        assert_eq!(mobi(&[]), None);
        // a file cut short gives what it has, or nothing; it never fails
        for cut in [10, 70, 90, 200, 300] {
            let _ = mobi(&palm[..cut.min(palm.len())]);
        }
    }

    /// A reader that counts the bytes taken from it.
    struct Counted<R>(R, std::rc::Rc<std::cell::Cell<usize>>);
    impl<R: Read> Read for Counted<R> {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.read(into)?;
            self.1.set(self.1.get() + n);
            Ok(n)
        }
    }
    impl<R: Seek> Seek for Counted<R> {
        fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
            self.0.seek(to)
        }
    }

    #[test]
    fn the_beginning_of_a_kindle_file_is_read_by_its_records() {
        // twenty thousand records of 4 KB: 80 MB, of which the beginning and the end are read
        let record = |n: usize| format!("<p>Paragraph {n}. {}</p>\0", "word ".repeat(810)).into_bytes();
        let mut records: Vec<Vec<u8>> = (0..20_000).map(record).collect();
        *records.last_mut().unwrap() = b"<p>ISBN 978-0-306-40615-7</p>\0".to_vec();
        let file = kindle(1, &records, u32::MAX, 65001, 0);
        let read = std::rc::Rc::default();
        let text = Kindle::open(Counted(Cursor::new(&file), std::rc::Rc::clone(&read))).unwrap().beginning().unwrap();
        assert!(text.trim_start().starts_with("Paragraph 0. word") && text.trim_end().ends_with("ISBN 978-0-306-40615-7"));
        assert!(text.len() < 400_000 && read.get() < 2 << 20, "{} bytes of text, {} of {} read", text.len(), read.get(), file.len());

        // a small one is given whole, once
        let small = kindle(1, &[b"<p>Death comes to us all.</p>\0".to_vec(), b"<p>The end.</p>\0".to_vec()], 100, 65001, 0);
        assert_eq!(Kindle::open(Cursor::new(&small)).unwrap().beginning(), mobi(&small));
    }

    #[test]
    fn an_rtf_is_read_no_further_than_its_first_words() {
        // a picture first, then the words
        let mut file = format!("{{\\rtf1{{\\pict {}}}First words.\\par ", "00ff".repeat(1 << 20)).into_bytes();
        let before = file.len();
        file.extend_from_slice("More of them.\\par ".repeat(1 << 20).as_bytes());
        let read = std::rc::Rc::default();
        let text = rtf(Counted(&file[..], std::rc::Rc::clone(&read)), 1000);
        assert!(text.starts_with("First words.\nMore of them.\n") && text.len() < 1010);
        assert!(read.get() < before + (64 << 10), "{} of {} read", read.get(), file.len());
    }

    #[test]
    fn counts_what_follows_the_text_of_a_record() {
        // nothing; one byte saying "no cut character"; an index of three bytes, its size last
        assert_eq!(trailing(b"text", 0), 0);
        assert_eq!(trailing(b"text\x00", 1), 1);
        assert_eq!(trailing(b"text\xc3\x01", 1), 2);
        assert_eq!(trailing(b"text\x11\x22\x83", 2), 3);
        assert_eq!(trailing(b"text\x00\x11\x22\x83", 3), 4);
        assert_eq!(trailing(b"", 3), 0);
    }

    #[test]
    fn reads_the_other_text_formats() {
        let dir = scratch("formats");
        // FictionBook, in the Russian Windows character set, with a picture to leave out
        let mut fb = b"<?xml version=\"1.0\" encoding=\"windows-1251\"?><FictionBook><description><title-info><book-title>X</book-title></title-info></description><body><section><title><p>".to_vec();
        fb.extend_from_slice(&[0xC3, 0xEB, 0xE0, 0xE2, 0xE0]);
        fb.extend_from_slice(b"</p></title><p>");
        fb.extend_from_slice(&[0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2]);
        fb.extend_from_slice(b" &amp; co.</p></section></body><binary id=\"c\">QUJDREVGRw==</binary></FictionBook>");
        std::fs::write(dir.join("a.fb2"), &fb).unwrap();
        assert_eq!(read(&dir.join("a.fb2"), "FB2").unwrap().split_whitespace().collect::<Vec<_>>(), ["Глава", "Привет", "&", "co."]);

        // Word and OpenDocument: a zip whose text is one XML file
        let zip_of = |name: &str, inner: &str, xml: &str| {
            let mut zip = zip::ZipWriter::new(File::create(dir.join(name)).unwrap());
            zip.start_file(inner, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
            zip.finish().unwrap();
        };
        zip_of(
            "a.docx",
            "word/document.xml",
            "<w:document><w:body><w:p><w:r><w:t>First</w:t></w:r><w:r><w:tab/><w:t>line.</w:t></w:r></w:p><w:p><w:r><w:t>Second &lt;one&gt;.</w:t></w:r></w:p></w:body></w:document>",
        );
        assert_eq!(read(&dir.join("a.docx"), "DOCX").unwrap().trim(), "First line.\nSecond <one>.");
        zip_of("a.odt", "content.xml", "<office:text><text:h>Title</text:h><text:p>One<text:line-break/>two.</text:p></office:text>");
        assert_eq!(read(&dir.join("a.odt"), "ODT").unwrap().trim(), "Title\nOne two.");
        // what stands for a space, with something said of it
        zip_of("b.docx", "word/document.xml", r#"<w:p><w:r><w:t>One</w:t><w:br w:type="page"/><w:t>two</w:t><w:br /><w:t>three</w:t></w:r></w:p>"#);
        assert_eq!(read(&dir.join("b.docx"), "DOCX").unwrap().trim(), "One two three");
        zip_of("b.odt", "content.xml", r#"<text:p>One<text:s text:c="3"/>two<text:tab text:tab-ref="1"/>three.</text:p>"#);
        assert_eq!(read(&dir.join("b.odt"), "ODT").unwrap().trim(), "One two three.");
        std::fs::write(dir.join("b.fb2"), "<FictionBook><body><section><p>One</p><v>two</v><subtitle>three</subtitle>four<empty-line/>five</section></body></FictionBook>").unwrap();
        assert_eq!(read(&dir.join("b.fb2"), "FB2").unwrap().split_whitespace().collect::<Vec<_>>(), ["One", "two", "three", "four", "five"]);

        // RTF: commands dropped, paragraphs kept, characters by their number
        std::fs::write(dir.join("a.rtf"), br"{\rtf1\ansi{\fonttbl{\f0 Times New Roman;}}{\*\generator Riched20;}\f0\fs24 Caf\'e9 \u8220?noir\u8221?.\par Second line \{here\}.\par}").unwrap();
        assert_eq!(read(&dir.join("a.rtf"), "RTF").unwrap().trim(), "Caf\u{e9} \u{201c}noir\u{201d}.\nSecond line {here}.");

        // plain text cut at a fixed width: a paragraph is not each of its lines
        std::fs::write(dir.join("a.txt"), "The first paragraph runs\nover two lines.\n\nThe second one\ndoes too.\n").unwrap();
        assert_eq!(read(&dir.join("a.txt"), "TXT").unwrap().trim(), "The first paragraph runs over two lines. \nThe second one does too.");
        std::fs::write(dir.join("b.txt"), b"\xff\xfeH\x00i\x00").unwrap();
        assert_eq!(read(&dir.join("b.txt"), "TXT").unwrap(), "Hi ");

        // formats that are not text, and files that are not what they say
        assert_eq!(read(&dir.join("a.txt"), "PDF"), None);
        assert_eq!(read(&dir.join("a.txt"), "DOCX"), None);
        assert_eq!(read(&dir.join("missing.mobi"), "MOBI"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A dictionary whose code `b` (one byte) stands for the phrase `255 - b`.
    fn dictionary(phrases: Vec<(Vec<u8>, bool)>) -> Huff {
        Huff { first: vec![(8, true, u32::MAX); 256], smallest: [0; 33], largest: [0; 33], phrases }
    }

    /// Each phrase is twice the next and the last says nothing: 2^25 steps, and not a letter.
    #[test]
    fn phrases_made_of_phrases_are_given_up_in_time() {
        let mut phrases: Vec<(Vec<u8>, bool)> = vec![(Vec::new(), true); 256];
        for level in 0..24u8 {
            phrases[usize::from(level)] = (vec![255 - (level + 1); 2], false);
        }
        let huff = dictionary(phrases);
        let started = std::time::Instant::now();
        let mut out = Vec::new();
        assert_eq!(huff.unpack(&[255], &mut out, 0, 4096, &mut 0), None);
        assert!(out.is_empty() && started.elapsed() < std::time::Duration::from_secs(2), "{:?}", started.elapsed());
    }

    /// A book's own phrases made of phrases are read whole.
    #[test]
    fn phrases_made_of_phrases_are_read() {
        let mut phrases: Vec<(Vec<u8>, bool)> = vec![(b"ab".to_vec(), true); 256];
        phrases[0] = (vec![254, 254], false);
        phrases[1] = (vec![253, 253], false);
        let (mut out, mut steps) = (Vec::new(), 0);
        for _ in 0..100 {
            dictionary(phrases.clone()).unpack(&[255; 1000], &mut out, 0, 1 << 20, &mut steps).unwrap();
        }
        assert_eq!((out.len(), &out[..4]), (800_000, b"abab".as_slice()));
    }
}
