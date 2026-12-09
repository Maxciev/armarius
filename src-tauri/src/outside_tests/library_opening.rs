//! The opening of a library (`library::load`, what the window asks first): with none yet, with a
//! folder library, with its folder unplugged, and with covers that are not what they say.

use super::{Made, jpeg, library_of, scratch};
use crate::folder::index::thumb_name;
use crate::library::{self, thumbs_dir};
use std::fs;

fn book<'a>(id: &'a str, title: &'a str, cover: Option<Vec<u8>>) -> Made<'a> {
    Made { id, title, author: "Ursula K. Le Guin", cover }
}

#[test]
fn with_no_library_yet_there_is_nothing_to_open() {
    // the window then shows its first page, to make or choose a library
    let root = scratch("none");
    assert!(library::load(&root.join("data")).unwrap().is_none());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_library_folder_opens_with_its_books_and_their_thumbnails() {
    let root = scratch("opens");
    let (folder, data) = library_of(&root, &[book("card-a", "The Dispossessed", Some(jpeg(800, 1200))), book("card-b", "Lavinia", None)]);
    let view = library::load(&data).unwrap().unwrap();
    // (the thumbnails are made once the library is open, on a thread of their own)
    crate::folder::index::wait_for_thumbs(&data);
    assert_eq!((view.folder.as_str(), view.folder_reachable, view.reading_failed.is_none()), (folder.to_string_lossy().as_ref(), true, true));
    let books = crate::folder::index::load(&data).unwrap();
    let mut titles: Vec<&str> = books.iter().map(|b| b.title.as_str()).collect();
    titles.sort();
    assert_eq!(titles, ["Lavinia", "The Dispossessed"]);
    // the book with a cover has a thumbnail, 360 pixels high, named after its card
    let with = books.iter().find(|b| b.title == "The Dispossessed").unwrap();
    assert_eq!(with.thumb.as_deref(), Some(thumb_name("card-a").as_str()));
    let thumb = image::open(thumbs_dir(&data).join(thumb_name("card-a"))).unwrap();
    assert_eq!((thumb.width(), thumb.height()), (240, 360));
    // the one without has none
    let without = books.iter().find(|b| b.title == "Lavinia").unwrap();
    assert!(!without.has_cover && without.thumb.is_none());
    crate::folder::index::close(&data);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_library_whose_folder_is_unplugged_opens_with_the_books_it_had() {
    // (a library on a USB drive, the drive not there)
    let root = scratch("unplugged");
    let (folder, data) = library_of(&root, &[book("card-a", "The Dispossessed", None), book("card-b", "Lavinia", None)]);
    let before = library::load(&data).unwrap().unwrap();
    fs::rename(&folder, root.join("elsewhere")).unwrap();
    let after = library::load(&data).unwrap().unwrap();
    assert!(!after.folder_reachable);
    assert!(after.reading_failed.is_none(), "a folder not there is not a failure to read it");
    assert_eq!((after.books, before.books), (2, 2));
    let mut titles: Vec<String> = crate::folder::index::load(&data).unwrap().into_iter().map(|b| b.title).collect();
    titles.sort();
    assert_eq!(titles, ["Lavinia", "The Dispossessed"]);
    // plugged in again, it is read as before
    fs::rename(root.join("elsewhere"), &folder).unwrap();
    assert!(library::load(&data).unwrap().unwrap().folder_reachable);
    crate::folder::index::close(&data);
    let _ = fs::remove_dir_all(&root);
}

/// A PNG of `width` × `height` pixels in colour with transparency, as its header says; the pixels
/// themselves are one. (Decoding it whole would ask for `width × height × 4` bytes.)
fn png_said(width: u32, height: u32) -> Vec<u8> {
    let mut png = Vec::new();
    image::DynamicImage::new_rgba8(1, 1).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    assert_eq!(&png[12..16], b"IHDR");
    png[16..20].copy_from_slice(&width.to_be_bytes());
    png[20..24].copy_from_slice(&height.to_be_bytes());
    let mut crc = flate2::Crc::new();
    crc.update(&png[12..29]);
    png[29..33].copy_from_slice(&crc.sum().to_be_bytes());
    png
}

#[test]
fn a_cover_that_is_not_a_picture_or_too_large_to_decode_leaves_its_book_without_a_thumbnail() {
    // the audit, finding 7: a file made to harm must not close the window
    let root = scratch("hostile");
    let (_, data) = library_of(
        &root,
        &[
            book("card-text", "Not a picture", Some(b"<html>not a cover</html>".to_vec())),
            // 30,000 × 30,000 in colour: 3.6 GB once decoded
            book("card-huge", "Too large", Some(png_said(30_000, 30_000))),
            book("card-fine", "A real cover", Some(jpeg(400, 600))),
        ],
    );
    let view = library::load(&data).unwrap().unwrap();
    assert_eq!(view.books, 3);
    assert!(view.reading_failed.is_none());
    crate::folder::index::wait_for_thumbs(&data);
    assert!(!thumbs_dir(&data).join(thumb_name("card-text")).exists());
    assert!(!thumbs_dir(&data).join(thumb_name("card-huge")).exists());
    assert!(thumbs_dir(&data).join(thumb_name("card-fine")).is_file());
    crate::folder::index::close(&data);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_jpeg_cover_beyond_the_converters_limits_gets_its_thumbnail_read_smaller() {
    // what the converter refuses (`convert::bounds::picture`), a thumbnail no longer leaves without
    // one when it is a JPEG: it is decoded at an eighth of its size, never whole. A cover of
    // 30,000 × 30,000 would be 900 MB decoded whole in grey, 2.7 GB in colour; at an eighth it is
    // 14 MB. (Until session 12 of version 0.6 it was refused, and its book had no thumbnail.)
    let root = scratch("beyond");
    let huge = crate::convert::bounds::jpeg_said(30_000, 30_000);
    let (_, data) = library_of(&root, &[book("card-huge", "Very large", Some(huge.clone())), book("card-wide", "Very wide", Some(jpeg(25_000, 1)))]);
    assert!(crate::convert::bounds::picture(&huge).is_err(), "the converter refuses it");
    library::load(&data).unwrap().unwrap();
    crate::folder::index::wait_for_thumbs(&data);
    let thumb = image::open(thumbs_dir(&data).join(thumb_name("card-huge"))).unwrap();
    assert_eq!((thumb.width(), thumb.height()), (360, 360));
    // one pixel high: read at half its width, 12,500 × 1
    let wide = image::open(thumbs_dir(&data).join(thumb_name("card-wide"))).unwrap();
    assert_eq!((wide.width(), wide.height()), (12_500, 1));
    crate::folder::index::close(&data);
    let _ = fs::remove_dir_all(&root);
}
