//! The text of a book file in the formats other than EPUB: Kindle (MOBI, AZW, AZW3, PRC),
//! FictionBook (FB2), Word (DOCX), OpenDocument (ODT), RTF and plain text.
//!
//! Only the words matter here (they are compared between books, and searched for an ISBN), so
//! the layout is dropped: a paragraph gives a line. Nothing here fails loudly: a file that
//! cannot be understood, or one protected against copying (DRM), gives no text.
//!
//! Not read: PDF (its text needs a whole engine, and many are pictures of pages), comics (CBZ,
//! CBR: pictures), DjVu, LIT and KFX.

use super::plain;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// A book file larger than this is not read (a text format never is).
const MAX_FILE: u64 = 400 << 20;
/// Text kept at most from one book.
const MAX_TEXT: usize = 20 << 20;

fn read_file(path: &Path) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_FILE {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// One file of a zip archive, as bytes.
fn zipped(bytes: &[u8], pick: impl Fn(&str) -> bool) -> Option<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let name = archive.file_names().filter_map(|name| name.ok().map(|name| name.to_string())).find(|name| pick(name))?;
    let mut out = Vec::new();
    archive.by_name(&name).ok()?.take(MAX_TEXT as u64 * 4).read_to_end(&mut out).ok()?;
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
        "DOCX" => zipped(&bytes, |name| name == "word/document.xml").map(|xml| marked_up(&xml, &["</w:p>"], &["<w:tab/>", "<w:br/>", "<w:cr/>"])),
        "ODT" => zipped(&bytes, |name| name == "content.xml").map(|xml| marked_up(&xml, &["</text:p>", "</text:h>"], &["<text:tab/>", "<text:line-break/>", "<text:s/>"])),
        "RTF" => Some(rtf(&bytes)),
        "TXT" => Some(unwrapped(&decode(&bytes, None, encoding_rs::WINDOWS_1252))),
        _ => None,
    }?;
    if text.len() > MAX_TEXT {
        let mut cut = MAX_TEXT;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
    }
    (!text.trim().is_empty()).then_some(text)
}

/// XML where a paragraph ends with one of `ends` and some empty elements stand for a space.
fn marked_up(xml: &[u8], ends: &[&str], spaces: &[&str]) -> String {
    let mut text = String::from_utf8_lossy(xml).into_owned();
    for end in ends {
        text = text.replace(end, "\n");
    }
    for space in spaces {
        text = text.replace(space, " ");
    }
    plain(&text)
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

fn fb2(bytes: &[u8]) -> Option<String> {
    // an .fb2 file is sometimes a zip holding the book
    let inner;
    let bytes = if bytes.starts_with(b"PK") {
        inner = zipped(bytes, |name| name.to_lowercase().ends_with(".fb2"))?;
        &inner[..]
    } else {
        bytes
    };
    static DECLARED: std::sync::LazyLock<regex::bytes::Regex> = std::sync::LazyLock::new(|| regex::bytes::Regex::new(r#"(?i)^[^>]{0,200}encoding\s*=\s*["']([A-Za-z0-9._-]+)["']"#).expect("regex"));
    static PICTURES: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?is)<binary\b.*?</binary>|<description\b.*?</description>").expect("regex"));
    let declared = DECLARED.captures(bytes).and_then(|found| std::str::from_utf8(found.get(1)?.as_bytes()).ok().map(str::to_string));
    let xml = decode(bytes, declared.as_deref(), encoding_rs::WINDOWS_1251);
    let xml = PICTURES.replace_all(&xml, "");
    let mut text = xml.into_owned();
    for end in ["</v>", "</subtitle>", "</text-author>", "</stanza>"] {
        text = text.replace(end, "\n");
    }
    Some(plain(&text))
}

// ---------------------------------------------------------------- RTF

/// The words of an RTF file: its commands are dropped, its paragraphs kept.
fn rtf(bytes: &[u8]) -> String {
    // groups that hold no text of the book: fonts, colours, styles, pictures, properties
    const SILENT: [&str; 14] =
        ["fonttbl", "colortbl", "stylesheet", "info", "pict", "object", "header", "footer", "footnote", "themedata", "colorschememapping", "datastore", "latentstyles", "generator"];
    let mut out = String::new();
    let mut silent_from: Option<usize> = None;
    let mut depth = 0usize;
    let mut skip_after_unicode = 0usize;
    let mut i = 0;
    let quiet = |silent_from: &Option<usize>| silent_from.is_some();
    while i < bytes.len() {
        let byte = bytes[i];
        i += 1;
        match byte {
            b'{' => depth += 1,
            b'}' => {
                if silent_from.is_some_and(|from| depth <= from) {
                    silent_from = None;
                }
                depth = depth.saturating_sub(1);
            }
            b'\\' => {
                let Some(&next) = bytes.get(i) else { break };
                if next == b'\'' {
                    // \'e9: one byte of the Windows character set
                    let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
                    i = (i + 3).min(bytes.len());
                    if skip_after_unicode > 0 {
                        skip_after_unicode -= 1;
                    } else if let (Some(code), false) = (hex, quiet(&silent_from)) {
                        out.push_str(&encoding_rs::WINDOWS_1252.decode_without_bom_handling(&[code]).0);
                    }
                } else if next.is_ascii_alphabetic() {
                    let start = i;
                    while bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
                        i += 1;
                    }
                    let word = std::str::from_utf8(&bytes[start..i]).unwrap_or("");
                    let digits = i;
                    if bytes.get(i) == Some(&b'-') {
                        i += 1;
                    }
                    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                        i += 1;
                    }
                    let number: Option<i32> = std::str::from_utf8(&bytes[digits..i]).ok().and_then(|n| n.parse().ok());
                    if bytes.get(i) == Some(&b' ') {
                        i += 1;
                    }
                    if SILENT.contains(&word) && silent_from.is_none() {
                        silent_from = Some(depth);
                    } else if !quiet(&silent_from) {
                        match word {
                            "par" | "line" | "sect" | "page" | "row" => out.push('\n'),
                            "tab" | "cell" => out.push(' '),
                            "u" => {
                                // \u8217?: a character by its number, followed by a stand-in
                                if let Some(ch) = number.map(|n| if n < 0 { n + 65536 } else { n }).and_then(|n| char::from_u32(n as u32)) {
                                    out.push(ch);
                                }
                                skip_after_unicode = 1;
                            }
                            _ => {}
                        }
                    }
                } else {
                    i += 1;
                    if next == b'*' {
                        // {\*\something …}: a group readers may leave out
                        if silent_from.is_none() {
                            silent_from = Some(depth);
                        }
                    } else if !quiet(&silent_from) {
                        match next {
                            b'\\' | b'{' | b'}' => out.push(next as char),
                            b'~' => out.push(' '),
                            b'\n' | b'\r' => out.push('\n'),
                            _ => {}
                        }
                    }
                }
            }
            b'\r' | b'\n' => {}
            _ if quiet(&silent_from) => {}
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

/// The text of a Kindle file (a Palm database holding the book as compressed HTML). A file
/// protected against copying gives nothing. A file that holds the book twice (the old format
/// and the new one, as calibre and Amazon make them) is read in its first form.
fn mobi(bytes: &[u8]) -> Option<String> {
    let kind = bytes.get(60..68)?;
    if kind != b"BOOKMOBI" && kind != b"TEXtREAd" {
        return None;
    }
    let count = be16(bytes, 76)?;
    let starts: Vec<usize> = (0..count).map(|n| be32(bytes, 78 + 8 * n)).collect::<Option<_>>()?;
    let record = |n: usize| -> Option<&[u8]> {
        let start = *starts.get(n)?;
        let end = starts.get(n + 1).copied().unwrap_or(bytes.len());
        bytes.get(start..end)
    };
    let first = record(0)?;
    let (compression, length, records, encryption) = (be16(first, 0)?, be32(first, 4)?, be16(first, 8)?, be16(first, 12)?);
    if encryption != 0 {
        return None;
    }
    let named = first.get(16..20) == Some(b"MOBI");
    let header = if named { be32(first, 20)? } else { 0 };
    let utf8 = named && be32(first, 28) == Some(65001);
    let version = if named { be32(first, 36).unwrap_or(0) } else { 0 };
    // what follows the text in each record (indexes, the end of a character cut in two)
    let extra = if header >= 0xE4 && version >= 5 { be16(first, 0xF2).unwrap_or(0) } else { 0 };
    let huff = if compression == 17480 { Some(Huff::read(&record, be32(first, 0x70)?, be32(first, 0x74)?)?) } else { None };

    let mut raw: Vec<u8> = Vec::with_capacity(length.min(MAX_TEXT));
    for n in 1..=records {
        let Some(data) = record(n) else { break };
        let data = &data[..data.len().saturating_sub(trailing(data, extra))];
        match (compression, &huff) {
            (1, _) => raw.extend_from_slice(data),
            (2, _) => palmdoc(data, &mut raw),
            (17480, Some(huff)) => huff.unpack(data, &mut raw, 0)?,
            _ => return None,
        }
        if raw.len() > MAX_TEXT * 2 {
            break;
        }
    }
    raw.truncate(length.max(1).min(raw.len()));
    let html = if utf8 { String::from_utf8_lossy(&raw).into_owned() } else { encoding_rs::WINDOWS_1252.decode_without_bom_handling(&raw).0.into_owned() };
    Some(plain(&html))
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
    fn read<'a>(record: &impl Fn(usize) -> Option<&'a [u8]>, at: usize, count: usize) -> Option<Huff> {
        let huff = record(at)?;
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
        for n in 1..count {
            let cdic = record(at + n)?;
            if cdic.get(..4) != Some(b"CDIC") {
                return None;
            }
            let (total, bits) = (be32(cdic, 8)?, be32(cdic, 12)?);
            let here = (1usize << bits.min(20)).min(total.saturating_sub(phrases.len()));
            for k in 0..here {
                let offset = be16(cdic, 16 + 2 * k)?;
                let length = be16(cdic, 16 + offset)?;
                let slice = cdic.get(18 + offset..18 + offset + (length & 0x7FFF))?;
                phrases.push((slice.to_vec(), length & 0x8000 != 0));
            }
        }
        Some(Huff { first, smallest, largest, phrases })
    }

    fn unpack(&self, data: &[u8], out: &mut Vec<u8>, depth: usize) -> Option<()> {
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
            let index = (largest.wrapping_sub(code) >> (32 - length)) as usize;
            let (phrase, plain) = self.phrases.get(index)?;
            if *plain {
                out.extend_from_slice(phrase);
            } else {
                self.unpack(phrase, out, depth + 1)?;
            }
            if out.len() > MAX_TEXT * 2 {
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
}
