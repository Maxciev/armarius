//! How much a book may unpack to, and a picture take once decoded, while it is converted.
//!
//! A file made to harm (a zip of a few kilobytes that unpacks to terabytes, a picture that says it
//! is a million pixels a side) would otherwise use up the memory and close the window. Past these
//! limits the conversion stops with an error that says why; the figures are far above what real
//! books need (the journal, "Nothing closes the window", says how they were chosen):
//!
//! - one part of an archive: 256 MB unpacked. The largest parts of real books are the pictures of
//!   art books and comics (a few MB, rarely 30), fonts (a CJK font is up to some 20 MB) and the
//!   sound or video of an EPUB 3 (tens of MB);
//! - a whole archive: 1 GB unpacked. An illustrated or fixed-layout EPUB is up to a few hundred MB;
//!   the converter holds every part in memory at once, so this is also what it may use;
//! - a picture: 20,000 pixels a side and 256 MB decoded (8,000 × 8,000 pixels in colour with
//!   transparency). A cover is about 1,600 × 2,560; a page scanned at 600 dpi about 5,000 × 7,000.
//!
//! The zip library already stops a part at the size the archive declares for it (a part that
//! unpacks to more than it says is an error), so the declared sizes are checked before anything is
//! read, and what is read is counted all the same.

use crate::error::{AppError, AppResult};
use std::io::{Read, Seek};

#[cfg(test)]
pub(crate) use tests::jpeg_said;

/// The most one part of an archive may unpack to.
pub const PART_BYTES: u64 = 256 << 20;
/// The most all the parts of an archive read for one book may unpack to.
pub const BOOK_BYTES: u64 = 1 << 30;
/// The most pixels a picture may have on a side.
pub const PICTURE_SIDE: u32 = 20_000;
/// The most memory a picture may take once decoded.
pub const PICTURE_BYTES: u64 = 256 << 20;

/// "256 MB", "1 GB".
pub(crate) fn size(bytes: u64) -> String {
    if bytes >= 1 << 30 && bytes.is_multiple_of(1 << 30) { format!("{} GB", bytes >> 30) } else { format!("{} MB", bytes >> 20) }
}

pub(crate) fn refused(what: String) -> AppError {
    AppError::new("convertFailed", format!("{what}: the file is damaged or made to harm, it is not read"))
}

/// Reading the parts of one archive into memory: each up to `PART_BYTES`, all of them up to
/// `BOOK_BYTES`.
pub struct Unpacking {
    left: u64,
}

impl Unpacking {
    /// Refuses at once an archive whose parts, as `wanted` picks them, say they unpack to more
    /// than the limits; otherwise ready to read them.
    pub fn of<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, wanted: impl Fn(&str) -> bool) -> AppResult<Unpacking> {
        let mut total: u64 = 0;
        for i in 0..zip.len() {
            let Ok(entry) = zip.by_index_raw(i) else { continue };
            let name = name_of(&entry);
            if entry.is_dir() || !wanted(&name) {
                continue;
            }
            check_part(&name, entry.size())?;
            total = total.saturating_add(entry.size());
        }
        if total > BOOK_BYTES {
            return Err(refused(format!("the book unpacks to more than {}", size(BOOK_BYTES))));
        }
        Ok(Unpacking { left: BOOK_BYTES })
    }

    /// One part, whole.
    pub fn read<R: Read>(&mut self, entry: &mut zip::read::ZipFile<'_, R>) -> AppResult<Vec<u8>> {
        let name = name_of(entry);
        let data = read_part(entry, &name, PART_BYTES.min(self.left))?;
        self.left -= data.len() as u64;
        Ok(data)
    }
}

fn check_part(name: &str, declared: u64) -> AppResult<()> {
    if declared > PART_BYTES {
        return Err(refused(format!("{name} unpacks to more than {}", size(PART_BYTES))));
    }
    Ok(())
}

/// One part of an archive read alone (the rest of the archive is not held in memory), up to
/// `PART_BYTES`.
pub fn part<R: Read>(entry: &mut zip::read::ZipFile<'_, R>) -> AppResult<Vec<u8>> {
    let name = name_of(entry);
    read_part(entry, &name, PART_BYTES)
}

fn name_of<R: Read>(entry: &zip::read::ZipFile<'_, R>) -> String {
    entry.name().map(|n| n.to_string()).unwrap_or_else(|_| "a part".into())
}

fn read_part<R: Read>(entry: &mut zip::read::ZipFile<'_, R>, name: &str, most: u64) -> AppResult<Vec<u8>> {
    check_part(name, entry.size())?;
    if entry.size() > most {
        return Err(refused(format!("the book unpacks to more than {}", size(BOOK_BYTES))));
    }
    let mut data = Vec::new();
    // (one byte more than allowed: enough to know that it was more)
    let read = entry.take(most + 1).read_to_end(&mut data);
    match read {
        Ok(_) if data.len() as u64 > most && most == PART_BYTES => Err(refused(format!("{name} unpacks to more than {}", size(PART_BYTES)))),
        Ok(_) if data.len() as u64 > most => Err(refused(format!("the book unpacks to more than {}", size(BOOK_BYTES)))),
        Ok(_) => Ok(data),
        // what the zip library says of a part that unpacks to more than the archive declares
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => Err(refused(format!("{name} unpacks to more than the archive says ({e})"))),
        Err(e) => Err(AppError::new("convertFailed", format!("{name}: {e}"))),
    }
}

/// Decodes a picture of a book within `PICTURE_SIDE` and `PICTURE_BYTES`, turned upright as its
/// EXIF says.
pub fn picture(data: &[u8]) -> AppResult<image::DynamicImage> {
    let reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().map_err(|e| not_read(&e))?;
    decode(reader, true)
}

/// Decodes a cover outside the converter (a thumbnail, a cover read from a book, fetched online or
/// enlarged) within the same limits as a picture of a book, as it is: not turned. A cover refused
/// is a cover that cannot be read, and its book goes without one.
pub fn cover<R: std::io::BufRead + Seek>(reader: image::ImageReader<R>) -> AppResult<image::DynamicImage> {
    decode(reader, false)
}

/// `cover`, from the bytes of a picture.
pub fn cover_bytes(data: &[u8]) -> AppResult<image::DynamicImage> {
    cover(image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().map_err(|e| not_read(&e))?)
}

/// `cover`, from a picture file.
pub fn cover_file(path: &std::path::Path) -> AppResult<image::DynamicImage> {
    let not_opened = |e: &dyn std::fmt::Display| not_read(&format!("{}: {e}", path.display()));
    cover(image::ImageReader::open(path).map_err(|e| not_opened(&e))?.with_guessed_format().map_err(|e| not_opened(&e))?)
}

/// A cover decoded no larger than it has to be, and the size it has in full.
pub struct Smaller {
    pub image: image::DynamicImage,
    /// Its width and height in full, as its header says.
    pub full: (u32, u32),
}

/// Decodes a cover smaller where its format allows it (a JPEG, at a half, a quarter or an eighth
/// of its size): no smaller than `height` pixels high when it is given (`Some(1)`: as small as it
/// can be), and never beyond the limits of `cover`. A JPEG beyond them is read at the first of those sizes within them, rather
/// than refused; any other picture beyond them is refused as `cover` refuses it. Within the limits
/// and with no `height`, it is decoded whole, as `cover` does.
pub fn cover_smaller<R: std::io::BufRead + Seek>(reader: image::ImageReader<R>, height: Option<u32>) -> AppResult<Smaller> {
    if reader.format() != Some(image::ImageFormat::Jpeg) {
        let image = decode(reader, false)?;
        return Ok(Smaller { full: (image.width(), image.height()), image });
    }
    let mut inner = reader.into_inner();
    let start = inner.stream_position().map_err(|e| not_read(&e))?;
    if let Some(smaller) = smaller_jpeg(&mut inner, height)? {
        return Ok(smaller);
    }
    // whole: the usual decoder, which reads more kinds of JPEG
    inner.seek(std::io::SeekFrom::Start(start)).map_err(|e| not_read(&e))?;
    let image = decode(image::ImageReader::with_format(inner, image::ImageFormat::Jpeg), false)?;
    Ok(Smaller { full: (image.width(), image.height()), image })
}

/// `cover_smaller`, from a picture file.
pub fn cover_file_smaller(path: &std::path::Path, height: Option<u32>) -> AppResult<Smaller> {
    let not_opened = |e: &dyn std::fmt::Display| not_read(&format!("{}: {e}", path.display()));
    cover_smaller(image::ImageReader::open(path).map_err(|e| not_opened(&e))?.with_guessed_format().map_err(|e| not_opened(&e))?, height)
}

/// `cover_smaller`, from the bytes of a picture.
pub fn cover_bytes_smaller(data: &[u8], height: Option<u32>) -> AppResult<Smaller> {
    cover_smaller(image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().map_err(|e| not_read(&e))?, height)
}

/// How much smaller a JPEG of `width` × `height` pixels, of `channels` bytes a pixel, is read: 1
/// (whole), 2, 4 or 8. `wanted` is the least height asked for. None when even an eighth is beyond
/// the limits.
fn jpeg_scale(width: u32, height: u32, channels: u64, wanted: Option<u32>) -> Option<u32> {
    let fits = |d: u32| {
        let (w, h) = (width.div_ceil(d), height.div_ceil(d));
        w <= PICTURE_SIDE && h <= PICTURE_SIDE && u64::from(w) * u64::from(h) * channels <= PICTURE_BYTES
    };
    let fitting: Vec<u32> = [1, 2, 4, 8].into_iter().filter(|&d| fits(d)).collect();
    let largest = *fitting.first()?;
    Some(match wanted {
        // the smallest that is still as high as asked; when none is, the largest that fits
        Some(wanted) => fitting.iter().rev().copied().find(|&d| height.div_ceil(d) >= wanted).unwrap_or(largest),
        None => largest,
    })
}

/// A JPEG read smaller by `jpeg_decoder`, which decodes it at a fraction of its size (from the
/// lower frequencies of each block): what is not held is never made. None when it is to be read
/// whole, or is of a kind read by the usual decoder only (lossless, more than 8 bits).
fn smaller_jpeg<R: std::io::BufRead>(reader: &mut R, wanted: Option<u32>) -> AppResult<Option<Smaller>> {
    use jpeg_decoder::{CodingProcess, PixelFormat};
    let mut decoder = jpeg_decoder::Decoder::new(reader);
    // (a header it cannot read: the usual decoder says what is wrong)
    if decoder.read_info().is_err() {
        return Ok(None);
    }
    let Some(info) = decoder.info() else { return Ok(None) };
    let channels: u64 = match info.pixel_format {
        PixelFormat::L8 => 1,
        PixelFormat::RGB24 => 3,
        PixelFormat::CMYK32 => 4,
        PixelFormat::L16 => return Ok(None),
    };
    if info.coding_process == CodingProcess::Lossless {
        return Ok(None);
    }
    let (w, h) = (u32::from(info.width), u32::from(info.height));
    let limits = format!("{PICTURE_SIDE} pixels a side, {} decoded", size(PICTURE_BYTES));
    let beyond = || refused(format!("a picture of {w} × {h} pixels is beyond what a book holds, even read at an eighth of its size ({limits})"));
    let Some(scale) = jpeg_scale(w, h, channels, wanted) else { return Err(beyond()) };
    if scale == 1 {
        return Ok(None);
    }
    // read smaller because it is beyond the limits, or only because it is enough: in that case a
    // JPEG this decoder fails on is left to the usual one
    let needed = jpeg_scale(w, h, channels, None) != Some(1);
    // a progressive JPEG holds every block of the whole picture until its last pass, whatever
    // size it is read at: two bytes for each of its 64 values, for each pixel of each channel
    if info.coding_process == CodingProcess::DctProgressive && u64::from(w) * u64::from(h) * 2 * channels > PICTURE_BYTES {
        return Err(beyond());
    }
    decoder.set_max_decoding_buffer_size(PICTURE_BYTES as usize);
    // (the decoder takes the first fraction that is as large as asked on either side: the longer
    // side alone is asked, so that the shorter cannot choose an eighth)
    let asked = if w >= h { (w.div_ceil(scale) as u16, u16::MAX) } else { (u16::MAX, h.div_ceil(scale) as u16) };
    let decoded = decoder.scale(asked.0, asked.1).and_then(|size| Ok((size, decoder.decode()?)));
    let ((sw, sh), pixels) = match decoded {
        Ok(decoded) => decoded,
        Err(_) if !needed => return Ok(None),
        Err(e) => return Err(not_read(&e)),
    };
    let (sw, sh) = (u32::from(sw), u32::from(sh));
    if (sw, sh) != (w.div_ceil(scale), h.div_ceil(scale)) {
        return Err(not_read(&format!("read at {sw} × {sh} instead of {} × {}", w.div_ceil(scale), h.div_ceil(scale))));
    }
    let image = match info.pixel_format {
        PixelFormat::L8 => image::GrayImage::from_raw(sw, sh, pixels).map(image::DynamicImage::ImageLuma8),
        PixelFormat::RGB24 => image::RgbImage::from_raw(sw, sh, pixels).map(image::DynamicImage::ImageRgb8),
        _ => image::RgbImage::from_raw(sw, sh, cmyk_to_rgb(&pixels)).map(image::DynamicImage::ImageRgb8),
    };
    let image = image.ok_or_else(|| not_read(&"the decoded picture is not the size it says"))?;
    Ok(Some(Smaller { image, full: (w, h) }))
}

/// The colours of a CMYK JPEG on a screen, as the `image` crate turned them when it read JPEGs
/// with `jpeg_decoder` (0.24).
fn cmyk_to_rgb(pixels: &[u8]) -> Vec<u8> {
    let (cmyk, _) = pixels.as_chunks::<4>();
    cmyk.iter()
        .flat_map(|&[c, m, y, k]| {
            let k = 255 - u32::from(k);
            [c, m, y].map(|c| ((255 - u32::from(c)) * k / 255) as u8)
        })
        .collect()
}

fn not_read(e: &dyn std::fmt::Display) -> AppError {
    AppError::new("convertFailed", format!("a picture could not be read: {e}"))
}

fn decode<R: std::io::BufRead + Seek>(mut reader: image::ImageReader<R>, upright: bool) -> AppResult<image::DynamicImage> {
    use image::ImageDecoder;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(PICTURE_SIDE);
    limits.max_image_height = Some(PICTURE_SIDE);
    limits.max_alloc = Some(PICTURE_BYTES);
    reader.limits(limits);
    let limits = format!("{PICTURE_SIDE} pixels a side, {} decoded", size(PICTURE_BYTES));
    let beyond = |w: u32, h: u32| refused(format!("a picture of {w} × {h} pixels is beyond what a book holds ({limits})"));
    let mut decoder = reader.into_decoder().map_err(|e| match e {
        image::ImageError::Limits(_) => refused(format!("a picture is beyond what a book holds ({limits})")),
        e => not_read(&e),
    })?;
    // (asked again here: some decoders leave the limits to the one who asks)
    let (w, h) = decoder.dimensions();
    if w > PICTURE_SIDE || h > PICTURE_SIDE || decoder.total_bytes() > PICTURE_BYTES {
        return Err(beyond(w, h));
    }
    let turn = if upright { decoder.orientation().ok() } else { None };
    let mut picture = image::DynamicImage::from_decoder(decoder).map_err(|e| not_read(&e))?;
    if let Some(turn) = turn {
        picture.apply_orientation(turn);
    }
    Ok(picture)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;
    use std::path::{Path, PathBuf};

    /// A zip of these parts, stored or deflated.
    pub fn zip_of(parts: &[(&str, &[u8])], deflated: bool) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let method = if deflated { zip::CompressionMethod::Deflated } else { zip::CompressionMethod::Stored };
        for (name, data) in parts {
            zip.start_file(*name, zip::write::SimpleFileOptions::default().compression_method(method)).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    /// Makes the archive say that its part `name` unpacks to `size` bytes, in the part's own
    /// header and in the archive's list of parts, as a zip made to harm would.
    pub fn declare(zip: &mut [u8], name: &str, size: u32) {
        let mut patched = 0;
        for at in 0..zip.len().saturating_sub(46) {
            let (signature, name_at, size_at) = match zip[at..at + 4] {
                [0x50, 0x4b, 0x03, 0x04] => ("local", 30, 22),
                [0x50, 0x4b, 0x01, 0x02] => ("central", 46, 24),
                _ => continue,
            };
            let length_at = if signature == "local" { 26 } else { 28 };
            let length = u16::from_le_bytes([zip[at + length_at], zip[at + length_at + 1]]) as usize;
            if zip.get(at + name_at..at + name_at + length) == Some(name.as_bytes()) {
                zip[at + size_at..at + size_at + 4].copy_from_slice(&size.to_le_bytes());
                patched += 1;
            }
        }
        assert_eq!(patched, 2, "{name}: its two headers");
    }

    pub fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("armarius-bounds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const CONTAINER: &[u8] = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

    /// An EPUB with these pictures beside its one page.
    fn epub(pictures: &[&str]) -> Vec<u8> {
        let items: String = pictures.iter().enumerate().map(|(i, p)| format!(r#"<item id="p{i}" href="{p}" media-type="image/png"/>"#)).collect();
        let opf = format!(
            r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>T</dc:title></metadata><manifest><item id="t" href="text.xhtml" media-type="application/xhtml+xml"/>{items}</manifest><spine><itemref idref="t"/></spine></package>"#
        );
        let page = br#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head><body><p>Text.</p></body></html>"#;
        let mut parts: Vec<(String, Vec<u8>)> = vec![
            ("mimetype".into(), b"application/epub+zip".to_vec()),
            ("META-INF/container.xml".into(), CONTAINER.to_vec()),
            ("OEBPS/content.opf".into(), opf.into_bytes()),
            ("OEBPS/text.xhtml".into(), page.to_vec()),
        ];
        parts.extend(pictures.iter().map(|p| (format!("OEBPS/{p}"), b"not much".to_vec())));
        zip_of(&parts.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect::<Vec<_>>(), false)
    }

    fn written(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn refusal(outcome: AppResult<impl Sized>) -> String {
        match outcome {
            Ok(_) => panic!("read"),
            Err(e) => {
                assert_eq!(e.code, "convertFailed");
                e.detail
            }
        }
    }

    #[test]
    fn a_part_that_unpacks_beyond_the_limit_is_refused_by_every_reader() {
        let dir = folder("part");
        let mut bomb = epub(&["huge.png"]);
        declare(&mut bomb, "OEBPS/huge.png", PART_BYTES as u32 + 1);
        let path = written(&dir, "bomb.epub", &bomb);
        let said = "OEBPS/huge.png unpacks to more than 256 MB: the file is damaged or made to harm, it is not read";
        assert_eq!(refusal(crate::convert::book::Book::read_epub(&path)), said);
        // DOCX, ODT and HTMLZ go through one reader of zips
        assert_eq!(refusal(crate::convert::input::unzip(&path)), said);
        // a KEPUB made from an EPUB: its pages are read, the rest is copied as it is
        let mut bomb = epub(&[]);
        declare(&mut bomb, "OEBPS/text.xhtml", PART_BYTES as u32 + 1);
        let path = written(&dir, "page.epub", &bomb);
        assert!(refusal(crate::convert::kepub::convert(&path, &dir.join("out.kepub.epub"), crate::convert::kepub::Way::ToKepub)).starts_with("OEBPS/text.xhtml unpacks to more than 256 MB"));
        // an FB2 in a zip
        let mut bomb = zip_of(&[("book.fb2", b"<FictionBook/>")], false);
        declare(&mut bomb, "book.fb2", u32::MAX);
        let path = written(&dir, "book.fbz", &bomb);
        assert!(refusal(crate::convert::input::fb2::read(&path)).starts_with("book.fb2 unpacks to more than 256 MB"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_book_that_unpacks_beyond_the_limit_is_refused() {
        let dir = folder("whole");
        // five pictures of 250 MB each: each one could be, not all of them
        let names: Vec<String> = (0..5).map(|i| format!("p{i}.png")).collect();
        let mut bomb = epub(&names.iter().map(String::as_str).collect::<Vec<_>>());
        for name in &names {
            declare(&mut bomb, &format!("OEBPS/{name}"), 250 << 20);
        }
        let path = written(&dir, "bomb.epub", &bomb);
        let said = "the book unpacks to more than 1 GB: the file is damaged or made to harm, it is not read";
        assert_eq!(refusal(crate::convert::book::Book::read_epub(&path)), said);
        assert_eq!(refusal(crate::convert::input::unzip(&path)), said);
        // four of them are a book
        let mut book = epub(&names[..4].iter().map(String::as_str).collect::<Vec<_>>());
        for name in &names[..4] {
            declare(&mut book, &format!("OEBPS/{name}"), 250 << 20);
        }
        let path = written(&dir, "four.epub", &book);
        // (they say 250 MB and hold eight bytes: whatever the zip library makes of that, it is
        // not refused for its size)
        if let Err(e) = crate::convert::book::Book::read_epub(&path) {
            assert!(!e.detail.contains("more than"), "{}", e.detail);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_part_that_unpacks_to_more_than_it_says_is_refused() {
        let dir = folder("lying");
        // a megabyte of zeros, said to be a hundred bytes
        let mut bomb = zip_of(&[("mimetype", b"application/epub+zip"), ("META-INF/container.xml", CONTAINER), ("OEBPS/zeros.png", &vec![0u8; 1 << 20])], true);
        declare(&mut bomb, "OEBPS/zeros.png", 100);
        let path = written(&dir, "bomb.epub", &bomb);
        assert!(refusal(crate::convert::book::Book::read_epub(&path)).starts_with("OEBPS/zeros.png unpacks to more than the archive says"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A PNG of `width` × `height` pixels in colour with transparency, as its header says (the
    /// pixels themselves are one).
    fn png_said(width: u32, height: u32) -> Vec<u8> {
        let mut png = Vec::new();
        image::DynamicImage::new_rgba8(1, 1).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        // the header's chunk: length, "IHDR", width, height, …, then its checksum
        assert_eq!(&png[12..16], b"IHDR");
        png[16..20].copy_from_slice(&width.to_be_bytes());
        png[20..24].copy_from_slice(&height.to_be_bytes());
        let mut crc = flate2::Crc::new();
        crc.update(&png[12..29]);
        png[29..33].copy_from_slice(&crc.sum().to_be_bytes());
        png
    }

    #[test]
    fn a_picture_beyond_the_limits_is_refused() {
        // too wide, however little it holds
        assert!(refusal(picture(&png_said(PICTURE_SIDE + 1, 1))).contains("beyond what a book holds"));
        // within the sides, beyond the memory: 15,000 × 15,000 in colour is 900 MB
        assert!(refusal(picture(&png_said(15_000, 15_000))).contains("beyond what a book holds"));
        // a real picture is read
        let mut cover = Vec::new();
        image::DynamicImage::new_rgb8(400, 640).write_to(&mut std::io::Cursor::new(&mut cover), image::ImageFormat::Jpeg).unwrap();
        let read = picture(&cover).unwrap();
        assert_eq!((read.width(), read.height()), (400, 640));
        assert!(refusal(picture(b"not a picture")).starts_with("a picture could not be read"));
    }

    /// A grey JPEG of `width` × `height` pixels, written by hand so that each block of 8 × 8 costs
    /// two bits: a table of quantization of ones, and a table for the first value and one for the
    /// others, each of one code ("no change", "the block ends"). 30,000 pixels a side is 3.5 MB.
    pub fn jpeg_said(width: u16, height: u16) -> Vec<u8> {
        let mut out = vec![0xFF, 0xD8];
        out.extend([0xFF, 0xDB, 0x00, 0x43, 0x00]);
        out.extend([1u8; 64]);
        // one channel, 8 bits, not subsampled, quantized by table 0
        out.extend([0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        out.extend(height.to_be_bytes());
        out.extend(width.to_be_bytes());
        out.extend([0x01, 0x01, 0x11, 0x00]);
        for class in [0x00, 0x10] {
            out.extend([0xFF, 0xC4, 0x00, 0x14, class, 1]);
            out.extend([0u8; 15]);
            out.push(0x00);
        }
        out.extend([0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]);
        let bits = 2 * u64::from(width).div_ceil(8) * u64::from(height).div_ceil(8);
        out.extend(std::iter::repeat_n(0u8, (bits / 8) as usize));
        if !bits.is_multiple_of(8) {
            // the last byte filled with ones, as the format wants
            out.push((1u8 << (8 - bits % 8)) - 1);
        }
        out.extend([0xFF, 0xD9]);
        out
    }

    #[test]
    fn a_jpeg_is_read_at_the_smallest_size_asked_within_the_limits() {
        // a cover of 1,600 × 2,560 for a thumbnail 360 high: a quarter (640 high), not an eighth (320)
        assert_eq!(jpeg_scale(1_600, 2_560, 3, Some(360)), Some(4));
        // already small: whole
        assert_eq!(jpeg_scale(400, 600, 3, Some(360)), Some(1));
        assert_eq!(jpeg_scale(1_600, 2_560, 3, None), Some(1));
        // beyond the limits: the first fraction within them, by the side and by the memory
        assert_eq!(jpeg_scale(30_000, 30_000, 1, None), Some(2));
        assert_eq!(jpeg_scale(30_000, 30_000, 3, None), Some(4));
        assert_eq!(jpeg_scale(30_000, 30_000, 3, Some(360)), Some(8));
        // beyond them even at an eighth
        assert_eq!(jpeg_scale(PICTURE_SIDE * 8 + 8, 1, 1, None), None);
    }

    #[test]
    fn a_jpeg_beyond_the_limits_is_read_smaller() {
        let wide = jpeg_said(25_000, 8);
        // the converter refuses it, and so does a cover read whole
        assert!(refusal(picture(&wide)).contains("beyond what a book holds"));
        assert!(refusal(cover_bytes(&wide)).contains("beyond what a book holds"));
        // read smaller, it is half its size
        let smaller = cover_bytes_smaller(&wide, None).unwrap();
        assert_eq!((smaller.full, smaller.image.width(), smaller.image.height()), ((25_000, 8), 12_500, 4));
        // a PNG cannot be read smaller: refused as before
        assert!(refusal(cover_bytes_smaller(&png_said(PICTURE_SIDE + 1, 1), None)).contains("beyond what a book holds"));
        // a JPEG within the limits is read whole, by the usual decoder
        let mut real = Vec::new();
        image::DynamicImage::new_rgb8(400, 640).write_to(&mut std::io::Cursor::new(&mut real), image::ImageFormat::Jpeg).unwrap();
        let whole = cover_bytes_smaller(&real, None).unwrap();
        assert_eq!((whole.full, whole.image.width(), whole.image.height()), ((400, 640), 400, 640));
        // and at a quarter for a picture 160 high
        let quarter = cover_bytes_smaller(&real, Some(160)).unwrap();
        assert_eq!((quarter.full, quarter.image.width(), quarter.image.height()), ((400, 640), 100, 160));
        // not a picture
        assert!(refusal(cover_bytes_smaller(b"not a picture", None)).starts_with("a picture could not be read"));
    }

    #[test]
    fn a_cover_beyond_the_limits_is_refused_wherever_it_is_decoded() {
        let dir = folder("covers");
        let fetched = crate::sorting::Cover { w: 1, h: 1, ..Default::default() };
        for (name, bytes) in [("wide.png", png_said(PICTURE_SIDE + 1, 1)), ("heavy.png", png_said(15_000, 15_000))] {
            assert!(refusal(cover_bytes(&bytes)).contains("beyond what a book holds"), "{name}");
            assert!(refusal(cover_file(&written(&dir, name, &bytes))).contains("beyond what a book holds"), "{name}");
            // a cover read from a book, sent to a Kindle, fetched online
            assert!(crate::bookfile::to_jpeg(&bytes).is_none(), "{name}");
            assert!(crate::device::kindle::picture(&bytes).is_none(), "{name}");
            assert!(crate::folder::apply::checked_jpeg(&bytes, &fetched).is_err(), "{name}");
        }
        // a real cover is read, as it is
        let mut real = Vec::new();
        image::DynamicImage::new_rgb8(400, 640).write_to(&mut std::io::Cursor::new(&mut real), image::ImageFormat::Png).unwrap();
        assert_eq!(cover_bytes(&real).map(|c| (c.width(), c.height())).unwrap(), (400, 640));
        assert!(crate::bookfile::to_jpeg(&real).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
