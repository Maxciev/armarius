//! A book's files, its cover and its thumbnail, by its card's identity. What is given is found by
//! the card (`own_file`), never by an address, and its place on the disk is never said.

use super::http::{Request, Response};
use super::{Shared, kosync, not_there};
use crate::error::{AppError, AppResult};
use crate::folder::card::{BookFile, COVER_FILE, Card, extension_of, own_file};
use crate::folder::index;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

/// One of a book's files that is there.
pub struct Given {
    /// What its address ends with: its format ("epub", "kepub"), then "-2" for a second of it.
    pub part: String,
    /// "EPUB", "KEPUB"…: what a reader is shown.
    pub format: String,
    pub kind: &'static str,
    pub size: u64,
    name: String,
    pub path: PathBuf,
}

/// The files of the book in this folder that can be given, in the card's order.
pub fn of_the_book(dir: &Path, card: &Card) -> Vec<Given> {
    let mut given: Vec<Given> = Vec::new();
    for file in &card.files {
        let Some(path) = own_file(dir, &file.name) else { continue };
        let Ok(about) = std::fs::metadata(&path) else { continue };
        let format = format_of(file);
        let same = given.iter().filter(|other| other.format == format).count();
        let part = if same == 0 { format.to_lowercase() } else { format!("{}-{}", format.to_lowercase(), same + 1) };
        given.push(Given { part, kind: kind_of(&format), format, size: about.len(), name: file.name.clone(), path });
    }
    given
}

/// The file's format, by its name, else as the card has it: letters and digits, whatever it says.
fn format_of(file: &BookFile) -> String {
    let named = crate::bookfile::format_of(Path::new(&file.name)).map(|(format, _)| format);
    let said = named.unwrap_or_else(|| if file.format.is_empty() { extension_of(file) } else { file.format.clone() });
    let said: String = said.chars().filter(char::is_ascii_alphanumeric).take(12).collect();
    if said.is_empty() { "FILE".into() } else { said.to_uppercase() }
}

/// The kind each format is given as: the name KOReader and Librera both know it by, where they know
/// one (they take a file by it, not by its address). A KEPUB is an EPUB to them, and is one.
fn kind_of(format: &str) -> &'static str {
    match format {
        "EPUB" | "KEPUB" => "application/epub+zip",
        "PDF" => "application/pdf",
        "MOBI" | "PRC" | "AZW" => "application/x-mobipocket-ebook",
        "AZW3" => "application/vnd.amazon.mobi8-ebook",
        "FB2" => "text/fb2+xml",
        "FBZ" => "application/fb2+zip",
        "HTMLZ" => "application/html+zip",
        "CBZ" => "application/x-cbz",
        "CBR" => "application/x-cbr",
        "DJVU" => "image/vnd.djvu",
        "LIT" => "application/x-ms-reader",
        "TXT" => "text/plain",
        "RTF" => "application/rtf",
        "DOCX" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "ODT" => "application/vnd.oasis.opendocument.text",
        "KFX" => "application/x-kfx-ebook",
        _ => "application/octet-stream",
    }
}

/// The folder of the book whose card has this identity, None when there is none.
pub fn folder_of(shared: &Shared, card: &str) -> AppResult<Option<PathBuf>> {
    let library = shared.library()?;
    Ok(shared.of_the_index(|| index::by_card_id(&shared.data, card))?.map(|place| library.join(place.folder)))
}

/// `/file/<card>/<format>`
pub fn file(shared: &Shared, request: &Request, card: &str, part: &str) -> AppResult<Response> {
    let Some(dir) = folder_of(shared, card)? else { return Ok(not_there()) };
    let of_the_card = Card::read(&dir)?;
    let Some(given) = of_the_book(&dir, &of_the_card).into_iter().find(|file| file.part.eq_ignore_ascii_case(part)) else { return Ok(not_there()) };
    let answer = Response::file(File::open(&given.path)?, given.kind, request)?;
    if request.method == "GET" {
        kosync::note_given(shared, &given.path, &of_the_card.id);
    }
    // (a file is taken, never shown as a page of this server's: a book may hold a script)
    Ok(answer.with("Content-Disposition", called(&given.name)).with("Content-Security-Policy", "sandbox; default-src 'none'").with("Cache-Control", "private, no-cache"))
}

/// A PDF, for the browser's own reader to show. (No policy with it: a browser's reader is held back by
/// one. Its kind is said, and is no page's.)
pub fn shown(given: &Given, request: &Request) -> AppResult<Response> {
    let answer = Response::file(File::open(&given.path)?, given.kind, request)?;
    Ok(answer.with("Content-Disposition", called(&given.name).replacen("attachment", "inline", 1)).with("X-Frame-Options", "DENY").with("Cache-Control", "private, no-cache"))
}

/// The name a file is kept under where it is taken: in plain letters for the programs that read no
/// other, then as it is.
fn called(name: &str) -> String {
    let plain: String = name
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        // (KOReader reads a "%" there as the beginning of a letter)
        .map(|c| if (c == ' ' || c.is_ascii_graphic()) && !matches!(c, '"' | '\\' | '%' | ';') { c } else { '_' })
        .collect();
    format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{}", crate::oauth::percent_encode(name))
}

/// `/cover/<card>`
pub fn cover(shared: &Shared, request: &Request, card: &str) -> AppResult<Response> {
    let Some(dir) = folder_of(shared, card)? else { return Ok(not_there()) };
    picture(&dir.join(COVER_FILE), request)
}

/// `/thumb/<card>`: the cover itself while its thumbnail is not made.
pub fn thumb(shared: &Shared, request: &Request, card: &str) -> AppResult<Response> {
    // (looked for in the index first: a book that left the library has no thumbnail to give)
    let Some(dir) = folder_of(shared, card)? else { return Ok(not_there()) };
    let small = crate::library::thumbs_dir(&shared.data).join(index::thumb_name(card));
    let cover = dir.join(COVER_FILE);
    picture(if small.is_file() { &small } else { &cover }, request)
}

/// Whether there is a cover to give: a file, not a link that leads elsewhere.
pub fn has_cover(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir.join(COVER_FILE)).is_ok_and(|about| about.is_file())
}

/// A picture, when it is one: whatever else has its name is not given.
fn picture(path: &Path, request: &Request) -> AppResult<Response> {
    if !std::fs::symlink_metadata(path).is_ok_and(|about| about.is_file()) {
        return Ok(not_there());
    }
    let mut file = File::open(path)?;
    let mut first = [0u8; 12];
    let read = file.read(&mut first)?;
    let Some(kind) = picture_kind(&first[..read]) else { return Ok(not_there()) };
    std::io::Seek::rewind(&mut file).map_err(AppError::io)?;
    Ok(Response::file(file, kind, request)?.with("Cache-Control", "private, no-cache"))
}

fn picture_kind(first: &[u8]) -> Option<&'static str> {
    Some(match first {
        [0xFF, 0xD8, 0xFF, ..] => "image/jpeg",
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_said_in_plain_letters_then_as_it_is() {
        assert_eq!(called("Été \"x\" 100%.epub"), "attachment; filename=\"Ete _x_ 100_.epub\"; filename*=UTF-8''%C3%89t%C3%A9%20%22x%22%20100%25.epub");
        assert!(!called("a\r\nSet-Cookie: b.epub").contains(['\r', '\n']));
    }

    #[test]
    fn a_format_is_a_word_whatever_the_card_says() {
        let file = |name: &str, format: &str| BookFile { name: name.into(), format: format.into(), ..Default::default() };
        assert_eq!(format_of(&file("a.kepub.epub", "EPUB")), "KEPUB");
        assert_eq!(format_of(&file("a.epub", "../..")), "EPUB");
        assert_eq!((format_of(&file("a.zzz", "../x/y")), format_of(&file("a.zzz", "")), format_of(&file("a", "//"))), ("XY".into(), "ZZZ".into(), "FILE".into()));
    }
}
