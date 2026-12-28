//! A PDF read into a `Book`, its text flowing again, so that it can be written as an EPUB.
//!
//! The PDF is read by pdfboss (MIT or Apache 2.0, pure Rust): it decodes the fonts, their
//! encodings and ToUnicode maps, and gives each run of text with its place on the page, its size
//! and its font. `layout.rs` makes lines, paragraphs and headings of them; here the book is put
//! together: its details from the Info dictionary and the XMP packet, one page of XHTML per
//! chapter (cut where the PDF's bookmarks point, else at the headings found), the table of
//! contents from the bookmarks or the headings, and the picture of the first page as cover when
//! it is a plain JPEG.
//!
//! A PDF that is only pictures (a scan without text, a comic, a picture book) has no text to
//! flow: it is refused with `convertPdfNoText`, and can be made into a CBZ instead (`cbz.rs`). One
//! that needs a password is refused with `convertDrm`.
//!
//! The pictures inside the text (figures, illustrations, photos) are kept, each between the
//! paragraphs around it on its page; `pictures.rs` says which are kept (not ornaments, nor the
//! scan behind recognised text, nor decorations repeated from page to page) and how.

pub mod cbz;
mod draw;
pub mod layout;
pub mod pictures;

use super::book::{Book, Meta, Toc, XHTML, escape};
use crate::error::{AppError, AppResult};
use layout::{Block, Flow, Kind};
use pdfboss_core::{Destination, DestinationPage, Document, Fit, ObjRef, Object};
use pdfboss_text::{ArtifactKind, ReadingOrder};
use std::collections::HashMap;
use std::path::Path;

const STYLE_HREF: &str = "styles/pdf.css";
/// The size past which a chapter's page is cut in two at a paragraph: e-readers turn the pages
/// of smaller files faster.
const PAGE_BYTES: usize = 200_000;

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::new("convertFailed", e)
}

/// Reads a PDF into a book.
pub fn read(path: &Path) -> AppResult<Book> {
    let data = std::fs::read(path)?;
    let pdf_len = data.len();
    let doc = match Document::load(data) {
        Ok(doc) => doc,
        Err(pdfboss_core::Error::Encrypted) => return Err(AppError::new("convertDrm", "")),
        Err(e) => return Err(failed(e)),
    };
    if doc.is_locked() {
        return Err(AppError::new("convertDrm", ""));
    }
    if doc.page_count() == 0 {
        return Err(failed("the PDF has no pages"));
    }
    let pages = pages_text(&doc);
    if !has_text(&doc, &pages) {
        return Err(AppError::new("convertPdfNoText", ""));
    }

    let mut meta = details(&doc);
    let mut flow = reflow(&meta, &pages);
    if flow.blocks.is_empty() {
        return Err(AppError::new("convertPdfNoText", ""));
    }
    if meta.language.is_none() {
        meta.language = guess_language(&flow);
    }
    if meta.title.is_empty() {
        meta.title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    }

    let mut book = Book { meta, ..Book::default() };
    if let Some(cover) = cover(&doc) {
        book.cover = Some(book.add("images/cover.jpg", "image/jpeg", cover));
    }
    let found = pictures::find(&doc, &pages, pdf_len);
    pictures::place(&mut book, &mut flow, found);
    let marks = outline_marks(&doc, &flow, &pages);
    write_pages(&mut book, &flow, marks);
    Ok(book)
}

/// The most text `text` gives.
const TEXT_BYTES: usize = 20 << 20;

/// The text of a PDF, a line for each paragraph (headings included), without building a book: no
/// pictures decoded, no XHTML. None when the file is not a PDF, needs a password, or has no text
/// (a scan, a comic). Used to find a book's ISBN and language and to compare books' texts.
pub fn text(path: &Path) -> Option<String> {
    let doc = Document::open(path).ok()?;
    if doc.is_locked() || doc.page_count() == 0 {
        return None;
    }
    let pages = pages_text(&doc);
    if !has_text(&doc, &pages) {
        return None;
    }
    let out = lines_of(&reflow(&details(&doc), &pages), TEXT_BYTES);
    (!out.is_empty()).then_some(out)
}

/// A PDF whose text is read by its paragraphs, each with the page it starts on: for the index of
/// the library's text. On the calling thread alone, where `text` takes all the processor's cores.
pub struct Paged {
    doc: Document,
    pub pages: usize,
}

impl Paged {
    /// None for what is not a PDF, or needs a password.
    pub fn of(data: Vec<u8>) -> Option<Paged> {
        let doc = Document::load(data).ok()?;
        let pages = doc.page_count();
        (!doc.is_locked() && pages > 0).then_some(Paged { doc, pages })
    }

    /// The page each starts on (from 0), and its text: `text`, of these pages alone when they are
    /// given (their running heads are then told by fewer pages, and may stay). Nothing for what
    /// `text` gives nothing for.
    pub fn paragraphs(&self, only: Option<std::ops::Range<usize>>) -> Vec<(usize, String)> {
        let some = only.map_or(0..self.pages, |only| only.start.min(self.pages)..only.end.min(self.pages));
        let first = some.start;
        let pages: Vec<layout::Page> = some.map(|n| self.doc.page(n).map(|page| page_text(&self.doc, &page)).unwrap_or_default()).collect();
        if pages.len() == self.pages && !has_text(&self.doc, &pages) {
            return Vec::new();
        }
        let mut left = TEXT_BYTES;
        reflow(&details(&self.doc), &pages)
            .blocks
            .into_iter()
            .map(|block| (first + block.page, block.text))
            .take_while(|(_, text)| {
                let room = text.len() < left;
                left = left.saturating_sub(text.len() + 1);
                room
            })
            .collect()
    }
}

/// Pages `beginning` reads at most: a title page, a copyright page, a table of contents, and words
/// enough to tell a book from a comic.
const FRONT_PAGES: usize = 40;
/// Pages it reads at least.
const FEWEST_PAGES: usize = 12;

/// The first words of a PDF, as `text` gives them, `most` bytes at most, and the language it says
/// it is in: from its first pages, the parts of the file that hold them read alone. Only a file
/// whose table of its parts is damaged is read whole. One PDF at a time, whoever asks.
pub fn beginning(path: &Path, most: usize) -> Option<(String, Option<String>)> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let front = std::thread::scope(|scope| {
        // (a thread of its own: whoever asks may be on one that waits for something else already)
        let reading = scope.spawn(|| {
            let runtime = tokio::runtime::Builder::new_current_thread().build().map_err(|_| ())?;
            runtime.block_on(front(path, most))
        });
        reading.join().unwrap_or(Err(()))
    });
    front.unwrap_or_else(|()| {
        let mut text = text(path)?;
        text.truncate(text.floor_char_boundary(most));
        Some((text, details_of(path).and_then(|(meta, _)| meta.language)))
    })
}

/// A document open by its parts, and the bytes taken from its file since: it keeps all it has read,
/// the pictures of a page too.
struct Parts {
    doc: pdfboss_aio::AsyncDocument,
    taken: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl Parts {
    /// What it may keep before it is opened again.
    const KEPT: u64 = 8 << 20;

    /// `Ok(None)`: a password is asked. `Err`: its parts cannot be found.
    async fn open(path: &Path) -> Result<Option<Parts>, ()> {
        use pdfboss_aio::{AsyncDocument, CachedBackend, Error, FileBackend};
        use std::sync::atomic::Ordering::Relaxed;
        let taken = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let count = taken.clone();
        let file = CachedBackend::with_capacity(FileBackend::open(path).await.map_err(|_| ())?, 64 << 10, 4 << 20).on_fetch(move |_, length| {
            count.fetch_add(length, Relaxed);
        });
        match AsyncDocument::with_backend(file).await {
            Ok(doc) if doc.page_count() > 0 => {
                // (opening takes what it takes, each time)
                taken.store(0, Relaxed);
                Ok(Some(Parts { doc, taken }))
            }
            Err(Error::Core(pdfboss_core::Error::Encrypted)) => Ok(None),
            _ => Err(()),
        }
    }

    fn full(&self) -> bool {
        self.taken.load(std::sync::atomic::Ordering::Relaxed) > Parts::KEPT
    }
}

/// `beginning`, from the parts of the file; `Err` when they cannot be found.
async fn front(path: &Path, most: usize) -> Result<Option<(String, Option<String>)>, ()> {
    let Some(mut parts) = Parts::open(path).await? else { return Ok(None) };
    let hidden = parts.doc.oc_state().await;
    let (mut pages, mut pictured) = (Vec::new(), 0);
    let mut found = 0;
    for n in 0..parts.doc.page_count().min(FRONT_PAGES) {
        if n >= FEWEST_PAGES && found > most / 4 {
            break;
        }
        if parts.full() {
            parts = Parts::open(path).await?.ok_or(())?;
        }
        let doc = &parts.doc;
        let Ok(page) = doc.page(n) else { continue };
        let spans = pdfboss_text::extract_spans_with(doc.clone(), &page, hidden.as_ref(), None, ReadingOrder::Content).await.unwrap_or_default();
        pictured += usize::from(covered(&page, &pdfboss_text::placed_images_with(doc.clone(), &page, hidden.as_ref()).await.unwrap_or_default()));
        let page = page_of(&page, spans);
        found += letters(&page);
        pages.push(page);
    }
    if !is_text(&pages, || pictured) {
        return Ok(None);
    }
    let doc = &parts.doc;
    let info = doc.metadata().await.map_err(|_| ())?;
    let meta = Meta { title: info.title.unwrap_or_default(), authors: info.author.map(|a| split_authors(&a)).unwrap_or_default(), ..Meta::default() };
    let mut text = lines_of(&reflow(&meta, &pages), usize::MAX);
    text.truncate(text.floor_char_boundary(most));
    let language = doc.language().await.map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && l.len() <= 35 && l.to_lowercase() != "x-unknown");
    Ok((!text.is_empty()).then_some((text, language)))
}

/// The text of the paragraphs, a line for each, `most` bytes at most.
fn lines_of(flow: &Flow, most: usize) -> String {
    let mut out = String::new();
    for block in &flow.blocks {
        if out.len() + block.text.len() + 1 > most {
            break;
        }
        out.push_str(&block.text);
        out.push('\n');
    }
    out
}

/// The text of every page, read on all the processor's cores.
fn pages_text(doc: &Document) -> Vec<layout::Page> {
    pdfboss_core::map_pages(doc, |doc, page| Ok(page_text(doc, page))).into_iter().map(|p| p.unwrap_or_default()).collect()
}

/// The text of the pages made into paragraphs and headings; the book's title and authors, as its
/// details say them, tell running heads.
fn reflow(meta: &Meta, pages: &[layout::Page]) -> Flow {
    let mut names: Vec<String> = meta.authors.clone();
    names.push(meta.title.clone());
    layout::reflow(pages, &names)
}

/// What a PDF says about itself (its Info dictionary and XMP packet), and the picture of its
/// first page when that is its cover, read without the text of its pages. None when the file
/// is not a PDF or needs a password.
pub fn details_of(path: &Path) -> Option<(Meta, Option<Vec<u8>>)> {
    let doc = Document::open(path).ok()?;
    if doc.is_locked() {
        return None;
    }
    Some((details(&doc), cover(&doc)))
}

// ------------------------------------------------------------------ reading the pages

/// The runs of text of a page, upright, measured from its top left corner. Running heads and
/// page numbers a tagged PDF marks as such are left out here already.
fn page_text(doc: &Document, page: &pdfboss_core::Page) -> layout::Page {
    page_of(page, pdfboss_text::extract_spans(doc, page, ReadingOrder::Content).unwrap_or_default())
}

fn page_of(page: &pdfboss_core::Page, spans: Vec<pdfboss_text::TextSpan>) -> layout::Page {
    let crop = page.crop_box;
    let (width, height) = (crop.x1 - crop.x0, crop.y1 - crop.y0);
    let runs = spans
        .into_iter()
        .filter(|s| s.rotate == 0 && !s.vertical && s.artifact.as_ref().is_none_or(|a| a.kind != ArtifactKind::Pagination))
        // the baseline already raised or lowered by the text rise of a superscript
        .map(|s| {
            let (bold, italic) = style_of(&s.font_name);
            layout::Run { x: s.x - crop.x0, end_x: s.end_x - crop.x0, y: crop.y1 - s.y, size: s.size, bold: s.bold || bold, italic: s.italic || italic, text: s.text }
        })
        .collect();
    layout::Page { width, height, runs }
}

/// Bold and italic as a font's name says them ("Minion-BoldIt", "Arial,BoldItalic",
/// "TimesNewRomanPS-BI"), for the fonts whose descriptor does not.
fn style_of(font: &str) -> (bool, bool) {
    // the name without its subset prefix ("ABCDEF+")
    let name = font.split_once('+').filter(|(prefix, _)| prefix.len() == 6).map_or(font, |(_, rest)| rest);
    let lower = name.to_lowercase();
    let style = lower.rsplit_once(['-', ',']).map_or("", |(_, s)| s);
    let italic = lower.contains("italic") || lower.contains("oblique") || lower.contains("kursiv") || ["it", "bi", "boldit", "ital", "i"].contains(&style) || style.ends_with("it");
    let bold = ["bold", "black", "heavy", "semibold", "demibold", "demi"].iter().any(|w| lower.contains(w)) || ["bd", "b", "bi", "bdit"].contains(&style);
    (bold, italic)
}

fn letters(page: &layout::Page) -> usize {
    page.runs.iter().map(|r| r.text.chars().filter(|c| c.is_alphanumeric()).count()).sum()
}

/// Whether the PDF has text to flow: not a scan without text, nor pages of pictures with a few
/// words on them (a comic's bubbles, a picture book).
fn has_text(doc: &Document, pages: &[layout::Page]) -> bool {
    is_text(pages, || {
        let pictured = pdfboss_core::map_pages(doc, |doc, page| Ok(covered(page, &pdfboss_text::placed_images(doc, page).unwrap_or_default())));
        pictured.into_iter().filter(|p| matches!(p, Ok(true))).count()
    })
}

/// Whether pictures cover a good part of the page.
fn covered(page: &pdfboss_core::Page, images: &[pdfboss_text::PlacedImage]) -> bool {
    let area = (page.crop_box.x1 - page.crop_box.x0) * (page.crop_box.y1 - page.crop_box.y0);
    let covered: f32 = images.iter().filter(|i| !i.stencil).map(|i| (i.bbox.x1 - i.bbox.x0).abs() * (i.bbox.y1 - i.bbox.y0).abs()).sum();
    area > 0.0 && covered >= 0.4 * area
}

/// `has_text`, of these pages; `pictured` counts those pictures cover, asked only when their words
/// do not say enough.
fn is_text(pages: &[layout::Page], pictured: impl FnOnce() -> usize) -> bool {
    let counts: Vec<usize> = pages.iter().map(letters).collect();
    let total: usize = counts.iter().sum();
    if total < 200 || total < 40 * pages.len() {
        return false;
    }
    // a book of text has a full page's worth of words on most of its pages
    let mut sorted = counts.clone();
    sorted.sort_unstable();
    let median = sorted[sorted.len() / 2];
    if median >= 900 {
        return true;
    }
    // little text on each page: pictures on most of them make it a comic or a picture book
    pictured() * 2 < pages.len()
}

// ------------------------------------------------------------------ details

/// The book's details: the Info dictionary, completed by the XMP packet.
fn details(doc: &Document) -> Meta {
    let info = doc.metadata();
    let xmp = xmp(doc).unwrap_or_default();
    let usable = |t: &Option<String>| t.as_ref().map(|t| t.trim().to_string()).filter(|t| !t.is_empty() && !junk_title(t));
    let title = usable(&info.title).or_else(|| usable(&xmp.title)).unwrap_or_default();
    let mut authors: Vec<String> = match usable(&info.author) {
        Some(a) => split_authors(&a),
        None => xmp.authors.clone(),
    };
    authors.retain(|a| !a.is_empty() && !junk_title(a));
    let language = doc.language().or(xmp.language).map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && l.len() <= 35 && l.to_lowercase() != "x-unknown");
    let mut tags: Vec<String> = info.keywords.map(|k| k.split([',', ';']).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect()).unwrap_or_default();
    if tags.is_empty() {
        tags = xmp.subjects;
    }
    // the subject is a summary, or a genre in a few words ("Fantasy Fiction"): that is a tag
    let mut description = usable(&info.subject).or(xmp.description);
    if let Some(genre) = description.take_if(|s| s.split_whitespace().count() <= 4 && !s.contains(['.', '!', '?']))
        && !tags.contains(&genre)
    {
        tags.push(genre);
    }
    Meta { title, authors, language, publisher: xmp.publisher, published: xmp.published, isbn: xmp.isbn, description, series: xmp.series, tags, ..Meta::default() }
}

/// A title a program left: a file's name, "Untitled", "Microsoft Word - …", or the first
/// sentence of the text (a word processor's guess).
fn junk_title(t: &str) -> bool {
    let lower = t.to_lowercase();
    ["untitled", "sans titre", "unknown", "inconnu", "anonymous"].contains(&lower.as_str())
        || t.chars().count() > 100
        || lower.starts_with("microsoft word")
        || [".doc", ".docx", ".pdf", ".indd", ".qxd", ".rtf", ".txt", ".odt", ".tex", ".dvi", ".ps"].iter().any(|e| lower.ends_with(e))
}

fn split_authors(a: &str) -> Vec<String> {
    let parts: Vec<&str> = if a.contains(';') {
        a.split(';').collect()
    } else if a.contains(" & ") {
        a.split(" & ").collect()
    } else if a.contains(" and ") {
        a.split(" and ").collect()
    } else {
        vec![a]
    };
    parts.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

#[derive(Default)]
struct Xmp {
    title: Option<String>,
    authors: Vec<String>,
    language: Option<String>,
    publisher: Option<String>,
    description: Option<String>,
    /// `dc:date`, where calibre writes the date the book was published.
    published: Option<String>,
    subjects: Vec<String>,
    isbn: Option<String>,
    /// calibre's own series, with its number (none when it writes none).
    series: Option<(String, Option<f64>)>,
}

/// The Dublin Core details of the XMP packet in the catalog's `/Metadata`.
fn xmp(doc: &Document) -> Option<Xmp> {
    let root = doc.resolve(doc.xref().trailer.get("Root")?).ok()?;
    let stream = doc.resolve(root.as_dict()?.get("Metadata")?).ok()?;
    let data = doc.stream_data(stream.as_stream()?).ok()?;
    parse_xmp(&String::from_utf8_lossy(&data))
}

fn parse_xmp(text: &str) -> Option<Xmp> {
    let start = text.find("<x:xmpmeta").or_else(|| text.find("<rdf:RDF"))?;
    let end = text.rfind("</x:xmpmeta>").map(|e| e + "</x:xmpmeta>".len()).or_else(|| text.rfind("</rdf:RDF>").map(|e| e + "</rdf:RDF>".len()))?;
    let doc = roxmltree::Document::parse(text.get(start..end)?).ok()?;
    const DC: &str = "http://purl.org/dc/elements/1.1/";
    let items = |name: &str| -> Vec<String> {
        doc.descendants()
            .filter(|n| n.tag_name().namespace() == Some(DC) && n.tag_name().name() == name)
            .flat_map(|n| {
                let li: Vec<String> = n.descendants().filter(|c| c.tag_name().name() == "li").filter_map(|c| c.text()).map(|t| t.trim().to_string()).collect();
                if li.is_empty() { n.text().map(|t| vec![t.trim().to_string()]).unwrap_or_default() } else { li }
            })
            .filter(|t| !t.is_empty())
            .collect()
    };
    // the ISBN: `prism:isbn`, `pdfx:ISBN`…, or an identifier, `xmp:Identifier` (where calibre
    // writes it, its scheme beside it) or `dc:identifier`
    let isbn = doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case("isbn"))
        .chain(doc.descendants().filter(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case("identifier")).flat_map(|n| n.descendants()))
        .filter_map(|n| n.text())
        .find_map(|t| {
            let t = t.trim();
            let lower = t.to_lowercase();
            let number = lower.strip_prefix("urn:isbn:").or_else(|| lower.strip_prefix("isbn:")).unwrap_or(&lower).trim();
            // only a number: the digits of a uuid are not an ISBN
            number.chars().all(|c| c.is_ascii_digit() || matches!(c, 'x' | '-' | ' ')).then(|| super::mobi::check_isbn(number)).flatten()
        });
    // calibre's series: <calibre:series><rdf:value>…</rdf:value><calibreSI:series_index>…
    const CALIBRE: &str = "http://calibre-ebook.com/xmp-namespace";
    let series = doc.descendants().find(|n| n.tag_name().namespace() == Some(CALIBRE) && n.tag_name().name() == "series").and_then(|n| {
        let name = n.descendants().find(|c| c.tag_name().name() == "value").and_then(|c| c.text()).map(str::trim).filter(|t| !t.is_empty())?;
        let index = n.descendants().find(|c| c.tag_name().name() == "series_index").and_then(|c| c.text()).and_then(|t| t.trim().parse::<f64>().ok()).filter(|i| i.is_finite() && *i >= 0.0);
        Some((name.to_string(), index))
    });
    Some(Xmp {
        title: items("title").into_iter().next(),
        authors: items("creator"),
        language: items("language").into_iter().next(),
        publisher: items("publisher").into_iter().next(),
        description: items("description").into_iter().next(),
        published: items("date").into_iter().next(),
        subjects: items("subject"),
        isbn,
        series,
    })
}

/// The language of the text, from its commonest small words, when the PDF does not say it.
fn guess_language(flow: &Flow) -> Option<String> {
    const WORDS: [(&str, [&str; 8]); 5] = [
        ("en", ["the", "and", "of", "to", "was", "he", "that", "it"]),
        ("fr", ["le", "la", "les", "et", "des", "est", "il", "une"]),
        ("de", ["der", "die", "und", "das", "nicht", "ist", "ein", "sie"]),
        ("es", ["el", "los", "las", "y", "que", "del", "una", "por"]),
        ("it", ["il", "che", "di", "della", "una", "non", "per", "gli"]),
    ];
    let mut counts = [0usize; 5];
    let mut seen = 0;
    for block in flow.blocks.iter().take(400) {
        for word in block.text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
            let w = word.to_lowercase();
            seen += 1;
            for (k, (_, list)) in WORDS.iter().enumerate() {
                if list.contains(&w.as_str()) {
                    counts[k] += 1;
                }
            }
        }
    }
    let (best, n) = counts.iter().enumerate().max_by_key(|&(_, n)| *n)?;
    (seen >= 50 && *n * 20 >= seen).then(|| WORDS[best].0.to_string())
}

// ------------------------------------------------------------------ cover

/// The picture of the first page, when it fills most of the page and is a JPEG as it is.
fn cover(doc: &Document) -> Option<Vec<u8>> {
    let page = doc.page(0).ok()?;
    let area = (page.crop_box.x1 - page.crop_box.x0) * (page.crop_box.y1 - page.crop_box.y0);
    let placed = pdfboss_text::placed_images(doc, &page).ok()?;
    let biggest = placed.iter().filter(|i| !i.stencil && !i.inline).max_by(|a, b| {
        let area = |i: &&pdfboss_text::PlacedImage| (i.bbox.x1 - i.bbox.x0).abs() * (i.bbox.y1 - i.bbox.y0).abs();
        area(a).total_cmp(&area(b))
    })?;
    if (biggest.bbox.x1 - biggest.bbox.x0).abs() * (biggest.bbox.y1 - biggest.bbox.y0).abs() < 0.5 * area {
        return None;
    }
    let xobjects = doc.resolve(page.resources.get("XObject")?).ok()?;
    for (_, value) in xobjects.as_dict()?.iter() {
        let Ok(object) = doc.resolve(value) else { continue };
        let Some(stream) = object.as_stream() else { continue };
        let dict = &stream.dict;
        let is_image = dict.get_name("Subtype").is_some_and(|n| n.0 == "Image");
        let size_matches = dict.get_int("Width") == Some(biggest.width as i64) && dict.get_int("Height") == Some(biggest.height as i64);
        let filters: Vec<String> = match dict.get("Filter") {
            Some(Object::Name(n)) => vec![n.0.clone()],
            Some(Object::Array(a)) => a.iter().filter_map(|f| f.as_name().map(|n| n.0.clone())).collect(),
            _ => Vec::new(),
        };
        // a JPEG in a colour space a reader shows as it is
        let plain_colours = match dict.get("ColorSpace") {
            Some(Object::Name(n)) => matches!(n.0.as_str(), "DeviceRGB" | "DeviceGray"),
            Some(Object::Ref(_)) | Some(Object::Array(_)) => {
                // an ICC profile around RGB or grey is fine; CMYK JPEGs show inverted in many readers
                dict.get("ColorSpace").and_then(|c| doc.resolve(c).ok()).and_then(|c| c.as_array().map(|a| a.to_vec())).is_some_and(|a| {
                    a.first().and_then(|n| n.as_name()).is_some_and(|n| n.0 == "ICCBased")
                        && a.get(1).and_then(|p| doc.resolve(p).ok()).and_then(|p| p.as_stream().and_then(|s| s.dict.get_int("N"))).is_some_and(|n| n == 1 || n == 3)
                })
            }
            _ => false,
        };
        if is_image && size_matches && filters.last().is_some_and(|f| f == "DCTDecode" || f == "DCT") && plain_colours {
            let data = doc.stream_data(stream).ok()?;
            return data.starts_with(&[0xFF, 0xD8, 0xFF]).then_some(data);
        }
    }
    None
}

// ------------------------------------------------------------------ bookmarks

/// A bookmark of the PDF, placed in the reflowed text: the block it points to.
struct Mark {
    title: String,
    block: usize,
    depth: usize,
}

/// The PDF's bookmarks, in order, each with the block it points to. Empty when the PDF has none
/// or when they do not point to at least two places of the text.
fn outline_marks(doc: &Document, flow: &Flow, pages: &[layout::Page]) -> Vec<Mark> {
    let outline = doc.outline();
    if outline.is_empty() {
        return Vec::new();
    }
    let refs: HashMap<ObjRef, usize> = (0..doc.page_count()).filter_map(|i| Some((doc.page(i).ok()?.object_ref()?, i))).collect();
    let crops: Vec<(f32, f32)> = (0..doc.page_count()).map(|i| doc.page(i).map(|p| (p.crop_box.y1, p.crop_box.y0)).unwrap_or((0.0, 0.0))).collect();
    let place = |dest: &Destination| -> Option<(usize, f32)> {
        let page = match dest.page {
            DestinationPage::Object(r) => *refs.get(&r)?,
            DestinationPage::Number(n) => n as usize,
        };
        let top = match dest.fit {
            Fit::Xyz { top, .. } | Fit::FitH { top } | Fit::FitBH { top } => top,
            Fit::FitR { top, .. } => Some(top),
            _ => None,
        };
        let (crop_top, crop_bottom) = *crops.get(page)?;
        // from the top of the page, down; a top above the page is its top
        let y = top.map_or(0.0, |t| (crop_top - t.clamp(crop_bottom, crop_top)).max(0.0));
        (page < pages.len()).then_some((page, y))
    };
    fn walk(items: &[pdfboss_core::outline::OutlineItem], depth: usize, out: &mut Vec<(String, Option<Destination>, usize)>) {
        for item in items {
            out.push((item.title.trim().to_string(), item.destination, depth));
            walk(&item.children, depth + 1, out);
        }
    }
    let mut flat = Vec::new();
    walk(&outline, 0, &mut flat);
    let mut marks = Vec::new();
    for (title, dest, depth) in flat {
        let Some((page, y)) = dest.as_ref().and_then(place) else { continue };
        // the first block at or below the place pointed to (a little above it allowed)
        let Some(block) = flow.blocks.iter().position(|b| b.page > page || (b.page == page && b.y >= y - 4.0)) else { continue };
        if title.is_empty() {
            continue;
        }
        marks.push(Mark { title, block, depth });
    }
    let mut places: Vec<usize> = marks.iter().map(|m| m.block).collect();
    places.dedup();
    if places.len() < 2 {
        return Vec::new();
    }
    marks
}

// ------------------------------------------------------------------ the book's pages

fn block_html(b: &Block) -> String {
    match b.kind {
        Kind::Heading(level) => format!("<h{level}>{}</h{level}>\n", b.html),
        Kind::Para if b.spaced => format!("<p class=\"space\">{}</p>\n", b.html),
        Kind::Para => format!("<p>{}</p>\n", b.html),
        Kind::Center => format!("<p class=\"center\">{}</p>\n", b.html),
        Kind::Note => format!("<p class=\"note\">{}</p>\n", b.html),
        Kind::Picture => format!("<div class=\"figure\">{}</div>\n", b.html),
    }
}

fn style(indented: bool) -> String {
    let paragraphs = if indented {
        "p { margin: 0; text-indent: 1.5em; text-align: justify; }\nh1 + p, h2 + p, p.space { text-indent: 0; }\np.space { margin-top: 1em; }\n"
    } else {
        "p { margin: 0 0 0.6em 0; text-indent: 0; text-align: justify; }\np.space { margin-top: 1.2em; }\n"
    };
    format!(
        "{paragraphs}p.center {{ text-align: center; text-indent: 0; margin: 0.6em 0; }}\np.note {{ font-size: 0.85em; text-indent: 0; margin: 0.4em 0; }}\nh1 {{ text-align: center; font-size: 1.5em; margin: 2em 0 1em 0; }}\nh2 {{ text-align: center; font-size: 1.2em; margin: 1.5em 0 0.8em 0; }}\nsup {{ font-size: 0.7em; line-height: 0; }}\ndiv.figure {{ text-align: center; text-indent: 0; margin: 1em 0; page-break-inside: avoid; }}\ndiv.figure img {{ max-width: 100%; height: auto; }}\n"
    )
}

fn page_xhtml(title: &str, lang: Option<&str>, body: &str) -> Vec<u8> {
    let lang = lang.map(|l| format!(" xml:lang=\"{0}\" lang=\"{0}\"", escape(l))).unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<html xmlns=\"http://www.w3.org/1999/xhtml\"{lang}>\n<head>\n<meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\"/>\n<title>{}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"../{STYLE_HREF}\"/>\n</head>\n<body>\n{body}</body>\n</html>\n",
        escape(title)
    )
    .into_bytes()
}

/// Cuts the text into chapters (at the bookmarks, else at the headings of the first level),
/// writes a page for each and the table of contents.
fn write_pages(book: &mut Book, flow: &Flow, marks: Vec<Mark>) {
    book.add(STYLE_HREF, "text/css", style(flow.indented).into_bytes());
    let blocks = &flow.blocks;
    // the entries of the table of contents: (title, block, depth)
    let entries: Vec<(String, usize, usize)> = if marks.is_empty() {
        let mut entries = Vec::new();
        let has_two = blocks.iter().any(|b| b.kind == Kind::Heading(2));
        for (i, b) in blocks.iter().enumerate() {
            match b.kind {
                Kind::Heading(1) => entries.push((b.text.clone(), i, 0)),
                Kind::Heading(2) if has_two => entries.push((b.text.clone(), i, 1)),
                _ => {}
            }
        }
        entries
    } else {
        marks.into_iter().map(|m| (m.title, m.block, m.depth)).collect()
    };
    // a chapter starts with the pictures above its heading, when they open its page
    let pulled = |start: usize| {
        let page = blocks.get(start).map_or(usize::MAX, |b| b.page);
        let mut first = start;
        while first > 0 && blocks[first - 1].kind == Kind::Picture && blocks[first - 1].page == page {
            first -= 1;
        }
        let opens = first == 0 || blocks[first - 1].page != page;
        if opens { first } else { start }
    };
    let entries: Vec<(String, usize, usize)> = entries.into_iter().map(|(title, block, depth)| (title, pulled(block), depth)).collect();
    // every entry starts a page: a part's chapters each get theirs
    let mut starts: Vec<usize> = entries.iter().map(|e| e.1).collect();
    starts.push(0);
    starts.sort_unstable();
    starts.dedup();

    let lang = book.meta.language.clone();
    let title = book.meta.title.clone();
    let mut href_of_block: HashMap<usize, String> = HashMap::new();
    let mut n = 0;
    for (k, &start) in starts.iter().enumerate() {
        let end = starts.get(k + 1).copied().unwrap_or(blocks.len());
        if start >= end {
            continue;
        }
        // a long chapter is cut at a paragraph
        let mut body = String::new();
        let mut first = start;
        for (i, block) in blocks.iter().enumerate().take(end).skip(start) {
            body.push_str(&block_html(block));
            if body.len() > PAGE_BYTES && i + 1 < end {
                n += 1;
                let href = book.add(&format!("text/part{n:04}.xhtml"), XHTML, page_xhtml(&title, lang.as_deref(), &body));
                book.spine.push(href.clone());
                href_of_block.insert(first, href);
                body.clear();
                first = i + 1;
            }
        }
        n += 1;
        let href = book.add(&format!("text/part{n:04}.xhtml"), XHTML, page_xhtml(&title, lang.as_deref(), &body));
        book.spine.push(href.clone());
        href_of_block.insert(first, href);
    }
    // the table of contents, nested as the bookmarks or the headings are
    let mut toc: Vec<Toc> = Vec::new();
    for (title, block, depth) in entries {
        let Some(href) = href_of_block.get(&block).cloned() else { continue };
        let entry = Toc { title, href, children: Vec::new() };
        let mut level = &mut toc;
        for _ in 0..depth {
            if level.is_empty() {
                break;
            }
            level = &mut level.last_mut().expect("not empty").children;
        }
        level.push(entry);
    }
    book.toc = toc;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn reads_details_from_xmp() {
        let xmp = r#"<?xpacket begin='' id='W5M0MpCehiHzreSzNTczkc9d'?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Les Tombeaux</rdf:li></rdf:Alt></dc:title><dc:creator><rdf:Seq><rdf:li>Ursula K. Le Guin</rdf:li><rdf:li>Someone Else</rdf:li></rdf:Seq></dc:creator><dc:language><rdf:Bag><rdf:li>fr</rdf:li></rdf:Bag></dc:language></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end='w'?>"#;
        let x = parse_xmp(xmp).expect("parsed");
        assert_eq!(x.title.as_deref(), Some("Les Tombeaux"));
        assert_eq!(x.authors, ["Ursula K. Le Guin", "Someone Else"]);
        assert_eq!(x.language.as_deref(), Some("fr"));
        assert!(x.isbn.is_none() && x.series.is_none());

        // what calibre writes in a PDF
        let calibre = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
            <rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Mort</rdf:li></rdf:Alt></dc:title>
              <dc:date><rdf:Seq><rdf:li>1987-11-12T00:00:00+00:00</rdf:li></rdf:Seq></dc:date>
              <dc:subject><rdf:Bag><rdf:li>Fantasy</rdf:li><rdf:li>Humour</rdf:li></rdf:Bag></dc:subject>
              <dc:identifier>urn:uuid:12345678-9012-3456-7890-123456789012</dc:identifier></rdf:Description>
            <rdf:Description xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:xmpidq="http://ns.adobe.com/xmp/Identifier/qual/1.0/"><xmp:Identifier><rdf:Bag>
              <rdf:li rdf:parseType="Resource"><xmpidq:Scheme>isbn</xmpidq:Scheme><rdf:value>9780552131063</rdf:value></rdf:li></rdf:Bag></xmp:Identifier></rdf:Description>
            <rdf:Description xmlns:calibre="http://calibre-ebook.com/xmp-namespace" xmlns:calibreSI="http://calibre-ebook.com/xmp-namespace-series-index">
              <calibre:series rdf:parseType="Resource"><rdf:value>Discworld</rdf:value><calibreSI:series_index>4.00</calibreSI:series_index></calibre:series></rdf:Description>
            </rdf:RDF></x:xmpmeta>"#;
        let x = parse_xmp(calibre).expect("parsed");
        assert_eq!(x.published.as_deref(), Some("1987-11-12T00:00:00+00:00"));
        assert_eq!(x.subjects, ["Fantasy", "Humour"]);
        assert_eq!(x.isbn.as_deref(), Some("9780552131063"));
        assert_eq!(x.series, Some(("Discworld".to_string(), Some(4.0))));
    }

    #[test]
    fn reads_the_details_alone() {
        let dir = std::env::temp_dir().join(format!("armarius-pdf-details-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("scan.pdf");
        // a page without text: its details are read all the same
        let data = pdf(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>",
                "<< /Title (Microsoft Word - mort.doc) /Author (Terry Pratchett & Neil Gaiman) /Keywords (Fantasy, Humour) >>",
            ],
            "/Info 4 0 R",
        );
        std::fs::write(&path, &data).unwrap();
        let (meta, cover) = details_of(&path).expect("read");
        assert_eq!(meta.title, "", "a word processor's title is not the book's");
        assert_eq!(meta.authors, ["Terry Pratchett", "Neil Gaiman"]);
        assert_eq!(meta.tags, ["Fantasy", "Humour"]);
        assert!(cover.is_none());

        // a genre as the XMP's description, with a Subject that says the same
        let packet = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:description><rdf:Alt><rdf:li xml:lang="x-default">Fantasy Fiction</rdf:li></rdf:Alt></dc:description></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let stream = format!("<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n{packet}\nendstream", packet.len());
        for info in ["<< /Title (A Wizard of Earthsea) >>", "<< /Title (A Wizard of Earthsea) /Subject (Fantasy Fiction) >>"] {
            let data = pdf(
                &["<< /Type /Catalog /Pages 2 0 R /Metadata 5 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>", info, &stream],
                "/Info 4 0 R",
            );
            std::fs::write(&path, &data).unwrap();
            let (meta, _) = details_of(&path).expect("read");
            assert_eq!((meta.description, meta.tags), (None, vec!["Fantasy Fiction".to_string()]), "{info}");
        }
        std::fs::write(&path, b"this is not a PDF").unwrap();
        assert!(details_of(&path).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn reads_bold_and_italic_from_font_names() {
        assert_eq!(style_of("ABCDEF+MinionPro-BoldIt"), (true, true));
        assert_eq!(style_of("TimesNewRomanPS-BI"), (true, true));
        assert_eq!(style_of("Arial,Italic"), (false, true));
        assert_eq!(style_of("Helvetica-Oblique"), (false, true));
        assert_eq!(style_of("DFIDHO+Cambria-Bold"), (true, false));
        assert_eq!(style_of("ABCDEF+BookAntiqua"), (false, false));
        assert_eq!(style_of("Times-Roman"), (false, false));
    }

    #[test]
    fn tells_junk_titles() {
        assert!(junk_title("Microsoft Word - livre.doc"));
        assert!(junk_title("tombs.indd"));
        assert!(!junk_title("The Tombs of Atuan"));
        assert_eq!(split_authors("A. One; B. Two"), ["A. One", "B. Two"]);
    }

    fn block(kind: Kind, text: &str) -> Block {
        Block { kind, html: escape(text), text: text.to_string(), page: 0, y: 0.0, spaced: false }
    }

    #[test]
    fn cuts_chapters_at_headings_and_makes_the_toc() {
        let flow = Flow {
            blocks: vec![
                block(Kind::Para, "Front matter"),
                block(Kind::Heading(1), "Part One"),
                block(Kind::Heading(2), "Chapter 1"),
                block(Kind::Para, "Text one"),
                block(Kind::Heading(2), "Chapter 2"),
                block(Kind::Para, "Text two"),
                block(Kind::Heading(1), "Part Two"),
                block(Kind::Para, "Text three"),
            ],
            indented: true,
        };
        let mut book = Book::default();
        write_pages(&mut book, &flow, Vec::new());
        assert_eq!(book.spine.len(), 5, "{:?}", book.spine);
        assert_eq!(book.toc.len(), 2);
        assert_eq!(book.toc[0].title, "Part One");
        assert_eq!(book.toc[0].children.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Chapter 1", "Chapter 2"]);
        for href in &book.spine {
            let page = String::from_utf8(book.item(href).unwrap().data.clone()).unwrap();
            assert!(roxmltree::Document::parse(&page).is_ok(), "{page}");
        }
        let text = book.plain_text();
        assert!(text.contains("Front matter") && text.contains("Text three"));
    }

    /// A PDF of the given objects (numbered from 1, the first the catalog), with its
    /// cross-reference table.
    pub(crate) fn pdf(objects: &[&str], trailer: &str) -> Vec<u8> {
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (n, o) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", n + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
        for o in offsets {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R {trailer} >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
        out
    }

    fn read_bytes(name: &str, data: &[u8]) -> AppResult<Book> {
        let dir = std::env::temp_dir().join(format!("armarius-pdf-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}.pdf"));
        std::fs::write(&path, data).unwrap();
        let book = read(&path);
        std::fs::remove_dir_all(&dir).ok();
        book
    }

    #[test]
    fn refuses_a_file_that_is_not_a_pdf() {
        assert_eq!(read_bytes("not", b"this is not a PDF").err().map(|e| e.code), Some("convertFailed"));
    }

    #[test]
    fn a_page_without_text_is_refused_as_such() {
        let data = pdf(&["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>"], "");
        assert_eq!(read_bytes("empty", &data).err().map(|e| e.code), Some("convertPdfNoText"));
    }

    #[test]
    fn a_pdf_that_needs_a_password_is_refused_as_such() {
        // a user password that is not the empty one: the U entry matches no key from ""
        let o = "<".to_string() + &"41".repeat(32) + ">";
        let u = "<".to_string() + &"42".repeat(32) + ">";
        let encrypt = format!("<< /Filter /Standard /V 2 /R 3 /Length 128 /O {o} /U {u} /P -4 >>");
        let data = pdf(
            &["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>", &encrypt],
            "/Encrypt 4 0 R /ID [<0123456789abcdef0123456789abcdef> <0123456789abcdef0123456789abcdef>]",
        );
        assert_eq!(read_bytes("locked", &data).err().map(|e| e.code), Some("convertDrm"));
    }

    #[test]
    fn reads_a_small_pdf_into_a_book() {
        let mut content = String::from("BT /F1 12 Tf 14 TL 72 720 Td ");
        for k in 0..30 {
            content.push_str(&format!("(Line {k} of a story told in plain words, as books are) ' "));
        }
        content.push_str("/F2 12 Tf (emphasis) ' /F1 12 Tf ( and the end.) Tj ET");
        let stream = format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len());
        let data = pdf(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R /F2 7 0 R >> >> /Contents 4 0 R >>",
                &stream,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>",
                "<< /Title (A Story) /Author (Some One) >>",
                "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Italic >>",
            ],
            "/Info 6 0 R",
        );
        let book = read_bytes("story", &data).expect("read");
        assert_eq!(book.meta.title, "A Story");
        assert_eq!(book.meta.authors, ["Some One"]);
        assert_eq!(book.meta.language.as_deref(), Some("en"));
        let text = book.plain_text();
        assert!(text.contains("Line 0 of a story") && text.contains("Line 29 of a story"), "{text}");
        let page = String::from_utf8(book.item(&book.spine[0]).unwrap().data.clone()).unwrap();
        assert!(page.contains("<i>emphasis</i> and the end."), "{page}");
    }

    /// A PDF of so many pages of words, in English as its catalog says; `beside`: bytes no page
    /// needs, in an object of their own.
    fn pages_of(pages: usize, beside: usize) -> Vec<u8> {
        let kids: String = (0..pages).map(|n| format!("{} 0 R ", 5 + 2 * n)).collect();
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R /Lang (en-GB) >>".to_string(),
            format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>"),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>".to_string(),
            format!("<< /Length {beside} >>\nstream\n{}\nendstream", "0".repeat(beside)),
        ];
        for n in 0..pages {
            objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>", 6 + 2 * n));
            let mut content = String::from("BT /F1 12 Tf 14 TL 72 720 Td ");
            for k in 0..30 {
                if k % 3 == 0 {
                    content.push_str("0 -14 Td ");
                }
                content.push_str(&format!("(Line {k} of page {n}, told in plain words as books are.) ' "));
            }
            content.push_str("ET");
            objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
        }
        pdf(&objects.iter().map(String::as_str).collect::<Vec<_>>(), "")
    }

    #[test]
    fn the_beginning_of_a_pdf_is_its_first_pages() {
        let dir = std::env::temp_dir().join(format!("armarius-pdf-beginning-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let forty = |text: &str| text.lines().take(40).map(str::to_string).collect::<Vec<_>>();
        let write = |name: &str, data: &[u8]| {
            std::fs::write(dir.join(name), data).unwrap();
            dir.join(name)
        };
        let small = write("small.pdf", &pages_of(3, 0));
        assert_eq!(beginning(&small, 200_000), Some((text(&small).unwrap(), Some("en-GB".into()))));

        let large = write("large.pdf", &pages_of(120, 1 << 20));
        let (first, _) = beginning(&large, 200_000).unwrap();
        assert_eq!(forty(&first), forty(&text(&large).unwrap()));
        assert!(first.contains("Line 0 of page 11,") && !first.contains("Line 0 of page 40,"), "{}", first.len());

        // the table of its parts cannot be found: read whole, the same words
        let mut damaged = pages_of(3, 0);
        let at = damaged.windows(9).rposition(|w| w == b"startxref").unwrap();
        damaged.truncate(at);
        let damaged = write("damaged.pdf", &damaged);
        let whole = text(&damaged).expect("the engine finds the parts again");
        assert_eq!(beginning(&damaged, 200_000).unwrap().0, whole);

        // no words, and no PDF
        assert_eq!(
            beginning(
                &write("empty.pdf", &pdf(&["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>"], "")),
                1000
            ),
            None
        );
        assert_eq!(beginning(&write("not.pdf", b"not a PDF"), 1000), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    // ------------------------------------------------------------------ pictures

    pub(crate) fn hex(data: &[u8]) -> String {
        data.iter().map(|b| format!("{b:02x}")).collect::<String>() + ">"
    }

    /// A JPEG of `w` × `h` pixels, its colours from `shade`.
    pub(crate) fn jpeg(w: u32, h: u32, shade: u8) -> Vec<u8> {
        let picture = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([shade, (x * 4) as u8, (y * 4) as u8]));
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).encode_image(&picture).unwrap();
        out
    }

    /// A picture object: a JPEG as it is, written in hexadecimal so that the PDF stays text.
    pub(crate) fn jpeg_object(data: &[u8], w: u32, h: u32) -> String {
        let hex = hex(data);
        format!(
            "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter [/ASCIIHexDecode /DCTDecode] /Length {} >>\nstream\n{hex}\nendstream",
            hex.len()
        )
    }

    /// Lines of text from `from` (up from the page's bottom) down, `word` and their number
    /// starting each; drawn invisible as the recognised text of a scan when `hidden`.
    pub(crate) fn lines(word: &str, from: f32, n: usize, hidden: bool) -> String {
        let mut content = format!("BT /F1 12 Tf 14 TL {} 72 {from} Td ", if hidden { "3 Tr" } else { "" });
        for k in 0..n {
            content.push_str(&format!("({word} {k} of a story told in plain words, as books are) ' "));
        }
        content + "ET "
    }

    /// A PDF of US Letter pages, each drawing its content with the pictures `/Im1`, `/Im2`… and the
    /// font `/F1`.
    pub(crate) fn picture_pdf(contents: &[String], pictures: &[String]) -> Vec<u8> {
        let k = pictures.len();
        let names: String = (0..k).map(|j| format!("/Im{} {} 0 R ", j + 1, j + 4)).collect();
        let kids: String = (0..contents.len()).map(|i| format!("{} 0 R ", 4 + k + 2 * i)).collect();
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", contents.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>".to_string(),
        ];
        objects.extend(pictures.iter().cloned());
        for (i, content) in contents.iter().enumerate() {
            objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> /XObject << {names}>> >> /Contents {} 0 R >>", 5 + k + 2 * i));
            objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
        }
        let objects: Vec<&str> = objects.iter().map(String::as_str).collect();
        pdf(&objects, "")
    }

    fn all_pages(book: &Book) -> String {
        book.pages().map(|(_, page)| page).collect()
    }

    fn pictures_of(book: &Book) -> Vec<&crate::convert::book::Item> {
        book.items.iter().filter(|i| i.media_type.starts_with("image/") && Some(&i.href) != book.cover.as_ref()).collect()
    }

    #[test]
    fn keeps_a_picture_between_its_paragraphs() {
        let figure = jpeg(64, 64, 200);
        let ornament = jpeg(16, 16, 20);
        // a flat picture, its samples as they are: made into a PNG
        let mut samples = Vec::new();
        for y in 0..64u32 {
            for _ in 0..64 {
                samples.extend_from_slice(if y < 32 { &[255, 0, 0] } else { &[0, 0, 255] });
            }
        }
        let samples = hex(&samples);
        let raw = format!(
            "<< /Type /XObject /Subtype /Image /Width 64 /Height 64 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length {} >>\nstream\n{samples}\nendstream",
            samples.len()
        );
        let content =
            lines("Before", 740.0, 12, false) + "q 300 0 0 200 156 340 cm /Im1 Do Q " + "q 20 0 0 20 296 560 cm /Im2 Do Q " + &lines("After", 320.0, 12, false) + "q 120 0 0 120 246 20 cm /Im3 Do Q";
        let data = picture_pdf(&[content], &[jpeg_object(&figure, 64, 64), jpeg_object(&ornament, 16, 16), raw]);
        let book = read_bytes("figure", &data).expect("read");
        assert!(book.cover.is_none());
        let pictures = pictures_of(&book);
        assert_eq!(pictures.iter().map(|p| p.media_type.as_str()).collect::<Vec<_>>(), ["image/jpeg", "image/png"], "the ornament is left out");
        assert_eq!(pictures[0].data, figure, "the JPEG as it is");
        let png = image::load_from_memory(&pictures[1].data).expect("a PNG").to_rgb8();
        assert_eq!((png.get_pixel(0, 0).0, png.get_pixel(0, 63).0), ([255, 0, 0], [0, 0, 255]));

        let text = all_pages(&book);
        let (before, img, after) = (text.rfind("Before 11").unwrap(), text.find("<img").unwrap(), text.find("After 0").unwrap());
        assert!(before < img && img < after, "{text}");
        assert!(text.contains(&format!("<div class=\"figure\"><img src=\"../{}\"", pictures[0].href)), "{text}");
        assert_eq!(text.matches("<img").count(), 2);
        for (_, page) in book.pages() {
            assert!(roxmltree::Document::parse(&page).is_ok(), "{page}");
        }
    }

    #[test]
    fn leaves_out_the_scan_behind_its_text() {
        // two scanned pages, each a picture of the whole page under its recognised text
        let page = |n: u8| format!("q 612 0 0 792 0 0 cm /Im{n} Do Q ") + &lines(if n == 1 { "Scanned" } else { "Recognised" }, 760.0, 30, true);
        let data = picture_pdf(&[page(1), page(2)], &[jpeg_object(&jpeg(64, 80, 100), 64, 80), jpeg_object(&jpeg(64, 80, 150), 64, 80)]);
        let book = read_bytes("scan", &data).expect("read");
        assert!(book.plain_text().contains("Recognised 29"));
        assert!(pictures_of(&book).is_empty(), "no page of the scan as a picture");
        assert!(!all_pages(&book).contains("<img"));
    }

    #[test]
    fn leaves_out_a_picture_repeated_on_every_page() {
        let page = |word: &str| lines(word, 740.0, 20, false) + "q 120 0 0 120 400 40 cm /Im1 Do Q";
        let data = picture_pdf(&[page("Alpha"), page("Beta"), page("Gamma")], &[jpeg_object(&jpeg(64, 64, 30), 64, 64)]);
        let book = read_bytes("logo", &data).expect("read");
        assert!(book.plain_text().contains("Gamma 19"));
        assert!(pictures_of(&book).is_empty() && !all_pages(&book).contains("<img"));
    }

    #[test]
    fn a_pdf_of_pictures_alone_is_still_refused() {
        let data = picture_pdf(&["q 612 0 0 792 0 0 cm /Im1 Do Q".to_string()], &[jpeg_object(&jpeg(64, 80, 100), 64, 80)]);
        assert_eq!(read_bytes("pictures", &data).err().map(|e| e.code), Some("convertPdfNoText"));
    }

    #[test]
    fn gives_the_text_alone() {
        let dir = std::env::temp_dir().join(format!("armarius-pdf-text-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("book.pdf");
        let content = lines("Before", 740.0, 12, false) + "q 300 0 0 200 156 340 cm /Im1 Do Q " + &lines("After", 320.0, 12, false);
        std::fs::write(&path, picture_pdf(&[content], &[jpeg_object(&jpeg(64, 64, 200), 64, 64)])).unwrap();
        let found = text(&path).expect("text");
        assert!(found.contains("Before 0 of a story") && found.contains("After 11 of a story"), "{found}");
        assert!(!found.contains('<') && found.lines().count() >= 2, "{found}");
        // pictures alone: no text
        std::fs::write(&path, picture_pdf(&["q 612 0 0 792 0 0 cm /Im1 Do Q".to_string()], &[jpeg_object(&jpeg(64, 80, 100), 64, 80)])).unwrap();
        assert_eq!(text(&path), None);
        std::fs::write(&path, b"this is not a PDF").unwrap();
        assert_eq!(text(&path), None);
        std::fs::remove_dir_all(&dir).ok();
    }
}
