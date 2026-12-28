//! A PDF of pages to look at (a comic, a scan without text) made into a CBZ: a picture a page, in
//! the order of the pages, in a zip.
//!
//! Such a PDF has no text to flow into an EPUB (`convertPdfNoText`), but a reader that opens
//! comics shows its pages one a screen, fitted to it, better than it shows a PDF. A page that is a
//! picture alone gives that picture, written as the PDF holds it when its format allows:
//! a JPEG is kept byte for byte, never decoded, unless it is CMYK (made RGB, as many readers show
//! CMYK inverted) or stands turned or mirrored on its page (turned back, so that it stands as the
//! page shows it). The other pictures (Flate, fax, JBIG2…) are made into a PNG, or a JPEG when that
//! is smaller, as in a book made from a PDF (`pictures.rs`). Nothing is decoded beyond the limits
//! of `bounds.rs`.
//!
//! Any other page is drawn into a picture (`draw.rs`): one with no picture covering most of it (words
//! or a drawing alone, a page cut into strips), one with visible text or paths over its picture (the
//! bubbles and the words of a comic), one whose picture goes well past the page's edges, stands
//! askew, can be seen through (it has a mask, or the page draws it under a transparency or a
//! blending), or is one no e-reader shows (JPEG 2000). It looks as the PDF shows it, but its text is
//! then part of the picture: it can no longer be selected or searched. How many pages were drawn is
//! said, so that the window can tell. What the picture hides (a white page or a scan's recognised
//! text behind it) and what nobody sees (invisible text over it) do not make a page one to draw.
//!
//! The files are named `001.jpg`, `002.png`… (as many digits as the last number needs, three at
//! least), so that every program sorts them in the order of the pages. A page that draws nothing
//! is left out. A page that cannot be drawn whole refuses the book with `convertPdfPageNotDrawn`, its
//! number said: a CBZ without some of its words or pictures would lose them without a word.

use super::draw::{self, Drawing};
use super::pictures::{self, Drawn};
use crate::error::{AppError, AppResult};
use pdfboss_core::{Document, Matrix, ObjRef, Page};
use pdfboss_text::ReadingOrder;
use std::collections::HashSet;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// A picture covering at least this share of its page is the page (a margin around it allowed).
const PAGE_SHARE: f32 = 0.6;
/// The share of a picture that must be on its page for the page to be that picture: past it, the
/// rest would show what the page does not (a cover's whole spread behind its front).
const PAGE_SHOWN: f32 = 0.95;

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::new("convertFailed", e)
}

/// Makes a CBZ at `made` from the PDF at `source`, and gives how many of its pages were drawn (the
/// others are the PDF's own pictures). `progress` goes from 0 to 100.
pub fn write(source: &Path, made: &Path, cancel: &AtomicBool, progress: &dyn Fn(f32)) -> AppResult<usize> {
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
    let mut pages = Pages { doc: &doc, drawing: Drawing::default(), checked: HashSet::new(), drawn: 0, cancel };
    let mut written = 0usize;
    for index in 0..count {
        if cancel.load(Ordering::Relaxed) {
            return Err(AppError::new("cancelled", ""));
        }
        let page = doc.page(index).map_err(failed)?;
        let Some((extension, data)) = pages.picture(&page)? else { continue };
        written += 1;
        zip.start_file(format!("{written:0digits$}.{extension}"), stored).map_err(failed)?;
        zip.write_all(&data).map_err(failed)?;
        progress(100.0 * (index + 1) as f32 / count as f32);
    }
    if written == 0 {
        return Err(failed("the PDF's pages draw nothing"));
    }
    zip.finish().map_err(failed)?.flush()?;
    Ok(pages.drawn)
}

/// The pages of a PDF being made into pictures, one at a time.
struct Pages<'a> {
    doc: &'a Document,
    drawing: Drawing,
    /// The parts of the PDF found within the limits already, on an earlier page.
    checked: HashSet<ObjRef>,
    /// How many pages were drawn so far.
    drawn: usize,
    cancel: &'a AtomicBool,
}

impl Pages<'_> {
    /// The picture of a page, as the file to put in the CBZ (its extension and bytes). None for a
    /// page that draws nothing.
    fn picture(&mut self, page: &Page) -> AppResult<Option<(&'static str, Vec<u8>)>> {
        let doc = self.doc;
        let number = page.index + 1;
        let not_drawn = || AppError::new("convertPdfPageNotDrawn", number);
        let walked = pictures::walk_page(doc, page);
        let biggest = walked.drawn.iter().filter(|d| !d.stencil).max_by(|a, b| a.share.total_cmp(&b.share));
        // the text seen on the page (a character whose letter the PDF does not say is seen too)
        let crop = page.crop_box.normalize();
        let spans = pdfboss_text::extract_spans(doc, page, ReadingOrder::Content).map_err(|_| not_drawn())?;
        let seen: Vec<_> = spans
            .iter()
            .filter(|s| !s.invisible && (s.text.is_empty() || s.text.contains(|c: char| !c.is_whitespace())))
            .filter(|s| s.bbox.x1 > crop.x0 && s.bbox.x0 < crop.x1 && s.bbox.y1 > crop.y0 && s.bbox.y0 < crop.y1)
            .collect();
        let notes = doc.annotations(page).iter().any(|a| a.has_appearance && !a.flags.hidden() && !a.flags.no_view() && a.subtype != "Popup");
        if walked.drawn.is_empty() && walked.last_paint.is_none() && seen.is_empty() && !notes && !walked.partial {
            return Ok(None);
        }

        let alone = |picture: &Drawn| {
            let under = |last: Option<usize>| last.is_none_or(|last| last < picture.order);
            !picture.see_through
                && picture.share >= PAGE_SHARE
                && picture.shown() >= PAGE_SHOWN
                && picture.straight()
                && under(walked.last_paint)
                && (seen.is_empty() || (under(walked.last_text) && seen.iter().all(|s| picture.hides(s.bbox, crop))))
                && walked.drawn.iter().all(|other| other.order == picture.order || (other.order < picture.order && picture.covers(other)))
                && !notes
                && !walked.partial
        };
        if let Some(picture) = biggest.filter(|p| alone(p))
            && let Some((media_type, data)) = pictures::read(doc, picture)
        {
            let turn = Turn::of(picture, page.rotate);
            let made = if turn == Turn::UPRIGHT { Ok((media_type, data)) } else { turned(media_type, &data, turn) };
            // (a JPEG that does not open to be turned: the page is drawn)
            if let Ok((media_type, data)) = made {
                return Ok(Some((if media_type == "image/png" { "png" } else { "jpg" }, data)));
            }
        }

        if walked.partial || pictures::beyond_bounds(doc, page, &mut self.checked) {
            return Err(not_drawn());
        }
        let asked = draw::Page { index: page.index, density: biggest.map(Drawn::density), text: !seen.is_empty(), beyond: seen.iter().any(|s| !s.text.chars().all(draw::lent)) };
        let made = self.drawing.page(doc, asked, self.cancel)?.ok_or_else(not_drawn)?;
        self.drawn += 1;
        Ok(Some(made))
    }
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
    use super::super::tests::{hex, jpeg, jpeg_object, lines, pdf, picture_pdf};
    use super::*;
    use std::io::Read;

    /// The files of a CBZ, in the zip's order: their names and their bytes.
    type Files = Vec<(String, Vec<u8>)>;

    fn cbz_of(name: &str, data: &[u8]) -> AppResult<Files> {
        made_of(name, data).map(|(files, _)| files)
    }

    /// A CBZ made from the PDF `data`: its files, and how many of them were drawn.
    fn made_of(name: &str, data: &[u8]) -> AppResult<(Files, usize)> {
        let dir = std::env::temp_dir().join(format!("armarius-cbz-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (pdf, made) = (dir.join("album.pdf"), dir.join("album.cbz"));
        std::fs::write(&pdf, data).unwrap();
        let told = std::cell::RefCell::new(Vec::new());
        let result = write(&pdf, &made, &AtomicBool::new(false), &|p| told.borrow_mut().push(p)).map(|drawn| {
            assert_eq!(told.borrow().last(), Some(&100.0));
            let mut zip = zip::ZipArchive::new(File::open(&made).unwrap()).unwrap();
            let files = (0..zip.len())
                .map(|i| {
                    let mut entry = zip.by_index(i).unwrap();
                    let mut bytes = Vec::new();
                    entry.read_to_end(&mut bytes).unwrap();
                    (entry.name().unwrap().to_string(), bytes)
                })
                .collect();
            (files, drawn)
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

    const FULL: &str = "q 612 0 0 792 0 0 cm /Im1 Do Q ";

    /// The page drawn for `content`, over a picture of the page all of one light colour.
    fn drawn(name: &str, content: &str) -> image::RgbImage {
        let light = image::RgbImage::from_pixel(64, 80, image::Rgb([250, 220, 180]));
        let mut data = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 90).encode_image(&light).unwrap();
        let (files, drawn) = made_of(name, &picture_pdf(&[FULL.to_string(), content.to_string()], &[jpeg_object(&data, 64, 80)])).expect(name);
        assert_eq!((files.len(), drawn), (2, 1), "{name}: the first page copied, the second drawn");
        assert_eq!(files[0].1, data, "{name}: the first page byte for byte");
        image::load_from_memory(&files[1].1).expect(name).to_rgb8()
    }

    fn near(pixel: &image::Rgb<u8>, colour: [u8; 3]) -> bool {
        pixel.0.iter().zip(colour).all(|(a, b)| a.abs_diff(b) < 12)
    }

    /// How many pixels are dark in the part of a page from `top` to `bottom` (shares of its height).
    fn dark(page: &image::RgbImage, top: f32, bottom: f32) -> usize {
        let at = |share: f32| (share * page.height() as f32) as u32;
        page.enumerate_pixels().filter(|(_, y, p)| (at(top)..at(bottom)).contains(y) && p.0.iter().all(|&c| c < 90)).count()
    }

    #[test]
    fn draws_a_page_that_is_not_a_picture_alone() {
        const PAPER: [u8; 3] = [250, 220, 180];
        const WHITE: [u8; 3] = [255; 3];
        // the words of a comic written over its picture as text: on it still, for the largest of
        // the usual screens
        let words = drawn("words", &(FULL.to_string() + &lines("Bubble", 700.0, 3, false)));
        assert_eq!(words.dimensions(), (1404, 1817));
        assert!(near(words.get_pixel(20, 20), PAPER) && dark(&words, 0.1, 0.2) > 2000 && dark(&words, 0.3, 1.0) == 0);
        // a single letter over it is not lost either
        assert!(dark(&drawn("letter", &(FULL.to_string() + "BT /F1 40 Tf 300 400 Td (A) Tj ET")), 0.4, 0.6) > 500);
        // a frame drawn over the picture
        let frame = drawn("frame", &(FULL.to_string() + "0 G 4 w 20 20 572 752 re S"));
        assert!(near(frame.get_pixel(46, 900), [0; 3]) && near(frame.get_pixel(700, 900), PAPER));
        // a small picture on a page of its own
        let small = drawn("small", "q 200 0 0 200 206 296 cm /Im1 Do Q");
        assert!(near(small.get_pixel(10, 10), WHITE) && near(small.get_pixel(702, 908), PAPER));
        // text alone; a drawing alone
        let text = drawn("text", &lines("Chapter", 740.0, 30, false));
        assert!(near(text.get_pixel(5, 5), WHITE) && dark(&text, 0.0, 0.6) > 20_000);
        assert!(near(drawn("paths", "0 0 1 rg 100 100 412 592 re f").get_pixel(702, 908), [0, 0, 255]));
        // a page cut into two strips, the second larger than the share of a page
        let strips = drawn("strips", "q 612 0 0 250 0 542 cm /Im1 Do Q q 612 0 0 542 0 0 cm /Im1 Do Q");
        assert!(near(strips.get_pixel(702, 100), PAPER) && near(strips.get_pixel(702, 1700), PAPER));
        // a second picture over the first
        drawn("over", &(FULL.to_string() + "q 100 0 0 100 256 346 cm /Im1 Do Q"));
        // a caption written before the picture, in the margin it leaves
        assert!(dark(&drawn("caption", "BT /F1 12 Tf 72 20 Td (A caption) Tj ET q 612 0 0 700 0 92 cm /Im1 Do Q"), 0.9, 1.0) > 100);
    }

    #[test]
    fn copies_a_picture_whose_page_shows_nothing_more() {
        let picture = jpeg(64, 80, 100);
        for (name, content) in [
            // a scan with its text recognised, drawn invisible over it
            ("scan", FULL.to_string() + &lines("Recognised", 740.0, 30, true)),
            // or visible, under it
            ("under", lines("Recognised", 740.0, 30, false) + FULL),
            // words past the page's edges
            ("marks", FULL.to_string() + "BT /F1 12 Tf 72 -40 Td (Printer's marks) Tj ET"),
            // a small picture under it
            ("hidden", "q 100 0 0 100 256 346 cm /Im1 Do Q ".to_string() + FULL),
        ] {
            let (files, drawn) = made_of(name, &picture_pdf(&[content], &[jpeg_object(&picture, 64, 80)])).expect(name);
            assert_eq!((files.len(), drawn), (1, 0), "{name}");
            assert_eq!(files[0].1, picture, "{name}: byte for byte");
        }
    }

    /// The front of a cover whose picture is the whole spread: the page's box alone is drawn, as
    /// fine as the picture.
    #[test]
    fn draws_what_the_page_shows_of_a_larger_picture() {
        let spread = image::RgbImage::from_fn(3200, 1600, |x, _| if x < 1600 { image::Rgb([220, 20, 20]) } else { image::Rgb([20, 20, 220]) });
        let mut data = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 90).encode_image(&spread).unwrap();
        // the right half on the page, 612 × 612 points of it
        let content = "q 1224 0 0 612 -612 90 cm /Im1 Do Q".to_string();
        let (files, drawn) = made_of("spread", &picture_pdf(&[content], &[jpeg_object(&data, 3200, 1600)])).unwrap();
        let page = image::load_from_memory(&files[0].1).unwrap().to_rgb8();
        assert_eq!((drawn, page.dimensions()), (1, (1600, 2071)));
        assert!(near(page.get_pixel(5, 1000), [20, 20, 220]) && near(page.get_pixel(1590, 1000), [20, 20, 220]));
    }

    /// One page with the resources given, the objects `more` from 4 on.
    fn page_with(resources: &str, content: &str, more: &[&str]) -> Vec<u8> {
        let content = format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len());
        let page = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << {resources} >> /Contents 4 0 R >>");
        let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", page.as_str(), content.as_str()];
        objects.extend(more);
        pdf(&objects, "")
    }

    #[test]
    fn refuses_a_page_that_cannot_be_drawn_whole() {
        let refused = |name: &str, data: Vec<u8>| {
            let e = made_of(name, &data).map(|(files, drawn)| (files.len(), drawn)).expect_err(name);
            assert_eq!((e.code, e.detail.as_str()), ("convertPdfPageNotDrawn", "1"), "{name}");
        };
        let words = "BT /F1 12 Tf 72 700 Td <00410042> Tj ET";
        // Japanese in a font the PDF does not hold: nothing can stand in for it
        let japanese = [
            "<< /Type /Font /Subtype /Type0 /BaseFont /Ryumin-Light /Encoding /UniJIS-UCS2-H /DescendantFonts [6 0 R] >>",
            "<< /Type /Font /Subtype /CIDFontType0 /BaseFont /Ryumin-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 2 >> /FontDescriptor 7 0 R >>",
            "<< /Type /FontDescriptor /FontName /Ryumin-Light /Flags 4 /FontBBox [0 -200 1000 900] /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 >>",
        ];
        refused("japanese", page_with("/Font << /F1 5 0 R >>", words, &japanese));
        // Russian, the same: the fonts lent have no such letters
        let russian = "<< /Type /Font /Subtype /Type1 /BaseFont /Arial /Encoding << /Type /Encoding /Differences [65 /afii10017 /afii10018] >> >>";
        refused("russian", page_with("/Font << /F1 5 0 R >>", "BT /F1 12 Tf 72 700 Td (AB) Tj ET", &[russian]));
        // a picture that says it is far too large, by its dictionary or by itself
        let huge = "<< /Type /XObject /Subtype /Image /Width 60000 /Height 60000 /ColorSpace /DeviceGray /BitsPerComponent 8 /Length 1 >>\nstream\n0\nendstream";
        let small = "q 100 0 0 100 100 100 cm /Im1 Do Q";
        refused("huge", page_with("/XObject << /Im1 5 0 R >>", small, &[huge]));
        let liar = jpeg_object(&crate::convert::bounds::jpeg_said(60000, 60000), 10, 10);
        refused("liar", page_with("/XObject << /Im1 5 0 R >>", small, &[&liar]));
        // a picture that does not read
        let broken = "<< /Type /XObject /Subtype /Image /Width 100 /Height 100 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length 4 >>\nstream\nnone\nendstream";
        refused("broken", page_with("/XObject << /Im1 5 0 R >>", small, &[broken]));
        // a form that draws itself without end
        let form = "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /XObject << /Fm1 5 0 R >> >> /Length 8 >>\nstream\n/Fm1 Do \nendstream";
        refused("form", page_with("/XObject << /Fm1 5 0 R >>", "/Fm1 Do", &[form]));
        // the same in a pattern; a pattern laid millions of times over itself
        let pattern = |cell: &str, step: &str, content: &str| {
            format!(
                "<< /Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox {cell} /XStep {step} /YStep {step} /Resources << /XObject << /Fm1 5 0 R >> >> /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            )
        };
        let filled = "/Pattern cs /P1 scn 0 0 612 792 re f";
        refused("form in a pattern", page_with("/Pattern << /P1 6 0 R >>", filled, &[form, &pattern("[0 0 9 9]", "9", "/Fm1 Do")]));
        refused("pattern", page_with("/Pattern << /P1 6 0 R >>", filled, &[form, &pattern("[0 0 612 792]", "0.01", "0 0 1 rg 0 0 612 792 re f")]));
    }

    /// A picture drawn on a thread of its own is left when the user stops.
    #[test]
    fn stops_while_a_page_is_drawn() {
        let doc = Document::load(picture_pdf(&["0 g 10 10 100 100 re f".to_string()], &[])).unwrap();
        let mut pages = Pages { doc: &doc, drawing: Drawing::default(), checked: HashSet::new(), drawn: 0, cancel: &AtomicBool::new(false) };
        assert_eq!(pages.picture(&doc.page(0).unwrap()).unwrap().unwrap().0, "png");
        assert_eq!(pages.drawn, 1);
        // a page of many large rectangles: seconds to draw
        let doc = Document::load(picture_pdf(&["0 g 10 10 500 500 re f ".repeat(200_000)], &[])).unwrap();
        let cancel = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(300));
                cancel.store(true, Ordering::Relaxed);
            });
            let started = std::time::Instant::now();
            let mut pages = Pages { doc: &doc, drawing: Drawing::default(), checked: HashSet::new(), drawn: 0, cancel: &cancel };
            let ended = pages.picture(&doc.page(0).unwrap()).map(|_| ()).unwrap_err();
            println!("stopped after {:?}", started.elapsed());
            assert_eq!(ended.code, "cancelled");
        });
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

    /// A JPEG of one colour.
    fn plain_jpeg(colour: [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&image::RgbImage::from_pixel(64, 80, image::Rgb(colour))).unwrap();
        out
    }

    const RED: [u8; 3] = [230, 20, 20];
    const BLUE: [u8; 3] = [20, 20, 230];

    /// A page with a red picture `/Im1`, a blue one `/Im2` that has `more` in its dictionary, a mask
    /// of `mask` (object 7), and the states and the form (object 8) given.
    fn layered(name: &str, content: &str, more: &str, mask: &str, states: &str, form: &str) -> (Files, usize) {
        let red = jpeg_object(&plain_jpeg(RED), 64, 80);
        let blue = jpeg_object(&plain_jpeg(BLUE), 64, 80).replacen("/Subtype /Image", &format!("/Subtype /Image {more}"), 1);
        let resources = format!("/XObject << /Im1 5 0 R /Im2 6 0 R /Fm1 8 0 R >> /ExtGState << {states} >> /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >> >>");
        let form = format!("<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /XObject << /Im2 6 0 R >> /ExtGState << {states} >> >> {form}");
        made_of(name, &page_with(&resources, content, &[&red, &blue, mask, &form])).expect(name)
    }

    /// A grey picture of the size of the others, every sample `value`; `kind` says which mask it is.
    fn mask_of(value: u8, kind: &str) -> String {
        let samples = hex(&vec![value; 64 * 80]);
        format!("<< /Type /XObject /Subtype /Image /Width 64 /Height 80 {kind} /Filter /ASCIIHexDecode /Length {} >>\nstream\n{samples}\nendstream", samples.len())
    }

    const GREY: &str = "/ColorSpace /DeviceGray /BitsPerComponent 8";
    const FULL_2: &str = "q 612 0 0 792 0 0 cm /Im2 Do Q ";
    const NO_FORM: &str = "/Length 0 >>\nstream\n\nendstream";

    /// A picture one can see through is not the page alone: what is under it shows, and is drawn.
    #[test]
    fn draws_what_a_see_through_picture_lets_show() {
        let both = FULL.to_string() + FULL_2;
        let under = |state: &str| format!("{FULL}q /{state} gs 612 0 0 792 0 0 cm /Im2 Do Q");
        let in_form = |group: &str, content: &str| format!("{group} /Length {} >>\nstream\n{content}\nendstream", content.len());
        let states = "/Gone << /ca 0 >> /Dark << /BM /Multiply >> /Either << /BM [/Unheard /Darken] >> /Plain << /ca 1 /BM /Normal /SMask /None >>";
        let one_bit = hex(&[0xFF; 8 * 80]);
        let stencil =
            format!("<< /Type /XObject /Subtype /Image /Width 64 /Height 80 /ImageMask true /BitsPerComponent 1 /Filter /ASCIIHexDecode /Length {} >>\nstream\n{one_bit}\nendstream", one_bit.len());
        let grey = mask_of(0, GREY);
        let group = "/Group << /S /Transparency >>";
        for (name, content, more, mask, form) in [
            ("soft mask", both.clone(), "/SMask 7 0 R", &grey, NO_FORM.to_string()),
            ("stencil", both.clone(), "/Mask 7 0 R", &stencil, NO_FORM.to_string()),
            ("transparency", under("Gone"), "", &grey, NO_FORM.to_string()),
            // the state set around a form holds for what the form draws, a group or not
            ("form", format!("{FULL}/Gone gs /Fm1 Do"), "", &grey, in_form("", FULL_2)),
            ("group", format!("{FULL}/Gone gs /Fm1 Do"), "", &grey, in_form(group, &format!("/Plain gs {FULL_2}"))),
        ] {
            let (files, drawn) = layered(name, &content, more, mask, states, &form);
            assert_eq!((files.len(), drawn), (1, 1), "{name}: drawn");
            let page = image::load_from_memory(&files[0].1).unwrap().to_rgb8();
            assert!(near(page.get_pixel(page.width() / 2, page.height() / 2), RED), "{name}: the picture under it shows");
        }
        // blue multiplied by red, or the darker of the two: neither picture alone
        for state in ["Dark", "Either"] {
            let (files, drawn) = layered(state, &under(state), "", &grey, states, NO_FORM);
            let page = image::load_from_memory(&files[0].1).unwrap().to_rgb8();
            assert_eq!(drawn, 1, "{state}");
            assert!(page.get_pixel(page.width() / 2, page.height() / 2).0.iter().all(|&c| c < 60), "{state}");
        }
        // a colour that is not painted; a mask of the page's own
        assert_eq!(layered("colour key", &both, "/Mask [0 255 0 255 0 255]", &grey, states, NO_FORM).1, 1);
        let masked = "/Masked << /SMask << /S /Luminosity /G 8 0 R >> >>";
        assert_eq!(layered("page mask", &format!("{FULL}/Masked gs {FULL_2}"), "", &grey, masked, &in_form(group, "0 g 0 0 612 792 re f")).1, 1);
        // the words under it show too, and a page it is alone on is drawn as the page shows it
        let (files, drawn) = layered("words", &(lines("Bubble", 700.0, 3, false) + FULL_2), "/SMask 7 0 R", &grey, states, NO_FORM);
        assert!(drawn == 1 && dark(&image::load_from_memory(&files[0].1).unwrap().to_rgb8(), 0.1, 0.2) > 2000);
        let (files, drawn) = layered("single", FULL_2, "/SMask 7 0 R", &grey, states, NO_FORM);
        assert!(drawn == 1 && near(image::load_from_memory(&files[0].1).unwrap().to_rgb8().get_pixel(100, 100), [255; 3]));
    }

    /// An opaque picture is still copied byte for byte, whatever was see-through before it.
    #[test]
    fn copies_an_opaque_picture_over_a_see_through_one() {
        let states = "/Gone << /ca 0 >> /Plain << /ca 1 /BM /Normal /SMask /None >> /Lines << /LW 2 /CA 0.5 >>";
        for (name, content) in [
            ("over", format!("q /Gone gs {FULL}Q {FULL_2}")),
            ("set back", format!("/Gone gs {FULL}/Plain gs {FULL_2}")),
            // (the transparency of lines alone, which a picture does not take)
            ("lines", format!("/Lines gs {FULL_2}")),
        ] {
            let (files, drawn) = layered(name, &content, "", &mask_of(0, GREY), states, NO_FORM);
            assert_eq!((files.len(), drawn), (1, 0), "{name}");
            assert_eq!(files[0].1, plain_jpeg(BLUE), "{name}: byte for byte");
        }
    }
}
