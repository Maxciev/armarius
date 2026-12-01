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
//! The same is done whether the Kindle shows up as a disk or speaks MTP (recent Kindles).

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

/// Writes the cover picture of a book just sent, when it is a Kindle book and has a cover.
/// Returns the picture's name.
pub fn put_for(store: &Store, book: &Path, cover: Option<&[u8]>) -> Option<String> {
    let bytes = std::fs::read(book).ok()?;
    let name = thumbnail_name(&bytes)?;
    // the card's cover, else the one inside the file
    let cover = cover.map(<[u8]>::to_vec).or_else(|| mobi::details_of(&bytes)?.cover)?;
    put(store, &name, &picture(&cover)?).ok()?;
    Some(name)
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
