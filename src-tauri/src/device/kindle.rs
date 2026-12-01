//! The cover a Kindle shows for a book put on it by USB.
//!
//! A Kindle shows in its library a small picture of each book's cover, which it keeps apart from
//! the book: `system/thumbnails/thumbnail_<identifier>_<kind>_portrait.jpg`, named after what the
//! book file says in its EXTH block (113: an ASIN, or the uuid calibre and Armarius write there;
//! 501: "EBOK" for a book, "PDOC" for a personal document). For a book of kind "EBOK" that does
//! not come from Amazon's store, the Kindle does not make that picture itself: without it, the
//! book shows a grey page with its title. So the picture is written when the book is sent, as
//! calibre's driver does, 500 pixels high.
//!
//! Amazon's cover bug: some Kindles, once on Wi-Fi, replace those pictures with a blank one. A
//! copy of each is kept on the Kindle, in `amazon-cover-bug` (calibre's folder, so that both
//! programs find and keep each other's), and put back each time the Kindle is plugged in and its
//! books read by Armarius.
//!
//! The same is done whether the Kindle shows up as a disk or speaks MTP (recent Kindles). The
//! page numbers it shows come from another file kept beside the book: see "page numbers" below.

use super::store::Store;
use crate::convert::mobi;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::ImageReader;
use std::io::Cursor;
use std::path::Path;

pub const THUMBNAILS: &str = "system/thumbnails";
pub const BACKUP: &str = "amazon-cover-bug";
/// What calibre found every Kindle takes (330 on a Paperwhite, 500 on an Oasis).
const HEIGHT: u32 = 500;
/// The Kindle formats that carry the EXTH block the name comes from.
pub const FORMATS: [&str; 4] = ["AZW3", "AZW", "MOBI", "PRC"];

fn plain(text: &str) -> bool {
    !text.is_empty() && text.len() <= 64 && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The name of a book's cover picture on a Kindle, from the book file's bytes; None when the file
/// says nothing of it (it is then not a Kindle book, or the Kindle makes the picture itself).
pub fn thumbnail_name(book: &[u8]) -> Option<String> {
    let (id, kind) = mobi::kindle_key(book)?;
    // (only letters, digits and dashes go into a file name on the reader)
    (plain(&id) && plain(&kind)).then(|| format!("thumbnail_{id}_{kind}_portrait.jpg"))
}

/// The cover, made 500 pixels high (never enlarged), as a JPEG.
pub fn picture(cover: &[u8]) -> Option<Vec<u8>> {
    let image = ImageReader::new(Cursor::new(cover)).with_guessed_format().ok()?.decode().ok()?;
    let image = if image.height() > HEIGHT {
        let width = ((image.width() as f64) * (HEIGHT as f64) / (image.height() as f64)).round() as u32;
        image.resize_exact(width.max(1), HEIGHT, FilterType::Lanczos3)
    } else {
        image
    };
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 90).encode_image(&image.to_rgb8()).ok()?;
    Some(out)
}

/// Writes the cover picture of a book, and its copy against Amazon's bug. Only on a Kindle: a
/// reader without a `system` folder is left alone.
pub fn put(store: &Store, name: &str, picture: &[u8]) -> Result<(), String> {
    if !store.is_dir("system") {
        return Err("no system folder".into());
    }
    store.write(&format!("{THUMBNAILS}/{name}"), picture)?;
    store.write(&format!("{BACKUP}/{name}"), picture)
}

/// Removes a book's cover picture and its copy.
pub fn remove(store: &Store, name: &str) {
    if name.starts_with("thumbnail_") && !name.contains('/') {
        let _ = store.remove_file(&format!("{THUMBNAILS}/{name}"));
        let _ = store.remove_file(&format!("{BACKUP}/{name}"));
    }
}

/// Puts back the pictures the Kindle lost or replaced with a blank one. Returns how many.
pub fn restore(store: &Store) -> usize {
    if !store.is_dir(THUMBNAILS) {
        return 0;
    }
    let there: std::collections::HashMap<String, u64> = store.list(THUMBNAILS).into_iter().filter(|e| !e.is_dir).map(|e| (e.name, e.size)).collect();
    let mut restored = 0;
    for kept in store.list(BACKUP).into_iter().filter(|e| !e.is_dir && e.name.starts_with("thumbnail_") && e.name.ends_with(".jpg")) {
        if there.get(&kept.name) == Some(&kept.size) {
            continue;
        }
        if let Some(bytes) = store.read(&format!("{BACKUP}/{}", kept.name))
            && store.write(&format!("{THUMBNAILS}/{}", kept.name), &bytes).is_ok()
        {
            restored += 1;
        }
    }
    restored
}

// ---------------------------------------------------------------- page numbers (APNX)
//
// A Kindle shows page numbers ("Page 12 of 340") for a book that comes with a page map: an APNX
// file of the same name, next to the book or, on Kindles that keep a `.sdr` folder by each book
// (all of them since the Kindle Touch), inside it. Without one, the Kindle shows only
// "Location 812". The map is made as calibre's driver makes it by default ("fast"): a page every
// 2,300 characters of the book's text, which the file's first record measures.

/// Characters of text, markup included, on a printed page (calibre's measure).
const PAGE: u32 = 2300;

/// The book's Palm database name as the Kindle is told it: each run of characters other than
/// letters, digits, dashes and spaces made one "_", as calibre writes it.
fn acr(name: &str) -> String {
    let mut out = String::new();
    let mut other = false;
    for c in name.chars().filter(|c| *c != '\0') {
        if c.is_ascii_alphanumeric() || c == '-' || c == ' ' {
            out.push(c);
            other = false;
        } else if !other {
            out.push('_');
            other = true;
        }
    }
    out
}

fn json_text(text: &str) -> String {
    text.chars().filter(|c| *c != '"' && *c != '\\' && !c.is_control()).collect()
}

/// The page map of a MOBI, AZW or AZW3 book, as an APNX file; None for another file.
pub fn page_map(book: &[u8]) -> Option<Vec<u8>> {
    let facts = mobi::kindle_facts(book)?;
    let pages: Vec<u32> = (0..facts.text_length).step_by(PAGE as usize).collect();
    let count = u16::try_from(pages.len()).ok().filter(|n| *n > 0)?;
    let guid: String = uuid::Uuid::new_v4().simple().to_string().chars().take(8).collect();
    let asin = json_text(facts.id.as_deref().unwrap_or(""));
    let kind = json_text(facts.kind.as_deref().unwrap_or("EBOK"));
    let content = if facts.version == 8 {
        format!(r#"{{"contentGuid":"{guid}","asin":"{asin}","cdeType":"{kind}","format":"MOBI_8","fileRevisionId":"1","acr":"{}"}}"#, acr(&facts.name))
    } else {
        // (older Kindles want the short header for older books)
        format!(r#"{{"contentGuid":"{guid}","asin":"{asin}","cdeType":"{kind}","fileRevisionId":"1"}}"#)
    };
    let map = format!(r#"{{"asin":"{asin}","pageMap":"(1,a,1)"}}"#);
    let mut out = Vec::with_capacity(32 + content.len() + map.len() + pages.len() * 4);
    out.extend_from_slice(&65537u32.to_be_bytes());
    out.extend_from_slice(&(12 + content.len() as u32).to_be_bytes());
    out.extend_from_slice(&(content.len() as u32).to_be_bytes());
    out.extend_from_slice(content.as_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&u16::try_from(map.len()).ok()?.to_be_bytes());
    out.extend_from_slice(&count.to_be_bytes());
    out.extend_from_slice(&32u16.to_be_bytes());
    out.extend_from_slice(map.as_bytes());
    for page in pages {
        out.extend_from_slice(&page.to_be_bytes());
    }
    Some(out)
}

/// "documents/Armarius/Pratchett/Mort - Terry Pratchett.azw3" → its folder and "Mort - Terry
/// Pratchett".
fn folder_and_stem(book: &str) -> (&str, &str) {
    let (folder, name) = book.rsplit_once('/').unwrap_or(("", book));
    (folder, name.rsplit_once('.').map_or(name, |(stem, _)| stem))
}

/// The two places a book's page map can be: inside its `.sdr` folder, and next to it.
fn page_map_places(book: &str) -> [String; 2] {
    let (folder, stem) = folder_and_stem(book);
    let join = |rest: String| if folder.is_empty() { rest } else { format!("{folder}/{rest}") };
    [join(format!("{stem}.sdr/{stem}.apnx")), join(format!("{stem}.apnx"))]
}

/// Whether the Kindle keeps a `.sdr` folder by its books: always on one that speaks MTP; on a
/// disk, when there is one in its books folder (calibre looks the same way).
fn keeps_sidecars(store: &Store, books_folder: &str) -> bool {
    fn any_sdr(store: &Store, folder: &str, depth: usize) -> bool {
        store.list(folder).into_iter().filter(|e| e.is_dir).any(|e| {
            let path = if folder.is_empty() { e.name.clone() } else { format!("{folder}/{}", e.name) };
            e.name.ends_with(".sdr") || (depth < 4 && any_sdr(store, &path, depth + 1))
        })
    }
    store.disk().is_none() || any_sdr(store, books_folder, 0)
}

/// Writes the page map of a book just sent to `on_reader`; the one an earlier copy left in the
/// other place goes. Returns where it is.
pub fn put_pages(store: &Store, books_folder: &str, book: &[u8], on_reader: &str) -> Option<String> {
    let apnx = page_map(book)?;
    let [inside, beside] = page_map_places(on_reader);
    let (place, other) = if keeps_sidecars(store, books_folder) { (inside, beside) } else { (beside, inside) };
    store.write(&place, &apnx).ok()?;
    if store.is_file(&other) {
        let _ = store.remove_file(&other);
    }
    Some(place)
}

/// Removes the page map of a book taken off the Kindle (and its `.sdr` folder when nothing else
/// is left in it: the Kindle keeps its own notes there).
pub fn remove_pages(store: &Store, book: &str) {
    for place in page_map_places(book) {
        if store.is_file(&place) {
            let _ = store.remove_file(&place);
            store.remove_dir_if_empty(super::store::parent(&place));
        }
    }
}

/// Writes what a Kindle keeps beside a book just sent: its cover picture and its page map.
/// Returns the picture's name.
pub fn put_extras(store: &Store, books_folder: &str, book: &Path, on_reader: &str, cover: Option<&[u8]>) -> Option<String> {
    let bytes = std::fs::read(book).ok()?;
    put_pages(store, books_folder, &bytes, on_reader);
    let name = thumbnail_name(&bytes)?;
    // the card's cover, else the one inside the file
    let cover = cover.map(<[u8]>::to_vec).or_else(|| mobi::details_of(&bytes)?.cover)?;
    put(store, &name, &picture(&cover)?).ok()?;
    Some(name)
}
