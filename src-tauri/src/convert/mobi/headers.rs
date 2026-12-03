//! The headers of a MOBI file: the PalmDOC header and MOBI header of record 0, and the EXTH
//! block after them, where the book's details are (authors, publisher, cover…).

/// "No such record" in MOBI headers and indexes.
pub const NULL: u32 = 0xFFFF_FFFF;

pub fn be16(d: &[u8], at: usize) -> Option<u16> {
    d.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]))
}

pub fn be32(d: &[u8], at: usize) -> Option<u32> {
    d.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// How the text of the book is encoded: Windows-1252, or UTF-8 (code page 65001).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Codec {
    Cp1252,
    Utf8,
}

impl Codec {
    /// Bytes as text; what cannot be read becomes U+FFFD.
    pub fn decode(self, bytes: &[u8]) -> String {
        match self {
            Codec::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
            Codec::Cp1252 => encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned(),
        }
    }
}

/// A short text of the headers, without the control characters some files leave in it.
fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r')).collect::<String>().trim().to_string()
}

/// What the EXTH block says.
#[derive(Clone, Debug, Default)]
pub struct Exth {
    pub authors: Vec<String>,
    pub publisher: Option<String>,
    pub description: Option<String>,
    pub isbn: Option<String>,
    pub subjects: Vec<String>,
    pub published: Option<String>,
    /// The "updated title" (503), which Amazon holds as the book's real title.
    pub title: Option<String>,
    pub language: Option<String>,
    /// A calibre uuid (`calibre:…` in 112) or the ASIN (113).
    pub uuid: Option<String>,
    pub asin: Option<String>,
    /// The kind of document (501): "EBOK" for a book, "PDOC" for a personal document.
    pub cdetype: Option<String>,
    /// Index of the cover among the book's pictures, from the first one.
    pub cover_offset: Option<u32>,
    pub thumbnail_offset: Option<u32>,
    /// Where reading starts, as a position in the text.
    pub start_offset: Option<u32>,
    /// In a joint MOBI 6 + KF8 file, the record of the KF8 header.
    pub kf8_header: Option<u32>,
}

/// An ISBN-10 or ISBN-13 whose check digit is right, without hyphens.
pub fn check_isbn(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit() || *c == 'x' || *c == 'X').collect::<String>().to_uppercase();
    let value = |c: char| if c == 'X' { 10 } else { c.to_digit(10).unwrap_or(0) };
    match digits.len() {
        10 if !digits[..9].contains('X') => {
            let sum: u32 = digits.chars().enumerate().map(|(i, c)| (10 - i as u32) * value(c)).sum();
            sum.is_multiple_of(11).then_some(digits)
        }
        13 if !digits.contains('X') => {
            let sum: u32 = digits.chars().enumerate().map(|(i, c)| if i % 2 == 0 { value(c) } else { 3 * value(c) }).sum();
            sum.is_multiple_of(10).then_some(digits)
        }
        _ => None,
    }
}

/// A language code made into BCP 47: `en`, `fr-FR`; the common three-letter codes made two.
pub fn canonical_language(raw: &str) -> Option<String> {
    let raw = raw.trim().replace('_', "-");
    let mut parts = raw.split('-').filter(|p| !p.is_empty());
    let main = parts.next()?.to_lowercase();
    if !main.chars().all(|c| c.is_ascii_alphabetic()) || !(2..=3).contains(&main.len()) || main == "und" {
        return None;
    }
    let main = match main.as_str() {
        "eng" => "en",
        "fre" | "fra" => "fr",
        "ger" | "deu" => "de",
        "spa" => "es",
        "ita" => "it",
        "por" => "pt",
        "dut" | "nld" => "nl",
        "rus" => "ru",
        "jpn" => "ja",
        "chi" | "zho" => "zh",
        "pol" => "pl",
        "swe" => "sv",
        "dan" => "da",
        "nor" | "nob" => "no",
        "fin" => "fi",
        "cze" | "ces" => "cs",
        "gre" | "ell" => "el",
        "tur" => "tr",
        "ara" => "ar",
        "heb" => "he",
        "kor" => "ko",
        other => other,
    }
    .to_string();
    match parts.next() {
        Some(region) if region.len() == 2 && region.chars().all(|c| c.is_ascii_alphabetic()) => Some(format!("{main}-{}", region.to_uppercase())),
        _ => Some(main),
    }
}

/// The language of the MOBI header's Windows language id (its low byte).
fn mobi_language(code: u32) -> Option<String> {
    const MAIN: [(u32, &str); 74] = [
        (1, "ar"),
        (2, "bg"),
        (3, "ca"),
        (4, "zh"),
        (5, "cs"),
        (6, "da"),
        (7, "de"),
        (8, "el"),
        (9, "en"),
        (10, "es"),
        (11, "fi"),
        (12, "fr"),
        (13, "he"),
        (14, "hu"),
        (15, "is"),
        (16, "it"),
        (17, "ja"),
        (18, "ko"),
        (19, "nl"),
        (20, "no"),
        (21, "pl"),
        (22, "pt"),
        (23, "rm"),
        (24, "ro"),
        (25, "ru"),
        (26, "hr"),
        (27, "sk"),
        (28, "sq"),
        (29, "sv"),
        (30, "th"),
        (31, "tr"),
        (32, "ur"),
        (33, "id"),
        (34, "uk"),
        (35, "be"),
        (36, "sl"),
        (37, "et"),
        (38, "lv"),
        (39, "lt"),
        (41, "fa"),
        (42, "vi"),
        (43, "hy"),
        (44, "az"),
        (45, "eu"),
        (46, "wen"),
        (47, "mk"),
        (48, "st"),
        (49, "ts"),
        (50, "tn"),
        (52, "xh"),
        (53, "zu"),
        (54, "af"),
        (55, "ka"),
        (56, "fo"),
        (57, "hi"),
        (58, "mt"),
        (59, "se"),
        (62, "ms"),
        (63, "kk"),
        (65, "sw"),
        (67, "uz"),
        (68, "tt"),
        (69, "bn"),
        (70, "pa"),
        (71, "gu"),
        (72, "or"),
        (73, "ta"),
        (74, "te"),
        (75, "kn"),
        (76, "ml"),
        (77, "as"),
        (78, "mr"),
        (79, "sa"),
        (87, "kok"),
    ];
    let id = code & 0xFF;
    MAIN.iter().find(|(n, _)| *n == id).map(|(_, l)| l.to_string()).or_else(|| (id == 97).then(|| "ne".to_string()))
}

impl Exth {
    fn parse(data: &[u8], codec: Codec) -> Option<Exth> {
        if data.get(..4)? != b"EXTH" {
            return None;
        }
        let count = be32(data, 8)? as usize;
        let mut exth = Exth::default();
        let mut pos = 12;
        for _ in 0..count {
            let (Some(id), Some(size)) = (be32(data, pos), be32(data, pos + 4)) else { break };
            let size = size as usize;
            if size < 8 {
                break;
            }
            let Some(content) = data.get(pos + 8..pos + size) else { break };
            pos += size;
            let text = || clean(&codec.decode(content));
            let number = || be32(content, 0);
            match id {
                100 => {
                    let author = text();
                    // Amazon writes "Last, First": made "First Last", as calibre does
                    let author = match author.split_once(',') {
                        Some((last, first)) if !first.contains(',') && !last.trim().is_empty() && first.starts_with(char::is_whitespace) && !first.trim().is_empty() => {
                            format!("{} {}", first.trim(), last.trim())
                        }
                        _ => author,
                    };
                    if !author.is_empty() && !exth.authors.contains(&author) {
                        exth.authors.push(author);
                    }
                }
                101 => exth.publisher = Some(text()).filter(|p| !p.is_empty() && p != "Unknown"),
                103 => exth.description = Some(text()).filter(|d| !d.is_empty()),
                104 => exth.isbn = exth.isbn.take().or_else(|| check_isbn(&text())),
                105 => {
                    for subject in text().split(';').map(str::trim).filter(|s| !s.is_empty()) {
                        if !exth.subjects.iter().any(|s| s == subject) {
                            exth.subjects.push(subject.to_string());
                        }
                    }
                }
                106 => exth.published = Some(text()).filter(|d| d.chars().take(4).all(|c| c.is_ascii_digit()) && d.len() >= 4),
                112 => {
                    let source = text();
                    let lower = source.to_lowercase();
                    if let Some(isbn) = lower.strip_prefix("urn:isbn:") {
                        exth.isbn = exth.isbn.take().or_else(|| check_isbn(isbn));
                    } else if let Some(id) = source.strip_prefix("calibre:") {
                        exth.uuid = Some(id.trim().to_string()).filter(|i| !i.is_empty());
                    }
                }
                113 => exth.asin = Some(text()).filter(|a| !a.is_empty() && a.is_ascii()),
                116 => exth.start_offset = number(),
                121 => exth.kf8_header = number().filter(|&n| n != NULL),
                201 => exth.cover_offset = number().filter(|&n| n != NULL),
                202 => exth.thumbnail_offset = number().filter(|&n| n != NULL),
                501 => exth.cdetype = Some(text()).filter(|t| !t.is_empty() && t.is_ascii()),
                503 => exth.title = Some(text()).filter(|t| !t.is_empty()),
                524 => exth.language = canonical_language(&text()),
                _ => {}
            }
        }
        if exth.uuid.is_none() {
            exth.uuid = exth.asin.clone();
        }
        Some(exth)
    }
}

/// Record 0 of a MOBI (or PalmDOC) file.
#[derive(Clone, Debug)]
pub struct Header {
    /// 1: none, 2: PalmDoc, 0x4448 ("DH"): HUFF/CDIC.
    pub compression: u16,
    pub text_records: usize,
    pub encryption: u16,
    pub codec: Codec,
    /// Which entries follow the text at the end of each text record.
    pub extra_flags: u16,
    /// The first HUFF record and how many HUFF and CDIC records there are.
    pub huff: Option<(usize, usize)>,
    pub title: Option<String>,
    pub language: Option<String>,
    pub version: u32,
    pub first_image: u32,
    pub exth: Option<Exth>,
    /// Indexes of KF8 books (records relative to this header), NULL when absent.
    pub ncx: u32,
    pub fragments: u32,
    pub skeletons: u32,
    pub guide: u32,
    pub fdst: u32,
    /// A PalmDOC file, without a MOBI header.
    pub ancient: bool,
}

impl Header {
    pub fn parse(rec: &[u8], textread: bool) -> Header {
        let u32_at = |at: usize| be32(rec, at).unwrap_or(NULL);
        let mut header = Header {
            compression: be16(rec, 0).unwrap_or(1),
            text_records: be16(rec, 8).unwrap_or(0) as usize,
            encryption: if textread { 0 } else { be16(rec, 12).unwrap_or(0) },
            codec: Codec::Cp1252,
            extra_flags: 0,
            huff: None,
            title: None,
            language: None,
            version: 1,
            first_image: NULL,
            exth: None,
            ncx: NULL,
            fragments: NULL,
            skeletons: NULL,
            guide: NULL,
            fdst: NULL,
            ancient: true,
        };
        if rec.len() <= 16 || &rec[16..20.min(rec.len())] != b"MOBI" {
            return header;
        }
        header.ancient = false;
        let length = u32_at(20) as usize;
        header.codec = if u32_at(28) == 65001 { Codec::Utf8 } else { Codec::Cp1252 };
        // some KF8 files have a header of 264 bytes; 500 leaves room for later versions
        if !textread && (0xE4..=500).contains(&length) {
            header.extra_flags = be16(rec, 0xF2).unwrap_or(0);
        }
        if header.compression == 0x4448 {
            header.huff = Some((u32_at(0x70) as usize, u32_at(0x74) as usize));
        }
        let (start, len) = (u32_at(0x54) as usize, u32_at(0x58) as usize);
        header.title = rec.get(start..start.saturating_add(len)).map(|t| clean(&header.codec.decode(t))).filter(|t| !t.is_empty());
        header.language = mobi_language(u32_at(0x5C));
        header.version = u32_at(0x68);
        header.first_image = u32_at(0x6C);
        if u32_at(0x80) & 0x40 != 0 {
            header.exth = rec.get(16 + length..).and_then(|d| Exth::parse(d, header.codec));
        }
        if rec.len() >= 0xF8 {
            header.ncx = u32_at(0xF4);
        }
        // old PRC files from Baen have random versions: KF8 only with a header that long
        if header.version == 8 && rec.len() >= 0xF8 + 16 {
            header.fragments = u32_at(0xF8);
            header.skeletons = u32_at(0xFC);
            header.guide = u32_at(0x104);
            header.fdst = if u32_at(0xC4) <= 1 { NULL } else { u32_at(0xC0) };
        }
        header
    }

    /// Whether this header starts a KF8 book (AZW3).
    pub fn is_kf8(&self) -> bool {
        self.version == 8 && self.skeletons != NULL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_isbns_and_languages() {
        assert_eq!(check_isbn("978-0-552-13106-3").as_deref(), Some("9780552131063"));
        assert_eq!(check_isbn("0552131067").as_deref(), Some("0552131067"));
        assert_eq!(check_isbn("9780552131064"), None);
        assert_eq!(canonical_language("en-us").as_deref(), Some("en-US"));
        assert_eq!(canonical_language("fre").as_deref(), Some("fr"));
        assert_eq!(canonical_language("und"), None);
        assert_eq!(mobi_language(0x0409).as_deref(), Some("en"));
        assert_eq!(mobi_language(0x040C).as_deref(), Some("fr"));
    }
}
