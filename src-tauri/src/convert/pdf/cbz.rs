//! A PDF of pictures of pages (a comic, a scan without text) made into a CBZ: the pictures, one a
//! page, in the order of the pages, in a zip.
//!
//! Such a PDF has no text to flow into an EPUB (`convertPdfNoText`), but a reader that opens
//! comics shows its pages one a screen, fitted to it, better than it shows a PDF. Each page gives
//! the picture that covers it; the picture is written as the PDF holds it when its format allows:
//! a JPEG is kept byte for byte, never decoded, unless it is CMYK (made RGB, as many readers show
//! CMYK inverted) or stands turned or mirrored on its page (turned back, so that it stands as the
//! page shows it). The other pictures (Flate, fax, JBIG2…) are made into a PNG, or a JPEG when that
//! is smaller, as in a book made from a PDF (`pictures.rs`); JPEG 2000, which no e-reader shows,
//! is refused. Nothing is decoded beyond the limits of `bounds.rs`.
//!
//! The files are named `001.jpg`, `002.png`… (as many digits as the last number needs, three at
//! least), so that every program sorts them in the order of the pages. A page that draws nothing
//! is left out. A page that is not a picture alone is refused with `convertPdfNotPictures`, its
//! number said: one with no picture covering most of it, one with visible text (the words of a
//! comic's bubbles written as text, which a picture of the page would not have), or one with paths
//! drawn over its picture (frames, lettering drawn as shapes). Paths under the picture (a white
//! page behind it) are fine: the picture covers them.

use super::pictures::{self, Drawn};
use crate::error::{AppError, AppResult};
use pdfboss_core::{Document, Matrix, Page};
use pdfboss_text::ReadingOrder;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// A picture covering at least this share of its page is the page (a margin around it allowed).
const PAGE_SHARE: f32 = 0.6;
/// Visible letters past which a page has text of its own (a stray mark or page number allowed).
const PAGE_LETTERS: usize = 10;

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::new("convertFailed", e)
}

/// Makes a CBZ at `made` from the PDF at `source`. `progress` goes from 0 to 100.
pub fn write(source: &Path, made: &Path, cancel: &AtomicBool, progress: &dyn Fn(f32)) -> AppResult<()> {
    let doc = match Document::load(std::fs::read(source)?) {
        Ok(doc) => doc,
        Err(pdfboss_core::Error::Encrypted) => return Err(AppError::new("convertDrm", "")),
        Err(e) => return Err(failed(e)),
    };
    if doc.is_locked() {
        return Err(AppError::new("convertDrm", ""));
    }
    let count = doc.page_count();
    if count == 0 {
        return Err(failed("the PDF has no pages"));
    }
    let digits = count.to_string().len().max(3);
    let mut zip = zip::ZipWriter::new(BufWriter::new(File::create(made)?));
    // (pictures are compressed already)
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(false);
    let mut written = 0usize;
    for index in 0..count {
        if cancel.load(Ordering::Relaxed) {
            return Err(AppError::new("cancelled", ""));
        }
        let page = doc.page(index).map_err(failed)?;
        let Some((extension, data)) = page_picture(&doc, &page)? else { continue };
        written += 1;
        zip.start_file(format!("{written:0digits$}.{extension}"), stored).map_err(failed)?;
        zip.write_all(&data).map_err(failed)?;
        progress(100.0 * (index + 1) as f32 / count as f32);
    }
    if written == 0 {
        return Err(failed("the PDF's pages draw nothing"));
    }
    zip.finish().map_err(failed)?.flush()?;
    Ok(())
}

/// The picture of a page, as the file to put in the CBZ (its extension and bytes). None for a
/// page that draws nothing.
fn page_picture(doc: &Document, page: &Page) -> AppResult<Option<(&'static str, Vec<u8>)>> {
    let number = page.index + 1;
    let not_pictures = || AppError::new("convertPdfNotPictures", number);
    let (drawn, last_paint) = pictures::walk_page(doc, page);
    let letters: usize =
        pdfboss_text::extract_spans(doc, page, ReadingOrder::Content).unwrap_or_default().iter().filter(|s| !s.invisible).map(|s| s.text.chars().filter(|c| c.is_alphanumeric()).count()).sum();
    let biggest = drawn.iter().filter(|d| !d.stencil).max_by(|a, b| a.share.total_cmp(&b.share));
    let Some(picture) = biggest else {
        return if letters == 0 && last_paint.is_none() { Ok(None) } else { Err(not_pictures()) };
    };
    if picture.share < PAGE_SHARE || letters > PAGE_LETTERS || last_paint.is_some_and(|p| p > picture.order) {
        return Err(not_pictures());
    }
    let (media_type, data) = pictures::read(doc, picture).ok_or_else(|| failed(format!("the picture of page {number} cannot be read (JPEG 2000, damaged, or too large)")))?;
    let turn = Turn::of(picture, page.rotate);
    let (media_type, data) = if turn == Turn::UPRIGHT { (media_type, data) } else { turned(media_type, &data, turn).map_err(|e| failed(format!("page {number}: {}", e.detail)))? };
    Ok(Some((if media_type == "image/png" { "png" } else { "jpg" }, data)))
}

// ------------------------------------------------------------------ which way up

/// How a picture stands on the screen, as the directions its own right and its own down point to:
/// each is a quarter turn of the screen's right, (1, 0), and the screen's down, (0, 1).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    right: (i8, i8),
    down: (i8, i8),
}

impl Turn {
    const UPRIGHT: Turn = Turn { right: (1, 0), down: (0, 1) };

    /// How the picture `d` stands on its page shown turned by `rotate` degrees clockwise.
    fn of(d: &Drawn, rotate: i32) -> Turn {
        Turn::from_matrix(d.ctm, rotate)
    }

    fn from_matrix(m: Matrix, rotate: i32) -> Turn {
        // the picture fills the unit square, its first row at the top (y = 1): its right is the
        // matrix's first column, its down the second one reversed; the page's y goes up, the
        // screen's down
        let snap = |x: f32, y: f32| -> (i8, i8) { if x.abs() >= y.abs() { (if x >= 0.0 { 1 } else { -1 }, 0) } else { (0, if y >= 0.0 { 1 } else { -1 }) } };
        let mut turn = Turn { right: snap(m.a, -m.b), down: snap(-m.c, m.d) };
        // the page turned clockwise on the screen: (x, y) goes to (-y, x)
        for _ in 0..(rotate.rem_euclid(360) / 90) {
            let quarter = |(x, y): (i8, i8)| (-y, x);
            turn = Turn { right: quarter(turn.right), down: quarter(turn.down) };
        }
        turn
    }
}

/// A picture made to stand upright: decoded (within the limits), turned or mirrored, and written
/// again as a PNG when it was one, else as a JPEG.
fn turned(media_type: &'static str, data: &[u8], turn: Turn) -> AppResult<(&'static str, Vec<u8>)> {
    let picture = crate::convert::bounds::picture(data)?;
    let picture = match (turn.right, turn.down) {
        ((1, 0), (0, 1)) => picture,
        ((-1, 0), (0, 1)) => picture.fliph(),
        ((1, 0), (0, -1)) => picture.flipv(),
        ((-1, 0), (0, -1)) => picture.rotate180(),
        ((0, 1), (-1, 0)) => picture.rotate90(),
        ((0, -1), (1, 0)) => picture.rotate270(),
        ((0, 1), (1, 0)) => picture.rotate90().fliph(),
        ((0, -1), (-1, 0)) => picture.rotate270().fliph(),
        // (a right and a down along the same line: a picture squashed flat, shown as it is)
        _ => picture,
    };
    let mut out = Vec::new();
    if media_type == "image/png" {
        picture.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).map_err(failed)?;
        Ok(("image/png", out))
    } else {
        let rgb = picture.to_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&rgb).map_err(failed)?;
        Ok(("image/jpeg", out))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{hex, jpeg, jpeg_object, lines, picture_pdf};
    use super::*;
    use std::io::Read;

    /// A CBZ made from the PDF `data`: the names of its files, in the zip's order, and their bytes.
    fn cbz_of(name: &str, data: &[u8]) -> AppResult<Vec<(String, Vec<u8>)>> {
        let dir = std::env::temp_dir().join(format!("armarius-cbz-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (pdf, made) = (dir.join("album.pdf"), dir.join("album.cbz"));
        std::fs::write(&pdf, data).unwrap();
        let told = std::cell::RefCell::new(Vec::new());
        let result = write(&pdf, &made, &AtomicBool::new(false), &|p| told.borrow_mut().push(p)).map(|()| {
            assert_eq!(told.borrow().last(), Some(&100.0));
            let mut zip = zip::ZipArchive::new(File::open(&made).unwrap()).unwrap();
            (0..zip.len())
                .map(|i| {
                    let mut entry = zip.by_index(i).unwrap();
                    let mut bytes = Vec::new();
                    entry.read_to_end(&mut bytes).unwrap();
                    (entry.name().unwrap().to_string(), bytes)
                })
                .collect()
        });
        std::fs::remove_dir_all(&dir).ok();
        result
    }

    /// A flat picture of `w` × `h` pixels, its samples as they are: red above, blue below.
    fn flat_object(w: u32, h: u32) -> String {
        let mut samples = Vec::new();
        for y in 0..h {
            for _ in 0..w {
                samples.extend_from_slice(if y < h / 2 { &[255, 0, 0] } else { &[0, 0, 255] });
            }
        }
        let samples = hex(&samples);
        format!(
            "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length {} >>
stream
{samples}
endstream",
            samples.len()
        )
    }

    /// A JPEG red above and blue below, as a scanned page whose top and bottom can be told apart.
    fn two_colour_jpeg(w: u32, h: u32) -> Vec<u8> {
        let picture = image::RgbImage::from_fn(w, h, |_, y| if y < h / 2 { image::Rgb([230, 20, 20]) } else { image::Rgb([20, 20, 230]) });
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&picture).unwrap();
        out
    }

    #[test]
    fn makes_a_cbz_of_the_pages_in_their_order() {
        let first = jpeg(64, 80, 100);
        let last = two_colour_jpeg(64, 80);
        let full = |name: &str| format!("q 612 0 0 792 0 0 cm /{name} Do Q");
        let pages = [
            // a JPEG covering the page
            full("Im1"),
            // a page that draws nothing
            String::new(),
            // a white page under a picture with a margin around it
            "1 g 0 0 612 792 re f q 540 0 0 700 36 46 cm /Im2 Do Q".to_string(),
            // a JPEG drawn upside down: turned back
            "q 612 0 0 -792 0 792 cm /Im3 Do Q".to_string(),
        ];
        let data = picture_pdf(&pages, &[jpeg_object(&first, 64, 80), flat_object(64, 80), jpeg_object(&last, 64, 80)]);
        let files = cbz_of("order", &data).expect("made");
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["001.jpg", "002.png", "003.jpg"]);
        assert_eq!(files[0].1, first, "the JPEG byte for byte");
        let png = image::load_from_memory(&files[1].1).expect("a PNG").to_rgb8();
        assert_eq!((png.get_pixel(0, 0).0, png.get_pixel(0, 79).0), ([255, 0, 0], [0, 0, 255]));
        let turned = image::load_from_memory(&files[2].1).expect("a JPEG").to_rgb8();
        assert!(turned.get_pixel(32, 2).0[2] > 150 && turned.get_pixel(32, 77).0[0] > 150, "blue above, red below: as the page shows it");
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, names);
    }

    #[test]
    fn names_sort_past_a_thousand_pages() {
        let pages = vec!["q 612 0 0 792 0 0 cm /Im1 Do Q".to_string(); 1001];
        let files = cbz_of("thousand", &picture_pdf(&pages, &[jpeg_object(&jpeg(64, 80, 10), 64, 80)])).expect("made");
        assert_eq!((files[0].0.as_str(), files[1000].0.as_str()), ("0001.jpg", "1001.jpg"));
    }

    #[test]
    fn refuses_a_page_that_is_not_a_picture_alone() {
        let picture = || jpeg_object(&jpeg(64, 80, 100), 64, 80);
        let full = "q 612 0 0 792 0 0 cm /Im1 Do Q ";
        let refused = |name: &str, second: String| cbz_of(name, &picture_pdf(&[full.to_string(), second], &[picture()])).map(|_| ()).unwrap_err();
        // the words of a comic written over its picture as text
        let words = refused("words", full.to_string() + &lines("Bubble", 700.0, 3, false));
        assert_eq!((words.code, words.detail.as_str()), ("convertPdfNotPictures", "2"));
        // a frame drawn over the picture
        assert_eq!(refused("frame", full.to_string() + "0 G 4 w 20 20 572 752 re S").code, "convertPdfNotPictures");
        // a small picture on a page of its own: not the page
        assert_eq!(refused("small", "q 200 0 0 200 206 296 cm /Im1 Do Q".to_string()).code, "convertPdfNotPictures");
        // text alone
        assert_eq!(refused("text", lines("Chapter", 740.0, 30, false)).code, "convertPdfNotPictures");
        // a scan with its text recognised, drawn invisible: its pictures make a CBZ
        let scan = picture_pdf(&[full.to_string() + &lines("Recognised", 740.0, 30, true)], &[picture()]);
        assert_eq!(cbz_of("scan", &scan).expect("made").len(), 1);
    }

    fn matrix(a: f32, b: f32, c: f32, d: f32) -> Matrix {
        Matrix { a, b, c, d, e: 0.0, f: 0.0 }
    }

    #[test]
    fn knows_which_way_up_a_picture_stands() {
        assert_eq!(Turn::from_matrix(matrix(612.0, 0.0, 0.0, 792.0), 0), Turn::UPRIGHT);
        // drawn upside down: its rows from the bottom
        assert_eq!(Turn::from_matrix(matrix(612.0, 0.0, 0.0, -792.0), 0), Turn { right: (1, 0), down: (0, -1) });
        // a page shown turned a quarter: the picture's right is now down
        assert_eq!(Turn::from_matrix(matrix(612.0, 0.0, 0.0, 792.0), 90), Turn { right: (0, 1), down: (-1, 0) });
        // drawn turned a quarter counterclockwise on a page turned a quarter clockwise: upright
        assert_eq!(Turn::from_matrix(matrix(0.0, 792.0, -612.0, 0.0), 90), Turn::UPRIGHT);
        assert_eq!(Turn::from_matrix(matrix(612.0, 0.0, 0.0, 792.0), -270), Turn::from_matrix(matrix(612.0, 0.0, 0.0, 792.0), 90));
    }
}
