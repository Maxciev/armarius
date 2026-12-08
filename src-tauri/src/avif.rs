//! Pictures in AVIF, the format Amazon serves its covers in: decoded by the window.
//!
//! Armarius reads JPEG, PNG and WebP itself, and has no AV1 decoder: the `image` crate reads AVIF
//! only through a C library, and the decoders in Rust are a large library built with an assembler
//! whose panics stop the program. The web view that draws the window has one, made for pictures
//! from anywhere. So wherever a cover turns out to be an AVIF image (in a book added, fetched from
//! a source, picked by hand), it is queued here, the window is told its number ("avif-decode"),
//! takes the file, decodes it and hands back a JPEG, which is then checked like any other picture.
//!
//! Without a window (the tests, the examples), or with a web view that reads no AVIF, an AVIF
//! image is a picture Armarius cannot read, as it was before.

use crate::convert::bounds::{PICTURE_BYTES, PICTURE_SIDE};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// The largest file handed to the window: a cover is a few hundred kilobytes.
const MAX_BYTES: usize = 40 << 20;
/// How long the window is given to decode one picture (a cover takes a second or two).
const PATIENCE: Duration = Duration::from_secs(20);
/// After a picture the window did not answer for, how long it is no longer asked: a folder of
/// books added must not wait `PATIENCE` for each of its covers.
const SILENCE: Duration = Duration::from_secs(60);

/// The boxes laid end to end in an ISO media file, or inside one of its boxes: each one's name and
/// what it holds. A box cut short by the end of the bytes holds what is there.
fn boxes(mut bytes: &[u8]) -> impl Iterator<Item = (&[u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let (size, rest) = bytes.split_first_chunk::<4>()?;
        let name = rest.first_chunk::<4>()?;
        let (header, end) = match u32::from_be_bytes(*size) as usize {
            // "to the end of the file", and a size written after the name, on 8 bytes
            0 => (8, bytes.len()),
            1 => (16, usize::try_from(u64::from_be_bytes(*bytes.get(8..16)?.first_chunk()?)).ok()?),
            size => (8, size),
        };
        let held = bytes.get(header..end.min(bytes.len()))?;
        bytes = &bytes[end.min(bytes.len())..];
        Some((name, held))
    })
}

fn held<'a>(bytes: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(bytes).find(|(n, _)| *n == name).map(|(_, held)| held)
}

/// Whether the bytes are an AVIF file: an ISO media file whose first box, `ftyp`, names the brand
/// `avif` (a still picture) or `avis` (a sequence, read as its first picture), as its main brand
/// or as one it can also be read as.
pub fn is_avif(bytes: &[u8]) -> bool {
    let Some((b"ftyp", brands)) = boxes(bytes).next() else { return false };
    // the main brand, a version (not a brand: skipped), then the other brands
    brands.as_chunks::<4>().0.iter().enumerate().any(|(at, brand)| at != 1 && (brand == b"avif" || brand == b"avis"))
}

/// Width and height of an AVIF image, read in its header (`meta` › `iprp` › `ipco` › `ispe`),
/// decoding nothing. A file may hold several pictures (the tiles of a large one, its
/// transparency): the largest is the picture itself. Not turned: a picture its file says to show
/// on its side gives the sizes it is stored with.
pub fn size(avif: &[u8]) -> Option<(u32, u32)> {
    // (`meta` starts with a version and flags, 4 bytes, before its boxes; `ispe` too)
    let properties = held(held(held(avif, b"meta")?.get(4..)?, b"iprp")?, b"ipco")?;
    let side = |ispe: &[u8], at: usize| Some(u32::from_be_bytes(*ispe.get(at..at + 4)?.first_chunk()?));
    boxes(properties).filter(|(name, _)| *name == b"ispe").filter_map(|(_, ispe)| Some((side(ispe, 4)?, side(ispe, 8)?))).max_by_key(|(w, h)| u64::from(*w) * u64::from(*h))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A picture the window was asked to decode.
struct Waiting {
    /// The AVIF file, until the window has taken it.
    picture: Option<Vec<u8>>,
    answer: mpsc::SyncSender<Option<Vec<u8>>>,
}

/// The pictures waiting for the window, each under its number.
#[derive(Default)]
struct Desk {
    last: AtomicU64,
    waiting: Mutex<HashMap<u64, Waiting>>,
    /// When the window last left a picture without an answer.
    silent: Mutex<Option<Instant>>,
}

impl Desk {
    /// Queues the picture, tells its number through `ask`, and waits up to `patience` for what
    /// the window hands back. None when it could not decode it, or did not answer.
    fn decode(&self, avif: &[u8], ask: &dyn Fn(u64), patience: Duration) -> Option<Vec<u8>> {
        if lock(&self.silent).is_some_and(|since| since.elapsed() < SILENCE) {
            return None;
        }
        let id = self.last.fetch_add(1, Ordering::Relaxed) + 1;
        let (answer, answered) = mpsc::sync_channel(1);
        lock(&self.waiting).insert(id, Waiting { picture: Some(avif.to_vec()), answer });
        ask(id);
        let said = answered.recv_timeout(patience);
        lock(&self.waiting).remove(&id);
        *lock(&self.silent) = said.is_err().then(Instant::now);
        said.ok().flatten()
    }

    /// The file of a picture that waits, given once.
    fn picture(&self, id: u64) -> Option<Vec<u8>> {
        lock(&self.waiting).get_mut(&id)?.picture.take()
    }

    /// What the window made of a picture; an answer that comes after the wait is dropped.
    fn answer(&self, id: u64, decoded: Option<Vec<u8>>) {
        if let Some(waiting) = lock(&self.waiting).get(&id) {
            let _ = waiting.answer.try_send(decoded);
        }
    }
}

static DESK: LazyLock<Desk> = LazyLock::new(Desk::default);
static WINDOW: OnceLock<Box<dyn Fn(u64) + Send + Sync>> = OnceLock::new();

/// How the window is told that a picture waits for it (an "avif-decode" event with its number).
/// Set once, when the application starts; a second call changes nothing.
pub fn decoded_by_window(ask: impl Fn(u64) + Send + Sync + 'static) {
    let _ = WINDOW.set(Box::new(ask));
}

/// An AVIF image → the same picture as a JPEG file, decoded by the window. None when there is no
/// window, when it cannot decode the picture, or when the picture is beyond what a book holds.
/// The JPEG comes from outside: the caller checks it like a picture read from a file.
pub fn to_jpeg(avif: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = size(avif)?;
    if avif.len() > MAX_BYTES || w > PICTURE_SIDE || h > PICTURE_SIDE || u64::from(w) * u64::from(h) * 4 > PICTURE_BYTES {
        return None;
    }
    // the window's messages pass through the main thread: waiting for one there waits for nothing
    if std::thread::current().name() == Some("main") {
        return None;
    }
    DESK.decode(avif, WINDOW.get()?, PATIENCE).filter(|jpeg| jpeg.starts_with(&[0xFF, 0xD8]))
}

/// The file of a picture that waits to be decoded, for the window; given once.
pub fn picture(id: u64) -> Option<Vec<u8>> {
    DESK.picture(id)
}

/// The window's answer for a picture: the JPEG, or None when it could not decode it.
pub fn answer(id: u64, decoded: Option<Vec<u8>>) {
    DESK.answer(id, decoded);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Arc;

    fn boxed(name: &[u8; 4], held: &[u8]) -> Vec<u8> {
        [&(8 + held.len() as u32).to_be_bytes()[..], &name[..], held].concat()
    }

    fn ftyp(main: &[u8; 4], also: &[&[u8; 4]]) -> Vec<u8> {
        let also: Vec<u8> = also.iter().flat_map(|brand| brand.iter().copied()).collect();
        boxed(b"ftyp", &[&main[..], &[0; 4][..], &also[..]].concat())
    }

    fn ispe(w: u32, h: u32) -> Vec<u8> {
        boxed(b"ispe", &[[0; 4], w.to_be_bytes(), h.to_be_bytes()].concat())
    }

    fn meta(properties: &[u8]) -> Vec<u8> {
        boxed(b"meta", &[&[0; 4][..], &boxed(b"hdlr", &[0; 12])[..], &boxed(b"iprp", &boxed(b"ipco", properties))[..]].concat())
    }

    /// The header of an AVIF image of this size: what Armarius reads of one, with no picture
    /// behind it. The window's stand-in below answers it with a real JPEG of that size.
    pub fn avif(w: u32, h: u32) -> Vec<u8> {
        [ftyp(b"avif", &[b"mif1", b"miaf"]), meta(&[boxed(b"colr", b"nclx"), ispe(w, h)].concat()), boxed(b"mdat", &[7; 24])].concat()
    }

    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbImage::from_pixel(w, h, image::Rgb([60, 110, 90])).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Jpeg).unwrap();
        out
    }

    /// A window for the tests of what reads covers: it takes each picture that waits and answers
    /// with a JPEG of the size its header says, as the real one does; a picture of 77 pixels wide
    /// is one it cannot decode. For the whole run: there is one window.
    pub fn window_stand_in() {
        decoded_by_window(|id| {
            std::thread::spawn(move || {
                let file = picture(id).expect("the picture waits");
                answer(id, size(&file).filter(|(w, _)| *w != 77).map(|(w, h)| jpeg(w, h)));
            });
        });
    }

    #[test]
    fn knows_an_avif_file_by_its_first_box() {
        assert!(is_avif(&ftyp(b"avif", &[b"mif1", b"miaf", b"MA1B"])));
        assert!(is_avif(&ftyp(b"avis", &[])));
        assert!(is_avif(&avif(600, 900)));
        // (a phone's HEIF file that can also be read as AVIF)
        assert!(is_avif(&ftyp(b"mif1", &[b"miaf", b"avif"])));
        // other ISO media files, a version that spells a brand, and what is no such file
        assert!(!is_avif(&ftyp(b"heic", &[b"mif1"])));
        assert!(!is_avif(&ftyp(b"isom", &[b"mp41"])));
        let mut version = ftyp(b"isom", &[]);
        version[12..16].copy_from_slice(b"avif");
        assert!(!is_avif(&version));
        assert!(!is_avif(&[boxed(b"free", b""), ftyp(b"avif", &[])].concat()));
        assert!(!is_avif(&jpeg(60, 90)));
        assert!(!is_avif(b"ftyp"));
        assert!(!is_avif(b""));
        // a box that says it is longer than the file
        let mut cut = ftyp(b"avif", &[]);
        cut[..4].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(is_avif(&cut));
    }

    #[test]
    fn reads_the_size_in_the_header() {
        assert_eq!(size(&avif(1600, 2560)), Some((1600, 2560)));
        // the tiles of a large picture, then the picture; its transparency, of the same size
        let tiled = [ftyp(b"avif", &[]), meta(&[ispe(512, 512), ispe(4000, 6000), ispe(4000, 6000)].concat())].concat();
        assert_eq!(size(&tiled), Some((4000, 6000)));
        // a size written on 8 bytes, and a last box that runs to the end of the file
        let mut long = 1u32.to_be_bytes().to_vec();
        long.extend_from_slice(b"free");
        long.extend_from_slice(&20u64.to_be_bytes());
        long.extend_from_slice(&[0; 4]);
        let mut last = meta(&ispe(30, 40));
        last[..4].copy_from_slice(&0u32.to_be_bytes());
        assert_eq!(size(&[ftyp(b"avif", &[]), long, last].concat()), Some((30, 40)));
        // no size: no properties, a size cut short, a file cut before it, not such a file
        assert_eq!(size(&[ftyp(b"avif", &[]), meta(&boxed(b"colr", b"nclx"))].concat()), None);
        assert_eq!(size(&[ftyp(b"avif", &[]), meta(&boxed(b"ispe", &[0; 6]))].concat()), None);
        assert_eq!(size(&avif(600, 900)[..40]), None);
        assert_eq!(size(&jpeg(60, 90)), None);
        assert_eq!(size(b""), None);
    }

    #[test]
    fn hands_a_picture_to_the_window_and_waits_for_its_answer() {
        let desk = Arc::new(Desk::default());
        let window = |answer: Option<Vec<u8>>| {
            let desk = desk.clone();
            move |id: u64| {
                let (desk, answer) = (desk.clone(), answer.clone());
                std::thread::spawn(move || {
                    assert_eq!(desk.picture(id), Some(avif(600, 900)));
                    // (given once)
                    assert_eq!(desk.picture(id), None);
                    desk.answer(id, answer);
                });
            }
        };
        let long = Duration::from_secs(30);
        assert_eq!(desk.decode(&avif(600, 900), &window(Some(jpeg(600, 900))), long), Some(jpeg(600, 900)));
        // a picture the window cannot decode
        assert_eq!(desk.decode(&avif(600, 900), &window(None), long), None);
        assert_eq!(desk.decode(&avif(600, 900), &window(Some(jpeg(600, 900))), long), Some(jpeg(600, 900)));
        assert!(lock(&desk.waiting).is_empty());
        // no picture under a number never given, and an answer for one is dropped
        assert_eq!(desk.picture(99), None);
        desk.answer(99, Some(jpeg(60, 90)));
    }

    #[test]
    fn a_window_that_does_not_answer_is_not_asked_for_a_while() {
        let desk = Desk::default();
        let asked = AtomicU64::new(0);
        let deaf = |id: u64| asked.store(id, Ordering::SeqCst);
        assert_eq!(desk.decode(&avif(600, 900), &deaf, Duration::from_millis(30)), None);
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        // its answer comes too late: dropped, and nothing waits any longer
        desk.answer(1, Some(jpeg(600, 900)));
        assert!(lock(&desk.waiting).is_empty());
        // the next pictures do not wait, and the window is not asked
        let started = Instant::now();
        assert_eq!(desk.decode(&avif(600, 900), &deaf, Duration::from_secs(30)), None);
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        // once the silence is over, it is asked again
        *lock(&desk.silent) = Some(Instant::now() - SILENCE);
        assert_eq!(desk.decode(&avif(600, 900), &|id| desk.answer(id, Some(jpeg(600, 900))), Duration::from_secs(30)), Some(jpeg(600, 900)));
        assert_eq!(*lock(&desk.silent), None);
    }

    #[test]
    fn decodes_through_the_window_within_the_limits_of_a_picture() {
        window_stand_in();
        let decoded = to_jpeg(&avif(300, 450)).unwrap();
        assert_eq!(image::load_from_memory(&decoded).unwrap().height(), 450);
        // refused by the window; too large to be decoded; not an AVIF image at all
        assert_eq!(to_jpeg(&avif(77, 450)), None);
        assert_eq!(to_jpeg(&avif(PICTURE_SIDE + 1, 100)), None);
        assert_eq!(to_jpeg(&avif(12_000, 12_000)), None);
        assert_eq!(to_jpeg(&jpeg(300, 450)), None);
    }
}
