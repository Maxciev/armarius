//! The text of a PDF made into flowing text again: what was laid out on fixed pages, in lines,
//! becomes paragraphs and headings an e-reader can lay out on its own screen.
//!
//! A PDF only says where each piece of text is drawn, in which font and at which size. From that
//! alone this module finds, page after page:
//! - the lines, in reading order (both columns of a page set in two, one after the other);
//! - the running headers and footers and the page numbers, which it leaves out: the lines at the
//!   top or bottom of pages that come back from page to page, that are only a number, or that
//!   are the book's title or its author;
//! - the notes at the foot of a page, in a smaller size, kept apart so that a paragraph running
//!   on to the next page is not cut by them;
//! - the paragraphs: a new one starts on an indented line, after a wider gap between lines, after
//!   a line that ends short of the margin although the next word would have fitted, or on the
//!   next page when a page ends a line early on the end of a sentence; otherwise a paragraph goes
//!   on from one page to the next;
//! - the words cut at a line's end by a hyphen, put together again unless the hyphen belongs to
//!   the word ("well-known"), from the words the book uses elsewhere; when they do not tell, from
//!   what the book does with the hyphens they explain (a typeset book cuts words, a PDF made from
//!   an e-book only breaks lines after the hyphens it has);
//! - the headings, from a bigger size, or a short line set in bold, centred or between rules on
//!   its own;
//! - italic and bold inside the text, and superscripts (note calls).
//!
//! Nothing here reads a PDF: the reader (`mod.rs`) hands over the runs of text of each page, so
//! this can be tested on text placed by hand.

use crate::convert::book::escape;
use std::collections::{HashMap, HashSet};

/// A run of text drawn on a page in one font, as the PDF reader gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub x: f32,
    pub end_x: f32,
    /// The baseline, measured down from the top of the page.
    pub y: f32,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
}

/// The text of one page.
#[derive(Clone, Debug, Default)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    pub runs: Vec<Run>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A heading, of level 1 (a chapter) or 2.
    Heading(u8),
    Para,
    /// A line set centred on its own (a verse, a scene break "* * *", a dedication…).
    Center,
    /// A note from the foot of a page.
    Note,
    /// A picture, put among the blocks by `pictures.rs` (never made here): its `html` is the
    /// `<img/>`, its `y` the picture's top.
    Picture,
}

/// A paragraph or a heading of the book, in reading order.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: Kind,
    /// Its text as XHTML (escaped, with `<i>`, `<b>`, `<sup>`, `<br/>`).
    pub html: String,
    /// Its text alone.
    pub text: String,
    /// The page it starts on (0-based).
    pub page: usize,
    /// The baseline of its first line, down from the top of that page.
    pub y: f32,
    /// A blank line was left before it.
    pub spaced: bool,
}

/// The book's text, reflowed.
#[derive(Clone, Debug, Default)]
pub struct Flow {
    pub blocks: Vec<Block>,
    /// The paragraphs start with an indented line (a novel), rather than after a blank line.
    pub indented: bool,
}

// ------------------------------------------------------------------ text of a run

/// Ligatures and presentation forms made into plain letters, characters with no meaning in text
/// left out. A soft hyphen that is drawn is a hyphen: some PDFs map the hyphen's glyph to it,
/// compounds included ("eau-de-vie"); at a line's end, the words around it tell whether it cut
/// a word (`Vocabulary::joins`).
pub fn clean_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{FB00}' => out.push_str("ff"),
            '\u{FB01}' => out.push_str("fi"),
            '\u{FB02}' => out.push_str("fl"),
            '\u{FB03}' => out.push_str("ffi"),
            '\u{FB04}' => out.push_str("ffl"),
            '\u{FB05}' | '\u{FB06}' => out.push_str("st"),
            '\u{A732}' => out.push_str("AA"),
            '\u{A733}' => out.push_str("aa"),
            '\u{0132}' => out.push_str("IJ"),
            '\u{0133}' => out.push_str("ij"),
            '\t' | '\u{2002}'..='\u{200A}' | '\u{3000}' => out.push(' '),
            '\u{AD}' => out.push('-'),
            // zero-width characters, byte order marks, private-use glyphs a font left unnamed
            '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{2060}' | '\u{FEFF}' | '\u{FFFD}' | '\u{E000}'..='\u{F8FF}' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Marks the gap after a big first letter, until it is known to be a space or not (a private-use
/// character: `clean_text` leaves none in the text).
const INITIAL: char = '\u{E000}';

// ------------------------------------------------------------------ lines

/// A piece of a line in one style.
#[derive(Clone, Debug, PartialEq)]
struct Piece {
    text: String,
    bold: bool,
    italic: bool,
    sup: bool,
}

#[derive(Clone, Debug)]
struct Line {
    pieces: Vec<Piece>,
    text: String,
    x: f32,
    end_x: f32,
    y: f32,
    size: f32,
    page: usize,
    /// 0 across the page, 1 or 2 for the left or right column.
    column: u8,
    bold: bool,
    /// The margins of its page or column, filled in once the whole book is read.
    left: f32,
    right: f32,
    /// The right edge of the text around this line and below it: the margin, or the edge of a
    /// narrower block (a quotation, a letter set in from both sides).
    edge: f32,
    note: bool,
}

impl Line {
    fn chars(&self) -> usize {
        self.text.chars().count().max(1)
    }

    fn char_width(&self) -> f32 {
        ((self.end_x - self.x) / self.chars() as f32).max(self.size * 0.3)
    }

    fn indent(&self) -> f32 {
        self.x - self.left
    }

    /// Set in the middle of the column, and short (an indented line ending short is not).
    fn centered(&self) -> bool {
        let (before, after, width) = (self.x - self.left, self.right - self.end_x, self.right - self.left);
        before > 1.5 * self.size && after > 1.5 * self.size && (before - after).abs() < (1.5 * self.size).max(0.05 * width) && self.end_x - self.x < 0.75 * width
    }
}

/// The vertical extent of a run's letters.
fn extent(r: &Run) -> (f32, f32) {
    (r.y - 0.75 * r.size, r.y + 0.2 * r.size)
}

/// A row of runs drawn on one baseline (superscripts included).
struct Row {
    runs: Vec<Run>,
    top: f32,
    bottom: f32,
}

fn rows_of(mut runs: Vec<Run>) -> Vec<Row> {
    runs.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let mut rows: Vec<Row> = Vec::new();
    for run in runs {
        let (top, bottom) = extent(&run);
        if let Some(row) = rows.last_mut() {
            let overlap = row.bottom.min(bottom) - row.top.max(top);
            if overlap >= 0.5 * (row.bottom - row.top).min(bottom - top) {
                row.top = row.top.min(top);
                row.bottom = row.bottom.max(bottom);
                row.runs.push(run);
                continue;
            }
        }
        rows.push(Row { runs: vec![run], top, bottom });
    }
    rows
}

/// The x of the gap between two columns of text, if the page is set in two.
fn gutter(runs: &[Run], width: f32) -> Option<f32> {
    if width <= 0.0 || runs.len() < 20 {
        return None;
    }
    // the runs of a line joined where they are close (letters drawn one by one, words): what is
    // left apart on a line is a gap wider than any between two words
    let mut sorted: Vec<&Run> = runs.iter().collect();
    sorted.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let mut stretches: Vec<(f32, f32, f32)> = Vec::new(); // x, end, y
    for r in sorted {
        if let Some(last) = stretches.last_mut()
            && (r.y - last.2).abs() < 0.3 * r.size
            && r.x >= last.0
            && r.x - last.1 < r.size
        {
            last.1 = last.1.max(r.end_x);
            continue;
        }
        stretches.push((r.x, r.end_x, r.y));
    }
    let bins = width.ceil() as usize + 1;
    let mut cover = vec![0usize; bins];
    for &(x, end, _) in &stretches {
        let (a, b) = (x.max(0.0) as usize, (end.max(0.0) as usize).min(bins - 1));
        for c in cover.iter_mut().take(b + 1).skip(a) {
            *c += 1;
        }
    }
    let total: usize = runs.iter().map(|r| r.text.chars().count()).sum();
    // the widest stretch in the middle of the page that no line crosses but a few (headings)
    let (from, to) = ((width * 0.3) as usize, (width * 0.7) as usize);
    let allowed = stretches.len() / 20;
    let (mut best, mut best_len, mut start) = (None, 0, None);
    for (i, &crossing) in cover.iter().enumerate().take(to.min(bins - 1) + 1).skip(from) {
        if crossing <= allowed {
            let s = *start.get_or_insert(i);
            if i + 1 - s > best_len {
                best_len = i + 1 - s;
                best = Some((s + i) as f32 / 2.0);
            }
        } else {
            start = None;
        }
    }
    let x = best?;
    let median = median_size(runs);
    if (best_len as f32) < (0.6 * median).max(6.0) {
        return None;
    }
    // text on both sides, on many lines of each
    let side = |left: bool| -> (usize, HashSet<i32>) {
        let mut chars = 0;
        let mut lines = HashSet::new();
        for r in runs.iter().filter(|r| if left { r.end_x <= x } else { r.x >= x }) {
            chars += r.text.chars().count();
            lines.insert((r.y / (median * 0.5)).round() as i32);
        }
        (chars, lines)
    };
    let (lc, ll) = side(true);
    let (rc, rl) = side(false);
    (lc * 4 >= total && rc * 4 >= total && ll.len() >= 6 && rl.len() >= 6).then_some(x)
}

fn median_size(runs: &[Run]) -> f32 {
    let mut sizes: Vec<f32> = runs.iter().map(|r| r.size).collect();
    if sizes.is_empty() {
        return 10.0;
    }
    sizes.sort_by(f32::total_cmp);
    sizes[sizes.len() / 2]
}

/// Joins the runs of a row into a line, with a space wherever the gap between two runs is one.
fn line_of(row: Row, page: usize, column: u8) -> Option<Line> {
    let mut runs = row.runs;
    runs.sort_by(|a, b| a.x.total_cmp(&b.x));
    // text drawn twice at the same place (a bold or a shadow made by hand) is kept once
    runs.dedup_by(|b, a| a.text == b.text && (a.x - b.x).abs() < 1.0 && (a.y - b.y).abs() < 1.0);
    // the size and baseline of the line: those of most of its letters
    let mut by_size: HashMap<i32, usize> = HashMap::new();
    for r in &runs {
        *by_size.entry((r.size * 4.0).round() as i32).or_default() += r.text.trim().chars().count();
    }
    let size = by_size.into_iter().max_by_key(|&(s, n)| (n, s)).map(|(s, _)| s as f32 / 4.0)?;
    let main = runs.iter().filter(|r| ((r.size * 4.0).round() / 4.0 - size).abs() < 0.01).max_by_key(|r| r.text.len())?;
    let baseline = main.y;
    let mut pieces: Vec<Piece> = Vec::new();
    let mut last: Option<&Run> = None;
    for r in &runs {
        let sup = r.size < size * 0.8 && r.y < baseline - 0.15 * size;
        if let Some(prev) = last {
            let gap = r.x - prev.end_x;
            let had_space = pieces.last().is_some_and(|p| p.text.ends_with(' ')) || r.text.starts_with(' ');
            // a big first letter is set apart from the rest of its word ("T" "he house")
            let first = prev.text.trim();
            let initial = prev.size > 1.4 * size && first.chars().count() <= 2 && first.chars().filter(|c| c.is_alphabetic()).count() == 1 && r.text.starts_with(char::is_lowercase);
            if !had_space
                && gap > 0.15 * r.size.min(size)
                && let Some(p) = pieces.last_mut()
            {
                // whether the letter starts the word or is one ("I was") is told once the book's
                // words are known
                p.text.push(if initial { INITIAL } else { ' ' });
            }
        }
        last = Some(r);
        pieces.push(Piece { text: r.text.clone(), bold: r.bold, italic: r.italic, sup });
    }
    // spaces collapsed, the line trimmed; a no-break space next to a space is only a space (a
    // word processor's justification), elsewhere it stays (French ; : ! ?)
    let mut text = String::new();
    for p in &mut pieces {
        let chars: Vec<char> = p.text.chars().collect();
        let mut collapsed = String::with_capacity(p.text.len());
        for (k, &c) in chars.iter().enumerate() {
            let near_space = |c: Option<&char>| c.is_some_and(|c| *c == ' ' || *c == '\u{A0}');
            let c = if c == '\u{A0}' && (near_space(chars.get(k + 1)) || near_space(k.checked_sub(1).and_then(|j| chars.get(j)))) { ' ' } else { c };
            let space = c == ' ';
            if space && (collapsed.ends_with(' ') || (collapsed.is_empty() && (text.is_empty() || text.ends_with(' ')))) {
                continue;
            }
            collapsed.push(c);
        }
        text.push_str(&collapsed);
        p.text = collapsed;
    }
    while let Some(p) = pieces.last_mut() {
        let trimmed = p.text.trim_end().len();
        p.text.truncate(trimmed);
        if p.text.is_empty() {
            pieces.pop();
        } else {
            break;
        }
    }
    pieces.retain(|p| !p.text.is_empty());
    let text = text.trim().to_string();
    if text.is_empty() {
        return None;
    }
    let bold = runs.iter().filter(|r| !r.text.trim().is_empty()).all(|r| r.bold);
    let x = runs.iter().find(|r| !r.text.trim().is_empty()).map_or(runs[0].x, |r| r.x);
    let end_x = runs.iter().rev().find(|r| !r.text.trim().is_empty()).map_or(runs[runs.len() - 1].end_x, |r| r.end_x);
    Some(Line { pieces, text, x, end_x, y: baseline, size, page, column, bold, left: 0.0, right: 0.0, edge: 0.0, note: false })
}

/// The lines of a page, in reading order.
fn page_lines(page: &Page, index: usize) -> Vec<Line> {
    let mut runs: Vec<Run> = page
        .runs
        .iter()
        .filter(|r| r.size > 0.5 && r.x.is_finite() && r.y.is_finite() && r.end_x.is_finite())
        .map(|r| Run { text: clean_text(&r.text), ..r.clone() })
        .filter(|r| !r.text.trim().is_empty())
        .collect();
    if runs.is_empty() {
        return Vec::new();
    }
    // a big first letter set across several lines (a drop cap) belongs to the line it starts
    let median = median_size(&runs);
    let (drops, rest): (Vec<Run>, Vec<Run>) = runs.drain(..).partition(|r| {
        let t = r.text.trim();
        r.size > 2.2 * median && t.chars().count() <= 2 && t.chars().any(char::is_alphabetic)
    });
    runs = rest;

    let mut lines: Vec<Line> = Vec::new();
    match gutter(&runs, page.width) {
        None => lines.extend(rows_of(runs).into_iter().filter_map(|r| line_of(r, index, 0))),
        Some(x) => {
            let (mut across, mut left, mut right) = (Vec::new(), Vec::new(), Vec::new());
            for r in runs {
                if r.end_x <= x {
                    left.push(r);
                } else if r.x >= x {
                    right.push(r);
                } else {
                    across.push(r);
                }
            }
            let across: Vec<Line> = rows_of(across).into_iter().filter_map(|r| line_of(r, index, 0)).collect();
            let left: Vec<Line> = rows_of(left).into_iter().filter_map(|r| line_of(r, index, 1)).collect();
            let right: Vec<Line> = rows_of(right).into_iter().filter_map(|r| line_of(r, index, 2)).collect();
            // the lines across the page cut it into bands; each band is read left column first
            let mut bounds: Vec<f32> = across.iter().map(|l| l.y).collect();
            bounds.push(f32::INFINITY);
            let (mut l, mut r) = (left.into_iter().peekable(), right.into_iter().peekable());
            let mut across = across.into_iter();
            for bound in bounds {
                while let Some(line) = l.next_if(|line| line.y < bound) {
                    lines.push(line);
                }
                while let Some(line) = r.next_if(|line| line.y < bound) {
                    lines.push(line);
                }
                if let Some(line) = across.next() {
                    lines.push(line);
                }
            }
        }
    }
    for drop in drops {
        let target = lines.iter_mut().filter(|l| l.y > drop.y - drop.size * 0.85 && l.y <= drop.y + 0.3 * drop.size && l.x > drop.x).min_by(|a, b| a.y.total_cmp(&b.y));
        match target {
            Some(line) => {
                let mut letter = drop.text.trim().to_string();
                if line.text.starts_with(char::is_lowercase) {
                    letter.push(INITIAL);
                }
                line.text.insert_str(0, &letter);
                line.pieces.insert(0, Piece { text: letter, bold: line.bold, italic: false, sup: false });
                line.x = drop.x;
            }
            None => {
                if let Some(line) = line_of(Row { top: 0.0, bottom: 0.0, runs: vec![drop] }, index, 0) {
                    let at = lines.iter().position(|l| l.y > line.y).unwrap_or(lines.len());
                    lines.insert(at, line);
                }
            }
        }
    }
    lines
}

// ------------------------------------------------------------------ the book's measures

fn round_to(v: f32, step: f32) -> i32 {
    (v / step).round() as i32
}

/// The value seen most often, weighted.
fn mode(values: impl IntoIterator<Item = (i32, usize)>) -> Option<i32> {
    let mut counts: HashMap<i32, usize> = HashMap::new();
    for (v, w) in values {
        *counts.entry(v).or_default() += w;
    }
    counts.into_iter().max_by_key(|&(v, n)| (n, -v)).map(|(v, _)| v)
}

fn percentile(mut values: Vec<f32>, p: f32) -> Option<f32> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    Some(values[((values.len() - 1) as f32 * p).round() as usize])
}

struct Measures {
    /// The size of the body text.
    size: f32,
    /// The distance between the baselines of two lines of a paragraph.
    spacing: f32,
    /// Where the text of a full page ends: the baseline of its last line.
    bottom: f32,
}

fn measures(lines: &[Line]) -> Measures {
    let size = mode(lines.iter().map(|l| (round_to(l.size, 0.25), l.chars()))).map_or(10.0, |s| s as f32 * 0.25);
    let body = |l: &Line| (l.size - size).abs() <= size * 0.1;
    let spacing = mode(lines.windows(2).filter_map(|w| {
        let d = w[1].y - w[0].y;
        (w[0].page == w[1].page && w[0].column == w[1].column && body(&w[0]) && body(&w[1]) && d >= 0.9 * size && d <= 3.0 * size).then(|| (round_to(d, 0.25), 1))
    }))
    .map_or(size * 1.2, |d| d as f32 * 0.25);
    Measures { size, spacing, bottom: f32::INFINITY }
}

/// The baseline of the last line of a full page, the most common one.
fn bottom(lines: &[Line], m: &Measures) -> f32 {
    let mut last: HashMap<usize, (f32, usize)> = HashMap::new();
    for l in lines.iter().filter(|l| !l.note && l.column == 0) {
        let e = last.entry(l.page).or_insert((l.y, 0));
        e.0 = e.0.max(l.y);
        e.1 += 1;
    }
    mode(last.values().filter(|(_, n)| *n >= 10).map(|(y, _)| (round_to(*y, m.spacing / 4.0), 1))).map_or(f32::INFINITY, |b| b as f32 * m.spacing / 4.0)
}

/// Sets each line's margins: those of the pages on the same side of the book (left and right
/// pages differ), moved with the page when its text sits elsewhere (a scan, a page set apart).
/// A page's own lines alone would mislead on a page of short lines (a list, a poem, dialogue).
fn set_margins(lines: &mut [Line], m: &Measures) {
    let body = |l: &Line| (l.size - m.size).abs() <= m.size * 0.1 && !l.note;
    let margins = |group: &[&Line]| -> Option<(f32, f32)> {
        let left = mode(group.iter().map(|l| (round_to(l.x, 1.0), 1)))? as f32;
        let right = percentile(group.iter().map(|l| l.end_x).collect(), 0.9)?;
        Some((left, right))
    };
    let mut by_side: HashMap<(usize, u8), Vec<&Line>> = HashMap::new();
    let mut by_page: HashMap<(usize, u8), Vec<&Line>> = HashMap::new();
    for l in lines.iter().filter(|l| body(l)) {
        by_side.entry((l.page % 2, l.column)).or_default().push(l);
        by_page.entry((l.page, l.column)).or_default().push(l);
    }
    let side: HashMap<(usize, u8), (f32, f32)> = by_side.iter().filter_map(|(k, g)| Some((*k, margins(g)?))).collect();
    let page: HashMap<(usize, u8), (f32, f32)> = by_page.iter().filter(|(_, g)| g.len() >= 8).filter_map(|(k, g)| Some((*k, margins(g)?))).collect();
    // the lines of a page with too few, all the same
    let few: HashMap<(usize, u8), (f32, f32)> =
        by_page.iter().map(|(k, g)| (*k, (g.iter().map(|l| l.x).fold(f32::INFINITY, f32::min), g.iter().map(|l| l.end_x).fold(f32::NEG_INFINITY, f32::max)))).collect();
    for l in lines.iter_mut() {
        let key = (l.page, l.column);
        let (left, right) = match (side.get(&(l.page % 2, l.column)), page.get(&key)) {
            // the whole text moved, both its edges
            (Some(&(left, right)), Some(&(page_left, page_right))) if (page_left - left).abs() > 1.5 * m.size && (page_right - right - (page_left - left)).abs() < 2.0 * m.size => {
                (page_left, page_right)
            }
            (Some(&s), _) => s,
            (None, Some(&p)) => p,
            (None, None) => few.get(&key).copied().unwrap_or((l.x, l.end_x)),
        };
        // a margin found on other pages must still hold this line
        l.left = left.min(l.x);
        l.right = right.max(l.left + m.size);
    }
}

// ------------------------------------------------------------------ running heads, page numbers

/// A line with its numbers made into `#`, for lines that come back on page after page.
fn signature(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            if !out.ends_with('#') {
                out.push('#');
            }
        } else if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if c == ' ' && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim().to_string()
}

fn is_roman(word: &str) -> bool {
    !word.is_empty() && word.len() <= 7 && word.chars().all(|c| "ivxlcdmIVXLCDM".contains(c))
}

/// A page number on its own: "12", "- 12 -", "xii", "Page 12", "12 / 300", "12 of 300".
fn page_number(text: &str) -> Option<String> {
    let words: Vec<String> = text.split(|c: char| c.is_whitespace() || "-–—|()[]·•.".contains(c)).filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).filter(|w| !matches!(*w, "page" | "p" | "pg" | "seite" | "página" | "pagina")).collect();
    match words.as_slice() {
        [n] if n.chars().all(|c| c.is_ascii_digit()) && n.len() <= 5 => Some(n.to_string()),
        [n] if is_roman(n) => Some(n.to_string()),
        [n, sep, m] if matches!(*sep, "of" | "sur" | "de" | "von" | "/") && n.chars().all(|c| c.is_ascii_digit()) && m.chars().all(|c| c.is_ascii_digit()) => Some(n.to_string()),
        [nm] if nm.contains('/') => {
            let (n, m) = nm.split_once('/')?;
            (n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty() && m.chars().all(|c| c.is_ascii_digit())).then(|| n.to_string())
        }
        _ => None,
    }
}

/// The text of a line without a page number at its start or end ("12 THE TOMBS" → "the tombs").
fn without_number(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let numberish = |w: &str| w.chars().all(|c| c.is_ascii_digit() || "-–—|·•".contains(c));
    let mut from = 0;
    let mut to = words.len();
    while from < to && numberish(words[from]) {
        from += 1;
    }
    while to > from && numberish(words[to - 1]) {
        to -= 1;
    }
    signature(&words[from..to].join(" "))
}

/// A line's words, lower case, without its figures, to compare it with the title or an author.
fn fold(text: &str) -> String {
    signature(text).replace('#', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Removes the running heads and feet and the page numbers.
fn remove_margins(lines: &mut Vec<Line>, m: &Measures, names: &[String], page_count: usize) {
    if lines.is_empty() {
        return;
    }
    let names: Vec<String> = names.iter().map(|n| fold(n)).filter(|n| n.chars().count() >= 4).collect();
    // the lines of each page, top to bottom
    let mut pages: Vec<Vec<usize>> = vec![Vec::new(); page_count.max(lines.iter().map(|l| l.page + 1).max().unwrap_or(0))];
    for (i, l) in lines.iter().enumerate() {
        pages[l.page].push(i);
    }
    for p in &mut pages {
        p.sort_by(|&a, &b| lines[a].y.total_cmp(&lines[b].y));
    }
    // the first and the last two lines of each page are candidates
    #[derive(Clone, Copy, PartialEq)]
    enum Side {
        Top,
        Bottom,
    }
    let mut candidates: Vec<(usize, Side, bool)> = Vec::new(); // line, side, apart from the text
    for p in &pages {
        let n = p.len();
        for k in 0..n.min(2) {
            let apart = if k + 1 < n { lines[p[k + 1]].y - lines[p[k]].y > 1.6 * m.spacing } else { true };
            candidates.push((p[k], Side::Top, apart || lines[p[k]].size < 0.92 * m.size));
        }
        for k in (n.saturating_sub(2).max(2.min(n))..n).rev() {
            let apart = if k > 0 { lines[p[k]].y - lines[p[k - 1]].y > 1.6 * m.spacing } else { true };
            candidates.push((p[k], Side::Bottom, apart || lines[p[k]].size < 0.92 * m.size));
        }
    }
    // how often each line comes back, on which pages
    let mut seen: HashMap<(String, bool), Vec<usize>> = HashMap::new();
    for &(i, side, _) in &candidates {
        let top = side == Side::Top;
        let page = lines[i].page;
        for sig in [signature(&lines[i].text), without_number(&lines[i].text)] {
            if sig.is_empty() {
                continue;
            }
            let pages = seen.entry((sig, top)).or_default();
            if pages.last() != Some(&page) {
                pages.push(page);
            }
        }
    }
    let total_pages = pages.iter().filter(|p| !p.is_empty()).count().max(1);
    let repeated = |sig: &str, top: bool| -> bool {
        let Some(on) = seen.get(&(sig.to_string(), top)) else { return false };
        if on.len() < 3 {
            return false;
        }
        // a running head is on pages next to each other; a chapter's heading never is
        let near = on.windows(2).filter(|w| w[1] - w[0] <= 2).count();
        near >= 2 || on.len() * 4 >= total_pages
    };
    // page numbers: the number printed minus the index of the page stays the same
    let mut offsets: HashMap<i64, usize> = HashMap::new();
    for &(i, _, _) in &candidates {
        if let Some(n) = page_number(&lines[i].text).and_then(|n| n.parse::<i64>().ok()) {
            *offsets.entry(n - lines[i].page as i64).or_default() += 1;
        }
    }
    let offset = offsets.iter().filter(|&(_, &n)| n >= 3).max_by_key(|&(_, &n)| n).map(|(&o, _)| o);
    // once the book's page numbers are known, a number on its own that is not one of them stays
    // (a chapter's number); before the first of them, the front matter's (roman) ones go
    let first_numbered = offset.and_then(|o| {
        candidates.iter().filter(|&&(i, _, _)| page_number(&lines[i].text).and_then(|n| n.parse::<i64>().ok()).is_some_and(|n| n - lines[i].page as i64 == o)).map(|&(i, _, _)| lines[i].page).min()
    });
    let mut drop: HashSet<usize> = HashSet::new();
    for &(i, side, apart) in &candidates {
        let l = &lines[i];
        let top = side == Side::Top;
        let number = page_number(&l.text);
        let by_offset = number.as_ref().and_then(|n| n.parse::<i64>().ok()).is_some_and(|n| Some(n - l.page as i64) == offset);
        // a bigger line is a heading, unless it is the page's number
        if l.size > 1.15 * m.size && !by_offset {
            continue;
        }
        let folded = fold(&l.text);
        let rest = without_number(&l.text);
        let named = !folded.is_empty() && names.iter().any(|n| folded == *n || (folded.contains(n.as_str()) && folded.len() <= n.len() + 12) || (rest.replace('#', "").trim() == n));
        let remove = by_offset
            || (apart && number.is_some() && first_numbered.is_none_or(|first| l.page < first && number.as_deref().is_some_and(is_roman)))
            || ((apart || l.size < 0.92 * m.size) && (repeated(&signature(&l.text), top) || (!rest.is_empty() && rest != signature(&l.text) && repeated(&rest, top))))
            || (apart && named)
            // a short line on a third of the pages or more, even set close to the text
            || (l.text.chars().count() <= 50 && repeated(&signature(&l.text), top) && seen.get(&(signature(&l.text), top)).is_some_and(|on| on.len() * 3 >= total_pages));
        if remove {
            drop.insert(i);
        }
    }
    // a second line is only taken when the first was: never a line from inside the text
    for p in &pages {
        let n = p.len();
        if n >= 2 && drop.contains(&p[1]) && !drop.contains(&p[0]) {
            drop.remove(&p[1]);
        }
        if n >= 3 && drop.contains(&p[n - 2]) && !drop.contains(&p[n - 1]) {
            drop.remove(&p[n - 2]);
        }
    }
    let mut i = 0;
    lines.retain(|_| {
        i += 1;
        !drop.contains(&(i - 1))
    });
}

/// Marks the notes at the foot of each page: the last lines, in a smaller size than the text.
fn mark_notes(lines: &mut [Line], m: &Measures) {
    let mut by_page: HashMap<(usize, u8), Vec<usize>> = HashMap::new();
    for (i, l) in lines.iter().enumerate() {
        by_page.entry((l.page, l.column)).or_default().push(i);
    }
    for idx in by_page.values() {
        let body = idx.iter().filter(|&&i| (lines[i].size - m.size).abs() <= 0.1 * m.size).count();
        if body < 3 {
            continue;
        }
        let mut sorted = idx.clone();
        sorted.sort_by(|&a, &b| lines[a].y.total_cmp(&lines[b].y));
        let small: Vec<usize> = sorted.iter().rev().take_while(|&&i| lines[i].size <= 0.88 * m.size).copied().collect();
        if small.is_empty() || small.len() * 2 > sorted.len() {
            continue;
        }
        // a note starts with its number or mark, or follows a clear gap
        let first = *small.last().expect("not empty");
        let pos = sorted.iter().position(|&i| i == first).expect("in the page");
        let gap = pos > 0 && lines[first].y - lines[sorted[pos - 1]].y > 1.3 * m.spacing;
        let marked = lines[first].text.chars().next().is_some_and(|c| c.is_ascii_digit() || "*†‡§¹²³⁴⁵⁶⁷⁸⁹".contains(c)) || lines[first].pieces.first().is_some_and(|p| p.sup);
        if gap || marked {
            for i in small {
                lines[i].note = true;
            }
        }
    }
}

// ------------------------------------------------------------------ words cut by a hyphen

/// The words of the book as they appear inside lines, to tell a cut word from a compound.
struct Vocabulary {
    words: HashMap<String, usize>,
    /// What to do with a hyphen at a line's end the words do not explain: join the halves in a
    /// book whose lines are cut inside words (a typeset book), keep it in one whose lines only
    /// break after the hyphens it has (a PDF made from an e-book).
    join_unknown: bool,
}

fn word_chars(c: char) -> bool {
    c.is_alphanumeric() || c == '\'' || c == '’'
}

impl Vocabulary {
    fn of(lines: &[Line]) -> Vocabulary {
        let mut words: HashMap<String, usize> = HashMap::new();
        for l in lines {
            let tokens: Vec<&str> = l.text.split_whitespace().collect();
            for (k, token) in tokens.iter().enumerate() {
                if k + 1 == tokens.len() && token.ends_with('-') {
                    continue;
                }
                let word = token.trim_matches(|c: char| !word_chars(c) && c != '-').to_lowercase();
                if word.is_empty() {
                    continue;
                }
                if word.contains('-') {
                    for part in word.split('-').filter(|p| !p.is_empty()) {
                        *words.entry(part.to_string()).or_default() += 1;
                    }
                }
                *words.entry(word).or_default() += 1;
            }
        }
        let mut vocabulary = Vocabulary { words, join_unknown: true };
        // the hyphens at the ends of lines the words explain tell which book this is
        let (mut cut, mut kept, mut hyphens) = (0usize, 0usize, 0usize);
        for w in lines.windows(2) {
            let Some(left) = w[0].text.strip_suffix('-').filter(|_| cut_by_hyphen(&w[0].text)) else { continue };
            let left: String = left.chars().rev().take_while(|c| c.is_alphabetic()).collect::<Vec<_>>().into_iter().rev().collect();
            let right: String = w[1].text.chars().take_while(|c| c.is_alphabetic()).collect();
            if left.is_empty() || !right.starts_with(char::is_lowercase) {
                continue;
            }
            hyphens += 1;
            let (l, r) = (left.to_lowercase(), right.to_lowercase());
            if vocabulary.has(&format!("{l}{r}")) {
                cut += 1;
            } else if vocabulary.has(&format!("{l}-{r}")) || (vocabulary.has(&l) && vocabulary.has(&r)) {
                kept += 1;
            }
        }
        vocabulary.join_unknown = if cut + kept >= 5 { cut >= kept } else { hyphens * 50 >= lines.len() };
        vocabulary
    }

    fn has(&self, word: &str) -> bool {
        self.words.contains_key(word)
    }

    /// Whether "left-" at a line's end and "right" at the next one's start make one word
    /// ("ex-" "ample") rather than a compound ("well-" "known").
    fn joins(&self, left: &str, right: &str) -> bool {
        let (l, r) = (left.to_lowercase(), right.to_lowercase());
        if self.has(&format!("{l}{r}")) {
            return true;
        }
        if self.has(&format!("{l}-{r}")) {
            return false;
        }
        // both halves are words of their own: a compound
        if self.has(&l) && self.has(&r) && l.chars().count() >= 2 && r.chars().count() >= 2 {
            return false;
        }
        self.join_unknown
    }
}

/// Joins each big first letter to the rest of its word ("T" "he" → "The"), or leaves it a word
/// of its own ("I" "was"), from the words the book uses.
fn resolve_initials(lines: &mut [Line], vocabulary: &Vocabulary) {
    for l in lines.iter_mut().filter(|l| l.text.contains(INITIAL)) {
        let chars: Vec<char> = l.text.chars().collect();
        let mut joins = Vec::new();
        for (i, &c) in chars.iter().enumerate() {
            if c != INITIAL {
                continue;
            }
            let before: String = chars[..i].iter().rev().take_while(|c| c.is_alphabetic()).collect::<Vec<_>>().into_iter().rev().collect();
            let after: String = chars[i + 1..].iter().take_while(|c| c.is_alphabetic()).collect();
            let joined = format!("{before}{after}").to_lowercase();
            joins.push(vocabulary.has(&joined) || !vocabulary.has(&after.to_lowercase()));
        }
        // the marks are in the same order in the line's text and in its pieces
        let apply = |text: &str, decisions: &mut std::slice::Iter<bool>| -> String {
            text.chars().filter_map(|c| if c == INITIAL { (!decisions.next().copied().unwrap_or(true)).then_some(' ') } else { Some(c) }).collect()
        };
        l.text = apply(&l.text, &mut joins.iter());
        let mut decisions = joins.iter();
        for p in &mut l.pieces {
            p.text = apply(&p.text, &mut decisions);
        }
    }
}

// ------------------------------------------------------------------ paragraphs

/// A paragraph being put together from lines.
struct Draft {
    pieces: Vec<Piece>,
    lines: usize,
    first: usize,
    last: usize,
    centered: bool,
    note: bool,
    spaced: bool,
    gap_before: f32,
}

impl Draft {
    fn text(&self) -> String {
        self.pieces.iter().map(|p| p.text.as_str()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// Adds a line's pieces to a paragraph, putting together a word the line's end cut.
fn append(draft: &mut Draft, line: &Line, vocabulary: &Vocabulary) {
    let pieces = line.pieces.clone();
    // the word before the line's end, whatever pieces it is made of
    let tail: String = draft.pieces.iter().rev().flat_map(|p| p.text.chars().rev()).skip(1).take_while(|c| c.is_alphabetic()).collect::<Vec<_>>().into_iter().rev().collect();
    if let (Some(last), Some(next)) = (draft.pieces.last_mut(), pieces.first()) {
        let next_first = next.text.chars().next().unwrap_or(' ');
        if (last.text.ends_with('-') || last.text.ends_with('\u{2010}')) && !tail.is_empty() && next_first.is_alphabetic() {
            let left = tail;
            let right: String = line.text.chars().take_while(|c| c.is_alphabetic()).collect();
            if next_first.is_lowercase() && vocabulary.joins(&left, &right) {
                last.text.pop();
            }
            // a hyphen kept: the two halves are written together anyway
        } else if (last.text.ends_with('—') || last.text.ends_with('–')) && !last.text.ends_with(" —") && !last.text.ends_with(" –") {
            // a dash at a line's end joins the words it sits between
        } else if last.text.ends_with('/') || last.text.chars().last().is_some_and(is_cjk) && is_cjk(next_first) {
        } else {
            last.text.push(' ');
        }
    }
    draft.pieces.extend(pieces);
    draft.lines += 1;
}

/// Whether a line ends with a word and a hyphen (not a rule of dashes).
fn cut_by_hyphen(text: &str) -> bool {
    let mut end = text.chars().rev();
    matches!(end.next(), Some('-' | '\u{2010}')) && end.next().is_some_and(char::is_alphabetic)
}

/// The words of a line's start.
fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or("")
}

fn ends_sentence(text: &str) -> bool {
    let text = text.trim_end();
    let bare = text.trim_end_matches(['"', '\'', '’', '”', '»', ')', ']', '*']);
    // words cut short by a dash at the end of what someone says ("Now—”") end it too
    bare.ends_with(['.', '!', '?', '…', ':']) || (bare.len() < text.len() && bare.ends_with(['—', '–']))
}

/// Whether line `l` starts a new paragraph after line `p`.
/// `alone`: `p` is the only line of its paragraph yet.
fn starts_paragraph(p: &Line, l: &Line, block_indent: Option<f32>, alone: bool, m: &Measures) -> (bool, bool) {
    let same_place = p.page == l.page && p.column == l.column && l.y > p.y;
    let gap = l.y - p.y;
    let spaced = same_place && gap > 1.9 * m.spacing.max(p.size);
    // a page ending a line early or more on the end of a sentence: the next paragraph did not fit
    if !same_place && p.column == 0 && p.y < m.bottom - 0.9 * m.spacing && p.y > m.bottom - 6.0 * m.spacing && ends_sentence(&p.text) {
        return (true, false);
    }
    if same_place && gap > 1.45 * m.spacing.max(p.size * 1.05) {
        return (true, spaced);
    }
    if (l.size - p.size).abs() > 0.12 * l.size.max(p.size) || p.note != l.note {
        return (true, false);
    }
    if p.centered() || l.centered() {
        return (true, false);
    }
    if p.bold != l.bold && (p.bold && p.text.chars().count() < 80) {
        return (true, false);
    }
    let unit = l.size.min(p.size);
    let (li, pi) = (l.indent(), p.indent());
    let width = l.right - l.left;
    let indented = li > 0.5 * unit && li < 0.3 * width;
    // indented after an indented line: a new paragraph when that line was one on its own (a
    // line of dialogue), not inside an indented block (a quotation)
    let after_one = alone && (li - pi).abs() < 0.5 * unit && ends_sentence(&p.text);
    if indented && (pi < 0.5 * unit || li > pi + 0.5 * unit || after_one) {
        return (true, false);
    }
    // back to the margin after an indented block of several lines
    if block_indent.is_some_and(|block| block > 0.5 * unit && li < block - 0.5 * unit) {
        return (true, false);
    }
    // the previous line ended short although this line's first word would have fitted
    if !cut_by_hyphen(&p.text) {
        let word = first_word(&l.text).chars().count() as f32 + 1.0;
        if p.end_x + word * l.char_width() < p.edge - 0.3 * unit {
            return (true, false);
        }
    }
    (false, false)
}

// ------------------------------------------------------------------ headings

const HEADING_WORDS: [&str; 22] = [
    "chapter", "chapitre", "part", "partie", "book", "livre", "prologue", "epilogue", "épilogue", "interlude", "kapitel", "capítulo", "capitolo", "introduction", "preface", "préface", "foreword",
    "avant-propos", "appendix", "annexe", "acte", "act",
];

fn heading_word(text: &str) -> bool {
    let word = first_word(text).trim_matches(|c: char| !c.is_alphabetic()).to_lowercase();
    HEADING_WORDS.contains(&word.as_str()) && text.split_whitespace().count() <= 7
}

fn numberish(text: &str) -> bool {
    let t = text.trim_matches(|c: char| !c.is_alphanumeric());
    !t.is_empty() && (t.chars().all(|c| c.is_ascii_digit()) || is_roman(t))
}

/// A line of dashes, stars or rules, without a letter or a figure.
fn separator(text: &str) -> bool {
    text.chars().filter(|c| !c.is_whitespace()).count() >= 3 && !text.chars().any(char::is_alphanumeric)
}

fn uppercase_share(text: &str) -> f32 {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return 0.0;
    }
    letters.iter().filter(|c| c.is_uppercase()).count() as f32 / letters.len() as f32
}

// ------------------------------------------------------------------ the whole

/// Reflows the pages of a book. `names` are its title and authors, left out where a running
/// head repeats them.
pub fn reflow(pages: &[Page], names: &[String]) -> Flow {
    let mut lines: Vec<Line> = pages.iter().enumerate().flat_map(|(i, p)| page_lines(p, i)).collect();
    if lines.is_empty() {
        return Flow::default();
    }
    let mut m = measures(&lines);
    remove_margins(&mut lines, &m, names, pages.len());
    mark_notes(&mut lines, &m);
    m.bottom = bottom(&lines, &m);
    set_margins(&mut lines, &m);
    // a block set in from the left margin (three lines or more) ends at its own right edge
    for i in 0..lines.len() {
        let (page, column) = (lines[i].page, lines[i].column);
        let around: Vec<&Line> = lines[i..lines.len().min(i + 4)].iter().filter(|l| l.page == page && l.column == column && !l.note).collect();
        let set_in = around.len() >= 3 && around.iter().all(|l| l.indent() > l.size);
        let edge = around.iter().map(|l| l.end_x).fold(f32::NEG_INFINITY, f32::max);
        lines[i].edge = if set_in { edge.min(lines[i].right) } else { lines[i].right };
    }
    let vocabulary = Vocabulary::of(&lines);
    resolve_initials(&mut lines, &vocabulary);

    // the lines made into paragraphs; the notes of a page wait until the paragraph running over
    // it ends
    let mut drafts: Vec<Draft> = Vec::new();
    let mut notes: Vec<Draft> = Vec::new();
    let mut last_text: Option<usize> = None;
    let mut last_note: Option<usize> = None;
    let mut block_indent: Option<f32> = None;
    let new_draft = |i: usize, l: &Line, spaced: bool, gap: f32| Draft { pieces: Vec::new(), lines: 0, first: i, last: i, centered: l.centered(), note: l.note, spaced, gap_before: gap };
    for i in 0..lines.len() {
        let l = &lines[i];
        if l.note {
            let continues = last_note.is_some_and(|p| {
                let p = &lines[p];
                p.page == l.page && !starts_paragraph(p, l, None, false, &m).0 && !l.text.starts_with(|c: char| c.is_ascii_digit() || "*†‡§".contains(c))
            });
            match notes.last_mut().filter(|_| continues) {
                Some(draft) => {
                    append(draft, l, &vocabulary);
                    draft.last = i;
                }
                None => {
                    let mut draft = new_draft(i, l, false, 0.0);
                    append(&mut draft, l, &vocabulary);
                    notes.push(draft);
                }
            }
            last_note = Some(i);
            continue;
        }
        let (start, spaced, gap) = match last_text {
            None => (true, false, f32::INFINITY),
            Some(p) => {
                let alone = drafts.last().is_some_and(|d| d.lines == 1);
                let (start, spaced) = starts_paragraph(&lines[p], l, block_indent, alone, &m);
                let p = &lines[p];
                let gap = if p.page == l.page && p.column == l.column { l.y - p.y } else { f32::INFINITY };
                (start, spaced, gap)
            }
        };
        if start {
            // the notes read since the paragraph began come after it
            drafts.append(&mut notes);
            let mut draft = new_draft(i, l, spaced, gap);
            append(&mut draft, l, &vocabulary);
            drafts.push(draft);
            block_indent = None;
        } else {
            let draft = drafts.last_mut().expect("a paragraph");
            append(draft, l, &vocabulary);
            draft.last = i;
            if draft.lines == 2 {
                block_indent = Some(l.indent());
            }
        }
        last_text = Some(i);
    }
    drafts.append(&mut notes);
    drafts.retain(|d| !d.pieces.is_empty());
    finish(drafts, &lines, &m)
}

/// Tells headings from paragraphs and writes each block's XHTML.
fn finish(drafts: Vec<Draft>, lines: &[Line], m: &Measures) -> Flow {
    // the styles of the body: a book set all in a bold or italic font marks none
    let (mut chars, mut bold, mut italic) = (0usize, 0usize, 0usize);
    for l in lines.iter().filter(|l| (l.size - m.size).abs() <= 0.1 * m.size) {
        for p in &l.pieces {
            let n = p.text.chars().count();
            chars += n;
            bold += if p.bold { n } else { 0 };
            italic += if p.italic { n } else { 0 };
        }
    }
    let (body_bold, body_italic) = (bold * 2 > chars, italic * 2 > chars);

    // the size of each block, and whether it stands apart
    let size_of = |d: &Draft| lines[d.first].size;
    let mut kinds: Vec<Kind> = Vec::with_capacity(drafts.len());
    let mut big_sizes: Vec<i32> = Vec::new();
    for (k, d) in drafts.iter().enumerate() {
        let first = &lines[d.first];
        let text = d.text();
        let chars = text.chars().count();
        let top_of_page = k == 0 || lines[drafts[k - 1].last].page != first.page || lines[drafts[k - 1].last].column != first.column;
        // set apart by space, by the page's top, or by a rule of dashes or stars
        let rule_before = k > 0 && separator(&drafts[k - 1].text());
        let rule_after = drafts.get(k + 1).is_some_and(|n| separator(&n.text()));
        let before = top_of_page || d.gap_before > 1.9 * m.spacing || rule_before;
        let after = rule_after || drafts.get(k + 1).is_none_or(|n| n.gap_before > 1.9 * m.spacing || lines[n.first].page != lines[d.last].page || size_of(n) < first.size * 0.95);
        let letters = text.chars().any(char::is_alphabetic);
        let kind = if d.note {
            Kind::Note
        } else if first.size >= 1.18 * m.size && chars <= 160 && d.lines <= 4 && (letters || numberish(&text)) {
            big_sizes.push(round_to(first.size, 0.5));
            Kind::Heading(0)
        } else if d.lines <= 2 && chars <= 100 && before && after && (letters || numberish(&text)) && {
            let bold_line = !body_bold && (d.first..=d.last).all(|i| lines[i].bold);
            let centred = d.centered && (uppercase_share(&text) > 0.6 || numberish(&text) || heading_word(&text) || top_of_page);
            let word = heading_word(&text) && !ends_sentence(&text.replace("…", ""));
            let framed = rule_before && rule_after && text.split_whitespace().count() <= 8 && !text.ends_with(['.', ',', ';', '!', '?']);
            bold_line || centred || word || framed
        } {
            Kind::Heading(2)
        } else if d.centered && d.lines == 1 {
            Kind::Center
        } else {
            Kind::Para
        };
        kinds.push(kind);
    }
    // the bigger headings: the first size, from the biggest down, used more than once marks
    // the chapters; every size above it too
    let mut tiers: Vec<(i32, usize)> = Vec::new();
    for s in &big_sizes {
        match tiers.iter_mut().find(|(t, _)| t == s) {
            Some(t) => t.1 += 1,
            None => tiers.push((*s, 1)),
        }
    }
    tiers.sort_by_key(|t| std::cmp::Reverse(t.0));
    let chapter_size = tiers.iter().find(|t| t.1 >= 2).or(tiers.first()).map_or(i32::MAX, |t| t.0);
    for (k, d) in drafts.iter().enumerate() {
        if kinds[k] == Kind::Heading(0) {
            kinds[k] = Kind::Heading(if round_to(size_of(d), 0.5) >= chapter_size { 1 } else { 2 });
        }
    }
    if !kinds.contains(&Kind::Heading(1)) {
        for k in kinds.iter_mut() {
            if *k == Kind::Heading(2) {
                *k = Kind::Heading(1);
            }
        }
    }

    let mut blocks: Vec<Block> = Vec::with_capacity(drafts.len());
    let mut indented = (0usize, 0usize);
    for (k, d) in drafts.iter().enumerate() {
        let first = &lines[d.first];
        let kind = kinds[k];
        let heading = matches!(kind, Kind::Heading(_));
        let text = d.text();
        // the rules around a heading are its frame, not text
        let next_to_heading = |j: Option<usize>| j.and_then(|j| kinds.get(j)).is_some_and(|k| matches!(k, Kind::Heading(_)));
        if !heading && separator(&text) && (next_to_heading(k.checked_sub(1)) || next_to_heading(Some(k + 1))) {
            continue;
        }
        let html = render(&d.pieces, body_bold || heading, body_italic);
        if kind == Kind::Para && k > 0 && !matches!(kinds[k - 1], Kind::Heading(_)) {
            indented.1 += 1;
            if first.indent() > 0.5 * first.size {
                indented.0 += 1;
            }
        }
        // headings that follow each other closely are one ("Chapter One" / "The Shadow")
        if let (Kind::Heading(level), Some(prev)) = (kind, blocks.last_mut())
            && let Kind::Heading(prev_level) = prev.kind
        {
            let prev_last = &lines[drafts[k - 1].last];
            if prev_last.page == first.page && first.y - prev_last.y < 4.0 * first.size.max(prev_last.size) && prev.text.chars().count() + text.chars().count() < 200 {
                let sep = if numberish(&prev.text) || ends_sentence(&prev.text) || prev.text.ends_with([',', ';', '—', '-']) { " " } else { ": " };
                prev.text = format!("{}{sep}{text}", prev.text);
                prev.html = format!("{}<br/>{html}", prev.html);
                prev.kind = Kind::Heading(level.min(prev_level));
                continue;
            }
        }
        blocks.push(Block { kind, html, text, page: first.page, y: first.y, spaced: d.spaced && !heading });
    }
    Flow { blocks, indented: indented.0 * 2 >= indented.1 && indented.1 > 0 }
}

/// XHTML of styled pieces: neighbours in the same style merged, spaces kept outside the tags.
fn render(pieces: &[Piece], no_bold: bool, no_italic: bool) -> String {
    let mut merged: Vec<Piece> = Vec::new();
    for p in pieces {
        let p = Piece { text: p.text.clone(), bold: p.bold && !no_bold, italic: p.italic && !no_italic, sup: p.sup };
        match merged.last_mut() {
            Some(last) if last.bold == p.bold && last.italic == p.italic && last.sup == p.sup => last.text.push_str(&p.text),
            // a space alone takes the style around it
            _ if p.text.trim().is_empty() => match merged.last_mut() {
                Some(last) => last.text.push_str(&p.text),
                None => merged.push(p),
            },
            _ => merged.push(p),
        }
    }
    let mut out = String::new();
    for p in &merged {
        let text: String = p.text.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
        let lead = p.text.starts_with(' ') && !out.is_empty() && !out.ends_with(' ');
        let trail = p.text.ends_with(' ');
        if lead {
            out.push(' ');
        }
        if text.is_empty() {
            continue;
        }
        let tags: Vec<&str> = [(p.bold, "b"), (p.italic, "i"), (p.sup, "sup")].into_iter().filter(|(on, _)| *on).map(|(_, t)| t).collect();
        for t in &tags {
            out.push_str(&format!("<{t}>"));
        }
        out.push_str(&escape(&text));
        for t in tags.iter().rev() {
            out.push_str(&format!("</{t}>"));
        }
        if trail {
            out.push(' ');
        }
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run in a plain upright font, a character half the size wide.
    fn run(x: f32, y: f32, size: f32, text: &str) -> Run {
        Run { text: text.to_string(), x, end_x: x + text.chars().count() as f32 * size * 0.5, y, size, bold: false, italic: false }
    }

    /// A justified line of the body: as wide as the column (40 to 360), whatever its text.
    fn full(y: f32, text: &str) -> Run {
        Run { text: text.to_string(), x: 40.0, end_x: 360.0, y, size: 10.0, bold: false, italic: false }
    }

    fn texts(flow: &Flow) -> Vec<String> {
        flow.blocks.iter().map(|b| b.text.clone()).collect()
    }

    #[test]
    fn cleans_ligatures_and_odd_characters() {
        assert_eq!(clean_text("e\u{FB03}cient \u{FB01}sh\u{200B}\u{E001}"), "efficient fish");
        assert_eq!(clean_text("a\tb"), "a b");
    }

    #[test]
    fn finds_page_numbers() {
        for n in ["12", "- 12 -", "xii", "Page 12", "12 / 300", "12 of 300", "[12]"] {
            assert!(page_number(n).is_some(), "{n}");
        }
        for t in ["12 apples", "The end", "1984 was a year"] {
            assert!(page_number(t).is_none(), "{t}");
        }
        assert_eq!(without_number("12 THE TOMBS OF ATUAN"), "the tombs of atuan");
    }

    #[test]
    fn makes_paragraphs_from_indents_and_short_lines() {
        let mut runs = vec![
            Run { x: 55.0, ..full(100.0, "It was a dark and stormy night; the rain fell in") },
            full(112.0, "torrents, except at occasional intervals, when it was"),
            run(40.0, 124.0, 10.0, "checked by a gust."),
            Run { x: 55.0, ..full(136.0, "Not far away a dog barked at the wind, and the") },
            run(40.0, 148.0, 10.0, "night went on."),
        ];
        runs.iter_mut().for_each(|r| r.text = r.text.clone());
        let flow = reflow(&[Page { width: 400.0, height: 600.0, runs }], &[]);
        assert_eq!(
            texts(&flow),
            [
                "It was a dark and stormy night; the rain fell in torrents, except at occasional intervals, when it was checked by a gust.",
                "Not far away a dog barked at the wind, and the night went on."
            ]
        );
        assert!(flow.indented);
    }

    #[test]
    fn joins_words_cut_by_a_hyphen_but_keeps_compounds() {
        let runs = vec![
            Run { x: 55.0, ..full(100.0, "The well-known story was told again, and won-") },
            full(112.0, "derfully so: everyone knew it was a well-"),
            full(124.0, "known tale of an extra-"),
            full(136.0, "ordinary man, a story everyone known well, so very"),
            run(40.0, 148.0, 10.0, "extraordinary."),
        ];
        let flow = reflow(&[Page { width: 400.0, height: 600.0, runs }], &[]);
        assert_eq!(
            texts(&flow),
            ["The well-known story was told again, and wonderfully so: everyone knew it was a well-known tale of an extraordinary man, a story everyone known well, so very extraordinary."]
        );
    }

    #[test]
    fn soft_hyphens_and_capitals_after_a_hyphen() {
        let runs = vec![Run { x: 55.0, ..full(100.0, "A long and windy inter\u{AD}") }, full(112.0, "lude, said Jean-"), run(40.0, 124.0, 10.0, "Pierre to them.")];
        let flow = reflow(&[Page { width: 400.0, height: 600.0, runs }], &[]);
        assert_eq!(texts(&flow), ["A long and windy interlude, said Jean-Pierre to them."]);
    }

    /// Pages of a novel with a running head (the title, then the author), a page number at the
    /// foot, and a paragraph running from one page to the next.
    fn novel() -> Vec<Page> {
        let mut pages = Vec::new();
        for n in 0..6 {
            let mut runs = vec![run(170.0, 40.0, 8.0, if n % 2 == 0 { "THE TOMBS" } else { "URSULA LE GUIN" }), run(195.0, 560.0, 8.0, &format!("{}", n + 11))];
            for k in 0..30 {
                let y = 80.0 + k as f32 * 12.0;
                let first = k == 0 && n == 0;
                let text = format!("line {k} of page {n} goes on, and the story is told at length here");
                runs.push(if first { Run { x: 55.0, ..full(y, &text) } } else { full(y, &text) });
            }
            pages.push(Page { width: 400.0, height: 600.0, runs });
        }
        pages
    }

    #[test]
    fn leaves_out_running_heads_and_page_numbers_and_joins_pages() {
        let flow = reflow(&novel(), &["The Tombs".to_string(), "Ursula Le Guin".to_string()]);
        assert_eq!(flow.blocks.len(), 1, "{:?}", texts(&flow));
        let text = &flow.blocks[0].text;
        assert!(text.starts_with("line 0 of page 0") && text.ends_with("line 29 of page 5 goes on, and the story is told at length here"), "{text}");
        assert!(!text.contains("TOMBS") && !text.contains("URSULA") && !text.contains("here 1"), "{text}");
    }

    #[test]
    fn running_heads_go_even_without_the_names() {
        let flow = reflow(&novel(), &[]);
        assert_eq!(flow.blocks.len(), 1, "{:?}", texts(&flow));
        assert!(!flow.blocks[0].text.contains("TOMBS"));
    }

    #[test]
    fn finds_headings_and_their_levels() {
        let mut pages = Vec::new();
        for c in 0..3 {
            let mut runs = vec![run(150.0, 100.0, 18.0, &format!("Chapter {}", c + 1)), run(150.0, 130.0, 14.0, "A title")];
            for k in 0..20 {
                let y = 170.0 + k as f32 * 12.0;
                runs.push(if k == 0 { Run { x: 55.0, ..full(y, "Some text") } } else { full(y, "more text") });
            }
            pages.push(Page { width: 400.0, height: 600.0, runs });
        }
        let flow = reflow(&pages, &[]);
        let headings: Vec<(&Kind, &str)> = flow.blocks.iter().filter(|b| matches!(b.kind, Kind::Heading(_))).map(|b| (&b.kind, b.text.as_str())).collect();
        assert_eq!(headings, [(&Kind::Heading(1), "Chapter 1: A title"), (&Kind::Heading(1), "Chapter 2: A title"), (&Kind::Heading(1), "Chapter 3: A title")]);
        assert_eq!(flow.blocks.len(), 6);
        assert!(flow.blocks[0].html.contains("<br/>"));
    }

    #[test]
    fn a_centred_line_on_its_own_is_a_heading() {
        let mut runs = vec![run(170.0, 60.0, 10.0, "PROLOGUE")];
        for k in 0..12 {
            runs.push(full(100.0 + k as f32 * 12.0, "text text text"));
        }
        let flow = reflow(&[Page { width: 400.0, height: 600.0, runs }], &[]);
        assert_eq!(flow.blocks[0].kind, Kind::Heading(1));
        assert_eq!(flow.blocks[0].text, "PROLOGUE");
        assert_eq!(flow.blocks.len(), 2);
    }

    #[test]
    fn keeps_italic_and_bold_and_spaces_between_runs() {
        let runs = vec![
            Run { text: "He said".into(), x: 55.0, end_x: 90.0, y: 100.0, size: 10.0, bold: false, italic: false },
            Run { text: "never".into(), x: 93.0, end_x: 118.0, y: 100.0, size: 10.0, bold: false, italic: true },
            Run { text: ", and".into(), x: 118.0, end_x: 140.0, y: 100.0, size: 10.0, bold: false, italic: false },
            Run { text: "left".into(), x: 143.0, end_x: 160.0, y: 100.0, size: 10.0, bold: true, italic: false },
            Run { text: "1".into(), x: 160.5, end_x: 163.0, y: 96.0, size: 6.0, bold: false, italic: false },
            Run { text: ".".into(), x: 163.0, end_x: 165.0, y: 100.0, size: 10.0, bold: false, italic: false },
        ];
        let flow = reflow(&[Page { width: 400.0, height: 600.0, runs }], &[]);
        assert_eq!(flow.blocks[0].html, "He said <i>never</i>, and <b>left</b><sup>1</sup>.");
    }

    #[test]
    fn reads_two_columns_one_after_the_other() {
        let mut runs = Vec::new();
        for k in 0..12 {
            let y = 100.0 + k as f32 * 12.0;
            runs.push(Run { text: format!("left {k}"), x: 40.0, end_x: 190.0, y, size: 10.0, bold: false, italic: false });
            runs.push(Run { text: format!("right {k}"), x: 210.0, end_x: 360.0, y, size: 10.0, bold: false, italic: false });
        }
        let flow = reflow(&[Page { width: 400.0, height: 600.0, runs }], &[]);
        let all = texts(&flow).join(" ");
        assert!(all.starts_with("left 0 left 1") && all.contains("left 11 right 0"), "{all}");
    }

    #[test]
    fn notes_at_the_foot_wait_for_the_paragraph_to_end() {
        let mut pages = Vec::new();
        for n in 0..2 {
            let mut runs = Vec::new();
            for k in 0..20 {
                let y = 80.0 + k as f32 * 12.0;
                let text = format!("p{n} l{k} words");
                runs.push(if k == 0 && n == 0 { Run { x: 55.0, ..full(y, &text) } } else { full(y, &text) });
            }
            if n == 0 {
                runs.push(run(40.0, 400.0, 7.0, "1 A note at the foot."));
            } else {
                runs.push(run(40.0, 80.0 + 20.0 * 12.0, 10.0, "The end."));
            }
            pages.push(Page { width: 400.0, height: 600.0, runs });
        }
        let flow = reflow(&pages, &[]);
        let kinds: Vec<Kind> = flow.blocks.iter().map(|b| b.kind).collect();
        assert_eq!(kinds, [Kind::Para, Kind::Note], "{:?}", texts(&flow));
        assert!(flow.blocks[0].text.contains("p0 l19 words p1 l0 words"));
        assert!(flow.blocks[0].text.ends_with("The end."));
    }

    #[test]
    fn a_drop_cap_starts_its_line() {
        let runs = vec![
            Run { text: "T".into(), x: 40.0, end_x: 62.0, y: 124.0, size: 36.0, bold: false, italic: false },
            Run { text: "he house stood on a hill above the".into(), x: 66.0, end_x: 360.0, y: 100.0, size: 10.0, bold: false, italic: false },
            Run { text: "village, alone, and nobody went".into(), x: 66.0, end_x: 360.0, y: 112.0, size: 10.0, bold: false, italic: false },
            Run { text: "there.".into(), x: 66.0, end_x: 90.0, y: 124.0, size: 10.0, bold: false, italic: false },
        ];
        let flow = reflow(&[Page { width: 400.0, height: 600.0, runs }], &[]);
        assert_eq!(texts(&flow), ["The house stood on a hill above the village, alone, and nobody went there."]);
    }

    #[test]
    fn a_big_first_letter_joins_its_word_or_stays_one() {
        let big = |text: &str, y: f32| Run { text: text.into(), x: 40.0, end_x: 52.0, y, size: 20.0, bold: false, italic: false };
        let runs = vec![
            big("T", 100.0),
            Run { text: "he night was cold, and the wind came down from the hills".into(), x: 56.0, end_x: 360.0, y: 100.0, size: 10.0, bold: false, italic: false },
            full(112.0, "over the town, where the night watch stood."),
            run(40.0, 124.0, 10.0, "It was late."),
            big("I", 160.0),
            Run { text: "was there, said the man; the cold was in my bones".into(), x: 56.0, end_x: 360.0, y: 160.0, size: 10.0, bold: false, italic: false },
            run(40.0, 172.0, 10.0, "all the same."),
        ];
        let flow = reflow(&[Page { width: 400.0, height: 600.0, runs }], &[]);
        let all = texts(&flow).join(" | ");
        assert!(all.starts_with("The night was cold") && all.contains("I was there, said"), "{all}");
    }

    #[test]
    fn a_drawn_soft_hyphen_is_a_hyphen() {
        let runs = vec![Run { x: 55.0, ..full(100.0, "An eau\u{AD}de\u{AD}vie, he said, and then") }, run(40.0, 112.0, 10.0, "nothing.")];
        let flow = reflow(&[Page { width: 400.0, height: 600.0, runs }], &[]);
        assert_eq!(texts(&flow), ["An eau-de-vie, he said, and then nothing."]);
    }

    #[test]
    fn hyphens_kept_in_a_book_whose_lines_break_only_after_hyphens() {
        // the hyphens the words explain are all compounds: one they do not explain stays too
        let mut runs = Vec::new();
        let mut y = 100.0;
        for _ in 0..5 {
            runs.push(full(y, "and there the dining-"));
            runs.push(full(y + 12.0, "hall was, with a dining table and a hall for the"));
            y += 24.0;
        }
        runs.push(full(y, "boats, by the lizard-"));
        runs.push(run(40.0, y + 12.0, 10.0, "brood."));
        let flow = reflow(&[Page { width: 400.0, height: 600.0, runs }], &[]);
        let text = texts(&flow).join(" ");
        assert!(text.contains("dining-hall") && text.contains("lizard-brood") && !text.contains("lizardbrood"), "{text}");
    }

    #[test]
    fn a_title_between_rules_is_a_heading() {
        let mut runs = vec![run(40.0, 100.0, 10.0, "------"), run(40.0, 112.0, 10.0, "The Eaten One"), run(40.0, 124.0, 10.0, "------")];
        for k in 0..10 {
            runs.push(full(136.0 + k as f32 * 12.0, "text of the chapter goes on and on"));
        }
        let flow = reflow(&[Page { width: 400.0, height: 600.0, runs }], &[]);
        assert_eq!(flow.blocks[0].kind, Kind::Heading(1));
        assert_eq!(flow.blocks[0].text, "The Eaten One");
        assert!(!texts(&flow).iter().any(|t| t.contains("---")));
    }

    #[test]
    fn a_page_ending_early_on_a_sentence_ends_its_paragraph() {
        // block paragraphs, no indent: the first page ends a line early, after "end."
        let mut pages = Vec::new();
        for n in 0..3 {
            let mut runs = Vec::new();
            let count = if n == 1 { 19 } else { 20 };
            for k in 0..count {
                let text = if n == 1 && k == count - 1 { "and this paragraph comes to its end.".to_string() } else { format!("words of page {n} line {k}, which go on and on, and on and on again") };
                runs.push(full(80.0 + k as f32 * 12.0, &text));
            }
            pages.push(Page { width: 400.0, height: 600.0, runs });
        }
        let flow = reflow(&pages, &[]);
        assert_eq!(flow.blocks.len(), 2, "{:?}", texts(&flow));
        assert!(flow.blocks[0].text.ends_with("its end.") && flow.blocks[1].text.starts_with("words of page 2 line 0"));
    }

    #[test]
    fn an_indented_line_after_a_line_of_dialogue_starts_a_paragraph() {
        let runs = vec![
            Run { x: 55.0, ..full(100.0, "“Yes, master,” he said, and he said nothing more.”") },
            Run { x: 55.0, ..full(112.0, "“Shall. It is your holy duty to resist the voices,") },
            full(124.0, "said the master, and he went on talking about the voices"),
            full(136.0, "and the duty and the Great God, for a long while, and"),
            run(40.0, 148.0, 10.0, "then stopped."),
        ];
        let flow = reflow(&[Page { width: 400.0, height: 600.0, runs }], &[]);
        assert_eq!(flow.blocks.len(), 2, "{:?}", texts(&flow));
    }
}
