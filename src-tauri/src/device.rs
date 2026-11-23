//! E-readers plugged in by USB. For now: Kobo readers, which show up as a disk holding a `.kobo`
//! folder.
//!
//! Books are sent into a `Librarian` folder on the reader, as a copy that carries the card's
//! title, authors, series and cover (see `bookfile::embed`). A small file in that folder remembers
//! which books were sent, so that the library can show what is on the reader and replace a book
//! instead of sending it twice. Nothing else on the reader is touched.

use crate::bookfile::{self, embed};
use crate::error::{AppError, AppResult};
use crate::folder::card::{tmp_path, write_json, Card, COVER_FILE};
use crate::folder::create::copy_checked;
use crate::folder::{index, names};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Formats a Kobo reads, best first.
pub const KOBO_FORMATS: [&str; 8] = ["KEPUB", "EPUB", "PDF", "CBZ", "CBR", "MOBI", "TXT", "RTF"];
const FOLDER: &str = "Librarian";
const MANIFEST: &str = "librarian.json";

/// Kobo models, by the last digits of the identifier in `.kobo/version`.
const MODELS: [(&str, &str); 20] = [
    ("310", "Kobo Touch"),
    ("330", "Kobo Glo"),
    ("340", "Kobo Mini"),
    ("350", "Kobo Aura HD"),
    ("360", "Kobo Aura"),
    ("370", "Kobo Aura H2O"),
    ("371", "Kobo Glo HD"),
    ("375", "Kobo Aura ONE"),
    ("376", "Kobo Clara HD"),
    ("377", "Kobo Forma"),
    ("382", "Kobo Nia"),
    ("383", "Kobo Sage"),
    ("384", "Kobo Libra H2O"),
    ("386", "Kobo Clara 2E"),
    ("387", "Kobo Elipsa"),
    ("388", "Kobo Libra 2"),
    ("389", "Kobo Elipsa 2E"),
    ("390", "Kobo Libra Colour"),
    ("391", "Kobo Clara BW"),
    ("393", "Kobo Clara Colour"),
];

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// Where the reader is mounted (`E:\`, `/Volumes/KOBOeReader`).
    pub root: String,
    /// "Kobo Clara HD", or "Kobo" when the model is not known here.
    pub name: String,
    pub firmware: Option<String>,
    pub free_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
}

/// One book sent to the reader.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Sent {
    /// Path of the file on the reader, relative to its root, with `/`.
    pub path: String,
    pub title: String,
    pub sent_at: String,
}

/// `Librarian/librarian.json` on the reader: book id → what was sent.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Manifest {
    pub books: BTreeMap<String, Sent>,
}

#[cfg(windows)]
fn mounted() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    use windows_sys::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS};
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    let mut out = Vec::new();
    // SAFETY: plain Win32 calls; the drive name is a NUL-terminated UTF-16 string that outlives the call.
    unsafe {
        // an empty card reader must answer "not ready", not open a dialog
        SetErrorMode(SEM_FAILCRITICALERRORS);
        let drives = GetLogicalDrives();
        for n in 0..26u32 {
            if drives & (1 << n) == 0 {
                continue;
            }
            let letter = (b'A' + n as u8) as char;
            let name: Vec<u16> = format!("{letter}:\\").encode_utf16().chain(std::iter::once(0)).collect();
            let kind = GetDriveTypeW(name.as_ptr());
            if kind == REMOVABLE || kind == FIXED {
                out.push(PathBuf::from(format!("{letter}:\\")));
            }
        }
    }
    out
}

#[cfg(not(windows))]
fn mounted() -> Vec<PathBuf> {
    let mut parents = vec![PathBuf::from("/Volumes"), PathBuf::from("/mnt"), PathBuf::from("/media")];
    if let Some(user) = std::env::var_os("USER") {
        parents.push(Path::new("/media").join(&user));
        parents.push(Path::new("/run/media").join(&user));
    }
    parents.iter().filter_map(|p| fs::read_dir(p).ok()).flat_map(|d| d.flatten().map(|e| e.path())).filter(|p| p.is_dir()).collect()
}

/// The reader mounted at `root`, if it is one.
pub fn inspect(root: &Path) -> Option<Device> {
    if !root.join(".kobo").is_dir() {
        return None;
    }
    let version = fs::read_to_string(root.join(".kobo").join("version")).unwrap_or_default();
    let fields: Vec<&str> = version.trim().split(',').collect();
    let model = fields.last().and_then(|id| MODELS.iter().find(|(code, _)| id.ends_with(code)).map(|(_, name)| name.to_string()));
    Some(Device {
        root: root.to_string_lossy().into_owned(),
        name: model.unwrap_or_else(|| "Kobo".into()),
        firmware: fields.get(2).map(|f| f.trim().to_string()).filter(|f| !f.is_empty()),
        free_bytes: fs4::available_space(root).ok(),
        total_bytes: fs4::total_space(root).ok(),
    })
}

/// The readers plugged in now. `LIBRARIAN_DEVICE_DIR` names a folder to treat as one more (tests).
pub fn detect() -> Vec<Device> {
    let mut roots = mounted();
    if let Some(dir) = std::env::var_os("LIBRARIAN_DEVICE_DIR").filter(|d| !d.is_empty()) {
        roots.push(PathBuf::from(dir));
    }
    roots.iter().filter_map(|root| inspect(root)).collect()
}

fn manifest_path(root: &Path) -> PathBuf {
    root.join(FOLDER).join(MANIFEST)
}

/// What Librarian sent to this reader and is still there.
pub fn on_device(root: &Path) -> Manifest {
    let mut manifest: Manifest = fs::read(manifest_path(root)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    manifest.books.retain(|_, sent| root.join(&sent.path).is_file());
    manifest
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub book: i64,
    pub title: String,
    pub code: &'static str,
    pub detail: String,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SendReport {
    /// Books now on the reader (index ids).
    pub sent: Vec<i64>,
    pub bytes: u64,
    /// Books none of whose formats the reader can open.
    pub no_format: Vec<Problem>,
    pub failed: Vec<Problem>,
    pub cancelled: bool,
}

/// Sends one book. Returns the bytes written.
fn send_book(library: &Path, root: &Path, folder: &str, card: &Card, manifest: &mut Manifest, now: i64, cancel: &AtomicBool) -> Result<u64, AppError> {
    let dir = library.join(folder);
    let file = KOBO_FORMATS
        .iter()
        .find_map(|format| card.files.iter().find(|f| f.format.eq_ignore_ascii_case(format) && dir.join(&f.name).is_file()))
        .ok_or_else(|| AppError::new("noReaderFormat", card.files.iter().map(|f| f.format.as_str()).collect::<Vec<_>>().join(", ")))?;
    let source = dir.join(&file.name);
    let (format, extension) = bookfile::format_of(&source).unwrap_or_else(|| (file.format.clone(), file.format.to_lowercase()));
    if fs4::available_space(root).is_ok_and(|free| free < file.size + (8 << 20)) {
        return Err(AppError::new("readerFull", &card.title));
    }
    let relative = format!("{FOLDER}/{}/{}.{extension}", names::author_dir(&card.authors), names::file_stem(&card.authors, &card.title));
    let target = root.join(&relative);
    fs::create_dir_all(target.parent().expect("author folder")).map_err(|e| AppError::new("readerWrite", e))?;

    // EPUB: a copy that says what the card says, when the file itself says something else
    let cover = fs::read(dir.join(COVER_FILE)).ok();
    let meta = embed::Embed {
        title: &card.title,
        authors: &card.authors,
        series: card.series.as_ref().map(|s| (s.name.as_str(), s.index.unwrap_or(1.0))),
        cover: cover.as_deref(),
    };
    let tmp = tmp_path(&target);
    let embedded = (format == "EPUB" || format == "KEPUB") && !embed::already_says(&source, &meta) && embed::write_copy(&source, &tmp, &meta).is_ok();
    if embedded {
        fs::rename(&tmp, &target).map_err(|e| AppError::new("readerWrite", e))?;
    } else {
        copy_checked(&source, &target, cancel, &AtomicU64::new(0)).map_err(|e| AppError::new(if e == "cancelled" { "cancelled" } else { "readerWrite" }, e))?;
    }
    let bytes = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);

    // the book was on the reader under another name (its title changed since): one copy is enough
    if let Some(previous) = manifest.books.get(&card.id).filter(|p| p.path != relative) {
        let old = root.join(&previous.path);
        let _ = fs::remove_file(&old);
        if let Some(parent) = old.parent() {
            let _ = fs::remove_dir(parent);
        }
    }
    manifest.books.insert(card.id.clone(), Sent { path: relative, title: card.title.clone(), sent_at: crate::folder::card::iso(now) });
    write_json(&manifest_path(root), manifest).map_err(|e| AppError::new("readerWrite", e.detail))?;
    Ok(bytes)
}

/// Sends books of the library (index ids) to the reader mounted at `root`.
pub fn send<F>(library: &Path, data: &Path, root: &Path, books: &[i64], now: i64, cancel: &AtomicBool, progress: F) -> AppResult<SendReport>
where
    F: Fn(usize, usize, &str),
{
    inspect(root).ok_or_else(|| AppError::new("readerGone", root.display()))?;
    let mut manifest = on_device(root);
    let mut report = SendReport::default();
    for (n, id) in books.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        let Some(location) = index::by_id(data, *id)? else { continue };
        let card = match Card::read(&library.join(&location.folder)) {
            Ok(card) => card,
            Err(e) => {
                report.failed.push(Problem { book: *id, title: location.folder.clone(), code: e.code, detail: e.detail });
                continue;
            }
        };
        progress(n, books.len(), &card.title);
        match send_book(library, root, &location.folder, &card, &mut manifest, now, cancel) {
            Ok(bytes) => {
                report.sent.push(*id);
                report.bytes += bytes;
            }
            Err(e) if e.code == "cancelled" => {
                report.cancelled = true;
                break;
            }
            Err(e) if e.code == "noReaderFormat" => report.no_format.push(Problem { book: *id, title: card.title.clone(), code: e.code, detail: e.detail }),
            Err(e) => {
                let stop = e.code == "readerFull" || !root.join(".kobo").is_dir();
                report.failed.push(Problem { book: *id, title: card.title.clone(), code: e.code, detail: e.detail });
                if stop {
                    break;
                }
            }
        }
    }
    progress(books.len(), books.len(), "");
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bookfile::tests::{png, write_epub, MORT_OPF};
    use crate::folder::{self, add};

    #[test]
    fn sends_books_to_a_reader() {
        let tmp = std::env::temp_dir().join(format!("librarian-device-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("KOBOeReader"));
        fs::create_dir_all(&inbox).unwrap();
        // a folder is a reader only with its ".kobo" folder
        fs::create_dir_all(&reader).unwrap();
        assert_eq!(inspect(&reader), None);
        fs::create_dir_all(reader.join(".kobo")).unwrap();
        fs::write(reader.join(".kobo/version"), "N249,4.1.15,4.38.21908,4.1.15,4.1.15,00000000-0000-0000-0000-000000000376\n").unwrap();
        let device = inspect(&reader).unwrap();
        assert_eq!((device.name.as_str(), device.firmware.as_deref()), ("Kobo Clara HD", Some("4.38.21908")));
        fs::write(reader.join("my own notes.txt"), b"mine").unwrap();

        folder::open(&data, &library, 0).unwrap();
        let jpeg = bookfile::to_jpeg(&png(80, 120)).unwrap();
        let opf = MORT_OPF.replace("images/the%20cover.png\" media-type=\"image/png\"", "images/cover.jpg\" media-type=\"image/jpeg\"");
        write_epub(&inbox.join("Mort.epub"), &opf, Some(("images/cover.jpg", &jpeg)));
        fs::write(inbox.join("Notes - Somebody.azw3"), b"kindle only").unwrap();
        fs::write(inbox.join("Plans - Somebody.pdf"), b"a pdf").unwrap();
        let added = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        assert_eq!(added.added.len(), 3);
        let view = added.view.unwrap();
        let ids: Vec<i64> = view.books.iter().map(|b| b.id).collect();
        let mort = view.books.iter().find(|b| b.title == "Mort").unwrap().id;

        let cancel = AtomicBool::new(false);
        let report = send(&library, &data, &reader, &ids, 1_795_429_800, &cancel, |_, _, _| {}).unwrap();
        assert_eq!((report.sent.len(), report.no_format.len(), report.failed.len()), (2, 1, 0));
        assert_eq!((report.no_format[0].title.as_str(), report.no_format[0].detail.as_str()), ("Notes", "AZW3"));
        // the file says what the card says: copied as it is
        let sent = reader.join("Librarian/Terry Pratchett/Mort - Terry Pratchett.epub");
        assert_eq!(fs::read(&sent).unwrap(), fs::read(inbox.join("Mort.epub")).unwrap());
        assert_eq!(fs::read(reader.join("Librarian/Somebody/Plans - Somebody.pdf")).unwrap(), b"a pdf");
        let manifest = on_device(&reader);
        assert_eq!(manifest.books.len(), 2);

        // the book is sorted in the library (new title, series and cover), then sent again:
        // the reader gets a copy that says so, in place of the first one
        let dir = library.join("Terry Pratchett/Mort");
        let mut card = Card::read(&dir).unwrap();
        card.title = "Mort (Discworld)".into();
        card.series.as_mut().unwrap().index = Some(4.5);
        card.write(&dir).unwrap();
        let new_cover = bookfile::to_jpeg(&png(300, 450)).unwrap();
        fs::write(dir.join(COVER_FILE), &new_cover).unwrap();
        let again = send(&library, &data, &reader, &[mort], 1_795_429_900, &cancel, |_, _, _| {}).unwrap();
        assert_eq!(again.sent, vec![mort]);
        assert!(!sent.exists());
        let renamed = reader.join("Librarian/Terry Pratchett/Mort (Discworld) - Terry Pratchett.epub");
        let copy = bookfile::read(&renamed);
        assert_eq!((copy.title.as_str(), copy.series_index), ("Mort (Discworld)", Some(4.5)));
        assert_eq!(copy.cover.as_deref(), Some(new_cover.as_slice()));
        assert_eq!(on_device(&reader).books.len(), 2);
        // the library's own file did not change
        assert_eq!(fs::read(dir.join("Mort - Terry Pratchett.epub")).unwrap(), fs::read(inbox.join("Mort.epub")).unwrap());

        // a book removed from the reader by hand is no longer counted; the rest of the reader is untouched
        fs::remove_file(reader.join("Librarian/Somebody/Plans - Somebody.pdf")).unwrap();
        assert_eq!(on_device(&reader).books.len(), 1);
        assert_eq!(fs::read(reader.join("my own notes.txt")).unwrap(), b"mine");

        // unplugged
        fs::remove_dir_all(&reader).unwrap();
        assert_eq!(send(&library, &data, &reader, &ids, 0, &cancel, |_, _, _| {}).unwrap_err().code, "readerGone");
        let _ = fs::remove_dir_all(&tmp);
    }
}
