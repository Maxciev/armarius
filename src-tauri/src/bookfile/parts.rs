//! A book's text cut in its parts, for the index of the whole library's text
//! (`folder::text_index`): the chapters as the book cuts itself for an EPUB, a Kindle file and a
//! FictionBook; pieces of some 20,000 characters, cut between two paragraphs, for the others (whole
//! pages of them for a PDF).
//!
//! Each part says where it starts as the reader counts, so that the reader opened there is there:
//! the size of what comes before it for a file of HTML, the pages for a PDF.
//!
//! The words are those of `bookfile::text`, and like it nothing here fails: a file that cannot be
//! understood, or one protected against copying, has no parts.

use super::{epub_text_of, format_of, open_epub, parse, plain, resolve, resolve_whole, text, zip_text};
use crate::convert::book::{Toc, read_nav, read_ncx};
use crate::convert::pdf::Paged;
use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

/// The characters of a part, in a format that does not cut itself.
const GATHERED: usize = 20_000;
/// A paragraph longer than this is cut (a text without a line's end).
const LONGEST: usize = 2 * GATHERED;
/// The most parts of one book: what comes after is in the last.
pub const MOST: usize = 4_000;
/// The most characters of a part's name.
const NAME: usize = 200;
/// The most text of a chapter, and of a book.
const MAX_CHAPTER: u64 = 8 << 20;
const MAX_TEXT: usize = 20 << 20;

/// What is read of the file to have a part's text again: from, and up to and not with.
pub type Reach = (u32, u32);

/// A part of a book that holds words.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Its name: from the table of contents, else its own heading, else the name of the part before
    /// it, which it goes on (a chapter cut in two files).
    pub name: Option<String>,
    /// For an EPUB, its address in the book, as a link to it is written.
    pub href: Option<String>,
    /// Where it starts, as a part of the book (0 to 1).
    pub start: f64,
    pub reach: Reach,
    /// Its text, a line for each paragraph.
    pub text: String,
}

/// The parts of the book that hold words, in order; None for what `text` gives nothing for.
pub fn parts(path: &Path) -> Option<Vec<Part>> {
    let (format, _) = format_of(path)?;
    match format.as_str() {
        "EPUB" | "KEPUB" => at_most(epub(path)?),
        "PDF" => pdf_parts(std::fs::read(path).ok()?),
        other => at_most(numbered(path, other)?),
    }
}

/// The same, of a PDF already read whole: making sense of it takes seconds, its file let go of.
pub fn pdf_parts(data: Vec<u8>) -> Option<Vec<Part>> {
    at_most(std::panic::catch_unwind(|| pdf(&Paged::of(data)?)).ok().flatten()?)
}

fn at_most(mut parts: Vec<Part>) -> Option<Vec<Part>> {
    if parts.len() > MOST {
        for part in parts.split_off(MOST) {
            let last = parts.last_mut().expect("the most parts");
            last.text.push('\n');
            last.text.push_str(&part.text);
            last.reach.1 = part.reach.1;
        }
    }
    (!parts.is_empty()).then_some(parts)
}

/// The text of some parts of the book, by what is read for each (`Part::reach`): of an EPUB and of a
/// PDF, those parts alone are read. None for one the file no longer has.
pub fn reread(path: &Path, reaches: &[Reach]) -> Vec<Option<String>> {
    let format = format_of(path).map(|(format, _)| format).unwrap_or_default();
    let again = match format.as_str() {
        "EPUB" | "KEPUB" => epub_again(path, reaches),
        "PDF" => std::panic::catch_unwind(|| {
            let pdf = Paged::of(std::fs::read(path).ok()?)?;
            Some(reaches.iter().map(|reach| pdf_again(&pdf, *reach)).collect())
        })
        .ok()
        .flatten(),
        other => numbered(path, other).map(|parts| {
            let of = |(from, to): Reach| parts.iter().filter(|part| (from..to).contains(&part.reach.0)).map(|part| part.text.as_str()).collect::<Vec<_>>().join("\n");
            reaches.iter().map(|reach| Some(of(*reach))).collect()
        }),
    };
    let again: Vec<Option<String>> = again.unwrap_or_else(|| vec![None; reaches.len()]);
    again.into_iter().map(|text| text.filter(|text| !text.trim().is_empty())).collect()
}

/// A name as it is shown: on one line, not endless; None when it says nothing.
pub(super) fn name_of(text: &str) -> Option<String> {
    let name: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME).collect();
    (!name.is_empty()).then_some(name)
}

/// The first heading of a piece of HTML.
pub(super) fn heading(html: &str) -> Option<String> {
    static HEADING: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?is)<h[1-3]\b[^>]*>(.*?)</h[1-3]>").expect("regex"));
    HEADING.captures_iter(html).take(3).find_map(|found| name_of(&plain(&found[1])))
}

// ---------------------------------------------------------------- EPUB

/// A chapter of an EPUB, as its record lists them: its path in the archive (as written, then
/// without what follows its "#"), and whether the reader counts it in the book's length.
struct Chapter {
    paths: (String, String),
    counted: bool,
}

fn epub(path: &Path) -> Option<Vec<Part>> {
    let (mut archive, opf_path, opf) = open_epub(path)?;
    let doc = parse(&opf)?;
    let chapters = spine(&doc, &opf_path);
    let names = contents(&doc, &opf_path, &mut archive);
    // (a chapter not in the book's own order, a note opened from a link, takes no room in it)
    let sizes: Vec<(String, u64)> = chapters
        .iter()
        .map(|chapter| {
            let name = if archive.by_name(&chapter.paths.0).is_ok() { &chapter.paths.0 } else { &chapter.paths.1 };
            (name.clone(), archive.by_name(name).map_or(0, |file| if chapter.counted { file.size() } else { 0 }))
        })
        .collect();
    let whole = sizes.iter().map(|(_, size)| *size).sum::<u64>().max(1) as f64;
    let (mut before, mut read) = (0, 0);
    let mut parts: Vec<Part> = Vec::new();
    let mut name: Option<String> = None;
    for (n, (path, size)) in sizes.iter().enumerate() {
        let start = before as f64 / whole;
        before += size;
        let Some(html) = zip_text(&mut archive, path, MAX_CHAPTER) else { continue };
        name = names.get(path).cloned().or_else(|| heading(&html)).or(name);
        let text = plain(&html);
        if text.trim().is_empty() {
            continue;
        }
        read += text.len();
        // (a "%" of the file's own name; the reader undoes the escapes of an address)
        let href = Some(path.replace('%', "%25"));
        parts.push(Part { name: name.clone(), href, start, reach: (n as u32, n as u32 + 1), text });
        if read > MAX_TEXT {
            break;
        }
    }
    Some(parts)
}

fn epub_again(path: &Path, reaches: &[Reach]) -> Option<Vec<Option<String>>> {
    let (mut archive, opf_path, opf) = open_epub(path)?;
    let chapters = spine(&parse(&opf)?, &opf_path);
    let mut read = |(from, to): Reach| {
        let some = chapters.get(from as usize..(to as usize).min(chapters.len()))?;
        Some(some.iter().filter_map(|chapter| epub_text_of(&mut archive, &chapter.paths, MAX_CHAPTER)).collect::<Vec<_>>().join("\n"))
    };
    Some(reaches.iter().map(|reach| read(*reach)).collect())
}

fn spine(opf: &roxmltree::Document, opf_path: &str) -> Vec<Chapter> {
    let element = |name: &'static str| opf.descendants().filter(move |n| n.is_element() && n.tag_name().name() == name);
    let hrefs: HashMap<&str, &str> = element("item").filter_map(|n| Some((n.attribute("id")?, n.attribute("href")?))).collect();
    let chapter = |n: roxmltree::Node| {
        let href = hrefs.get(n.attribute("idref")?)?;
        Some(Chapter { paths: (resolve_whole(opf_path, href), resolve(opf_path, href)), counted: n.attribute("linear") != Some("no") })
    };
    element("itemref").filter_map(chapter).collect()
}

/// The names the table of contents gives the chapters, by their paths in the archive: the navigation
/// of an EPUB 3, else the NCX. Of several places in one chapter, the first.
fn contents(opf: &roxmltree::Document, opf_path: &str, archive: &mut zip::ZipArchive<File>) -> HashMap<String, String> {
    const MAX_CONTENTS: u64 = 4 << 20;
    fn gather(entries: Vec<Toc>, names: &mut HashMap<String, String>) {
        for entry in entries {
            let path = entry.href.split('#').next().unwrap_or("").to_string();
            if let Some(name) = name_of(&entry.title) {
                names.entry(path).or_insert(name);
            }
            gather(entry.children, names);
        }
    }
    let item = |wanted: &dyn Fn(&roxmltree::Node) -> bool| {
        opf.descendants().filter(|n| n.is_element() && n.tag_name().name() == "item").find(|n| wanted(n)).and_then(|n| n.attribute("href")).map(|href| resolve(opf_path, href))
    };
    let nav = item(&|n| n.attribute("properties").is_some_and(|p| p.split_whitespace().any(|x| x == "nav")));
    let ncx = item(&|n| n.attribute("media-type") == Some("application/x-dtbncx+xml"));
    let mut names = HashMap::new();
    if let Some(path) = nav
        && let Some(text) = zip_text(archive, &path, MAX_CONTENTS)
    {
        gather(read_nav(&text, &path, ""), &mut names);
    }
    if names.is_empty()
        && let Some(path) = ncx
        && let Some(text) = zip_text(archive, &path, MAX_CONTENTS)
    {
        gather(read_ncx(&text, &path, ""), &mut names);
    }
    names
}

// ---------------------------------------------------------------- The others

/// The parts of a file read whole each time, known by their number.
fn numbered(path: &Path, format: &str) -> Option<Vec<Part>> {
    let pieces: Vec<text::Piece> = match format {
        "FB2" => text::fb2_parts(path)?,
        "MOBI" | "AZW" | "AZW3" | "PRC" => text::mobi_parts(path)?,
        other => vec![(0.0, None, text::read(path, other)?)],
    };
    // a book that does not cut itself is cut here
    let pieces = match <[text::Piece; 1]>::try_from(pieces) {
        Ok([(_, name, text)]) => gathered(&text).into_iter().map(|(at, piece)| (at as f64 / text.len().max(1) as f64, name.clone(), piece.to_string())).collect(),
        Err(pieces) => pieces,
    };
    let mut parts: Vec<Part> = Vec::new();
    let mut name = None;
    for (n, (start, own, text)) in pieces.into_iter().enumerate() {
        name = own.or(name);
        if !text.trim().is_empty() {
            parts.push(Part { name: name.clone(), href: None, start, reach: (n as u32, n as u32 + 1), text });
        }
    }
    Some(parts)
}

/// A text cut in pieces of `GATHERED` characters or a little more, between two paragraphs: where
/// each starts (in bytes), and it.
fn gathered(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let (mut from, mut held, mut space) = (0, 0, None);
    for (at, c) in text.char_indices() {
        held += 1;
        if c.is_whitespace() {
            space = Some(at + c.len_utf8());
        }
        let end = at + c.len_utf8();
        if c == '\n' && held >= GATHERED {
            out.push((from, &text[from..end]));
            (from, held, space) = (end, 0, None);
        } else if held >= LONGEST {
            // (between two words when there are any)
            let cut = space.filter(|space| *space > from).unwrap_or(end);
            out.push((from, &text[from..cut]));
            (from, held, space) = (cut, text[cut..end].chars().count(), None);
        }
    }
    if from < text.len() {
        out.push((from, &text[from..]));
    }
    out
}

/// The pages of a PDF gathered until they hold `GATHERED` characters. A paragraph is on the page it
/// starts on.
fn pdf(pdf: &Paged) -> Option<Vec<Part>> {
    let mut parts: Vec<Part> = Vec::new();
    let mut held = usize::MAX;
    for (page, text) in pdf.paragraphs(None) {
        if held >= GATHERED && parts.last().is_none_or(|part| page >= part.reach.1 as usize) {
            parts.push(Part { name: None, href: None, start: page as f64 / pdf.pages as f64, reach: (page as u32, page as u32 + 1), text: String::new() });
            held = 0;
        }
        let part = parts.last_mut()?;
        part.reach.1 = part.reach.1.max(page as u32 + 1);
        held += text.chars().count();
        part.text.push_str(&text);
        part.text.push('\n');
    }
    parts.retain(|part| !part.text.trim().is_empty());
    Some(parts)
}

fn pdf_again(pdf: &Paged, (from, to): Reach) -> Option<String> {
    // (one page more: the last paragraph may end on it)
    let paragraphs = pdf.paragraphs(Some(from as usize..to as usize + 1));
    Some(paragraphs.into_iter().filter(|(page, _)| *page < to as usize).map(|(_, text)| text).collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("armarius-parts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn zip_of(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    const CONTAINER: (&str, &str) = ("META-INF/container.xml", r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#);

    #[test]
    fn an_epub_is_cut_in_its_chapters_named_by_its_contents() {
        let dir = scratch("epub");
        let page = |words: &str| format!("<html><head><title>x</title></head><body>{words}</body></html>");
        let opf = r#"<package><manifest>
            <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="pic" href="cover.xhtml"/>
            <item id="a" href="text/one%20a.xhtml"/><item id="b" href="text/one-b.xhtml"/><item id="n" href="text/notes.xhtml"/><item id="c" href="text/two.xhtml"/><item id="d" href="text/100%25.xhtml"/>
            </manifest><spine><itemref idref="pic"/><itemref idref="a"/><itemref idref="b"/><itemref idref="n" linear="no"/><itemref idref="c"/><itemref idref="d"/><itemref idref="gone"/></spine></package>"#;
        let nav = r##"<html xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol><li><a href="text/one%20a.xhtml">The <i>Lighthouse</i></a>
            <ol><li><a href="text/one%20a.xhtml#later">Later</a></li></ol></li></ol></nav></body></html>"##;
        let (cover, one, more, notes) = (page("<img src='c.jpg'/>"), page("<p>The keeper lit the lamp.</p>"), page("<p>He slept.</p>"), page("<p>A note.</p>"));
        let (two, last) = (page("<h2>Chapter <b>Two</b></h2><p>Morning came.</p>"), page("<h1> </h1><p>The end.</p>"));
        let files = [
            ("OEBPS/cover.xhtml", cover.as_str()),
            ("OEBPS/text/one a.xhtml", &one),
            ("OEBPS/text/one-b.xhtml", &more),
            ("OEBPS/text/notes.xhtml", &notes),
            ("OEBPS/text/two.xhtml", &two),
            ("OEBPS/text/100%.xhtml", &last),
        ];
        let mut all = vec![CONTAINER, ("OEBPS/content.opf", opf), ("OEBPS/nav.xhtml", nav)];
        all.extend(files);
        let book = dir.join("a.epub");
        zip_of(&book, &all);
        let parts = parts(&book).unwrap();
        // the cover holds no word; the second file goes on with the first chapter; the last has no
        // heading that says anything
        let named: Vec<_> = parts.iter().map(|p| (p.name.as_deref().unwrap_or(""), p.href.as_deref().unwrap(), p.reach.0)).collect();
        assert_eq!(
            named,
            [
                ("The Lighthouse", "OEBPS/text/one a.xhtml", 1),
                ("The Lighthouse", "OEBPS/text/one-b.xhtml", 2),
                ("The Lighthouse", "OEBPS/text/notes.xhtml", 3),
                ("Chapter Two", "OEBPS/text/two.xhtml", 4),
                ("Chapter Two", "OEBPS/text/100%25.xhtml", 5)
            ]
        );
        // where each starts, as the reader counts: by the size of the files before, the notes apart
        let sizes: Vec<f64> = files.iter().map(|(name, text)| if name.contains("notes") { 0.0 } else { text.len() as f64 }).collect();
        let whole: f64 = sizes.iter().sum();
        for part in &parts {
            let before: f64 = sizes[..part.reach.0 as usize].iter().sum();
            assert!((part.start - before / whole).abs() < 1e-9, "{part:?}");
        }
        // the same words as the whole text, and each part read again alone
        let text = super::super::text(&book).unwrap();
        assert_eq!(parts.iter().flat_map(|p| p.text.split_whitespace()).collect::<Vec<_>>(), text.split_whitespace().collect::<Vec<_>>());
        let again = reread(&book, &[parts[3].reach, parts[0].reach, (40, 41)]);
        assert_eq!(again, [Some(parts[3].text.clone()), Some(parts[0].text.clone()), None]);
        // an older EPUB, whose contents are an NCX
        let opf =
            r#"<package><manifest><item id="x" href="toc.ncx" media-type="application/x-dtbncx+xml"/><item id="a" href="a.html"/></manifest><spine toc="x"><itemref idref="a"/></spine></package>"#;
        let ncx = r#"<ncx><navMap><navPoint><navLabel><text>Old names</text></navLabel><content src="a.html#top"/></navPoint></navMap></ncx>"#;
        zip_of(&dir.join("b.epub"), &[CONTAINER, ("OEBPS/content.opf", opf), ("OEBPS/toc.ncx", ncx), ("OEBPS/a.html", &one)]);
        assert_eq!(super::parts(&dir.join("b.epub")).unwrap()[0].name.as_deref(), Some("Old names"));
        // a file that is no book, and one that is not there
        std::fs::write(dir.join("c.epub"), "not a zip").unwrap();
        assert_eq!(super::parts(&dir.join("c.epub")), None);
        assert_eq!(super::parts(&dir.join("missing.epub")), None);
        assert_eq!(reread(&dir.join("missing.epub"), &[(0, 1)]), [None]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_fictionbook_is_cut_at_its_titled_sections() {
        let dir = scratch("fb2");
        let xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?><FictionBook><description><title-info/></description><body><epigraph><p>Before.</p></epigraph>
            <section><title><p>Part One</p></title><section><title><p>Chapter</p><p>First</p></title><p>The lamp.</p><section><p>A scene.</p></section></section>
            <section id=\"x\"><title><p>Second</p></title><p>The sea.</p></section></section></body><binary id=\"c\">QUJD</binary></FictionBook>";
        std::fs::write(dir.join("a.fb2"), xml).unwrap();
        let parts = parts(&dir.join("a.fb2")).unwrap();
        let named: Vec<(Option<&str>, String)> = parts.iter().map(|p| (p.name.as_deref(), p.text.split_whitespace().collect::<Vec<_>>().join(" "))).collect();
        assert_eq!(
            named,
            [(None, "Before.".to_string()), (Some("Part One"), "Part One".into()), (Some("Chapter First"), "Chapter First The lamp. A scene.".into()), (Some("Second"), "Second The sea.".into())]
        );
        assert!(parts.windows(2).all(|two| two[0].start < two[1].start) && parts[0].start == 0.0);
        assert_eq!(reread(&dir.join("a.fb2"), &[parts[3].reach]), [Some(parts[3].text.clone())]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_kindle_file_is_cut_in_its_pages() {
        let dir = scratch("kindle");
        // a book of the new format, as the converter writes it: its styles, in the same text, are not
        // words of it
        let mut book = crate::convert::book::Book::default();
        book.meta.title = "The Lamp".into();
        book.add("style.css", "text/css", b"p { margin: 0 } /* stylesheetword */".to_vec());
        for (n, words) in ["<h1>One</h1><p>The keeper.</p>", "<h1>Two</h1><p>The sea.</p>", "<p>Still the sea.</p>"].iter().enumerate() {
            let page = format!(
                r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>x</title><link rel="stylesheet" type="text/css" href="style.css"/></head><body>{words}</body></html>"#
            );
            let href = book.add(&format!("p{n}.xhtml"), "application/xhtml+xml", page.into_bytes());
            book.spine.push(href);
        }
        crate::convert::kf8::write(&book, &dir.join("a.azw3")).unwrap();
        let cut = parts(&dir.join("a.azw3")).unwrap();
        let named: Vec<(Option<&str>, String)> = cut.iter().map(|p| (p.name.as_deref(), p.text.split_whitespace().collect::<Vec<_>>().join(" "))).collect();
        assert_eq!(named, [(Some("One"), "One The keeper.".to_string()), (Some("Two"), "Two The sea.".into()), (Some("Two"), "Still the sea.".into())]);
        assert_eq!(reread(&dir.join("a.azw3"), &[cut[1].reach]), [Some(cut[1].text.clone())]);
        // a line ended by a mark that has a class
        let page =
            r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>x</title></head><body><p>THE BLAST OF LASERS<br class="calibre1"/>FILLS EVERY PAGE</p></body></html>"#;
        let mut book = crate::convert::book::Book::default();
        book.meta.title = "Lasers".into();
        let href = book.add("p.xhtml", "application/xhtml+xml", page.as_bytes().to_vec());
        book.spine.push(href);
        crate::convert::kf8::write(&book, &dir.join("b.azw3")).unwrap();
        assert_eq!(parts(&dir.join("b.azw3")).unwrap()[0].text.split_whitespace().collect::<Vec<_>>().join(" "), "THE BLAST OF LASERS FILLS EVERY PAGE");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_text_that_is_not_cut_is_cut_between_two_paragraphs() {
        let paragraph = format!("{}\n", "word ".repeat(100));
        let text = paragraph.repeat(100);
        let cut = gathered(&text);
        assert_eq!(cut.len(), 3);
        assert!(cut.iter().all(|(at, piece)| text[*at..].starts_with(piece) && piece.ends_with('\n')));
        assert_eq!(cut.iter().map(|(_, piece)| *piece).collect::<String>(), text);
        // no end of a line: between two words; no space either: anywhere, never in a character
        let spaced = "word ".repeat(30_000);
        assert!(gathered(&spaced).iter().all(|(_, piece)| piece.ends_with(' ')));
        let whole = "海".repeat(100_000);
        let cut = gathered(&whole);
        assert_eq!((cut.len(), cut.iter().map(|(_, piece)| piece.len()).sum::<usize>()), (3, whole.len()));
        assert!(gathered("").is_empty());

        let dir = scratch("txt");
        std::fs::write(dir.join("a.txt"), &text).unwrap();
        let parts = parts(&dir.join("a.txt")).unwrap();
        assert_eq!(parts.len(), 3);
        assert!(parts[0].start == 0.0 && (parts[1].start - 0.4).abs() < 0.02 && parts[1].href.is_none() && parts[1].name.is_none(), "{}", parts[1].start);
        assert_eq!(reread(&dir.join("a.txt"), &[parts[2].reach]), [Some(parts[2].text.clone())]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_pdf_is_cut_between_two_pages() {
        use crate::convert::pdf::tests::{lines, picture_pdf};
        let dir = scratch("pdf");
        // forty pages of some 2,000 characters, each with a word of its own; a paragraph ends in
        // the middle of each, and the next one runs on to the page after
        let word = |n: usize| format!("Page{}{}x", char::from(b'a' + n as u8 / 26), char::from(b'a' + n as u8 % 26));
        let half = |n: usize, from: f32| lines(&word(n), from, 19, false);
        let pages: Vec<String> = (0..40).map(|n| half(n, 720.0).replace("ET ", &format!("(So said {}.) ' ET ", word(n))) + &half(n, 380.0)).collect();
        std::fs::write(dir.join("a.pdf"), picture_pdf(&pages, &[])).unwrap();
        let cut = parts(&dir.join("a.pdf")).unwrap();
        assert!(cut.len() >= 3, "{}: {:.300}", cut.len(), cut[0].text);
        assert_eq!((cut[0].start, cut[0].reach.0, cut.last().unwrap().reach.1), (0.0, 0, 40));
        for part in &cut {
            assert!(part.start == f64::from(part.reach.0) / 40.0 && part.href.is_none() && part.text.chars().count() < 30_000, "{:?}", part.reach);
        }
        // no word is lost, and a part is found again from its own pages alone
        let held = |text: &str| (0..40).filter(|n| text.contains(&word(*n))).collect::<Vec<_>>();
        let every: std::collections::BTreeSet<usize> = cut.iter().flat_map(|part| held(&part.text)).collect();
        assert!(every.into_iter().eq(0..40));
        let again = reread(&dir.join("a.pdf"), &[cut[1].reach])[0].clone().unwrap();
        assert_eq!(held(&again), held(&cut[1].text));
        assert!(held(&again).len() < 20);
        // a page of a picture alone gives nothing
        std::fs::write(dir.join("b.pdf"), picture_pdf(&[String::new()], &[])).unwrap();
        assert_eq!(parts(&dir.join("b.pdf")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
