//! A page of a PDF drawn into a picture, for the CBZ: the pages that are not a picture alone (the
//! bubbles and the words of a comic drawn over its artwork, a page in vectors, a page cut into
//! strips).
//!
//! hayro (MIT or Apache 2.0, pure Rust) draws; docs/TECH-CHOICES.md says why it does and not
//! pdfboss's own renderer. A page is drawn whole or not at all: what hayro says it could not read
//! (a picture, a font), and the letters it has no shape for in a font the PDF does not hold, refuse
//! the page, so that nothing is lost without a word.
//!
//! The drawing is done on a thread of its own, one page at a time. A page that never ends (a
//! pattern repeated without end) would otherwise hold the conversion, and its Stop, for ever: past
//! `PAGE_TIME` the page is refused, and a Stop is heard within a tenth of a second. The thread left
//! behind ends with its page. A panic in it is a page refused, and its stack is large enough for
//! forms drawn within forms.

use crate::convert::bounds::PICTURE_SIDE;
use crate::error::{AppError, AppResult};
use hayro::hayro_interpret::font::{FontQuery, StandardFont};
use hayro::hayro_interpret::{InterpreterSettings, InterpreterWarning};
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use pdfboss_core::Document;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

/// The screen a drawn page fills at least, its shorter and its longer side in pixels: the largest
/// of the usual e-readers (a Kobo Elipsa, 10.3 inches), so that the lettering is as sharp as they
/// show it.
const LEAST: (f32, f32) = (1404.0, 1872.0);
/// The screen a page is never drawn larger than: the largest sold (a Kindle Scribe). Between the
/// two, the page is drawn as fine as its own picture.
const MOST: (f32, f32) = (1860.0, 2480.0);
/// A page longer than this many times its width (a strip to scroll) is measured by its width.
const LONGEST: f32 = 2.0;
/// The most pixels a drawn page has (64 MB in memory): what a strip can come to.
const PIXELS: f32 = 16_000_000.0;
/// The quality of the JPEGs made, as for the pictures turned back upright.
const QUALITY: u8 = 90;
/// The longest a page may take to be drawn. The slowest of the real ones took half a second.
const PAGE_TIME: Duration = Duration::from_secs(120);
/// The stack of the drawing's thread.
const STACK: usize = 32 << 20;

/// A page to draw.
pub(super) struct Page {
    /// Its place in the PDF, from 0.
    pub index: usize,
    /// How fine its picture is, in pixels a point.
    pub density: Option<f32>,
    /// It shows characters (not only invisible ones, as a scan's recognised text).
    pub text: bool,
    /// Some of them are past the few hundred the fonts lent to a PDF have (`lent`).
    pub beyond: bool,
}

/// The characters the fonts lent in place of one the PDF does not hold can draw (Latin of western
/// Europe, as Windows and PDF's own encodings have it). What is not a letter is not looked at.
pub(super) fn lent(c: char) -> bool {
    !c.is_alphabetic() || c <= '\u{FF}' || "ŒœŠšŽžŸŁłıƒ\u{FB01}\u{FB02}".contains(c)
}

/// The file of a page drawn: its extension and its bytes. None when it could not be drawn whole.
type Made = Option<(&'static str, Vec<u8>)>;

/// The thread that draws, started at the first page to draw.
#[derive(Default)]
pub(super) struct Drawing {
    thread: Option<(SyncSender<Page>, Receiver<Made>)>,
}

impl Drawing {
    /// Draws a page of `doc`. None when it cannot be drawn whole; `cancelled` when stopped.
    pub(super) fn page(&mut self, doc: &Document, page: Page, cancel: &AtomicBool) -> AppResult<Made> {
        if self.thread.is_none() {
            let (ask, asked) = sync_channel::<Page>(1);
            let (give, given) = sync_channel::<Made>(1);
            let (data, count) = (doc.bytes().to_vec(), doc.page_count());
            std::thread::Builder::new().name("pdf-pages".into()).stack_size(STACK).spawn(move || work(data, count, &asked, &give))?;
            self.thread = Some((ask, given));
        }
        let Some((ask, given)) = &self.thread else { return Ok(None) };
        if ask.send(page).is_err() {
            return Ok(None);
        }
        let started = Instant::now();
        loop {
            match given.recv_timeout(Duration::from_millis(100)) {
                Ok(made) => return Ok(made),
                Err(_) if cancel.load(Ordering::Relaxed) => return Err(AppError::new("cancelled", "")),
                Err(RecvTimeoutError::Timeout) if started.elapsed() < PAGE_TIME => {}
                // (it takes too long, or the thread panicked)
                Err(_) => return Ok(None),
            }
        }
    }
}

/// The thread's work: each page asked for, until nobody asks any more.
fn work(data: Vec<u8>, count: usize, asked: &Receiver<Page>, give: &SyncSender<Made>) {
    // (two readers of PDFs that do not find the same pages in a damaged one: its numbers are not
    // to be trusted)
    let pdf = Pdf::new(data).ok().filter(|pdf| pdf.pages().len() == count);
    for page in asked {
        let made = pdf.as_ref().and_then(|pdf| draw(pdf, &page));
        if give.send(made).is_err() {
            return;
        }
    }
}

/// How many pixels a point a page of `width` × `height` points is drawn at, its picture having
/// `density`: see `LEAST` and `MOST`.
fn scale(width: f32, height: f32, density: Option<f32>) -> f32 {
    let (short, long) = (width.min(height), width.max(height));
    let fitting = |screen: (f32, f32)| (screen.0 / short).min(screen.1 / long.min(LONGEST * short));
    let (least, most) = (fitting(LEAST), fitting(MOST));
    let wanted = density.filter(|d| d.is_finite()).map_or(least, |d| d.clamp(least, most));
    wanted.min(PICTURE_SIDE as f32 / long).min((PIXELS / (width * height)).sqrt())
}

fn draw(pdf: &Pdf, page: &Page) -> Made {
    let on = pdf.pages().get(page.index)?;
    let (width, height) = on.render_dimensions();
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return None;
    }
    let scale = scale(width, height, page.density);
    let (w, h) = ((width * scale).round().max(1.0), (height * scale).round().max(1.0));

    let missed = Arc::new(Missed::default());
    let (told, asked) = (missed.clone(), missed.clone());
    let usual = InterpreterSettings::default().font_resolver;
    let settings = InterpreterSettings {
        warning_sink: Arc::new(move |warning| match warning {
            InterpreterWarning::ImageDecodeFailure => told.picture.store(true, Ordering::Relaxed),
            InterpreterWarning::UnsupportedFont => told.font.store(true, Ordering::Relaxed),
            // (a note that says it has a look and has none that can be read: the page is whole)
            _ => {}
        }),
        // a font the PDF does not hold is lent one of the 14 every PDF reader has, when it writes
        // in Latin letters; none of them has Chinese, Japanese or Korean
        font_resolver: Arc::new(move |query| {
            match query {
                FontQuery::Standard(StandardFont::Symbol | StandardFont::ZapfDingBats) => {}
                FontQuery::Fallback(font) if font.character_collection.is_some() => asked.font.store(true, Ordering::Relaxed),
                _ => asked.lent.store(true, Ordering::Relaxed),
            }
            usual(query)
        }),
        ..Default::default()
    };
    // (a cache for this page only: kept for the whole book it would hold every picture of it)
    let cache = RenderCache::new();
    // the artwork made larger is smoothed, as every reader of PDFs shows it
    let render = RenderSettings { force_image_interpolation: true, ..Default::default() };
    // (hayro rounds the size down: a hundredth of a pixel more, and it is the one asked for)
    let size = PixmapSettings { x_scale: (w + 0.01) / width, y_scale: (h + 0.01) / height, bg_color: WHITE };
    let drawn = hayro::render(on, &cache, &settings, &render, &size);

    let is = |missed: &AtomicBool| missed.load(Ordering::Relaxed);
    if is(&missed.picture) || (page.text && is(&missed.font)) || (page.beyond && is(&missed.lent)) {
        return None;
    }
    encode(drawn.data_as_u8_slice(), u32::from(drawn.width()), u32::from(drawn.height()))
}

/// What a page asked for and was not given.
#[derive(Default)]
struct Missed {
    picture: AtomicBool,
    /// A font that could not be read, or with nothing to stand in for it.
    font: AtomicBool,
    /// A font the PDF does not hold: another was lent in its place.
    lent: AtomicBool,
}

/// Opaque RGBA pixels made into a JPEG, or into a PNG for a flat page (words, a drawing in plain
/// colours) that is smaller so; in grey when nothing has a colour.
fn encode(rgba: &[u8], w: u32, h: u32) -> Made {
    use image::{ExtendedColorType, ImageEncoder};
    let (pixels, _) = rgba.as_chunks::<4>();
    let grey = pixels.iter().all(|[r, g, b, _]| r == g && g == b);
    let (data, colour): (Vec<u8>, _) =
        if grey { (pixels.iter().map(|p| p[0]).collect(), ExtendedColorType::L8) } else { (pixels.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect(), ExtendedColorType::Rgb8) };
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, QUALITY).encode(&data, w, h, colour).ok()?;
    // (most of its pixels like the one before: a PNG is worth trying)
    let alike = pixels.windows(2).filter(|pair| pair[0] == pair[1]).count();
    if alike * 5 > pixels.len() * 4 {
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png).write_image(&data, w, h, colour).ok()?;
        if png.len() <= jpeg.len() {
            return Some(("png", png));
        }
    }
    Some(("jpg", jpeg))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The size a page of `width` × `height` points is drawn at.
    fn size(width: f32, height: f32, density: Option<f32>) -> (u32, u32) {
        let scale = scale(width, height, density);
        ((width * scale).round() as u32, (height * scale).round() as u32)
    }

    #[test]
    fn a_page_is_drawn_for_the_screens_it_is_read_on() {
        // a comic's page, its picture coarser than the screen: as large as a 10.3-inch one shows it
        assert_eq!(size(477.0, 733.5, Some(999.0 / 477.0)), (1217, 1872));
        // its picture finer: as fine as the picture, up to the largest screen
        assert_eq!(size(477.0, 733.5, Some(3.0)), (1431, 2201));
        assert_eq!(size(477.0, 733.5, Some(8.0)), (1613, 2480));
        // no picture; two pages side by side: the same screen, turned
        assert_eq!(size(612.0, 792.0, None), (1404, 1817));
        assert_eq!(size(954.0, 733.5, None), (1826, 1404));
        // a strip to scroll: by its width, within what a page may take
        assert_eq!(size(800.0, 8000.0, None), (936, 9360));
        let (w, h) = size(800.0, 40_000.0, None);
        assert!(h <= PICTURE_SIDE && w * h <= 16_100_000 && w > 390, "{w} × {h}");
        // a page as small as a stamp is no more than the screen
        assert_eq!(size(2.0, 3.0, Some(f32::INFINITY)), (1248, 1872));
    }

    #[test]
    fn a_flat_page_is_a_png_and_a_grey_one_has_no_colours() {
        let page = |pixel: &dyn Fn(u32, u32) -> [u8; 3]| -> Vec<u8> {
            (0..200)
                .flat_map(|y| (0..200).map(move |x| (x, y)))
                .flat_map(|(x, y)| {
                    let [r, g, b] = pixel(x, y);
                    [r, g, b, 255]
                })
                .collect()
        };
        let (kind, png) = encode(&page(&|x, _| if x < 100 { [0; 3] } else { [255; 3] }), 200, 200).unwrap();
        assert_eq!((kind, image::load_from_memory(&png).unwrap().color()), ("png", image::ColorType::L8));
        let (kind, jpeg) = encode(&page(&|x, y| [(x * 7 + y * 13) as u8, (x * y) as u8, (x + y) as u8]), 200, 200).unwrap();
        assert_eq!((kind, image::load_from_memory(&jpeg).unwrap().color()), ("jpg", image::ColorType::Rgb8));
    }

    #[test]
    fn knows_the_letters_a_lent_font_has() {
        assert!("Déjà vu, Œuvre 100 % « … »".chars().all(lent));
        assert!(!"Привет".chars().all(lent) && !"漫画".chars().all(lent) && !"książka".chars().all(lent));
    }
}
