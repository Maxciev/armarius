//! A CBR made into a CBZ: the pictures of a comic taken out of its RAR archive and put, as they
//! are, into a zip.
//!
//! A CBR and a CBZ hold the same thing, one picture a page; only the archive differs. RAR is a
//! closed format that some e-readers do not open, or open only in its older version, and that
//! nothing but its maker's program may write; a zip is opened everywhere. So each picture is
//! copied byte for byte, never decoded: the CBZ shows exactly what the CBR showed. The archive is
//! read by `rar-reader` (a port of libarchive's readers, with no code under the unRAR licence:
//! `docs/TECH-CHOICES.md`), which checks each picture against the sum the archive keeps of it.
//!
//! The pages are the archive's pictures, whatever folders they lie in, in the order a reader of
//! comics shows them: by name, a number inside a name counted as a number (`2.jpg` before
//! `10.jpg`), capitals and small letters alike. They are named `001.jpg`, `002.png`… as in a CBZ
//! made from a PDF (`pdf/cbz.rs`), so that every program sorts them in that order, even one that
//! sorts letter by letter. A `ComicInfo.xml` (the comic's details, which many programs read) is
//! kept as it is. Everything else is left out: the files systems add (`Thumbs.db`, `__MACOSX`,
//! names starting with a dot), texts, programs.
//!
//! A file named `.cbr` that is a zip, as many are, is read as the zip it is and gives the same
//! CBZ. What is refused, with why: an archive protected by a password, one that holds no picture,
//! one that is damaged (a picture that does not match its sum is never copied), a solid archive
//! of the old RAR format (which the reader used here does not read past its first file), one part
//! of an archive cut in several, a 7z archive, and anything past the limits below.
//!
//! Armarius's own reader is given the same zip, made in memory and never written (`pages_of`):
//! its engine opens a zip of pictures and no RAR, so a CBR is read without a CBZ being made of it.

use super::bounds;
use crate::error::{AppError, AppResult};
use std::cmp::Ordering as Order;
use std::fs::File;
use std::io::{BufReader, BufWriter, Cursor, Read, Seek, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a comic's file holds as pages: the pictures e-readers, and Armarius's own reader, show.
const PICTURES: [&str; 9] = ["jpg", "jpeg", "jpe", "png", "gif", "webp", "bmp", "avif", "jxl"];
/// The comic's details, as ComicRack first wrote them: kept as they are.
const DETAILS: &str = "ComicInfo.xml";
/// The most a comic's details may take.
const DETAILS_BYTES: u64 = 4 << 20;
/// The most all the pictures of one comic may unpack to. They go from one file to the other one
/// at a time, never all in memory, so this bounds the disk a file made to harm may fill: the
/// largest real comics (a whole series in one file) are a few gigabytes.
const COMIC_BYTES: u64 = 8 << 30;
/// The most files an archive may list (a long comic has a few hundred pages).
const COMIC_FILES: u32 = 50_000;

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::new("convertFailed", e)
}

/// One file of the archive: where it is in it, its name with `/` between folders, and the size
/// the archive says it unpacks to.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    index: usize,
    name: String,
    size: u64,
    locked: bool,
}

/// The archive a `.cbr` file really is.
enum Shelf {
    Rar(Box<rar_reader::Archive<BufReader<File>>>),
    Zip(Box<zip::ZipArchive<BufReader<File>>>),
}

impl Shelf {
    fn open(source: &Path) -> AppResult<Shelf> {
        let mut head = [0u8; 6];
        let read = File::open(source)?.read(&mut head)?;
        let head = &head[..read];
        if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
            let zip = zip::ZipArchive::new(BufReader::new(File::open(source)?)).map_err(|e| failed(format!("the file is a zip archive that cannot be read ({e})")))?;
            return Ok(Shelf::Zip(Box::new(zip)));
        }
        if head == b"7z\xBC\xAF\x27\x1C" {
            return Err(failed("the file is a 7z archive, which is not read"));
        }
        let mut limits = rar_reader::Limits::default();
        limits.max_entry_size = bounds::PART_BYTES;
        limits.max_total_size = COMIC_BYTES;
        limits.max_entries = COMIC_FILES;
        // (one file only: a part of an archive cut in several is refused, no other file is opened)
        let archive = rar_reader::Archive::with_limits(BufReader::new(File::open(source)?), limits).map_err(|e| unread(e, None))?;
        Ok(Shelf::Rar(Box::new(archive)))
    }

    /// The files of the archive (not its folders nor its links), in its own order.
    fn parts(&mut self) -> Vec<Part> {
        match self {
            Shelf::Rar(archive) => {
                archive.entries().iter().enumerate().filter(|(_, e)| e.is_file()).map(|(index, e)| Part { index, name: e.name.replace('\\', "/"), size: e.size, locked: e.encrypted }).collect()
            }
            Shelf::Zip(zip) => (0..zip.len())
                .filter_map(|index| {
                    let entry = zip.by_index_raw(index).ok()?;
                    let name = entry.name().ok()?.replace('\\', "/");
                    (!entry.is_dir()).then(|| Part { index, name, size: entry.size(), locked: entry.encrypted() })
                })
                .collect(),
        }
    }

    /// Writes the file `part` into `out`, as the archive holds it once unpacked.
    fn copy(&mut self, part: &Part, out: &mut dyn Write) -> AppResult<()> {
        match self {
            Shelf::Rar(archive) => archive.extract(part.index, out).map(|_| ()).map_err(|e| unread(e, Some(&part.name))),
            Shelf::Zip(zip) => {
                let damaged = |e: &dyn std::fmt::Display| failed(format!("“{}” cannot be read: the archive is damaged ({e})", part.name));
                // (the zip library stops at the size the archive says, and checks the picture's sum)
                let mut entry = zip.by_index(part.index).map_err(|e| damaged(&e))?;
                std::io::copy(&mut entry, out).map(|_| ()).map_err(|e| damaged(&e))
            }
        }
    }
}

/// Why a RAR archive, or the file `name` in it, could not be read.
fn unread(e: rar_reader::Error, name: Option<&str>) -> AppError {
    use rar_reader::{Error, Unsupported};
    let what = name.map_or_else(|| "the archive".to_string(), |name| format!("“{name}”"));
    match e {
        Error::Io(e) | Error::Output(e) => e.into(),
        Error::NotRar => failed("the file is not a RAR archive, whatever its name says"),
        Error::Unsupported(Unsupported::EncryptedData | Unsupported::EncryptedHeaders) => failed("the archive is protected by a password"),
        Error::Unsupported(Unsupported::Rar4Solid) => failed("the archive is a solid one of the old RAR format, which Armarius does not read"),
        Error::Unsupported(other) => failed(format!("{what} uses a part of RAR that Armarius does not read ({other:?})")),
        Error::Limit(_) => bounds::refused(format!("{what} unpacks to more than {} or {}, or asks for too much memory", bounds::size(bounds::PART_BYTES), bounds::size(COMIC_BYTES))),
        Error::MissingVolume(_) | Error::WrongVolume { .. } | Error::NotFirstVolume => failed("the file is one part of an archive cut in several, which is not read"),
        e @ (Error::ChecksumMismatch | Error::Corrupt(_) | Error::Truncated) => failed(format!("{what} cannot be read: the archive is damaged ({e})")),
        other => failed(format!("{what} cannot be read ({other})")),
    }
}

/// The last part of a path, and its extension in small letters.
fn leaf(name: &str) -> (&str, String) {
    let leaf = name.rsplit('/').next().unwrap_or(name);
    (leaf, leaf.rsplit_once('.').map(|(_, ext)| ext.to_lowercase()).unwrap_or_default())
}

/// A file a system put there, not the comic's maker: Apple's copies of a file's other half
/// (`__MACOSX`, `._page.jpg`, which carry a picture's extension without being one), hidden files.
fn stray(name: &str) -> bool {
    name.split('/').any(|step| step.starts_with('.') || step.eq_ignore_ascii_case("__MACOSX"))
}

/// Names in the order a reader of comics shows them: letter by letter, capitals and small letters
/// alike, a run of digits counted as the number it writes.
fn natural(a: &str, b: &str) -> Order {
    let (mut left, mut right) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (left.peek().copied(), right.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Order::Less,
            (Some(_), None) => return Order::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |from: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(d) = from.next_if(char::is_ascii_digit) {
                        digits.push(d);
                    }
                    digits.trim_start_matches('0').to_string()
                };
                let (x, y) = (number(&mut left), number(&mut right));
                let order = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));
                if order != Order::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Order::Equal {
                    return order;
                }
                left.next();
                right.next();
            }
        }
    }
}

/// The pages of a comic among the files of its archive, in the order they are read, and its
/// details when it has some (those at the top of the archive first).
fn pages(parts: &[Part]) -> (Vec<&Part>, Option<&Part>) {
    let mut pictures: Vec<&Part> = parts.iter().filter(|p| !stray(&p.name) && PICTURES.contains(&leaf(&p.name).1.as_str())).collect();
    pictures.sort_by(|a, b| natural(&a.name, &b.name));
    let details = parts.iter().filter(|p| !stray(&p.name) && leaf(&p.name).0.eq_ignore_ascii_case(DETAILS)).min_by_key(|p| p.name.matches('/').count());
    (pictures, details)
}

/// Makes a CBZ at `made` from the CBR at `source`. `progress` goes from 0 to 100.
pub fn write(source: &Path, made: &Path, cancel: &AtomicBool, progress: &dyn Fn(f32)) -> AppResult<()> {
    pack(source, BufWriter::new(File::create(made)?), COMIC_BYTES, cancel, progress)?.flush()?;
    Ok(())
}

/// The pages of the CBR at `source` as the bytes of a CBZ, for Armarius's own reader: the same
/// zip as `write` makes, held in memory and written nowhere. A comic that unpacks to more than
/// `bounds::BOOK_BYTES` is not held whole in memory: it is refused (a CBZ can be made of it).
pub fn pages_of(source: &Path) -> AppResult<Vec<u8>> {
    Ok(pack(source, Cursor::new(Vec::new()), bounds::BOOK_BYTES, &AtomicBool::new(false), &|_| {})?.into_inner())
}

/// Writes into `out` the CBZ of the CBR at `source`, whose pictures may unpack to `most` bytes
/// in all.
fn pack<W: Write + Seek>(source: &Path, out: W, most: u64, cancel: &AtomicBool, progress: &dyn Fn(f32)) -> AppResult<W> {
    let mut shelf = Shelf::open(source)?;
    let parts = shelf.parts();
    let (pictures, details) = pages(&parts);
    if pictures.is_empty() {
        return Err(failed("the archive holds no picture"));
    }
    if pictures.iter().any(|p| p.locked) {
        return Err(failed("the archive is protected by a password"));
    }
    // what the archive says it unpacks to, before anything is read
    if pictures.len() > COMIC_FILES as usize || pictures.iter().any(|p| p.size > bounds::PART_BYTES) || pictures.iter().map(|p| p.size).fold(0u64, u64::saturating_add) > most {
        return Err(bounds::refused(format!("the comic unpacks to more than {} a picture or {} in all", bounds::size(bounds::PART_BYTES), bounds::size(most))));
    }
    let digits = pictures.len().to_string().len().max(3);
    let mut zip = zip::ZipWriter::new(out);
    // (pictures are compressed already)
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(false);
    for (at, picture) in pictures.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(AppError::new("cancelled", ""));
        }
        let extension = match leaf(&picture.name).1.as_str() {
            "jpeg" | "jpe" => "jpg".to_string(),
            other => other.to_string(),
        };
        zip.start_file(format!("{:0digits$}.{extension}", at + 1), stored).map_err(failed)?;
        shelf.copy(picture, &mut zip)?;
        progress(100.0 * (at + 1) as f32 / pictures.len() as f32);
    }
    // (after the pictures: a program that takes the first file for the cover finds the first page)
    if let Some(details) = details.filter(|d| !d.locked && d.size <= DETAILS_BYTES) {
        zip.start_file(DETAILS, zip::write::SimpleFileOptions::default()).map_err(failed)?;
        shelf.copy(details, &mut zip)?;
    }
    zip.finish().map_err(failed)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The sum RAR and zip keep of a file (CRC-32).
    fn sum(data: &[u8]) -> u32 {
        let mut crc = !0u32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    /// A block of a RAR 4 archive: its type, flags and what follows, under the sum of them.
    fn block(kind: u8, flags: u16, rest: &[u8]) -> Vec<u8> {
        let mut body = vec![kind];
        body.extend_from_slice(&flags.to_le_bytes());
        body.extend_from_slice(&((rest.len() + 7) as u16).to_le_bytes());
        body.extend_from_slice(rest);
        let mut out = (sum(&body) as u16).to_le_bytes().to_vec();
        out.extend_from_slice(&body);
        out
    }

    /// A RAR 4 archive of `files`, each kept as it is (the format's "store": nothing here packs
    /// as RAR does). `locked`: its files say they are under a password.
    pub(crate) fn rar_of(files: &[(&str, &[u8])], locked: bool) -> Vec<u8> {
        let mut out = b"Rar!\x1a\x07\x00".to_vec();
        out.extend_from_slice(&block(0x73, 0, &[0; 6]));
        for (name, data) in files {
            let name = name.replace('/', "\\");
            let mut rest = Vec::new();
            rest.extend_from_slice(&(data.len() as u32).to_le_bytes());
            rest.extend_from_slice(&(data.len() as u32).to_le_bytes());
            rest.push(2); // made on Windows
            rest.extend_from_slice(&sum(data).to_le_bytes());
            rest.extend_from_slice(&0x4A21_0000u32.to_le_bytes()); // a date
            rest.push(29); // RAR 2.9 and later
            rest.push(0x30); // stored
            rest.extend_from_slice(&(name.len() as u16).to_le_bytes());
            rest.extend_from_slice(&0x20u32.to_le_bytes());
            rest.extend_from_slice(name.as_bytes());
            // (a file's block says the size of its header alone; its data follows)
            out.extend_from_slice(&block(0x74, 0x8000 | if locked { 0x04 } else { 0 }, &rest));
            out.extend_from_slice(data);
        }
        out.extend_from_slice(&block(0x7B, 0x4000, &[]));
        out
    }

    /// A zip of `files`, as a CBZ named `.cbr` is.
    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    /// A CBZ made from the file `data`: the names of its files, in the zip's order, and their bytes.
    fn cbz_of(name: &str, data: &[u8]) -> AppResult<Vec<(String, Vec<u8>)>> {
        let dir = std::env::temp_dir().join(format!("armarius-cbr-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (cbr, made) = (dir.join("album.cbr"), dir.join("album.cbz"));
        std::fs::write(&cbr, data).unwrap();
        let told = std::cell::RefCell::new(Vec::new());
        let result = write(&cbr, &made, &AtomicBool::new(false), &|p| told.borrow_mut().push(p)).map(|()| {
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

    const ALBUM: [(&str, &[u8]); 8] = [
        ("Album/page10.jpg", b"the tenth page"),
        ("Album/page2.JPEG", b"the second page"),
        ("Album/Page1.png", b"the first page"),
        ("Album/Thumbs.db", b"a system's file"),
        ("__MACOSX/Album/._Page1.png", b"another system's file"),
        ("Album/.hidden.jpg", b"a hidden file"),
        ("Album/notes.txt", b"a text"),
        ("ComicInfo.xml", b"<ComicInfo><Series>Album</Series></ComicInfo>"),
    ];

    fn said(made: &[(String, Vec<u8>)]) -> Vec<(&str, &[u8])> {
        made.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect()
    }

    #[test]
    fn names_are_read_as_a_reader_of_comics_reads_them() {
        let mut names = ["b/1.jpg", "a/10.jpg", "a/9.jpg", "A/009b.jpg", "a/2.jpg", "cover.jpg", "a/02.jpg"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["a/02.jpg", "a/2.jpg", "a/9.jpg", "A/009b.jpg", "a/10.jpg", "b/1.jpg", "cover.jpg"]);
        assert_eq!(natural("page", "page1"), Order::Less);
        assert_eq!(natural("Page1", "page1"), Order::Less);
        // (a number too long for any integer is still a number)
        assert_eq!(natural("9", "100000000000000000000000000000"), Order::Less);
    }

    #[test]
    fn a_cbr_gives_a_cbz_of_its_pictures_as_they_are() {
        let made = cbz_of("album", &rar_of(&ALBUM, false)).unwrap();
        // the pages in the order they are read, the system's files and the text left out, the details kept
        assert_eq!(said(&made), [("001.png", ALBUM[2].1), ("002.jpg", ALBUM[1].1), ("003.jpg", ALBUM[0].1), ("ComicInfo.xml", ALBUM[7].1)]);
        // a comic of a thousand pages: four digits, so that every program sorts them right
        let many: Vec<(String, Vec<u8>)> = (1..=1000).map(|n| (format!("{n}.jpg"), n.to_string().into_bytes())).collect();
        let many: Vec<(&str, &[u8])> = many.iter().map(|(name, data)| (name.as_str(), data.as_slice())).collect();
        let made = cbz_of("many", &rar_of(&many, false)).unwrap();
        assert_eq!((made[0].0.as_str(), made[0].1.as_slice()), ("0001.jpg", b"1".as_slice()));
        assert_eq!((made[999].0.as_str(), made[999].1.as_slice()), ("1000.jpg", b"1000".as_slice()));
    }

    #[test]
    fn a_zip_named_cbr_gives_the_same_cbz() {
        let made = cbz_of("zip", &zip_of(&ALBUM)).unwrap();
        assert_eq!(said(&made), [("001.png", ALBUM[2].1), ("002.jpg", ALBUM[1].1), ("003.jpg", ALBUM[0].1), ("ComicInfo.xml", ALBUM[7].1)]);
    }

    #[test]
    fn what_cannot_be_copied_whole_is_refused() {
        let refused = |name: &str, data: &[u8]| cbz_of(name, data).unwrap_err();
        let detail = |name: &str, data: &[u8]| {
            let e = refused(name, data);
            assert_eq!(e.code, "convertFailed");
            e.detail
        };
        assert!(detail("none", &rar_of(&[("notes.txt", b"a text")], false)).contains("no picture"));
        assert!(detail("locked", &rar_of(&ALBUM, true)).contains("password"));
        assert!(detail("text", b"not an archive at all, whatever its name says").contains("not a RAR archive"));
        assert!(detail("seven", b"7z\xBC\xAF\x27\x1C and the rest").contains("7z"));
        assert!(detail("empty", b"").contains("not a RAR archive"));
        // a picture that no longer matches its sum is not copied
        let mut damaged = rar_of(&ALBUM, false);
        let at = damaged.windows(14).position(|w| w == b"the tenth page").unwrap();
        damaged[at] ^= 0x20;
        assert!(detail("damaged", &damaged).contains("damaged"));
        // stopped by the user
        let dir = std::env::temp_dir().join(format!("armarius-cbr-{}-stopped", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.cbr"), rar_of(&ALBUM, false)).unwrap();
        assert_eq!(write(&dir.join("a.cbr"), &dir.join("a.cbz"), &AtomicBool::new(true), &|_| {}).unwrap_err().code, "cancelled");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// An archive cut anywhere, or with any one byte changed, gives a CBZ or an error, never a
    /// fault; and a CBZ made of it never holds a picture other than the comic's own.
    #[test]
    fn a_cut_or_damaged_cbr_never_faults() {
        let whole = rar_of(&ALBUM[..3], false);
        let own: Vec<&[u8]> = ALBUM[..3].iter().map(|(_, data)| *data).collect();
        let dir = std::env::temp_dir().join(format!("armarius-cbr-{}-cut", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (cbr, made) = (dir.join("a.cbr"), dir.join("a.cbz"));
        let mut tried = 0;
        let mut check = |data: &[u8]| {
            std::fs::write(&cbr, data).unwrap();
            tried += 1;
            if write(&cbr, &made, &AtomicBool::new(false), &|_| {}).is_ok() {
                let mut zip = zip::ZipArchive::new(File::open(&made).unwrap()).unwrap();
                for i in 0..zip.len() {
                    let mut bytes = Vec::new();
                    zip.by_index(i).unwrap().read_to_end(&mut bytes).unwrap();
                    assert!(own.contains(&bytes.as_slice()), "a picture that is not the comic's");
                }
            }
        };
        for cut in 0..whole.len() {
            check(&whole[..cut]);
        }
        for at in 0..whole.len() {
            let mut changed = whole.clone();
            changed[at] ^= 0x55;
            check(&changed);
        }
        assert_eq!(tried, whole.len() * 2);
        std::fs::remove_dir_all(&dir).ok();
    }
}
