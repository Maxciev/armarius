//! Rich Text Format (`.rtf`): a reader of its own, small, that knows what a book needs.
//!
//! RTF is text with control words (`\b`, `\par`…) in nested groups `{…}`; each group keeps the
//! formatting it had when it opened. The reader follows groups and control words, writes
//! paragraphs (`\par`) with their bold, italic, underline, strike-through, raised and lowered
//! text and small capitals, decodes `\'hh` bytes in the document's code page (or its font's
//! character set) and `\uN` characters (skipping the `\ucN` replacement characters after them),
//! leaves out what is not text (`\*` destinations, font and colour tables, headers, footers…),
//! reads the title and author from `\info`, the PNG and JPEG pictures of `\pict`, footnotes,
//! hyperlink fields, bookmarks and simple tables. Paragraphs whose style is named "heading N"
//! (from the style sheet) or that have an outline level are headings; `\page` and `\sect` start
//! new pages.

use super::{BASE_CSS, Block, EMPTY, Inline, Layout, Props, anchor, assemble, failed, finish_meta, from_page, hyperlink_of, join, text_of, unwrap_paragraph};
use crate::convert::book::{Book, escape, image_type};
use crate::error::AppResult;
use encoding_rs::Encoding;
use regex::Regex;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

const CSS: &str = "span.smallcaps { font-variant: small-caps; }
div.note p { margin: 0.2em 0; }
";

static HEADING_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:heading|titre|überschrift|título|titulo|titolo|kop|nagłówek|заголовок)\s*([1-6])$").expect("a pattern"));

/// What the text of a group is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Dest {
    Text,
    FontTable,
    StyleSheet,
    /// a field of `\info`: title, author, subject, keywords, comment
    Info(usize),
    /// `\info` itself, or a part of it that is not text
    InfoOther,
    FieldInstruction,
    Bookmark,
    Picture,
    /// a drawing's properties: no text, but the picture it is filled with
    Shape,
}

/// What to do when the group closes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ends {
    Nothing,
    Field,
    FieldInstruction,
    FieldResult,
    Bookmark,
    Picture,
    Note,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Align {
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Debug)]
struct State {
    props: Props,
    dest: Dest,
    ends: Ends,
    uc: usize,
    encoding: Option<&'static Encoding>,
    // paragraph
    align: Align,
    style: i32,
    outline: Option<u8>,
    in_table: bool,
    page_before: bool,
}

/// Where the text goes: the document, or a footnote being read.
#[derive(Default)]
struct Target {
    inline: Inline,
    blocks: Vec<Block>,
    /// rows of the table being read, the row's cells, the cell's paragraphs
    table: Option<(String, String, String)>,
}

struct Picture {
    hex: Vec<u8>,
    kind: Option<&'static str>,
}

struct Reader<'b> {
    book: &'b mut Book,
    stack: Vec<State>,
    targets: Vec<Target>,
    default_encoding: &'static Encoding,
    fonts: HashMap<i32, &'static Encoding>,
    font_in_table: i32,
    default_font: Option<i32>,
    /// style number → (name, outline level)
    styles: HashMap<i32, (String, Option<u8>)>,
    style_number: i32,
    style_name: String,
    info: [String; 5],
    fields: Vec<(String, bool)>,
    bookmark: String,
    picture: Option<Picture>,
    /// bytes of `\'hh` waiting to be decoded together (a character may take two)
    bytes: Vec<u8>,
    skip: usize,
    high_surrogate: Option<u16>,
    notes: Vec<(usize, String)>,
    /// pictures already in the book, by their length and a hash of their bytes: a document
    /// repeats the same picture (an ornament at each chapter) as often as it shows it
    pictures: HashMap<(usize, u64), String>,
    note_number: usize,
    /// the number of the note whose reference was just written (`\chftn` before `\footnote`)
    pending_ref: Option<usize>,
    language: Option<String>,
}

/// Reads an RTF file.
pub fn read(path: &Path) -> AppResult<Book> {
    let bytes = std::fs::read(path)?;
    let mut book = Book::default();
    from_bytes(&mut book, &bytes)?;
    finish_meta(&mut book, path);
    Ok(book)
}

fn code_page(cp: i32) -> &'static Encoding {
    use encoding_rs::*;
    match cp {
        874 => WINDOWS_874,
        932 => SHIFT_JIS,
        936 => GBK,
        949 => EUC_KR,
        950 => BIG5,
        1250 => WINDOWS_1250,
        1251 => WINDOWS_1251,
        1253 => WINDOWS_1253,
        1254 => WINDOWS_1254,
        1255 => WINDOWS_1255,
        1256 => WINDOWS_1256,
        1257 => WINDOWS_1257,
        1258 => WINDOWS_1258,
        866 => IBM866,
        10000 => MACINTOSH,
        10007 => X_MAC_CYRILLIC,
        20866 => KOI8_R,
        21866 => KOI8_U,
        28592 => ISO_8859_2,
        28595 => ISO_8859_5,
        28597 => ISO_8859_7,
        65001 => UTF_8,
        _ => WINDOWS_1252,
    }
}

/// The code page of a font's character set (`\fcharsetN`); None for the document's own.
fn charset(n: i32) -> Option<i32> {
    Some(match n {
        77 => 10000,
        128 => 932,
        129 | 130 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        2 => 1252,
        _ => return None,
    })
}

/// A Windows language id (`\deflangN`) as a language code.
fn lcid(n: i32) -> Option<&'static str> {
    Some(match n & 0x3ff {
        0x01 => "ar",
        0x04 => "zh",
        0x05 => "cs",
        0x06 => "da",
        0x07 => "de",
        0x08 => "el",
        0x09 => "en",
        0x0a => "es",
        0x0b => "fi",
        0x0c => "fr",
        0x0d => "he",
        0x0e => "hu",
        0x10 => "it",
        0x11 => "ja",
        0x12 => "ko",
        0x13 => "nl",
        0x14 => "no",
        0x15 => "pl",
        0x16 => "pt",
        0x19 => "ru",
        0x1d => "sv",
        0x1f => "tr",
        0x22 => "uk",
        _ => return None,
    })
}

fn from_bytes(book: &mut Book, data: &[u8]) -> AppResult<()> {
    if !data.starts_with(b"{\\rtf") {
        return Err(failed("not an RTF file"));
    }
    let initial = State { props: Props::default(), dest: Dest::Text, ends: Ends::Nothing, uc: 1, encoding: None, align: Align::Left, style: 0, outline: None, in_table: false, page_before: false };
    let mut reader = Reader {
        book,
        stack: vec![initial],
        targets: vec![Target::default()],
        default_encoding: encoding_rs::WINDOWS_1252,
        fonts: HashMap::new(),
        font_in_table: 0,
        default_font: None,
        styles: HashMap::new(),
        style_number: 0,
        style_name: String::new(),
        info: Default::default(),
        fields: Vec::new(),
        bookmark: String::new(),
        picture: None,
        bytes: Vec::new(),
        skip: 0,
        high_surrogate: None,
        notes: Vec::new(),
        pictures: HashMap::new(),
        note_number: 0,
        pending_ref: None,
        language: None,
    };
    reader.parse(data);
    reader.flush_bytes();
    if !reader.targets[0].inline.out.is_empty() {
        reader.end_paragraph();
    }
    reader.close_table();
    let mut blocks = std::mem::take(&mut reader.targets[0].blocks);
    if !reader.notes.is_empty() {
        let html: String = reader.notes.iter().map(|(n, body)| format!("<div class=\"note\" id=\"ftn-{n}\">{body}</div>\n")).collect();
        blocks.push(Block::Break);
        blocks.push(Block::Html(html));
    }
    let [title, author, subject, keywords, comment] = std::mem::take(&mut reader.info);
    let language = reader.language.take();
    let meta = &mut book.meta;
    meta.title = title.trim().to_string();
    meta.authors = author.split([';', '&']).map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
    meta.tags = subject.split([',', ';']).chain(keywords.split([',', ';'])).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    meta.description = Some(comment.trim().to_string()).filter(|c| !c.is_empty());
    meta.language = language;
    let css = format!("{BASE_CSS}{CSS}");
    assemble(book, blocks, &Layout { css: Some(&css), ..Layout::default() });
    Ok(())
}

impl Reader<'_> {
    fn state(&mut self) -> &mut State {
        self.stack.last_mut().expect("a group")
    }

    fn target(&mut self) -> &mut Target {
        self.targets.last_mut().expect("a target")
    }

    fn parse(&mut self, data: &[u8]) {
        let mut i = 0;
        while i < data.len() {
            let c = data[i];
            match c {
                b'{' => {
                    self.flush_bytes();
                    let top = self.stack.last().cloned().expect("a group");
                    self.stack.push(State { ends: Ends::Nothing, ..top });
                    i += 1;
                }
                b'}' => {
                    self.flush_bytes();
                    self.close_group();
                    i += 1;
                }
                b'\\' => i = self.control(data, i),
                b'\r' | b'\n' => i += 1,
                _ => {
                    if self.state().dest == Dest::Picture {
                        if c.is_ascii_hexdigit()
                            && let Some(p) = self.picture.as_mut()
                        {
                            p.hex.push(c);
                        }
                    } else if self.skip > 0 {
                        self.skip -= 1;
                    } else if c == b'\t' {
                        self.flush_bytes();
                        self.text("\t");
                    } else {
                        // plain text: decoded with the code page, gathered with \'hh bytes
                        self.bytes.push(c);
                    }
                    i += 1;
                }
            }
        }
    }

    /// Skips the rest of the current group, braces and escapes counted, and closes it.
    fn skip_group(&mut self, data: &[u8], mut i: usize) -> usize {
        let mut depth = 1;
        while i < data.len() {
            match data[i] {
                b'\\' => i += 1,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        self.stack.pop();
                        if self.stack.is_empty() {
                            self.stack.push(State {
                                props: Props::default(),
                                dest: Dest::Text,
                                ends: Ends::Nothing,
                                uc: 1,
                                encoding: None,
                                align: Align::Left,
                                style: 0,
                                outline: None,
                                in_table: false,
                                page_before: false,
                            });
                        }
                        return i + 1;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        i
    }

    /// A control word or symbol at `i` (a backslash); returns where the text goes on.
    fn control(&mut self, data: &[u8], i: usize) -> usize {
        let Some(&next) = data.get(i + 1) else { return i + 1 };
        if next == b'\'' {
            let hex = data.get(i + 2..i + 4).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(byte) = hex {
                if self.skip > 0 {
                    self.skip -= 1;
                } else if self.state().dest != Dest::Picture {
                    self.bytes.push(byte);
                }
            }
            return i + 4;
        }
        if !next.is_ascii_alphabetic() {
            self.flush_bytes();
            if self.skip > 0 && next != b'*' {
                self.skip -= 1;
                return i + 2;
            }
            match next {
                b'\\' | b'{' | b'}' => self.text(&(next as char).to_string()),
                b'~' => self.text("\u{a0}"),
                b'_' => self.text("\u{2011}"),
                b'\r' | b'\n' => self.word("par", None),
                b'*' => {
                    // an ignorable destination: kept only when it is one this reader knows
                    let mut j = i + 2;
                    while data.get(j).is_some_and(|c| c.is_ascii_whitespace()) {
                        j += 1;
                    }
                    let name: String = data[j.min(data.len())..].iter().skip(1).take_while(|c| c.is_ascii_alphabetic()).map(|c| *c as char).collect();
                    if data.get(j) == Some(&b'\\') && matches!(name.as_str(), "fldinst" | "bkmkstart" | "shppict" | "shpinst" | "shptxt") {
                        return j;
                    }
                    return self.skip_group(data, j);
                }
                _ => {}
            }
            return i + 2;
        }
        let mut j = i + 1;
        while j < data.len() && data[j].is_ascii_alphabetic() {
            j += 1;
        }
        let name = std::str::from_utf8(&data[i + 1..j]).unwrap_or("").to_string();
        let start = j;
        if j < data.len() && (data[j] == b'-' || data[j].is_ascii_digit()) {
            j += 1;
            while j < data.len() && data[j].is_ascii_digit() {
                j += 1;
            }
        }
        let param = std::str::from_utf8(&data[start..j]).ok().and_then(|p| p.parse::<i32>().ok());
        if data.get(j) == Some(&b' ') {
            j += 1;
        }
        if name == "bin" {
            let n = param.unwrap_or(0).max(0) as usize;
            let end = (j + n).min(data.len());
            if let Some(p) = self.picture.as_mut().filter(|_| self.stack.last().is_some_and(|s| s.dest == Dest::Picture)) {
                // raw bytes: written as hex so that pictures are made one way
                for b in &data[j..end] {
                    p.hex.extend_from_slice(format!("{b:02x}").as_bytes());
                }
            }
            return end;
        }
        if name == "u" {
            self.flush_bytes();
            if self.skip > 0 {
                self.skip -= 1;
                return j;
            }
            let v = param.unwrap_or(0);
            let unit = if v < 0 { (v + 65536) as u16 } else { v as u16 };
            match unit {
                0xD800..=0xDBFF => self.high_surrogate = Some(unit),
                0xDC00..=0xDFFF => {
                    if let Some(high) = self.high_surrogate.take() {
                        let s = String::from_utf16_lossy(&[high, unit]);
                        self.text(&s);
                    }
                }
                _ => {
                    if let Some(c) = char::from_u32(unit as u32) {
                        self.text(&c.to_string());
                    }
                }
            }
            self.skip = self.stack.last().map_or(1, |s| s.uc);
            return j;
        }
        if self.skip > 0 {
            self.skip -= 1;
            return j;
        }
        if is_skipped(&name) {
            self.flush_bytes();
            return self.skip_group(data, j);
        }
        self.flush_bytes();
        self.word(&name, param);
        j
    }

    fn word(&mut self, name: &str, param: Option<i32>) {
        let on = param != Some(0);
        let n = param.unwrap_or(0);
        let dest = self.state().dest;
        match dest {
            Dest::FontTable => {
                match name {
                    "f" => self.font_in_table = n,
                    "fcharset" => {
                        if let Some(cp) = charset(n) {
                            self.fonts.insert(self.font_in_table, code_page(cp));
                        }
                    }
                    "cpg" => {
                        self.fonts.insert(self.font_in_table, code_page(n));
                    }
                    _ => {}
                }
                return;
            }
            Dest::StyleSheet => {
                match name {
                    "s" => self.style_number = n,
                    "cs" | "ds" | "ts" | "tsrowd" => self.style_number = -1,
                    "outlinelevel" if self.style_number >= 0 => {
                        self.styles.entry(self.style_number).or_default().1 = u8::try_from(n).ok();
                    }
                    _ => {}
                }
                return;
            }
            _ => {}
        }
        match name {
            // the document
            "ansicpg" => self.default_encoding = code_page(n),
            "mac" => self.default_encoding = encoding_rs::MACINTOSH,
            "deff" => self.default_font = Some(n),
            "deflang" => self.language = self.language.take().or_else(|| lcid(n).map(str::to_string)),
            "uc" => self.state().uc = n.max(0) as usize,
            // destinations
            "fonttbl" => self.state().dest = Dest::FontTable,
            "stylesheet" => self.state().dest = Dest::StyleSheet,
            "info" => self.state().dest = Dest::InfoOther,
            "title" | "author" | "subject" | "keywords" | "doccomm" if matches!(dest, Dest::InfoOther | Dest::Info(_)) => {
                let index = ["title", "author", "subject", "keywords", "doccomm"].iter().position(|x| *x == name).unwrap_or(0);
                self.state().dest = Dest::Info(index);
            }
            "field" => {
                self.fields.push((String::new(), false));
                self.state().ends = Ends::Field;
            }
            "fldinst" => {
                let s = self.state();
                s.dest = Dest::FieldInstruction;
                s.ends = Ends::FieldInstruction;
            }
            "fldrslt" => {
                self.state().ends = Ends::FieldResult;
                let link = self.fields.last().and_then(|(instr, _)| hyperlink_of(instr.trim()));
                if let Some(href) = link {
                    self.target().inline.open_link(&href);
                    if let Some(f) = self.fields.last_mut() {
                        f.1 = true;
                    }
                }
            }
            "bkmkstart" => {
                self.bookmark.clear();
                let s = self.state();
                s.dest = Dest::Bookmark;
                s.ends = Ends::Bookmark;
            }
            "pict" => {
                self.picture = Some(Picture { hex: Vec::new(), kind: None });
                let s = self.state();
                s.dest = Dest::Picture;
                s.ends = Ends::Picture;
            }
            "pngblip" | "jpegblip" => {
                if let Some(p) = self.picture.as_mut() {
                    p.kind = Some(if name == "pngblip" { "png" } else { "jpeg" });
                }
            }
            "shpinst" => self.state().dest = Dest::Shape,
            "shptxt" => self.state().dest = Dest::Text,
            "footnote" => self.start_note(),
            "chftn" => self.note_mark(),
            // characters
            "par" => self.end_paragraph(),
            "line" | "lbr" => self.target().inline.raw("<br/>"),
            "tab" => self.text("\t"),
            "page" | "sect" => {
                if !self.target().inline.out.is_empty() {
                    self.end_paragraph();
                }
                self.close_table();
                self.target().blocks.push(Block::Break);
            }
            "cell" | "nestcell" => self.end_cell(),
            "row" | "nestrow" => {
                if let Some((rows, row, _)) = self.target().table.as_mut() {
                    rows.push_str(&format!("<tr>{row}</tr>"));
                    row.clear();
                }
            }
            "emdash" => self.text("—"),
            "endash" => self.text("–"),
            "emspace" => self.text("\u{2003}"),
            "enspace" => self.text("\u{2002}"),
            "qmspace" => self.text("\u{2005}"),
            "bullet" => self.text("•"),
            "lquote" => self.text("‘"),
            "rquote" => self.text("’"),
            "ldblquote" => self.text("“"),
            "rdblquote" => self.text("”"),
            "zwj" => self.text("\u{200d}"),
            "zwnj" => self.text("\u{200c}"),
            // character formatting
            "plain" => {
                let s = self.state();
                s.props = Props::default();
                s.encoding = None;
            }
            "b" => self.state().props.bold = on,
            "i" => self.state().props.italic = on,
            "ul" | "uld" | "uldb" | "uldash" | "uldashd" | "uldashdd" | "ulth" | "ulw" | "ulwave" | "uldbwave" | "ulhwave" | "ulthd" | "ulthdash" => self.state().props.underline = on,
            "ulnone" => self.state().props.underline = false,
            "strike" | "striked" => self.state().props.strike = on,
            "super" => {
                let s = self.state();
                s.props.sup = on;
                s.props.sub = false;
            }
            "sub" => {
                let s = self.state();
                s.props.sub = on;
                s.props.sup = false;
            }
            "nosupersub" => {
                let s = self.state();
                s.props.sup = false;
                s.props.sub = false;
            }
            "up" => self.state().props.sup = n > 0,
            "dn" => self.state().props.sub = n > 0,
            "scaps" => self.state().props.small_caps = on,
            "v" | "deleted" => self.state().props.hidden = on,
            "f" => {
                let enc = self.fonts.get(&n).copied();
                self.state().encoding = enc;
            }
            // paragraph formatting
            "pard" => {
                let s = self.state();
                s.align = Align::Left;
                s.style = 0;
                s.outline = None;
                s.in_table = false;
                s.page_before = false;
            }
            "ql" => self.state().align = Align::Left,
            "qc" => self.state().align = Align::Center,
            "qr" => self.state().align = Align::Right,
            "qj" | "qd" => self.state().align = Align::Justify,
            "s" => self.state().style = n,
            "outlinelevel" => self.state().outline = u8::try_from(n).ok(),
            "intbl" => self.state().in_table = on,
            "itap" => self.state().in_table = n > 0,
            "pagebb" => self.state().page_before = on,
            _ => {}
        }
    }

    fn close_group(&mut self) {
        let Some(closed) = self.stack.pop() else { return };
        if self.stack.is_empty() {
            self.stack.push(State { ends: Ends::Nothing, ..closed.clone() });
        }
        match (closed.dest, self.stack.last().map(|s| s.dest)) {
            // a style of the style sheet: its name is its text up to ';'
            (Dest::StyleSheet, Some(Dest::StyleSheet)) => {
                let name = self.style_name.trim().trim_end_matches(';').trim().to_string();
                if self.style_number >= 0 && !name.is_empty() {
                    self.styles.entry(self.style_number).or_default().0 = name;
                }
                self.style_name.clear();
                self.style_number = 0;
            }
            (Dest::FontTable, Some(Dest::FontTable)) => self.font_in_table = 0,
            _ => {}
        }
        match closed.ends {
            Ends::Field => {
                if let Some((_, true)) = self.fields.pop() {
                    self.target().inline.close_link();
                }
            }
            Ends::FieldResult => {
                if let Some(f) = self.fields.last_mut().filter(|f| f.1) {
                    f.1 = false;
                    self.target().inline.close_link();
                }
            }
            Ends::Bookmark => {
                let name = self.bookmark.trim().to_string();
                if !name.is_empty() {
                    self.target().inline.raw(&format!("<span id=\"{}\"></span>", anchor(&name)));
                }
            }
            Ends::Picture => self.end_picture(),
            Ends::Note => self.end_note(),
            Ends::Nothing | Ends::FieldInstruction => {}
        }
    }

    fn flush_bytes(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let bytes = std::mem::take(&mut self.bytes);
        let encoding = self.stack.last().and_then(|s| s.encoding).or_else(|| self.default_font.and_then(|f| self.fonts.get(&f).copied())).unwrap_or(self.default_encoding);
        let text = encoding.decode_without_bom_handling(&bytes).0.into_owned();
        self.text(&text);
    }

    fn text(&mut self, text: &str) {
        let state = self.stack.last().expect("a group").clone();
        match state.dest {
            Dest::Text if !state.props.hidden => self.targets.last_mut().expect("a target").inline.text(state.props, text),
            Dest::Info(i) => self.info[i].push_str(text),
            Dest::StyleSheet => self.style_name.push_str(text),
            Dest::FieldInstruction => {
                if let Some(f) = self.fields.last_mut() {
                    f.0.push_str(text);
                }
            }
            Dest::Bookmark => self.bookmark.push_str(text),
            _ => {}
        }
    }

    fn heading_level(&self, state: &State) -> Option<u8> {
        if let Some(o) = state.outline.filter(|o| *o < 6) {
            return Some(o + 1);
        }
        let (name, outline) = self.styles.get(&state.style)?;
        HEADING_NAME.captures(name.trim()).and_then(|c| c[1].parse().ok()).or_else(|| name.trim().eq_ignore_ascii_case("title").then_some(1)).or_else(|| outline.filter(|o| *o < 6).map(|o| o + 1))
    }

    fn end_paragraph(&mut self) {
        let state = self.stack.last().expect("a group").clone();
        let level = self.heading_level(&state);
        let in_note = self.targets.len() > 1;
        let target = self.targets.last_mut().expect("a target");
        let shown = target.inline.shown || target.inline.out.contains("<img");
        let html = target.inline.finish();
        let class = match state.align {
            Align::Center => " class=\"center\"",
            Align::Right => " class=\"right\"",
            Align::Justify => " class=\"justify\"",
            Align::Left => "",
        };
        if state.in_table {
            let table = target.table.get_or_insert_with(Default::default);
            if shown || !text_of(&html).is_empty() {
                table.2.push_str(&format!("<p{class}>{html}</p>"));
            }
            return;
        }
        self.close_table();
        let target = self.targets.last_mut().expect("a target");
        if state.page_before {
            target.blocks.push(Block::Break);
        }
        if let Some(level) = level.filter(|_| shown && !in_note) {
            target.blocks.push(Block::Heading { level, html, id: None });
        } else if shown || html.contains(" id=\"") {
            target.blocks.push(Block::Html(format!("<p{class}>{html}</p>")));
        } else if !in_note && !matches!(target.blocks.last(), Some(Block::Html(h)) if h == EMPTY) {
            target.blocks.push(Block::Html(EMPTY.to_string()));
        }
    }

    fn end_cell(&mut self) {
        let target = self.targets.last_mut().expect("a target");
        let html = target.inline.finish();
        let table = target.table.get_or_insert_with(Default::default);
        if !text_of(&html).is_empty() || html.contains("<img") {
            table.2.push_str(&format!("<p>{html}</p>"));
        }
        let cell = unwrap_paragraph(std::mem::take(&mut table.2));
        table.1.push_str(&format!("<td>{cell}</td>"));
    }

    fn close_table(&mut self) {
        let target = self.targets.last_mut().expect("a target");
        if let Some((mut rows, row, _)) = target.table.take() {
            if !row.is_empty() {
                rows.push_str(&format!("<tr>{row}</tr>"));
            }
            if !rows.is_empty() {
                target.blocks.push(Block::Html(format!("<table>{rows}</table>")));
            }
        }
    }

    fn end_picture(&mut self) {
        let Some(picture) = self.picture.take() else { return };
        if picture.kind.is_none() {
            return;
        }
        let data: Vec<u8> = picture.hex.chunks(2).filter(|c| c.len() == 2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
        if image_type(&data).is_none() {
            return;
        }
        let key = (data.len(), {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            data.hash(&mut hasher);
            hasher.finish()
        });
        let href = match self.pictures.get(&key) {
            Some(href) => href.clone(),
            None => {
                let number = self.pictures.len() + 1;
                let href = super::add_image(self.book, &format!("image{number}"), data);
                self.pictures.insert(key, href.clone());
                href
            }
        };
        let target = self.targets.last_mut().expect("a target");
        target.inline.raw(&format!("<img src=\"{}\" alt=\"\"/>", escape(&from_page(&href))));
        target.inline.shown = true;
    }

    /// `\chftn`: the number of a note, as its reference in the text, or, inside the note, as
    /// the way back.
    fn note_mark(&mut self) {
        if self.targets.len() > 1 {
            let n = self.note_number;
            self.target().inline.raw(&format!("<a href=\"#ftnref-{n}\">{n}</a> "));
            return;
        }
        self.note_number += 1;
        let n = self.note_number;
        let props = self.stack.last().map(|s| s.props).unwrap_or_default();
        let inline = &mut self.target().inline;
        inline.raw(&format!("<a class=\"noteref\" id=\"ftnref-{n}\" href=\"#ftn-{n}\">"));
        inline.text(Props { sup: true, ..props }, &n.to_string());
        inline.raw("</a>");
        self.pending_ref = Some(n);
    }

    fn start_note(&mut self) {
        if self.targets.len() > 1 {
            // a note inside a note is read as its text
            return;
        }
        if self.pending_ref.take().is_none() {
            // a note marked by a sign of its own, not \chftn: a number leads to it
            self.note_number += 1;
            let n = self.note_number;
            self.target().inline.raw(&format!("<a class=\"noteref\" id=\"ftnref-{n}\" href=\"#ftn-{n}\"><sup>{n}</sup></a>"));
        }
        self.state().ends = Ends::Note;
        self.targets.push(Target::default());
    }

    fn end_note(&mut self) {
        if self.targets.len() < 2 {
            return;
        }
        if !self.target().inline.out.is_empty() {
            self.end_paragraph();
        }
        self.close_table();
        let note = self.targets.pop().expect("the note");
        let mut body = join(note.blocks);
        let n = self.note_number;
        if !body.contains(&format!("#ftnref-{n}\"")) {
            body.insert_str(0, &format!("<p><a href=\"#ftnref-{n}\">{n}</a></p>"));
        }
        self.notes.push((n, body));
    }
}

/// Destinations that hold no text of the book.
fn is_skipped(name: &str) -> bool {
    matches!(
        name,
        "colortbl"
            | "header"
            | "headerl"
            | "headerr"
            | "headerf"
            | "footer"
            | "footerl"
            | "footerr"
            | "footerf"
            | "listtable"
            | "listoverridetable"
            | "revtbl"
            | "rsidtbl"
            | "filetbl"
            | "xmlnstbl"
            | "mmathPr"
            | "themedata"
            | "colorschememapping"
            | "latentstyles"
            | "datastore"
            | "pgdsctbl"
            | "generator"
            | "ftnsep"
            | "ftnsepc"
            | "ftncn"
            | "aftnsep"
            | "aftnsepc"
            | "aftncn"
            | "pnseclvl"
            | "nonshppict"
            | "template"
            | "fchars"
            | "lchars"
            | "protusertbl"
            | "userprops"
            | "docvar"
            | "bkmkend"
            | "datafield"
            | "formfield"
            | "objdata"
            | "objclass"
            | "picprop"
            | "blipuid"
            | "operator"
            | "creatim"
            | "revtim"
            | "printim"
            | "buptim"
            | "company"
            | "manager"
            | "category"
            | "comment"
            | "hlinkbase"
            | "wgrffmtfilter"
            | "listpicture"
            | "pn"
            | "fontemb"
            | "fontfile"
            | "falt"
            | "panose"
            | "xe"
            | "tc"
            | "tcn"
            | "atnid"
            | "atnauthor"
            | "annotation"
            | "atrfstart"
            | "atrfend"
            | "shprslt"
            | "sn"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::input::check_book;

    fn book_of(rtf: &str) -> Book {
        let mut book = Book::default();
        from_bytes(&mut book, rtf.as_bytes()).unwrap();
        if book.meta.title.is_empty() {
            book.meta.title = "T".into();
        }
        book
    }

    #[test]
    fn reads_text_formatting_and_characters() {
        let u = "\\u";
        let rtf = format!(
            r"{{\rtf1\ansi\ansicpg1252\deff0\deflang1036{{\fonttbl{{\f0\froman Times;}}{{\f1\fcharset204 Times Cyr;}}}}{{\colortbl;\red0\green0\blue0;}}
{{\info{{\title Le Titre}}{{\author Jean Dupont}}{{\creatim\yr2020}}}}
{{\*\generator Some Writer;}}{{\header Page header}}
\pard\qc{{\b Bold \i both}}\i0  {{\ul under\ulnone  not}} {{\strike gone\strike0}} H{{\sub 2}}O x{{\super 2}} caf\'e9 {u}8364?  {{\f1 \'cf\'f0\'e8\'e2\'e5\'f2}}\emdash end\par
\pard {u}-10179?{u}-8704? emoji, {{\scaps small caps}}, {{\v hidden}}visible\tab tab\line line\par
}}"
        );
        let book = book_of(&rtf);
        check_book(&book);
        assert_eq!(book.meta.title, "Le Titre");
        assert_eq!(book.meta.authors, ["Jean Dupont"]);
        assert_eq!(book.meta.language.as_deref(), Some("fr"));
        let all: String = book.pages().map(|(_, p)| p).collect();
        assert!(all.contains("<p class=\"center\"><b>Bold <i>both</i></b> <u>under</u> not <s>gone</s> H<sub>2</sub>O x<sup>2</sup> café €  Привет—end</p>"), "{all}");
        assert!(all.contains("😀 emoji, <span class=\"smallcaps\">small caps</span>, visible\ttab<br/>line"), "{all}");
        assert!(!all.contains("header") && !all.contains("hidden") && !all.contains("Some Writer") && !all.contains("2020"));
    }

    #[test]
    fn finds_headings_notes_links_pictures_and_tables() {
        let long: String = (0..50).map(|_| r"\pard Some words of the chapter, written for a test.\par ").collect();
        let png = "89504e470d0a1a0a0000000d49484452";
        let rtf = format!(
            r#"{{\rtf1\ansi{{\stylesheet{{\s0 Normal;}}{{\s1\outlinelevel0 heading 1;}}{{\s2 Heading 2;}}}}
\pard\s1 Chapter One\par
\pard\s2 A Section\par
{long}\pard Text with a note{{\super\chftn}}{{\footnote\pard\plain{{\super\chftn}} The note's text.}} and {{\field{{\*\fldinst HYPERLINK "http://example.org/"}}{{\fldrslt a link}}}} and {{\field{{\*\fldinst HYPERLINK \\l "two"}}{{\fldrslt back}}}}.\par
\pard{{\*\shppict{{\pict\pngblip\picw1\pich1 {png}}}}}{{\nonshppict{{\pict\wmetafile8 0102}}}}\par
\pard{{\shp{{\*\shpinst\shpleft0{{\sp{{\sn pib}}{{\sv{{\pict\pngblip {png}}}}}}}{{\sp{{\sn fFilled}}{{\sv 1}}}}}}{{\shprslt{{\*\do\dobxcolumn}}}}}}\par
\trowd\cellx1000\cellx2000\pard\intbl A1\cell B1\cell\row\pard After the table\par
\page\pard\outlinelevel0{{\*\bkmkstart two}}Chapter Two{{\*\bkmkend two}}\par
{long}}}"#
        );
        let book = book_of(&rtf);
        check_book(&book);
        let titles: Vec<&str> = book.toc.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["Chapter One", "Chapter Two"]);
        assert_eq!(book.toc[0].children[0].title, "A Section");
        let all: String = book.pages().map(|(_, p)| p).collect();
        assert!(all.contains("<a class=\"noteref\" id=\"ftnref-1\" href=\"part"), "{all}");
        let note = &all[all.find("<div class=\"note\" id=\"ftn-1\">").expect("the note")..];
        let note = &note[..note.find("</div>").unwrap()];
        assert!(note.contains("<a href=\"part0001.xhtml#ftnref-1\">1</a>") && note.contains("The note's text."), "{note}");
        assert!(all.contains("<a href=\"http://example.org/\">a link</a>"));
        assert!(all.contains("<img src=\"../images/image"), "{all}");
        // the same picture, shown twice (the second time as Word's floating shape), is kept once
        assert_eq!(book.items.iter().filter(|i| i.media_type == "image/png").count(), 1);
        assert_eq!(all.matches("<img ").count(), 2);
        assert!(!all.contains("pib") && !all.contains("fFilled"));
        assert!(all.contains("<table><tr><td>A1</td><td>B1</td></tr></table>"), "{all}");
        assert!(all.contains("After the table"));
        assert!(book.spine.len() >= 3);
    }
}
