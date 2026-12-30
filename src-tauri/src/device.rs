//! E-readers plugged in by USB that show up as a disk: Kobo, Kindle, tolino, PocketBook and
//! Vivlio, Nook, Sony, Bookeen, Onyx Boox… and any other reader or USB disk.
//!
//! What each family reads, and the folder its books go to, come from calibre's device drivers.
//! calibre tells readers apart by their USB identifiers; Armarius looks at the disk itself: a
//! folder only that family has (`.kobo`, `documents` + `system` on a Kindle…) or the disk's name.
//! A disk it does not recognise can still be used: the user says which family it is (remembered
//! for that disk), or uses it as a plain disk.
//!
//! Books are sent into a `Armarius` folder inside the reader's books folder, as a copy that
//! carries the card's title, authors, series and cover (see `bookfile::embed`). A small file in
//! that folder remembers which books were sent, so that the library can show what is on the reader
//! and replace a book instead of sending it twice. Nothing else on the reader is touched.
//!
//! Readers that do not show up as a disk and speak MTP instead (recent Kindles, Android readers
//! such as today's Boox, the latest Nook, Supernote, any Android phone or tablet) are used the
//! same way, through `store` and `mtp`; they are told apart by their USB maker's number.
//!
//! Not handled yet: the old Sony readers that need their own catalogue file updated.

#[cfg(desktop)]
pub mod eject;
pub mod kindle;
pub mod kobo;
pub mod kobo_sync;
pub mod koreader;
#[cfg_attr(mobile, path = "device/mtp_none.rs")]
pub mod mtp;
pub mod shelf;
pub mod store;

use crate::bookfile::{self, embed};
use crate::convert;
use crate::error::{AppError, AppResult};
use crate::folder::card::{COVER_FILE, Card, Open, own_file};
use crate::folder::people::{Whose, said_by};
use crate::folder::{add, index, marks, names};
use crate::settings;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use store::Store;

const FOLDER: &str = "Armarius";
const MANIFEST: &str = "armarius.json";
pub const GENERIC: &str = "generic";

/// A family of readers: what it opens and where its books go.
pub struct Profile {
    pub id: &'static str,
    pub name: &'static str,
    /// Formats the reader opens, best first.
    pub formats: &'static [&'static str],
    /// (a folder of the reader, the books folder to use when that folder exists); first match wins.
    dirs: &'static [(&'static str, &'static str)],
    /// The books folder when none of `dirs` exists ("" is the reader's root).
    default_dir: &'static str,
    /// Folders only this family has: every path of one group present means it is one of them.
    markers: &'static [&'static [&'static str]],
    /// Parts of the disk's name that give the family away, in lower case.
    labels: &'static [&'static str],
    /// USB makers' numbers (and products, 0 for any) that give the family away on an MTP device.
    usb: &'static [(u16, u16)],
}

/// The families, most telling marks first. Formats and folders: calibre's device drivers.
pub const PROFILES: [Profile; 10] = [
    Profile {
        id: "kobo",
        name: "Kobo",
        formats: &["KEPUB", "EPUB", "PDF", "CBZ", "CBR", "MOBI", "TXT", "RTF"],
        dirs: &[],
        default_dir: "",
        markers: &[&[".kobo"]],
        labels: &["koboereader"],
        usb: &[],
    },
    Profile {
        id: "kindle",
        name: "Kindle",
        formats: &["AZW3", "AZW", "MOBI", "PRC", "KFX", "AZW4", "PDF", "TXT"],
        dirs: &[],
        default_dir: "documents",
        markers: &[&["documents", "system"]],
        labels: &["kindle"],
        // Amazon
        usb: &[(0x1949, 0)],
    },
    Profile { id: "tolino", name: "tolino", formats: &["EPUB", "PDF", "TXT"], dirs: &[], default_dir: "Books", markers: &[&[".tolino"]], labels: &["tolino"], usb: &[] },
    Profile { id: "sony", name: "Sony Reader", formats: &["EPUB", "PDF", "TXT"], dirs: &[], default_dir: "Sony_Reader/media/books", markers: &[&["Sony_Reader"]], labels: &[], usb: &[] },
    Profile {
        id: "nook",
        name: "Nook",
        formats: &["EPUB", "PDF"],
        // (the latest Nook, in MTP, has `NOOK/My Books` and does not let files be written at its root)
        dirs: &[("NOOK/My Files", "NOOK/My Files/Books"), ("NOOK/My Books", "NOOK/My Books"), ("My Files", "My Files/Books"), ("my documents", "my documents"), ("NOOK", "NOOK")],
        default_dir: "My Files/Books",
        markers: &[&["NOOK/My Files"]],
        labels: &["nook"],
        // Barnes & Noble
        usb: &[(0x2080, 0)],
    },
    Profile {
        id: "pocketbook",
        name: "PocketBook / Vivlio",
        formats: &["EPUB", "PDF", "FB2", "MOBI", "DJVU", "CBZ", "CBR", "DOCX", "RTF", "TXT"],
        dirs: &[("Books", "Books"), ("books", "books")],
        default_dir: "Books",
        markers: &[],
        labels: &["pocketbook", "pocket", "vivlio"],
        usb: &[],
    },
    Profile {
        id: "bookeen",
        name: "Bookeen / Cybook",
        formats: &["EPUB", "PDF", "FB2", "DJVU", "TXT"],
        dirs: &[("Books", "Books"), ("Digital Editions", "Digital Editions"), ("eBooks", "eBooks")],
        default_dir: "Books",
        markers: &[],
        labels: &["cybook", "bookeen"],
        usb: &[],
    },
    Profile {
        id: "boox",
        name: "Onyx Boox",
        formats: &["EPUB", "PDF", "MOBI", "AZW3", "FB2", "DJVU", "CBZ", "CBR", "DOCX", "RTF", "TXT"],
        dirs: &[("Books", "Books"), ("MyBooks", "MyBooks")],
        default_dir: "Books",
        markers: &[],
        // (an MTP Boox says "ONYX" as its maker: see `inspect_mtp`)
        labels: &["boox", "onyx"],
        usb: &[],
    },
    // Supernote: its USB numbers and its folder come from calibre's MTP device defaults.
    Profile {
        id: "supernote",
        name: "Supernote",
        formats: &["EPUB", "PDF", "CBZ", "FB2", "DOCX", "TXT"],
        dirs: &[("Document", "Document"), ("Documents", "Documents")],
        default_dir: "Document",
        markers: &[],
        labels: &["supernote"],
        usb: &[(0x2207, 0x0031), (0x2207, 0x0011), (0x2207, 0x0007), (0x2207, 0x0017)],
    },
    // Any other reader, or a plain USB disk: every format, in the folder readers usually use.
    Profile {
        id: GENERIC,
        name: "",
        formats: &["EPUB", "KEPUB", "PDF", "MOBI", "AZW3", "AZW", "FB2", "CBZ", "CBR", "DJVU", "DOCX", "RTF", "TXT", "LIT", "ODT", "KFX"],
        dirs: &[("Books", "Books"), ("books", "books"), ("eBooks", "eBooks"), ("Ebooks", "Ebooks"), ("Documents", "Documents"), ("My Books", "My Books"), ("Book", "Book")],
        default_dir: "",
        markers: &[],
        labels: &[],
        usb: &[],
    },
];

pub fn profile(id: &str) -> Option<&'static Profile> {
    PROFILES.iter().find(|p| p.id == id)
}

/// What a family takes by mail, at the address its maker gives the reader (docs/MAIL.md, "What is
/// known of each family").
pub struct ByMail {
    /// Best first.
    pub formats: &'static [&'static str],
    /// The largest file taken, in bytes, when the maker says it.
    pub limit: Option<u64>,
}

/// A Kindle takes by mail what it does not open by the cable, and the other way round: Amazon
/// converts the EPUB, and refuses the Kindle's own files. The other families: their own formats,
/// until their maker's page is read.
pub fn by_mail(family: &str) -> ByMail {
    match profile(family) {
        Some(p) if p.id == "kindle" => ByMail { formats: &["EPUB", "PDF", "TXT", "RTF", "HTML"], limit: Some(50 << 20) },
        Some(p) => ByMail { formats: p.formats, limit: None },
        None => ByMail { formats: profile(GENERIC).expect("generic profile").formats, limit: None },
    }
}

/// The folder `relative` of the reader as it is really spelled there ("books" for "Books" on a
/// reader that writes it so), or None when the reader has no such folder.
fn existing(store: &Store, relative: &str) -> Option<String> {
    let mut real: Vec<String> = Vec::new();
    for part in relative.split('/') {
        let names: Vec<String> = store.list(&real.join("/")).into_iter().filter(|e| e.is_dir).map(|e| e.name).collect();
        let name = names.iter().find(|n| n.as_str() == part).or_else(|| names.iter().find(|n| n.eq_ignore_ascii_case(part)))?.clone();
        real.push(name);
    }
    Some(real.join("/"))
}

impl Profile {
    /// The reader's books folder, relative to its root ("" for the root itself).
    pub fn books_dir(&self, store: &Store) -> String {
        self.dirs.iter().find_map(|(folder, books)| existing(store, folder).map(|real| format!("{real}{}", &books[folder.len()..]))).unwrap_or_else(|| self.default_dir.to_string())
    }

    /// Whether the disk carries this family's own folders.
    fn marked(&self, store: &Store) -> bool {
        self.markers.iter().any(|group| group.iter().all(|path| store.is_dir(path)))
    }

    /// Whether an MTP device's USB numbers are this family's.
    fn made_by(&self, vendor: u16, product: u16) -> bool {
        self.usb.iter().any(|(v, p)| *v == vendor && (*p == 0 || *p == product))
    }

    fn named(&self, label: &str) -> bool {
        let label = label.to_lowercase();
        !label.is_empty() && self.labels.iter().any(|part| label.contains(part))
    }
}

/// A family the user can pick for a disk Armarius did not recognise.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    pub id: &'static str,
    /// Empty for "another reader or a USB disk": the interface has the words for it.
    pub name: &'static str,
    pub formats: Vec<&'static str>,
}

pub fn profiles() -> Vec<ProfileView> {
    PROFILES.iter().map(|p| ProfileView { id: p.id, name: p.name, formats: p.formats.to_vec() }).collect()
}

/// A disk the system has mounted.
#[derive(Clone, Debug)]
struct Mounted {
    root: PathBuf,
    removable: bool,
    /// The name the disk carries ("KOBOeReader", "Kindle").
    label: String,
    /// What tells this disk from another of the same name.
    serial: String,
}

/// Kobo models, by the last digits of the identifier in `.kobo/version`.
const KOBO_MODELS: [(&str, &str); 20] = [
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
    /// Where the reader is mounted (`E:\`, `/Volumes/KOBOeReader`); `mtp:<serial number>` for a
    /// reader that speaks MTP.
    pub root: String,
    /// "disk", or "mtp": a reader that is not a disk (nothing to eject, slower to read).
    pub transport: &'static str,
    /// A disk of the computer, that cannot be unplugged: a reader only on the user's word (see
    /// `plugged`), and nothing to eject.
    pub fixed: bool,
    /// What tells this disk from another: remembered with the family the user chose for it. For a
    /// disk of the computer, the place too (`place_key`): the word given is for that place alone.
    pub key: String,
    /// "Kobo Clara HD", "Kindle"…; the disk's own name for a reader that was not recognised.
    pub name: String,
    /// The family (a `Profile` id); "generic" for a reader or disk that was not recognised.
    pub profile: String,
    /// "auto": recognised from the disk. "chosen": the user said so. "none": not recognised.
    pub recognised: &'static str,
    /// Formats this reader opens, best first.
    pub formats: Vec<&'static str>,
    /// Where books go on the reader, relative to its root.
    pub books_folder: String,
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
    /// On a Kindle, the name of the book's cover picture in `system/thumbnails`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
}

/// `Armarius/armarius.json` on the reader: book id → what was sent.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Manifest {
    pub books: BTreeMap<String, Sent>,
}

#[cfg(windows)]
fn mounted() -> Vec<Mounted> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
    use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode};
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    /// The way this thread's errors were shown before the drives were read, given back however
    /// the reading ends (a panic included).
    struct Before(u32);
    impl Drop for Before {
        fn drop(&mut self) {
            // SAFETY: a plain Win32 call on this thread's own setting
            unsafe { SetThreadErrorMode(self.0, std::ptr::null_mut()) };
        }
    }
    let mut out = Vec::new();
    // SAFETY: plain Win32 calls; the names are NUL-terminated UTF-16 strings and the buffers
    // outlive the calls, with their sizes given.
    unsafe {
        // an empty card reader must answer "not ready", not open a dialog: for this thread only,
        // and only while the drives are read
        let mut before = 0u32;
        SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut before);
        let _before = Before(before);
        let drives = GetLogicalDrives();
        for n in 0..26u32 {
            if drives & (1 << n) == 0 {
                continue;
            }
            let letter = (b'A' + n as u8) as char;
            let name: Vec<u16> = format!("{letter}:\\").encode_utf16().chain(std::iter::once(0)).collect();
            let kind = GetDriveTypeW(name.as_ptr());
            if kind != REMOVABLE && kind != FIXED {
                continue;
            }
            let mut label = [0u16; 261];
            let mut serial = 0u32;
            let known = GetVolumeInformationW(name.as_ptr(), label.as_mut_ptr(), label.len() as u32, &mut serial, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0) != 0;
            if !known {
                // no disk in the drive
                continue;
            }
            let end = label.iter().position(|c| *c == 0).unwrap_or(label.len());
            out.push(Mounted { root: PathBuf::from(format!("{letter}:\\")), removable: kind == REMOVABLE, label: String::from_utf16_lossy(&label[..end]), serial: format!("{serial:08X}") });
        }
    }
    out
}

/// On Linux, the disks of the system's own list of mounts, wherever they are mounted (a desktop
/// uses `/media/<user>` or `/run/media/<user>`; by hand, it may be in a home), but those the system
/// keeps itself on (`mounts::may_be_readers`). A disk that cannot be unplugged is there too, as on
/// Windows: it is a reader only with a reader's folders.
#[cfg(target_os = "linux")]
fn mounted() -> Vec<Mounted> {
    use crate::mounts;
    let mounts = mounts::all();
    // what tells two disks of one name apart: the file system's own number
    let numbers: Vec<(PathBuf, String)> =
        fs::read_dir("/dev/disk/by-uuid").into_iter().flatten().flatten().filter_map(|e| Some((fs::canonicalize(e.path()).ok()?, e.file_name().to_string_lossy().into_owned()))).collect();
    mounts::may_be_readers(&mounts)
        .into_iter()
        .filter(|m| m.at.is_dir())
        .map(|m| {
            let label = m.at.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let disk = fs::canonicalize(&m.source).ok();
            let serial = numbers.iter().find(|(at, _)| Some(at) == disk.as_ref()).map(|(_, number)| number.clone()).unwrap_or_else(|| label.clone());
            Mounted { root: m.at.clone(), removable: m.unplugs(Path::new("/sys")), label, serial }
        })
        .collect()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn mounted() -> Vec<Mounted> {
    [PathBuf::from("/Volumes")]
        .iter()
        .filter_map(|p| fs::read_dir(p).ok())
        .flat_map(|d| d.flatten().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .map(|root| {
            let label = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            // the system's own disk shows up under /Volumes too: it is not a removable one
            let removable = fs::canonicalize(&root).map(|real| real != Path::new("/")).unwrap_or(true);
            Mounted { serial: label.clone(), removable, label, root }
        })
        .collect()
}

/// The folder a run, a test or a trial gives as the e-reader plugged in: `ARMARIUS_DEVICE_DIR`.
/// While it is set, that folder is the only reader there is: no disk nor device of the computer is
/// even looked at, so that a run can never see, write to or eject a real e-reader that happens to
/// be plugged in (session 68's first trial sent its book to one).
pub(crate) fn pretended() -> Option<PathBuf> {
    std::env::var_os("ARMARIUS_DEVICE_DIR").filter(|d| !d.is_empty()).map(PathBuf::from)
}

/// The folder given as the reader, as a disk (nothing when it is not there).
fn pretend(dir: &Path) -> Option<Mounted> {
    let label = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    dir.is_dir().then(|| Mounted { serial: format!("folder-{label}"), removable: true, label, root: dir.to_path_buf() })
}

/// The disks the library is on, by their numbers: the one that holds its folder, and any other
/// letter for the same disk (a drive made by `subst` gives its disk's number). The library's own
/// disk is never offered as an e-reader, removable or not.
fn library_disks(data: &Path, disks: &[Mounted]) -> Vec<String> {
    let Some(library) = crate::library::read_config(data).and_then(|c| c.library_folder).and_then(|folder| fs::canonicalize(folder).ok()) else {
        return Vec::new();
    };
    disks.iter().filter(|d| fs::canonicalize(&d.root).is_ok_and(|root| library.starts_with(root))).map(|d| d.serial.clone()).collect()
}

fn kobo_details(root: &Path) -> (Option<String>, Option<String>) {
    let version = fs::read_to_string(root.join(".kobo").join("version")).unwrap_or_default();
    let fields: Vec<&str> = version.trim().split(',').collect();
    let model = fields.last().and_then(|id| KOBO_MODELS.iter().find(|(code, _)| id.ends_with(code)).map(|(_, name)| name.to_string()));
    (model, fields.get(2).map(|f| f.trim().to_string()).filter(|f| !f.is_empty()))
}

/// A Kindle's software version, from `system/version.txt` ("Kindle 5.16.2.1.1 (4144250047)").
fn kindle_firmware(root: &Path) -> Option<String> {
    let text = fs::read_to_string(root.join("system").join("version.txt")).ok()?;
    text.split_whitespace().find(|word| word.contains('.') && word.chars().all(|c| c.is_ascii_digit() || c == '.')).map(str::to_string)
}

/// The reader on this disk, if the disk can be one: a disk that can be unplugged. `chosen` is the
/// family the user gave it. A disk of the computer is never one by itself, whatever its folders
/// or its name (`Documents` and `System` made a Kindle of one): see `plugged`.
fn inspect(disk: &Mounted, chosen: Option<&str>) -> Option<Device> {
    if !disk.removable {
        return None;
    }
    let root = &disk.root;
    let store = Store::Disk(root.clone());
    // Folders only one family has are the surest sign; then the user's word; then the disk's name.
    let by_marker = PROFILES.iter().find(|p| p.marked(&store));
    let by_choice = chosen.and_then(profile);
    let by_name = PROFILES.iter().find(|p| p.named(&disk.label));
    let (found, recognised) = match (by_marker, by_choice, by_name) {
        (Some(p), _, _) => (p, "auto"),
        (None, Some(p), _) => (p, "chosen"),
        (None, None, Some(p)) => (p, "auto"),
        (None, None, None) => (profile(GENERIC).expect("generic profile"), "none"),
    };
    let (model, firmware) = match found.id {
        "kobo" => kobo_details(root),
        "kindle" => (None, kindle_firmware(root)),
        _ => (None, None),
    };
    let name = match (found.id, model) {
        (_, Some(model)) => model,
        (GENERIC, None) => disk.label.clone(),
        (_, None) => found.name.to_string(),
    };
    Some(Device {
        root: root.to_string_lossy().into_owned(),
        transport: "disk",
        fixed: false,
        key: format!("{}-{}", disk.serial, disk.label),
        name,
        profile: found.id.to_string(),
        recognised,
        formats: found.formats.to_vec(),
        books_folder: found.books_dir(&store),
        firmware,
        free_bytes: fs4::available_space(root).ok(),
        total_bytes: fs4::total_space(root).ok(),
    })
}

/// What remembers the family the user gave an MTP device.
fn mtp_key(conn: &mtp::Conn) -> String {
    format!("mtp-{:04x}-{}", conn.vendor_id, conn.serial)
}

/// The reader an MTP device is. Its USB maker tells first (Amazon is a Kindle), then the maker
/// it gives itself (ONYX is a Boox), then its folders, then the user's word. Anything else (an
/// Android phone or tablet, a reader Armarius does not know) is usable as "another reader".
fn inspect_mtp(conn: &std::sync::Arc<mtp::Conn>, chosen: Option<&str>) -> Device {
    let store = Store::Mtp(conn.clone());
    let maker = conn.maker.to_lowercase();
    let by_usb = PROFILES.iter().find(|p| p.made_by(conn.vendor_id, conn.product_id));
    let by_maker = if maker.contains("onyx") { profile("boox") } else { None }.or_else(|| PROFILES.iter().find(|p| p.named(&conn.model)));
    let by_marker = || PROFILES.iter().find(|p| p.id != GENERIC && p.marked(&store));
    let (found, recognised) = match (by_usb.or(by_maker), chosen.and_then(profile)) {
        (Some(p), _) => (p, "auto"),
        (None, chosen) => match (by_marker(), chosen) {
            (Some(p), _) => (p, "auto"),
            (None, Some(p)) => (p, "chosen"),
            (None, None) => (profile(GENERIC).expect("generic profile"), "none"),
        },
    };
    // "Kindle Paperwhite", "Pixel 11 Pro XL" with its maker when the model does not say it
    let name = if conn.model.is_empty() {
        if found.id == GENERIC { conn.maker.clone() } else { found.name.to_string() }
    } else if conn.maker.is_empty() || conn.model.to_lowercase().contains(&maker) || found.id != GENERIC {
        conn.model.clone()
    } else {
        format!("{} {}", conn.maker, conn.model)
    };
    Device {
        root: conn.root(),
        transport: "mtp",
        fixed: false,
        key: mtp_key(conn),
        name,
        profile: found.id.to_string(),
        recognised,
        formats: found.formats.to_vec(),
        books_folder: found.books_dir(&store),
        // a phone's version says nothing worth showing
        firmware: Some(conn.version.clone()).filter(|v| !v.is_empty() && found.id != GENERIC),
        free_bytes: Some(conn.free_bytes()),
        total_bytes: Some(conn.total_bytes),
    }
}

/// The readers plugged in now (and the removable disks that could be used as one).
pub fn detect(data: &Path) -> Vec<Device> {
    plugged(data, pretended().as_deref(), mounted, mtp_devices).0
}

/// What remembers a disk that can be unplugged: the family the user gave it. Its serial and name
/// follow it from one letter or mount point to another.
fn disk_key(disk: &Mounted) -> String {
    format!("{}-{}", disk.serial, disk.label)
}

/// What remembers a disk of the computer: that it is used as a reader, and the family the user
/// gave it. Kept for the place the user pressed "Use it as an e-reader" for, and no wider: a
/// `subst` letter shows a folder of a disk with that disk's serial and name, and so does a disk
/// mounted at two places, so the serial and name alone made the whole disk a reader with the
/// letter (session 75h). The place is the root as the system lists it (`Q:\`, a mount point) and
/// the folder it shows (`D:\work\kindle` for a `subst` letter): another letter, or the same letter
/// made again for another folder, is asked for again. A word given before 0.9.3 was kept by the
/// serial and name alone, and allows nothing now: the place is offered again.
fn place_key(disk: &Mounted) -> String {
    use sha2::{Digest, Sha256};
    let shown = fs::canonicalize(&disk.root).unwrap_or_else(|_| disk.root.clone());
    let place = format!("{}\n{}", disk.root.display(), shown.display());
    // (a letter's case is no difference on Windows)
    let place = if cfg!(windows) { place.to_lowercase() } else { place };
    let digest = Sha256::digest(place.as_bytes());
    let short: String = digest.iter().take(6).map(|b| format!("{b:02x}")).collect();
    format!("{}@{short}", disk_key(disk))
}

/// The readers plugged in, and apart the devices that may be one, offered to the user (see
/// `others`). `mounted` and `mtp` list what the computer has; neither is asked when a folder is
/// given as the reader (`pretended`).
///
/// A disk that can be unplugged is a reader, recognised or not. A disk of the computer is one only
/// on the user's word: offered when it has a family's own folders (a reader the system takes for
/// a fixed disk), used once the user says so (`allow`) for that place alone (`place_key`), never
/// by its folders alone. The disk the library is on is neither, removable or not.
fn plugged(data: &Path, pretended: Option<&Path>, mounted: impl FnOnce() -> Vec<Mounted>, mtp: impl FnOnce(&Path) -> (Vec<Device>, Vec<Device>)) -> (Vec<Device>, Vec<Device>) {
    // (the settings file is enough here: no key is needed to look at a disk)
    let settings = settings::load_file(data);
    let chosen = |disk: &Mounted| settings.reader_profiles.get(&disk_key(disk)).cloned();
    if let Some(folder) = pretended {
        let reader = pretend(folder).and_then(|disk| inspect(&disk, chosen(&disk).as_deref()));
        return (reader.into_iter().collect(), Vec::new());
    }
    let disks = mounted();
    let library = library_disks(data, &disks);
    let (mut readers, mut offered) = (Vec::new(), Vec::new());
    for disk in disks.iter().filter(|d| !library.contains(&d.serial)) {
        if disk.removable {
            readers.extend(inspect(disk, chosen(disk).as_deref()));
            continue;
        }
        let key = place_key(disk);
        let used = settings.mtp_readers.contains(&key);
        if !used && !PROFILES.iter().any(|p| p.marked(&Store::Disk(disk.root.clone()))) {
            continue;
        }
        let family = settings.reader_profiles.get(&key).cloned();
        let Some(device) = inspect(&Mounted { removable: true, ..disk.clone() }, family.as_deref()) else { continue };
        if used {
            readers.push(Device { fixed: true, key, ..device });
        } else {
            // offered by the disk's own name, not the family its folders suggest
            let name = if disk.label.is_empty() { disk.root.display().to_string() } else { disk.label.clone() };
            offered.push(Device { fixed: true, key, name, ..device });
        }
    }
    let (more, others) = mtp(data);
    readers.extend(more);
    offered.extend(others);
    (readers, offered)
}

/// The MTP devices plugged in: those that are e-readers, and apart those Armarius does not know
/// as one. Any Android phone or tablet speaks MTP: it is not offered as a reader, nor written
/// to, until the user says so (`allow`), or says which family of reader it is.
fn mtp_devices(data: &Path) -> (Vec<Device>, Vec<Device>) {
    let settings = settings::load_file(data);
    mtp::plugged()
        .into_iter()
        .map(|conn| inspect_mtp(&conn, settings.reader_profiles.get(&mtp_key(&conn)).map(String::as_str)))
        .partition(|d| d.recognised != "none" || settings.mtp_readers.contains(&d.key))
}

/// The names of the devices plugged in that stopped answering (see `mtp`).
pub fn stuck() -> Vec<String> {
    mtp::stuck()
}

/// The devices plugged in that may not be e-readers (phones, tablets…, a disk of the computer
/// with a reader's folders), offered to the user.
pub fn others(data: &Path) -> Vec<Device> {
    plugged(data, pretended().as_deref(), mounted, mtp_devices).1
}

/// The places whose books are copied and never taken away when they are added to the library: the
/// readers, the devices offered, and the disks of the computer whose name is a family's. Those last
/// are not offered (a name is a weak sign: "Pocket SSD"), but a PocketBook, a Bookeen, a Boox or a
/// Supernote the system takes for a fixed disk has nothing else to be known by. Nothing says yet
/// that such a disk is no e-reader, and a file left where it is costs less than a book taken off one.
/// The MTP devices are not asked for: no file of the system's is on one (`mtp:<serial>` is no path),
/// and opening one may take seconds, before a question that has to come at once.
pub fn keeping(data: &Path) -> Vec<add::Keeper> {
    keeping_on(data, pretended().as_deref(), mounted)
}

/// `keeping`, of the disks given (see `plugged`).
fn keeping_on(data: &Path, pretended: Option<&Path>, mounted: impl FnOnce() -> Vec<Mounted>) -> Vec<add::Keeper> {
    let mut named = Vec::new();
    // (the disks are listed once, and not at all when a folder is given as the reader)
    let listed = || {
        let disks = mounted();
        let library = library_disks(data, &disks);
        let by_name = |d: &&Mounted| !d.removable && !library.contains(&d.serial) && PROFILES.iter().any(|p| p.named(&d.label));
        named = disks.iter().filter(by_name).map(|d| add::Keeper { root: d.root.clone(), unsure: Some(d.label.clone()) }).collect();
        disks
    };
    let (readers, offered) = plugged(data, pretended, listed, |_| (Vec::new(), Vec::new()));
    // (the readers in use first: a file on one is said to be on an e-reader, whatever its disk's name)
    let used = readers.into_iter().map(|d| add::Keeper { root: PathBuf::from(d.root), unsure: None });
    used.chain(offered.into_iter().map(|d| add::Keeper { root: PathBuf::from(d.root), unsure: Some(d.name) })).chain(named).collect()
}

/// Uses an MTP device Armarius does not know, or a disk of the computer, as an e-reader, or stops
/// using it as one (it then forgets the family the user gave it too).
pub fn allow(data: &Path, key: &str, allowed: bool) -> AppResult<()> {
    let mut current = settings::load_file(data);
    if allowed {
        current.mtp_readers.insert(key.to_string());
    } else {
        current.mtp_readers.remove(key);
        current.reader_profiles.remove(key);
    }
    settings::save(data, &current)
}

/// The reader at `root`, as `detect` sees it now. An MTP device is read afresh from here on (it
/// may have been changed by hand since it was last looked at).
pub fn at(data: &Path, root: &Path) -> AppResult<Device> {
    // (with a folder given as the reader, no device of the computer is touched)
    if let Some(conn) = root.to_str().filter(|_| pretended().is_none()).and_then(mtp::by_root) {
        conn.forget_listings();
    }
    detect(data).into_iter().find(|d| Path::new(&d.root) == root).ok_or_else(|| AppError::new("readerGone", root.display()))
}

/// Remembers which family a disk is ("" or an unknown family forgets it).
pub fn set_profile(data: &Path, key: &str, family: &str) -> AppResult<()> {
    let mut current = settings::load_file(data);
    if profile(family).is_some() {
        current.reader_profiles.insert(key.to_string(), family.to_string());
    } else {
        current.reader_profiles.remove(key);
    }
    settings::save(data, &current)
}

/// `a/b` from parts, skipping the empty ones.
fn join(parts: &[&str]) -> String {
    parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join("/")
}

fn manifest_rel(device: &Device) -> String {
    join(&[&device.books_folder, FOLDER, MANIFEST])
}

/// What Armarius sent to this reader and is still there.
pub fn on_device(device: &Device) -> Manifest {
    Store::of(device).map(|store| manifest_on(&store, device)).unwrap_or_default()
}

fn manifest_on(store: &Store, device: &Device) -> Manifest {
    // (over MTP a file replaced is written beside the old one, which goes before the new one takes
    // its name: unplugged between the two, the reader holds the list under that other name)
    let beside = || store.read(&join(&[&device.books_folder, FOLDER, &mtp::beside(MANIFEST)]));
    let mut manifest: Manifest = store.read(&manifest_rel(device)).or_else(beside).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    manifest.books.retain(|_, sent| store.is_file(&sent.path));
    one_book_a_place(store, &mut manifest.books);
    manifest
}

/// How the identity begins under which a file is noted when nothing says which book it is: one no
/// library has, so that the file is shown as a book the library does not know, and can be removed.
const WHOSE: &str = "unknown:";

/// Books noted at one place: until version 1.0, a book whose file would have the name of another's
/// was written over it, and both stayed noted there. One file is one book: the last sent, or, when
/// they were sent together, the one whose title the file says. The others are no longer said to be
/// on the reader; none is when nothing tells.
fn one_book_a_place(store: &Store, books: &mut BTreeMap<String, Sent>) {
    let mut places: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, sent) in books.iter() {
        places.entry(names::key(&sent.path)).or_default().push(id.clone());
    }
    for ids in places.into_values().filter(|ids| ids.len() > 1) {
        let mut claims: Vec<(String, Sent)> = ids.into_iter().filter_map(|id| books.remove_entry(&id)).collect();
        let last = claims.iter().map(|(_, sent)| sent.sent_at.clone()).max().unwrap_or_default();
        claims.retain(|(_, sent)| sent.sent_at == last);
        if claims.len() > 1 {
            let path = claims[0].1.path.clone();
            // (a reader that is not a disk would have to give the whole file each time it is looked at)
            let title = store.disk().and_then(|root| bookfile::epub_title(&root.join(&path)));
            claims.retain(|(_, sent)| title.as_deref() == Some(sent.title.trim()));
            if claims.len() != 1 {
                let title = title.unwrap_or_else(|| bookfile::stem_of(Path::new(&path)));
                claims = vec![(format!("{WHOSE}{path}"), Sent { path, title, sent_at: last, thumbnail: None })];
            }
        }
        books.extend(claims);
    }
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
    /// Books converted into a format the reader opens before they were sent (index ids).
    pub converted: Vec<i64>,
    /// The pages of PDFs drawn as pictures to make CBZs of them (`convert::Done`).
    pub drawn_pages: usize,
    pub failed: Vec<Problem>,
    pub cancelled: bool,
}

/// Sends one book. Returns the bytes written.
/// What sending one book did: the size of the copy, where it is on the reader, and whether it
/// took the place of a copy that was already there.
struct Copied {
    bytes: u64,
    path: String,
    in_place: bool,
}

/// The card's details, for a reader's own database.
fn details_for_kobo(card: &Card) -> kobo::Details {
    kobo::Details { title: card.title.clone(), authors: card.authors.clone(), description: card.description.clone(), series: card.series.as_ref().map(|s| (s.name.clone(), s.index)) }
}

/// Tells a Kobo's database about the books whose files were replaced or whose details changed,
/// so that the reader keeps them as the books it knew. The database is copied aside first.
fn tell_kobo(data: &Path, device: &Device, store: &Store, changes: &[kobo::Change], now: i64) -> AppResult<()> {
    // (a Kobo is always a disk)
    let Some(root) = store.disk() else { return Ok(()) };
    if device.profile != "kobo" || changes.is_empty() || !kobo::database(root).is_file() {
        return Ok(());
    }
    kobo::backup(root, data, &device.key, now)?;
    let (_, covers) = kobo::write(root, changes)?;
    kobo::forget_covers(root, &covers);
    Ok(())
}

/// Where the copy of a book already on the reader is (sent by Armarius, or put there by
/// calibre), if it is still there. A place noted for another book is not this one's.
fn kept_path(store: &Store, manifest: &Manifest, elsewhere: Option<&String>, id: &str) -> Option<String> {
    let another = |path: &str| manifest.books.values().any(|sent| names::key(&sent.path) == names::key(path));
    manifest.books.get(id).map(|sent| sent.path.clone()).or_else(|| elsewhere.filter(|path| !another(path)).cloned()).filter(|path| store.is_file(path))
}

/// The name of a new file in `folder`, on the reader: `stem.extension`, or `stem (2).extension`…
/// when something there has it, another book's file or one the user put there. (Two titles that
/// begin alike give one name, `names::file_stem` stopping at fifty characters; two editions too.)
fn free_name(store: &Store, device: &Device, folder: &str, stem: &str, extension: &str) -> Result<String, String> {
    let there = store.names(folder)?;
    let names: HashSet<String> = there.iter().map(|(name, _)| names::key(name)).collect();
    // a Kindle keeps its notes and the page map under the name without its extension: two books of
    // different kinds cannot share it
    let books = there.iter().filter(|(name, is_dir)| device.profile == "kindle" && !is_dir && format_on_reader(name).is_some());
    let stems: HashSet<String> = books.map(|(name, _)| names::key(&bookfile::stem_of(Path::new(name)))).collect();
    let free =
        (1..).map(|n| if n == 1 { stem.to_string() } else { format!("{stem} ({n})") }).find(|stem| !stems.contains(&names::key(stem)) && !names.contains(&names::key(&format!("{stem}.{extension}"))));
    Ok(format!("{}.{extension}", free.expect("a free name")))
}

/// The format of a file on the reader, from its name (`.kepub.epub` is a KEPUB).
fn format_on_reader(path: &str) -> Option<String> {
    bookfile::format_of(Path::new(path)).map(|(format, _)| format)
}

/// What the reader holds of the library: what Armarius sent, and where calibre put books.
pub fn held(device: &Device) -> (Manifest, std::collections::HashMap<String, String>) {
    match Store::of(device) {
        Ok(store) => (manifest_on(&store, device), shelf::calibre_paths(&store)),
        Err(_) => Default::default(),
    }
}

/// The format of the copy of a book already on the reader, if there is one.
pub fn kept_format(device: &Device, manifest: &Manifest, elsewhere: &std::collections::HashMap<String, String>, id: &str) -> Option<String> {
    let store = Store::of(device).ok()?;
    kept_path(&store, manifest, elsewhere.get(id), id).and_then(|path| format_on_reader(&path))
}

#[allow(clippy::too_many_arguments)]
fn send_book(
    library: &Path,
    device: &Device,
    store: &Store,
    folder: &str,
    card: &Card,
    manifest: &mut Manifest,
    elsewhere: Option<&String>,
    prefer: Option<&str>,
    now: i64,
    cancel: &AtomicBool,
) -> Result<Copied, AppError> {
    let dir = library.join(folder);
    let existing = kept_path(store, manifest, elsewhere, &card.id);
    // the format of the copy already there first (another format would be another book for the
    // reader), then the one planned or just made for it (a CBZ beside a PDF), then the reader's best
    let kept = existing.as_deref().and_then(format_on_reader).filter(|kept| device.formats.iter().any(|f| f.eq_ignore_ascii_case(kept)));
    let (file, source) = kept
        .iter()
        .map(String::as_str)
        .chain(prefer)
        .chain(device.formats.iter().copied())
        .find_map(|format| card.files.iter().filter(|f| f.format.eq_ignore_ascii_case(format)).find_map(|f| Some((f, own_file(&dir, &f.name)?))))
        .ok_or_else(|| AppError::new("noReaderFormat", card.files.iter().map(|f| f.format.as_str()).collect::<Vec<_>>().join(", ")))?;
    let (format, extension) = bookfile::format_of(&source).unwrap_or_else(|| (file.format.clone(), file.format.to_lowercase()));
    if store.available().is_some_and(|free| free < file.size + (8 << 20)) {
        return Err(AppError::new("readerFull", &card.title));
    }
    // A copy already on the reader, sent by Armarius or put there by another program, is
    // replaced where it is, under the name it has, when it is the same kind of file: a file that
    // changes place is another book for the reader, and what was read in it would be lost.
    // Otherwise the book goes to Armarius's own folder, under a name nothing there has.
    let in_place = existing.filter(|path| format_on_reader(path).is_some_and(|f| f == format));
    let relative = match &in_place {
        Some(path) => path.clone(),
        None => {
            let folder = join(&[&device.books_folder, FOLDER, &names::author_dir(&card.authors)]);
            store.create_dir_all(&folder).map_err(store::write_error)?;
            join(&[&folder, &free_name(store, device, &folder, &names::file_stem(&card.authors, &card.title), &extension).map_err(store::write_error)?])
        }
    };

    // EPUB: a copy that says what the card says, when the file itself says something else
    let cover = fs::read(dir.join(COVER_FILE)).ok();
    let meta = embed::Embed { title: &card.title, authors: &card.authors, series: card.series.as_ref().map(|s| (s.name.as_str(), s.index)), cover: cover.as_deref() };
    let staged = store.staging(&relative);
    let embedded = (format == "EPUB" || format == "KEPUB") && !embed::already_says(&source, &meta) && embed::write_copy(&source, &staged, &meta).is_ok();
    let written = if embedded { store.put_staged(&relative, &staged, cancel) } else { store.put_file(&relative, &source, cancel) };
    let bytes = written.map_err(store::write_error)?;

    // a Kindle shows the cover from a picture of its own, and page numbers from a map beside the book
    let kindle = device.profile == "kindle" && kindle::FORMATS.contains(&format.as_str());
    let thumbnail = if kindle { kindle::put_extras(store, &device.books_folder, &source, &relative, cover.as_deref()) } else { None };

    let remove = |path: &str| {
        let _ = store.remove_file(path);
        if device.profile == "kindle" {
            kindle::remove_pages(store, path);
        }
        store.remove_dir_if_empty(store::parent(path));
    };
    let previous = manifest.books.insert(card.id.clone(), Sent { path: relative.clone(), title: card.title.clone(), sent_at: crate::folder::card::iso(now), thumbnail: thumbnail.clone() });
    // (a book replaced where calibre had put it may be the first thing Armarius writes here)
    if let Err(e) = store.write_json(&manifest_rel(device), manifest) {
        // a new file nobody has noted would keep its name from the book when it is sent again
        if in_place.is_none() {
            remove(&relative);
            if let (Some(picture), None) = (&thumbnail, &previous) {
                kindle::remove(store, picture);
            }
        }
        match previous {
            Some(previous) => manifest.books.insert(card.id.clone(), previous),
            None => manifest.books.remove(&card.id),
        };
        return Err(store::write_error(e));
    }
    // the book was on the reader in another place (another kind of file): one copy is enough
    if let Some(previous) = previous.filter(|p| names::key(&p.path) != names::key(&relative)) {
        remove(&previous.path);
    }
    Ok(Copied { bytes, path: relative, in_place: in_place.is_some() })
}

/// A book that is twice on the reader, once where another program had put it and once in
/// Armarius's own folder (an earlier version sent a second copy of some books instead of replacing
/// the first): Armarius's copy goes, and Armarius remembers the other one as the book's place. Only
/// a file of the same kind is a second copy: a PDF put there by hand does not stand for the EPUB.
/// Returns how many copies were removed.
fn drop_twins(device: &Device, store: &Store, held: &mut Vec<shelf::ReaderBook>) -> usize {
    let own = format!("{}/", join(&[&device.books_folder, FOLDER])).to_lowercase();
    let mut manifest = manifest_on(store, device);
    let mut removed = 0;
    for sent in manifest.books.values_mut() {
        if !sent.path.to_lowercase().starts_with(&own) {
            continue;
        }
        let Some(mine) = held.iter().position(|b| b.path.eq_ignore_ascii_case(&sent.path) && b.book.is_some()) else { continue };
        let (book, format) = (held[mine].book, held[mine].format.clone());
        let Some(other) = held.iter().find(|b| b.book == book && b.format == format && !b.path.to_lowercase().starts_with(&own)).map(|b| b.path.clone()) else { continue };
        if store.remove_file(&sent.path).is_err() {
            continue;
        }
        if device.profile == "kindle" {
            kindle::remove_pages(store, &sent.path);
        }
        store.remove_dir_if_empty(store::parent(&sent.path));
        sent.path = other;
        held.remove(mine);
        removed += 1;
    }
    if removed > 0 {
        let _ = store.write_json(&manifest_rel(device), &manifest);
    }
    removed
}

/// Brings the books of the reader that no longer say what the library says in line with it.
///
/// On a Kobo the details and "read" are written into the reader's own database, and a file is
/// only replaced when it has to be (a new cover, a book the reader has not taken in): the reader
/// keeps what was read, the place reached and the collections. On other readers the copy is
/// replaced where it is.
pub fn refresh<F>(library: &Path, data: &Path, device: &Device, now: i64, cancel: &AtomicBool, progress: F) -> AppResult<SendReport>
where
    F: Fn(usize, usize, &str),
{
    let store = Store::of(device)?;
    let mut held = shelf::shelf(library, data, device)?;
    drop_twins(device, &store, &mut held);
    let outdated: Vec<shelf::ReaderBook> = held.into_iter().filter(|b| b.book.is_some() && !b.outdated.is_empty()).collect();
    if device.profile != "kobo" {
        let ids: Vec<i64> = outdated.iter().filter_map(|b| b.book).collect();
        return send(library, data, device, &ids, now, cancel, progress);
    }
    let mut manifest = manifest_on(&store, device);
    let elsewhere = shelf::calibre_paths(&store);
    let mut report = SendReport::default();
    let mut changes: Vec<kobo::Change> = Vec::new();
    let whose = shelf::owner(library, &device.key);
    for (n, entry) in outdated.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        let id = entry.book.expect("a book of the library");
        let Some(location) = index::by_id(data, id)? else { continue };
        let card = match Card::read(&library.join(&location.folder)) {
            Ok(card) => card,
            Err(e) => {
                report.failed.push(Problem { book: id, title: location.folder.clone(), code: e.code, detail: e.detail });
                continue;
            }
        };
        progress(n, outdated.len(), &card.title);
        let mut change = kobo::Change { path: entry.path.clone(), replaced: None, details: Some(details_for_kobo(&card)), read: None };
        if entry.outdated.contains(&"read") && whose != Whose::Nobody {
            // (read by whose the reader is. When their marks cannot be read now, this book waits, and the
            // others go on: the files already replaced are still to be told to the Kobo)
            let theirs = match said_by(library, &whose, card.clone()) {
                Ok(theirs) => theirs,
                Err(e) => {
                    report.failed.push(Problem { book: id, title: card.title.clone(), code: e.code, detail: e.detail });
                    continue;
                }
            };
            // (what was to be told was worked out before: they may have taken it back, or the reader be
            // another's, since)
            change.read = marks::is_read(&theirs).then(|| theirs.reading.as_ref().and_then(|r| r.date.clone()).unwrap_or_else(|| crate::folder::card::iso(now)));
        }
        // the file itself: only for what the database cannot carry
        if entry.outdated.contains(&"cover") || !entry.in_database {
            // (a copy Armarius did not send itself is replaced where the reader has it)
            let place = elsewhere.get(&card.id).cloned().or_else(|| Some(entry.path.clone()));
            match send_book(library, device, &store, &location.folder, &card, &mut manifest, place.as_ref(), None, now, cancel) {
                Ok(copied) => {
                    report.bytes += copied.bytes;
                    change.replaced = copied.in_place.then_some(copied.bytes);
                    change.path = copied.path;
                }
                Err(e) if e.code == "cancelled" => {
                    report.cancelled = true;
                    break;
                }
                Err(e) => {
                    let stop = e.code == "readerFull" || !store.here();
                    report.failed.push(Problem { book: id, title: card.title.clone(), code: e.code, detail: e.detail });
                    if stop {
                        break;
                    }
                    continue;
                }
            }
        }
        changes.push(change);
        report.sent.push(id);
    }
    tell_kobo(data, device, &store, &changes, now)?;
    progress(outdated.len(), outdated.len(), "");
    Ok(report)
}

/// Sends books of the library (index ids) to a reader.
pub fn send<F>(library: &Path, data: &Path, device: &Device, books: &[i64], now: i64, cancel: &AtomicBool, progress: F) -> AppResult<SendReport>
where
    F: Fn(usize, usize, &str),
{
    send_converting(library, data, device, books, Converting::default(), now, cancel, progress, &|_, _, _| {})
}

/// What may be converted on sending.
#[derive(Clone, Copy, Default)]
pub struct Converting {
    /// The reader's own better format (a KEPUB for a Kobo): made without asking.
    pub better: bool,
    /// Books the reader cannot open, or opens poorly: made when the user said yes.
    pub needed: bool,
    /// Books whose only text is a PDF: made when the user chose a flowing copy over the PDF (or a
    /// CBZ, for a PDF of pictures of pages on a reader that opens comics).
    pub pages: bool,
}

/// The books to send, by number, as the index has them before the first goes.
pub(crate) fn listed(data: &Path, books: &[i64]) -> AppResult<HashMap<i64, crate::calibre::Book>> {
    Ok(index::books(data, books)?.into_iter().map(|book| (book.id, book)).collect())
}

/// Where a book to send is, and its card, when its turn comes. Those before it may have taken
/// minutes: one taken out of the library meanwhile is put in the report, even when a book added
/// since was given its number.
pub(crate) fn at_its_turn(library: &Path, data: &Path, id: i64, listed: &HashMap<i64, crate::calibre::Book>, report: &mut SendReport) -> AppResult<Option<(index::Location, Card)>> {
    let Some(book) = listed.get(&id) else { return Ok(None) };
    let gone = Problem { book: id, title: book.title.clone(), code: "bookNotInLibrary", detail: book.title.clone() };
    let Some(location) = index::by_id(data, id)? else {
        report.failed.push(gone);
        return Ok(None);
    };
    match Card::read(&library.join(&location.folder)) {
        Ok(card) if book.uuid.as_ref().is_some_and(|uuid| *uuid != card.id) => report.failed.push(gone),
        Ok(card) => return Ok(Some((location, card))),
        Err(e) => report.failed.push(Problem { book: id, title: location.folder, code: e.code, detail: e.detail }),
    }
    Ok(None)
}

/// What came of making a book ready to be sent (`make_ready`).
pub(crate) enum Ready {
    /// It can go: the format to send, when the plan names one or one was just made.
    Go(Option<String>),
    /// It cannot, and the report says why.
    Left,
    /// The user stopped while it was converted.
    Stopped,
}

/// Converts a book first when its plan asks for it, as far as `allowed` goes; the file made stays
/// in the library. The book is free meanwhile: `folder` and `card` are then those it has by the
/// end. `converting`: see `send_converting`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_ready(
    library: &Path,
    data: &Path,
    id: i64,
    folder: &mut String,
    card: &mut Card,
    plan: convert::plan::Plan,
    allowed: Converting,
    now: i64,
    cancel: &AtomicBool,
    report: &mut SendReport,
    converting: &dyn Fn(&str, &str, f32),
) -> Ready {
    let (from, to, why, instead) = match plan {
        convert::plan::Plan::Send { format } => return Ready::Go(Some(format)),
        convert::plan::Plan::Impossible { .. } => return Ready::Go(None),
        convert::plan::Plan::Convert { from, to, why, instead } => (from, to, why, instead),
    };
    let wanted = match why {
        convert::plan::Why::Better => allowed.better,
        convert::plan::Why::Pages => allowed.pages,
        convert::plan::Why::Unreadable | convert::plan::Why::Poor => allowed.needed,
    };
    if !wanted {
        return Ready::Go(None);
    }
    let made = match convert::convert(library, data, id, Some(&from), &to, now, cancel, &|p| converting(&card.title, &to, p)) {
        // a PDF of pictures of pages, with no text to flow: its pictures as a comic, on a reader
        // that opens one
        Err(e) if e.code == "convertPdfNoText" && instead.is_some() => {
            let instead = instead.unwrap_or_default();
            convert::convert(library, data, id, Some(&from), &instead, now, cancel, &|p| converting(&card.title, &instead, p))
        }
        made => made,
    };
    match &made {
        Ok(done) => {
            report.converted.push(id);
            report.drawn_pages += done.drawn_pages;
        }
        Err(e) if e.code == "cancelled" => return Ready::Stopped,
        Err(_) => {}
    }
    // it may have been renamed meanwhile, or changed, or taken out of the library: whether or not
    // a file was made, it is sent from where it is now, as its card is now
    match Open::book(library, data, id) {
        Ok((location, open)) if open.card.id == card.id => {
            *folder = location.folder;
            *card = open.card.clone();
        }
        other => {
            let e = other.err().unwrap_or_else(|| AppError::new("bookNotInLibrary", id));
            let detail = if e.code == "bookNotInLibrary" { card.title.clone() } else { e.detail };
            report.failed.push(Problem { book: id, title: card.title.clone(), code: e.code, detail });
            return Ready::Left;
        }
    }
    match made {
        Ok(done) => Ready::Go(Some(done.file.format)),
        // the format came from elsewhere while it was being made: it is on the card just read
        Err(e) if e.code == "convertAlready" => Ready::Go(Some(e.detail)),
        // a book its reader opens well enough is sent as it is, without a word
        Err(_) if why == convert::plan::Why::Better => Ready::Go(None),
        Err(e) => {
            report.failed.push(Problem { book: id, title: card.title.clone(), code: e.code, detail: e.detail });
            // a book the reader opens poorly, or a PDF that gave no flowing copy (a scan), is still
            // sent as it is
            if why == convert::plan::Why::Unreadable { Ready::Left } else { Ready::Go(None) }
        }
    }
}

/// Sends books of the library to a reader, converting first the books the reader cannot open,
/// opens poorly, or opens better in its own format (`convert::plan`), as far as `allowed` goes;
/// the converted file stays in the library. `converting` is told the book's title, the format
/// being made and how far it is (0 to 100).
#[allow(clippy::too_many_arguments)]
pub fn send_converting<F>(
    library: &Path,
    data: &Path,
    device: &Device,
    books: &[i64],
    allowed: Converting,
    now: i64,
    cancel: &AtomicBool,
    progress: F,
    converting: &dyn Fn(&str, &str, f32),
) -> AppResult<SendReport>
where
    F: Fn(usize, usize, &str),
{
    let store = Store::of(device)?;
    if !store.here() {
        return Err(AppError::new("readerGone", &device.root));
    }
    let mut manifest = manifest_on(&store, device);
    let elsewhere = shelf::calibre_paths(&store);
    let mut report = SendReport::default();
    let listed = listed(data, books)?;
    // books whose copy took the place of one the reader already knew
    let mut replaced: Vec<kobo::Change> = Vec::new();
    for (n, id) in books.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        let Some((mut location, mut card)) = at_its_turn(library, data, *id, &listed, &mut report)? else { continue };
        progress(n, books.len(), &card.title);
        let dir = library.join(&location.folder);
        let formats: Vec<String> = card.files.iter().filter(|f| own_file(&dir, &f.name).is_some()).map(|f| f.format.clone()).collect();
        let kept = kept_format(device, &manifest, &elsewhere, &card.id);
        let plan = convert::plan::plan(&device.profile, &device.formats, &formats, kept.as_deref());
        // the format to send: the one the plan names, or the one just made
        let prefer = match make_ready(library, data, *id, &mut location.folder, &mut card, plan, allowed, now, cancel, &mut report, converting) {
            Ready::Go(prefer) => prefer,
            Ready::Left => continue,
            Ready::Stopped => {
                report.cancelled = true;
                break;
            }
        };
        match send_book(library, device, &store, &location.folder, &card, &mut manifest, elsewhere.get(&card.id), prefer.as_deref(), now, cancel) {
            Ok(copied) => {
                report.sent.push(*id);
                report.bytes += copied.bytes;
                if copied.in_place {
                    replaced.push(kobo::Change { path: copied.path, replaced: Some(copied.bytes), details: Some(details_for_kobo(&card)), read: None });
                }
            }
            Err(e) if e.code == "cancelled" => {
                report.cancelled = true;
                break;
            }
            Err(e) if e.code == "noReaderFormat" => report.no_format.push(Problem { book: *id, title: card.title.clone(), code: e.code, detail: e.detail }),
            Err(e) => {
                let stop = e.code == "readerFull" || !store.here();
                report.failed.push(Problem { book: *id, title: card.title.clone(), code: e.code, detail: e.detail });
                if stop {
                    break;
                }
            }
        }
    }
    tell_kobo(data, device, &store, &replaced, now)?;
    progress(books.len(), books.len(), "");
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bookfile::tests::{MORT_OPF, png, write_epub};
    use crate::folder;

    /// The disks a Linux computer has mounted, as the workflow mounts them (`ci.yml`, "Rust, on a
    /// real Linux"): those with a Kobo's folder are told apart, wherever they are, in a home too; a
    /// fixed disk, a home on a disk of its own and a folder of another computer are not offered as
    /// one, though that home has a Kobo's folder. The workflow's Kobos are files mounted as a disk
    /// (`loop`), which cannot be unplugged: since session 75c they are offered, and readers once the
    /// user says so, as any disk of the computer with a reader's folders.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs the disks the workflow mounts"]
    fn a_reader_is_told_from_the_other_disks() {
        let data = std::env::temp_dir().join(format!("armarius-readers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        assert_eq!(detect(&data), Vec::new());
        let offered = others(&data);
        let seen: Vec<_> = offered.iter().map(|d| (d.root.as_str(), d.profile.as_str(), d.fixed, d.transport)).collect();
        assert_eq!(seen, [("/media/armarius/KOBO eReader", "kobo", true, "disk"), ("/home/armarius/by hand", "kobo", true, "disk")]);
        // (told from another of its name by its disk's own number)
        assert!(offered[0].key.starts_with("70A0-0070-"), "{}", offered[0].key);
        allow(&data, &offered[0].key, true).unwrap();
        let found = detect(&data);
        let seen: Vec<_> = found.iter().map(|d| (d.root.as_str(), d.profile.as_str(), d.recognised, d.fixed)).collect();
        assert_eq!(seen, [("/media/armarius/KOBO eReader", "kobo", "auto", true)]);
        assert!(found[0].free_bytes.is_some_and(|free| free > 0));
        // both keep the books added from them, the one mounted by hand in a home too
        let kept: Vec<_> = keeping(&data).into_iter().map(|k| (k.root, k.unsure)).collect();
        assert_eq!(kept, [(PathBuf::from("/media/armarius/KOBO eReader"), None), (PathBuf::from("/home/armarius/by hand"), Some("by hand".to_string()))]);
        let _ = fs::remove_dir_all(&data);
    }

    /// Reading the drives asks that an empty one answer "not ready" instead of opening a dialog,
    /// and puts back what was there before: the program's other threads were never asked.
    #[cfg(windows)]
    #[test]
    fn reading_the_drives_leaves_the_error_mode_as_it_was() {
        use windows_sys::Win32::System::Diagnostics::Debug::{GetErrorMode, GetThreadErrorMode, SEM_NOOPENFILEERRORBOX, SetThreadErrorMode};
        // SAFETY: plain Win32 calls on this thread's and this program's own settings
        unsafe {
            SetThreadErrorMode(SEM_NOOPENFILEERRORBOX, std::ptr::null_mut());
            let program = GetErrorMode();
            let _ = mounted();
            assert_eq!(GetThreadErrorMode(), SEM_NOOPENFILEERRORBOX);
            assert_eq!(GetErrorMode(), program);
        }
    }

    fn disk(root: &Path, label: &str, removable: bool) -> Mounted {
        Mounted { root: root.to_path_buf(), removable, label: label.into(), serial: "1234ABCD".into() }
    }

    #[test]
    fn recognises_readers_from_the_disk() {
        let tmp = std::env::temp_dir().join(format!("armarius-readers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let make = |name: &str, folders: &[&str]| {
            let root = tmp.join(name);
            fs::create_dir_all(&root).unwrap();
            for folder in folders {
                fs::create_dir_all(root.join(folder)).unwrap();
            }
            root
        };
        // folders only one family has
        let kobo = make("kobo", &[".kobo"]);
        fs::write(kobo.join(".kobo/version"), "N249,4.1.15,4.38.21908,4.1.15,4.1.15,00000000-0000-0000-0000-000000000376\n").unwrap();
        let found = inspect(&disk(&kobo, "KOBOeReader", true), None).unwrap();
        assert_eq!((found.name.as_str(), found.profile.as_str(), found.recognised, found.firmware.as_deref()), ("Kobo Clara HD", "kobo", "auto", Some("4.38.21908")));
        assert_eq!(found.books_folder, "");
        let kindle = inspect(&disk(&make("kindle", &["documents", "system"]), "Kindle", true), None).unwrap();
        assert_eq!((kindle.name.as_str(), kindle.books_folder.as_str(), kindle.formats[0]), ("Kindle", "documents", "AZW3"));
        assert!(!kindle.formats.contains(&"EPUB"));
        assert_eq!(inspect(&disk(&make("tolino", &[".tolino"]), "", true), None).unwrap().profile, "tolino");
        assert_eq!(inspect(&disk(&make("sony", &["Sony_Reader"]), "READER", true), None).unwrap().books_folder, "Sony_Reader/media/books");
        let nook = inspect(&disk(&make("nook", &["NOOK/My Files"]), "NOOK", true), None).unwrap();
        assert_eq!((nook.profile.as_str(), nook.books_folder.as_str()), ("nook", "NOOK/My Files/Books"));
        // the disk's name, when nothing else tells
        let pocket = inspect(&disk(&make("pb", &["books"]), "PocketBook", true), None).unwrap();
        assert_eq!((pocket.profile.as_str(), pocket.recognised, pocket.books_folder.as_str()), ("pocketbook", "auto", "books"));
        assert_eq!(inspect(&disk(&make("vivlio", &[]), "Vivlio", true), None).unwrap().books_folder, "Books");

        // a disk Armarius does not know: usable as a plain disk, or as the family the user names
        let other = make("other", &["Documents"]);
        let plain = inspect(&disk(&other, "MY READER", true), None).unwrap();
        assert_eq!((plain.name.as_str(), plain.profile.as_str(), plain.recognised, plain.books_folder.as_str()), ("MY READER", GENERIC, "none", "Documents"));
        let named = inspect(&disk(&other, "MY READER", true), Some("boox")).unwrap();
        assert_eq!((named.name.as_str(), named.recognised, named.books_folder.as_str()), ("Onyx Boox", "chosen", "Books"));
        // the folders of a family win over what the user said earlier
        assert_eq!(inspect(&disk(&kobo, "KOBOeReader", true), Some("kindle")).unwrap().profile, "kobo");

        // a disk that is part of the computer is never a reader by itself, whatever it is called…
        assert_eq!(inspect(&disk(&other, "Kindle", false), None), None);
        assert_eq!(inspect(&disk(&other, "DATA", false), None), None);
        // …nor by a reader's folders (it may be offered apart: see `plugged`)
        assert_eq!(inspect(&disk(&kobo, "", false), None), None);
        assert_eq!(profiles().len(), PROFILES.len());
        let _ = fs::remove_dir_all(&tmp);
    }

    /// No disk nor device of the computer, for `plugged`.
    fn nothing_plugged(_: &Path) -> (Vec<Device>, Vec<Device>) {
        (Vec::new(), Vec::new())
    }

    /// A run, a test or a trial gives a folder as the reader (`ARMARIUS_DEVICE_DIR`): that folder
    /// is then the only reader, and the computer's own disks and devices are not even listed, so
    /// that an e-reader really plugged in is never seen, written to nor ejected (session 73: the
    /// run's guard held at one moment, and the real disks were listed beside the folder).
    #[test]
    fn a_folder_given_as_the_reader_is_the_only_one() {
        let tmp = std::env::temp_dir().join(format!("armarius-pretended-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (data, run, real) = (tmp.join("data"), tmp.join("run reader"), tmp.join("KOBOeReader"));
        fs::create_dir_all(run.join(".kobo")).unwrap();
        fs::create_dir_all(real.join(".kobo")).unwrap();
        let looked = std::cell::Cell::new(0);
        let disks = || {
            looked.set(looked.get() + 1);
            vec![disk(&real, "KOBOeReader", true)]
        };
        let devices = |data: &Path| {
            looked.set(looked.get() + 1);
            nothing_plugged(data)
        };
        let (readers, offered) = plugged(&data, Some(&run), disks, devices);
        let roots: Vec<String> = readers.iter().map(|d| d.root.clone()).collect();
        assert_eq!(roots, [run.to_string_lossy().into_owned()], "the reader plugged in was offered beside the run's folder");
        assert!(offered.is_empty());
        assert_eq!(looked.get(), 0, "the computer's disks or devices were looked at");
        // the folder not there: no reader at all, and still none of the computer's
        let (readers, offered) = plugged(&data, Some(&tmp.join("unplugged")), || vec![disk(&real, "KOBOeReader", true)], nothing_plugged);
        assert!(readers.is_empty() && offered.is_empty(), "{readers:?}");
        // without a folder given, the reader plugged in is found
        let (readers, _) = plugged(&data, None, || vec![disk(&real, "KOBOeReader", true)], nothing_plugged);
        assert_eq!(readers.iter().map(|d| d.profile.as_str()).collect::<Vec<_>>(), ["kobo"]);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A disk of the computer is not an e-reader by its folders alone: one holding `Documents` and
    /// `System` was offered as a Kindle (session 73's trial, a `subst` drive), its documents then
    /// "the reader's books" with "Remove from the e-reader" beside them. It is offered apart, and
    /// used only on the user's word; the disk the library is on is never offered, removable or not;
    /// a Kindle that can be unplugged is still recognised by itself. A Kindle's folders are
    /// `documents` and `system`: the trial's `Documents` and `System` are the same folders only
    /// where a name's capitals do not count (Windows, a Mac), not on Linux.
    #[test]
    fn a_disk_of_the_computer_is_not_taken_for_a_reader() {
        let tmp = std::env::temp_dir().join(format!("armarius-fixed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data = tmp.join("data");
        fs::create_dir_all(&data).unwrap();
        let make = |name: &str, folders: &[&str]| {
            let root = tmp.join(name);
            for folder in folders {
                fs::create_dir_all(root.join(folder)).unwrap();
            }
            fs::create_dir_all(&root).unwrap();
            root
        };
        let own = make("own", &["documents", "system"]);
        fs::write(own.join("documents/report.pdf"), b"%PDF").unwrap();
        let fixed = disk(&own, "DATA", false);
        assert_eq!(inspect(&fixed, None), None, "a disk of the computer was taken for a reader by its folders");
        let (readers, offered) = plugged(&data, None, || vec![fixed.clone()], nothing_plugged);
        assert!(readers.is_empty(), "{readers:?}");
        let names: Vec<(&str, bool)> = offered.iter().map(|d| (d.name.as_str(), d.fixed)).collect();
        assert_eq!(names, [("DATA", true)], "a disk with a reader's folders is offered, not used");
        // the user's word, then taken back
        let key = offered[0].key.clone();
        allow(&data, &key, true).unwrap();
        let (readers, offered) = plugged(&data, None, || vec![fixed.clone()], nothing_plugged);
        let seen: Vec<(&str, &str, bool)> = readers.iter().map(|d| (d.profile.as_str(), d.recognised, d.fixed)).collect();
        assert_eq!(seen, [("kindle", "auto", true)]);
        assert!(offered.is_empty());
        allow(&data, &key, false).unwrap();
        assert!(plugged(&data, None, || vec![fixed.clone()], nothing_plugged).0.is_empty());
        // a disk of the computer with no reader's folders is not even offered
        let plain = disk(&make("plain", &["Documents", "Books"]), "STORE", false);
        let (readers, offered) = plugged(&data, None, || vec![plain.clone()], nothing_plugged);
        assert!(readers.is_empty() && offered.is_empty());
        // the trial's own disk: never used; offered where its folders are a Kindle's
        let trial = disk(&make("trial", &["Documents", "System"]), "SSD 2 To", false);
        let alike = trial.root.join("documents").is_dir() && trial.root.join("system").is_dir();
        let (readers, offered) = plugged(&data, None, || vec![trial.clone()], nothing_plugged);
        assert!(readers.is_empty(), "{readers:?}");
        let names: Vec<&str> = offered.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, if alike { vec!["SSD 2 To"] } else { Vec::new() });

        // a Kindle that can be unplugged: recognised by itself, as before
        let kindle = disk(&make("kindle", &["documents", "system"]), "Kindle", true);
        let (readers, _) = plugged(&data, None, || vec![kindle.clone()], nothing_plugged);
        let seen: Vec<(&str, &str, bool)> = readers.iter().map(|d| (d.profile.as_str(), d.recognised, d.fixed)).collect();
        assert_eq!(seen, [("kindle", "auto", false)]);

        // the disk the library is on, here a USB disk: never offered, whatever it holds
        let usb = make("usb", &["documents", "system", "Books"]);
        let config = crate::library::Config { calibre_library: String::new(), imported_at: 0, library_folder: Some(usb.join("Books").to_string_lossy().into_owned()) };
        crate::library::write_config(&data, &config).unwrap();
        let usb = Mounted { serial: "5555AAAA".into(), ..disk(&usb, "USB", true) };
        let (readers, offered) = plugged(&data, None, || vec![usb.clone(), kindle.clone(), fixed.clone()], nothing_plugged);
        let roots: Vec<&str> = readers.iter().chain(&offered).map(|d| d.name.as_str()).collect();
        assert_eq!(roots, ["Kindle", "DATA"], "the library's own disk was offered as a reader");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A book added from an e-reader the system takes for a disk of the computer stays on it, before
    /// the user says "Use it as an e-reader" as after: the places offered keep their books as the
    /// readers do. They did not (from session 75c to this test): the original went to the recycle
    /// bin, which Windows has on such a disk. The places are those `library_add` is given.
    #[test]
    fn a_book_added_from_a_reader_not_yet_allowed_stays_on_it() {
        let tmp = std::env::temp_dir().join(format!("armarius-keeping-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("KOBOeReader"));
        folder::open(&data, &library, 0).unwrap();
        fs::create_dir_all(reader.join(".kobo")).unwrap();
        // (a Kindle's two folders, which a plain disk of the computer may have as well)
        let (own, plain) = (tmp.join("own"), tmp.join("plain"));
        for folder in [own.join("documents"), own.join("system"), plain.join("documents")] {
            fs::create_dir_all(folder).unwrap();
        }
        let disks = [disk(&reader, "KOBOeReader", false), disk(&own, "DATA", false), disk(&plain, "STORE", false)];
        let add = |file: &Path, bytes: &[u8]| {
            fs::write(file, bytes).unwrap();
            let places = keeping_on(&data, None, || disks.to_vec());
            let discard = |file: &Path| fs::remove_file(file).map_err(|e| e.to_string());
            add::add_with(&library, &data, &[file.to_path_buf()], Some(&add::Originals { readers: &places, discard: &discard }), 0, |_, _| {}).unwrap()
        };

        let eric = reader.join("Eric - Terry Pratchett.epub");
        let report = add(&eric, b"a book of the reader");
        assert!(eric.is_file(), "the book was taken off the e-reader");
        assert_eq!((report.added.len(), report.moved), (1, 0));
        let left = |report: &add::AddReport| report.left.iter().map(|l| (l.reason, l.detail.clone())).collect::<Vec<_>>();
        assert_eq!(left(&report), [("reader", "KOBOeReader".to_string())]);

        // used as an e-reader: the same, and the report may call it one
        let key = plugged(&data, None, || disks.to_vec(), nothing_plugged).1.into_iter().find(|d| d.name == "KOBOeReader").unwrap().key;
        allow(&data, &key, true).unwrap();
        let mort = reader.join("Mort - Terry Pratchett.epub");
        let report = add(&mort, b"another book of the reader");
        assert!(mort.is_file());
        assert_eq!((report.moved, left(&report)), (0, vec![("reader", String::new())]));

        // a plain disk with a Kindle's folders keeps its files too, and the report names the disk
        let report = add(&own.join("documents/Sourcery - Terry Pratchett.epub"), b"a book of the computer");
        assert!(own.join("documents/Sourcery - Terry Pratchett.epub").is_file());
        assert_eq!((report.moved, left(&report)), (0, vec![("reader", "DATA".to_string())]));

        // a disk that nothing makes a reader gives its files, as before
        let report = add(&plain.join("documents/Pyramids - Terry Pratchett.epub"), b"a book to move");
        assert!(!plain.join("documents/Pyramids - Terry Pratchett.epub").exists());
        assert_eq!((report.moved, report.left.len()), (1, 0));

        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A fixed disk that only its name gives away (a PocketBook, a Bookeen, a Boox and a Supernote
    /// have no folder of their own in the table) keeps its books too. It is not offered as a reader
    /// for all that; the disk the library is on gives its files whatever its name.
    #[test]
    fn a_book_added_from_a_fixed_disk_named_as_a_reader_stays_on_it() {
        let tmp = std::env::temp_dir().join(format!("armarius-named-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data = tmp.join("data");
        let own = tmp.join("own");
        folder::open(&data, &own.join("library"), 0).unwrap();
        let mut disks = vec![Mounted { serial: "5555AAAA".into(), ..disk(&own, "Pocket SSD", false) }];
        for (n, label) in ["PocketBook", "VIVLIO", "BOOKEEN", "Onyx Boox", "Supernote", "Kindle", "STORE", ""].into_iter().enumerate() {
            let root = tmp.join(format!("disk-{n}"));
            fs::create_dir_all(root.join("Books")).unwrap();
            disks.push(disk(&root, label, false));
        }
        let library = own.join("library");
        // what became of a book added from this disk: still there or not, and what the report says
        let add = |at: &Mounted, title: &str| {
            let file = at.root.join(format!("{title} - Terry Pratchett.epub"));
            fs::write(&file, format!("the book {title}")).unwrap();
            let places = keeping_on(&data, None, || disks.clone());
            let discard = |file: &Path| fs::remove_file(file).map_err(|e| e.to_string());
            let report = add::add_with(&library, &data, std::slice::from_ref(&file), Some(&add::Originals { readers: &places, discard: &discard }), 0, |_, _| {}).unwrap();
            assert_eq!(report.added.len(), 1, "{title}: {report:?}");
            (file.is_file(), report.moved, report.left.into_iter().map(|l| (l.reason, l.detail)).collect::<Vec<_>>())
        };
        let titles = ["Eric", "Mort", "Sourcery", "Pyramids", "Jingo", "Maskerade"];
        for (at, title) in disks[1..7].iter().zip(titles) {
            assert_eq!(add(at, title), (true, 0, vec![("reader", at.label.clone())]), "the disk {:?}", at.label);
        }
        // no name of a family, no name at all, and the library's own disk: moved, as before
        for (at, title) in [(&disks[7], "Hogfather"), (&disks[8], "Thud"), (&disks[0], "Snuff")] {
            assert_eq!(add(at, title), (false, 1, Vec::new()), "the disk {:?}", at.label);
        }

        // none is offered as an e-reader by its name, and none is one
        let (readers, offered) = plugged(&data, None, || disks.clone(), nothing_plugged);
        assert!(readers.is_empty() && offered.is_empty(), "{readers:?} {offered:?}");
        // a folder given as the reader is the only place looked at (`ARMARIUS_DEVICE_DIR`)
        let run = &disks[7].root;
        let places = keeping_on(&data, Some(run), || panic!("the computer's disks were looked at"));
        assert_eq!(places, [add::Keeper { root: run.clone(), unsure: None }]);

        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// The word "Use it as an e-reader" is for the place it was given to, and no wider. A `subst`
    /// letter shows a folder of a disk with that disk's serial and name, and so does a disk mounted
    /// at two places: pressing it for `Q:` (a folder of `D:` holding a Kindle's folders) made the
    /// whole of `D:\` a reader too, its `Documents` taken for the reader's books (session 75h's
    /// trial, in the window built for release).
    #[test]
    fn a_word_given_for_one_place_makes_no_other_a_reader() {
        let tmp = std::env::temp_dir().join(format!("armarius-place-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data = tmp.join("data");
        fs::create_dir_all(&data).unwrap();
        // the whole disk (`D:\`), with a `Documents` of files that are no books…
        let whole = tmp.join("whole");
        fs::create_dir_all(whole.join("Documents")).unwrap();
        fs::write(whole.join("Documents/accounts.xlsx"), b"not a book").unwrap();
        // …and a folder of it shown as a letter of its own (`Q:`), holding a Kindle's folders
        let folder = whole.join("work").join("kindle");
        for sub in ["documents", "system"] {
            fs::create_dir_all(folder.join(sub)).unwrap();
        }
        // the two share the disk's serial and name, as a `subst` letter does
        let (host, letter) = (disk(&whole, "SSD 2 To", false), disk(&folder, "SSD 2 To", false));
        let both = || vec![host.clone(), letter.clone()];
        let roots = |devices: &[Device]| devices.iter().map(|d| d.root.clone()).collect::<Vec<_>>();
        let (at_whole, at_letter) = (whole.to_string_lossy().into_owned(), folder.to_string_lossy().into_owned());

        let (readers, offered) = plugged(&data, None, both, nothing_plugged);
        assert!(readers.is_empty(), "{readers:?}");
        assert_eq!(roots(&offered), std::slice::from_ref(&at_letter), "only the place with a reader's folders is offered");
        let key = offered[0].key.clone();

        // pressed for the letter: the letter is a reader, the disk it points into is not
        allow(&data, &key, true).unwrap();
        let (readers, offered) = plugged(&data, None, both, nothing_plugged);
        assert_eq!(roots(&readers), std::slice::from_ref(&at_letter), "the whole disk was made a reader by the word given for one folder of it");
        assert!(!roots(&readers).contains(&at_whole));
        assert!(offered.is_empty(), "{offered:?}");
        assert!(readers.iter().all(|d| d.fixed && d.key == key));
        assert_ne!(key, disk_key(&host), "the word is kept for the whole disk");
        // the family chosen for the letter is the letter's alone
        set_profile(&data, &key, "kobo").unwrap();
        let (readers, _) = plugged(&data, None, both, nothing_plugged);
        assert_eq!(roots(&readers), std::slice::from_ref(&at_letter));
        // a place of the same disk mounted elsewhere is a place of its own, asked for again
        let again = Mounted { root: tmp.join("whole").join(".").join("work").join("kindle"), ..letter.clone() };
        let (readers, offered) = plugged(&data, None, || vec![again.clone()], nothing_plugged);
        assert!(readers.is_empty() && offered.len() == 1, "{readers:?} {offered:?}");

        // "No longer use it as an e-reader": given up, and offered again
        allow(&data, &key, false).unwrap();
        let (readers, offered) = plugged(&data, None, both, nothing_plugged);
        assert!(readers.is_empty(), "{readers:?}");
        assert_eq!(roots(&offered), std::slice::from_ref(&at_letter));

        // a word given before 0.9.3's fix was kept for the whole disk (its serial and name), and
        // said nothing of the place: it allows no place now, and the letter is asked for again
        allow(&data, &disk_key(&host), true).unwrap();
        let (readers, offered) = plugged(&data, None, both, nothing_plugged);
        assert!(readers.is_empty(), "a word kept for the whole disk still made a reader: {readers:?}");
        assert_eq!(roots(&offered), [at_letter]);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// The same through a real `subst` letter, as the system lists it: the letter has its disk's
    /// serial and name, and the word given for it is the letter's alone. Only the drives' names and
    /// numbers are read; the letter is a free one, never `H:` (an e-reader may be there), taken
    /// away at the end.
    #[cfg(windows)]
    #[test]
    fn a_subst_letter_is_a_place_of_its_own() {
        struct Letter(String);
        impl Drop for Letter {
            fn drop(&mut self) {
                let _ = std::process::Command::new("subst").arg(&self.0).arg("/d").status();
            }
        }
        let tmp = std::env::temp_dir().join(format!("armarius-subst-place-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (data, folder) = (tmp.join("data"), tmp.join("kindle"));
        for sub in ["documents", "system"] {
            fs::create_dir_all(folder.join(sub)).unwrap();
        }
        let free = ('M'..='Z').rev().filter(|l| *l != 'H').map(|l| format!("{l}:")).find(|d| !Path::new(&format!("{d}\\")).exists());
        let Some(letter) = free.filter(|d| std::process::Command::new("subst").arg(d).arg(&folder).status().is_ok_and(|s| s.success())).map(Letter) else {
            eprintln!("no free letter for a subst drive: not tried");
            return;
        };
        let host_root = fs::canonicalize(&folder).unwrap().components().next().map(|c| PathBuf::from(format!("{}\\", c.as_os_str().to_string_lossy().trim_start_matches(r"\\?\")))).unwrap();
        let disks = mounted();
        let at = |root: &Path| disks.iter().find(|d| d.root.to_string_lossy().eq_ignore_ascii_case(&root.to_string_lossy())).cloned();
        let (Some(host), Some(through)) = (at(&host_root), at(&PathBuf::from(format!("{}\\", letter.0)))) else {
            panic!("{} or {} not listed: {disks:?}", host_root.display(), letter.0);
        };
        assert_eq!((&through.serial, &through.label), (&host.serial, &host.label), "a subst letter has its disk's serial and name");
        assert_ne!(place_key(&through), place_key(&host));
        let pair = || vec![host.clone(), through.clone()];
        let (_, offered) = plugged(&data, None, pair, nothing_plugged);
        let mine: Vec<&Device> = offered.iter().filter(|d| d.root == through.root.to_string_lossy()).collect();
        assert_eq!(mine.len(), 1, "{offered:?}");
        allow(&data, &mine[0].key, true).unwrap();
        let (readers, _) = plugged(&data, None, pair, nothing_plugged);
        let roots: Vec<&str> = readers.iter().map(|d| d.root.as_str()).collect();
        assert_eq!(roots, [through.root.to_string_lossy()], "the disk the letter points into was made a reader too");
        drop(letter);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A reader with calibre's list of these books of the library, read there.
    #[test]
    fn what_a_reader_says_is_its_owners_and_it_is_told_of_theirs() {
        use folder::people;
        let tmp = std::env::temp_dir().join(format!("armarius-owner-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("KOBOeReader"));
        fs::create_dir_all(reader.join(".kobo")).unwrap();
        fs::write(reader.join(".kobo/version"), "N418,4.1.15,4.31.19086,4.1.15,4.1.15,00000000-0000-0000-0000-000000000388\n").unwrap();
        let device = inspect(&disk(&reader, "KOBOeReader", true), None).unwrap();
        folder::open(&data, &library, 0).unwrap();
        for title in ["Mort", "Eric"] {
            let dir = library.join("Terry Pratchett").join(title);
            fs::create_dir_all(&dir).unwrap();
            Card { format: folder::card::CARD_FORMAT, id: title.to_lowercase(), title: title.into(), authors: vec!["Terry Pratchett".into()], ..Default::default() }.write(&dir).unwrap();
            fs::write(reader.join(format!("{title}.epub")), b"a copy").unwrap();
        }
        index::scan(&library, &data, |_, _| {}).unwrap();
        let id = |title: &str| index::by_card_id(&data, title).unwrap().unwrap().id;
        // Mort is read there; Eric is not begun, and was read by the library's first person
        let kobo = rusqlite::Connection::open(reader.join(".kobo/KoboReader.sqlite")).unwrap();
        kobo.execute_batch(
            "CREATE TABLE content (ContentID TEXT, ContentType INTEGER, Title TEXT, Attribution TEXT, ReadStatus INTEGER, ___PercentRead INTEGER, DateLastRead TEXT, Series TEXT, SeriesNumber TEXT, ___FileSize INTEGER, Description TEXT, FirstTimeReading TEXT, ImageId TEXT, SeriesID TEXT, SeriesNumberFloat REAL);
             INSERT INTO content VALUES ('file:///mnt/onboard/Mort.epub', 6, 'Mort', 'Terry Pratchett', 2, 100, '2026-11-11T21:28:11Z', NULL, NULL, 6, 'A summary.', 'false', NULL, NULL, NULL);
             INSERT INTO content VALUES ('file:///mnt/onboard/Eric.epub', 6, 'Eric', 'Terry Pratchett', 0, 0, NULL, NULL, NULL, 6, 'A summary.', 'true', NULL, NULL, NULL);",
        )
        .unwrap();
        drop(kobo);
        folder::marks::set_read(&library, &data, id("eric"), true, None, 1_795_420_000, &mut Vec::new()).unwrap();
        let outdated = || {
            let mut books = shelf::shelf(&library, &data, &device).unwrap();
            books.sort_by(|a, b| a.title.cmp(&b.title));
            (books[0].outdated.contains(&"read"), books)
        };
        // the reader has the first name it always had
        shelf::remember(&library, &data, &device, &[], 0).unwrap();
        shelf::set_owner(&library, &device.key, "Zoé").unwrap();
        assert_eq!((shelf::owner(&library, &device.key), outdated().0), (Whose::First, true));
        let zoe = people::add(&library, "Zoé", 0).unwrap()[1].id.clone();
        shelf::give_named(&library, &zoe, "Zoé").unwrap();
        let card = || Card::read(&library.join("Terry Pratchett/Mort")).unwrap();
        let before = card();
        let (told, books) = outdated();
        assert_eq!((shelf::owner(&library, &device.key), told), (Whose::Other(zoe.clone()), false), "Eric is not read by her");
        assert_eq!(shelf::sync_reading(&library, &data, &device, &books, 1_795_429_800).unwrap(), vec![id("mort")]);
        let hers = people::marks_of(&library, &zoe).unwrap().card("mort");
        assert_eq!((hers.reading.unwrap().source.as_deref(), hers.finished.len()), (Some(device.name.as_str()), 1));
        assert_eq!((card(), index::load(&data).unwrap().iter().find(|b| b.title == "Mort").unwrap().read.as_deref()), (before, None));
        assert!(shelf::sync_reading(&library, &data, &device, &books, 1_795_429_900).unwrap().is_empty());

        // its record damaged and written again, it is nobody's until the user says whose it is
        let record = fs::read_dir(library.join(shelf::READERS_DIR)).unwrap().next().unwrap().unwrap().path();
        // (and so when it is not there at all, with what the reader says read meanwhile on no card)
        for (sent, there) in [(false, true), (true, true), (false, false), (true, false)] {
            if there {
                fs::write(&record, "{").unwrap()
            } else {
                fs::remove_file(&record).unwrap()
            }
            assert!(shelf::sync_reading(&library, &data, &device, &books, 1_795_429_900).unwrap().is_empty());
            assert_eq!(card().reading, None);
            assert_eq!(shelf::owner(&library, &device.key), Whose::Nobody);
            if sent {
                shelf::remember_sent(&library, &data, &device, &[], 0).unwrap()
            } else {
                shelf::remember(&library, &data, &device, &[], 0).unwrap()
            }
            assert_eq!(shelf::owner(&library, &device.key), Whose::Nobody);
        }

        // given to the first, it is theirs whatever its name; gone, nothing it says is written
        shelf::set_person(&library, &device.key, Some(people::FIRST)).unwrap();
        assert!(outdated().0);
        shelf::set_person(&library, &device.key, Some(&zoe)).unwrap();
        people::remove(&library, &zoe, 0).unwrap();
        assert_eq!(shelf::owner(&library, &device.key), Whose::Nobody);
        assert!(shelf::sync_reading(&library, &data, &device, &books, 1_795_430_000).unwrap().is_empty());
        assert_eq!(card().reading, None);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn reads_a_reader_that_calibre_filled() {
        let tmp = std::env::temp_dir().join(format!("armarius-shelf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("KOBOeReader"));
        fs::create_dir_all(&inbox).unwrap();
        fs::create_dir_all(reader.join(".kobo")).unwrap();
        fs::write(reader.join(".kobo/version"), "N418,4.1.15,4.31.19086,4.1.15,4.1.15,00000000-0000-0000-0000-000000000388\n").unwrap();
        let device = inspect(&disk(&reader, "KOBOeReader", true), None).unwrap();
        assert_eq!((device.name.as_str(), device.firmware.as_deref()), ("Kobo Libra 2", Some("4.31.19086")));

        folder::open(&data, &library, 0).unwrap();
        write_epub(&inbox.join("Mort.epub"), MORT_OPF, Some(("images/the cover.png", &png(80, 120))));
        fs::write(inbox.join("Sourcery - Terry Pratchett.epub"), b"another book").unwrap();
        let view = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        let mort = view.books.iter().find(|b| b.title == "Mort").unwrap().clone();
        let sourcery = view.books.iter().find(|b| b.title == "Sourcery").unwrap().clone();

        // what calibre left: its list, the files where it put them, and the Kobo's own database
        let on_reader = "Pratchett, Terry/Mort [4] - Terry Pratchett.epub";
        fs::create_dir_all(reader.join("Pratchett, Terry")).unwrap();
        fs::write(reader.join(on_reader), b"the copy calibre sent").unwrap();
        fs::write(reader.join("Pratchett, Terry/Eric - Terry Pratchett.epub"), b"a book the library does not have").unwrap();
        let list = serde_json::json!([
            { "lpath": on_reader, "uuid": mort.uuid, "title": "Mort [4]", "authors": ["Terry Pratchett"], "series": "Discworld", "series_index": 4.0 },
            { "lpath": "Pratchett, Terry/Eric - Terry Pratchett.epub", "uuid": "not-in-the-library", "title": "Eric", "authors": ["Terry Pratchett"], "series": null, "series_index": null },
            { "lpath": "Pratchett, Terry/Gone - Terry Pratchett.epub", "uuid": sourcery.uuid, "title": "Removed from the reader since", "authors": ["Terry Pratchett"] },
        ]);
        fs::write(reader.join("metadata.calibre"), serde_json::to_vec(&list).unwrap()).unwrap();
        let kobo = rusqlite::Connection::open(reader.join(".kobo/KoboReader.sqlite")).unwrap();
        kobo.execute_batch(&format!(
            "CREATE TABLE content (ContentID TEXT, ContentType INTEGER, Title TEXT, Attribution TEXT, ReadStatus INTEGER, ___PercentRead INTEGER, DateLastRead TEXT, Series TEXT, SeriesNumber TEXT);
             INSERT INTO content VALUES ('file:///mnt/onboard/{on_reader}', 6, 'Mort [4]', 'Terry Pratchett', 2, 100, '2026-11-11T21:28:11Z', 'Discworld', '4');
             INSERT INTO content VALUES ('file:///mnt/onboard/Pratchett, Terry/Eric - Terry Pratchett.epub', 6, 'Eric', 'Terry Pratchett', 1, 12, '2026-11-12T08:00:00Z', NULL, NULL);
             INSERT INTO content VALUES ('a-book-bought-in-the-store', 6, 'Store book', 'Somebody', 2, 100, NULL, NULL, NULL);
             ALTER TABLE content ADD COLUMN ___FileSize INTEGER; ALTER TABLE content ADD COLUMN Description TEXT; ALTER TABLE content ADD COLUMN FirstTimeReading TEXT;
             ALTER TABLE content ADD COLUMN ImageId TEXT; ALTER TABLE content ADD COLUMN SeriesID TEXT; ALTER TABLE content ADD COLUMN SeriesNumberFloat REAL;
             UPDATE content SET ___FileSize = 21, Description = 'A summary.', FirstTimeReading = 'false';"
        ))
        .unwrap();
        drop(kobo);
        let before = fs::read(reader.join(".kobo/KoboReader.sqlite")).unwrap();

        let books = shelf::shelf(&library, &data, &device).unwrap();
        assert_eq!(books.len(), 2, "{books:?}");
        let eric = books.iter().find(|b| b.title == "Eric").unwrap();
        assert_eq!((eric.book, eric.source, eric.read.as_ref().map(|r| (r.status, r.percent))), (None, "calibre", Some(("reading", Some(12)))));
        // calibre's book is the library's "Mort": read on the reader, and named as it no longer is
        let found = books.iter().find(|b| b.book == Some(mort.id)).unwrap();
        assert_eq!((found.source, found.path.as_str(), &found.outdated, found.in_database), ("calibre", on_reader, &vec!["title"], true));
        assert_eq!(found.read.as_ref().map(|r| r.status), Some("read"));
        // reading the reader wrote nothing on it
        assert_eq!(fs::read(reader.join(".kobo/KoboReader.sqlite")).unwrap(), before);

        // what was read comes back to the library, once
        assert_eq!(shelf::sync_reading(&library, &data, &device, &books, 1_795_429_800).unwrap(), vec![mort.id]);
        let card = Card::read(&library.join(&mort.path)).unwrap();
        let reading = card.reading.unwrap();
        assert_eq!((reading.status.as_str(), reading.source.as_deref(), reading.date.as_deref()), ("read", Some("Kobo Libra 2"), Some("2026-11-11T21:28:11Z")));
        assert_eq!(index::load(&data).unwrap().iter().find(|b| b.id == mort.id).unwrap().read.as_deref(), Some("read"));
        assert!(shelf::sync_reading(&library, &data, &device, &books, 1_795_429_900).unwrap().is_empty());
        // with the day it was finished there
        let day = folder::days::day_of(folder::card::secs_of("2026-11-11T21:28:11Z").unwrap());
        assert_eq!(card.finished, [day]);

        // what the reader says of a book set aside, here or there: the later word stands
        let says = |status: &'static str, percent: u8, date: &str| {
            let mut book = books.iter().find(|b| b.book == Some(mort.id)).unwrap().clone();
            book.read = Some(shelf::ReadState { status, percent: Some(percent), date: Some(date.into()) });
            shelf::sync_reading(&library, &data, &device, &[book], 1_795_600_000).unwrap();
            let card = Card::read(&library.join(&mort.path)).unwrap();
            (folder::marks::state(&card), card.reading.and_then(|r| r.percent), card.finished.len())
        };
        assert_eq!(says("aside", 30, "2026-11-20T10:00:00Z"), (Some("read"), Some(100), 1), "a book read stays read");
        let unread = |now| folder::marks::set_read(&library, &data, mort.id, false, None, now, &mut Vec::new()).unwrap();
        unread(1_795_430_000);
        assert_eq!(says("aside", 30, "2026-11-20T10:00:00Z"), (Some("aside"), Some(30), 0));
        // the reader plugged in again, saying the same: taken up again here, it stays so
        folder::marks::set_aside(&library, &data, mort.id, false, 1_795_600_100, &mut Vec::new()).unwrap();
        assert_eq!(says("aside", 30, "2026-11-20T10:00:00Z"), (Some("reading"), Some(30), 0));
        // set aside here: what was read there before does not take it up again, what is read since does
        folder::marks::set_aside(&library, &data, mort.id, true, 1_795_500_000, &mut Vec::new()).unwrap();
        assert_eq!(says("reading", 35, "2026-11-21T10:00:00Z"), (Some("aside"), Some(30), 0));
        assert_eq!(says("reading", 40, "2026-11-25T10:00:00Z"), (Some("reading"), Some(40), 0));
        // a day after today is a clock that is wrong
        assert_eq!(says("read", 100, "2031-01-01T00:00:00Z"), (Some("read"), Some(100), 0));
        unread(1_795_600_200);
        assert_eq!(says("read", 100, "2026-11-11T21:28:11Z"), (Some("read"), Some(100), 1));

        // the library remembers what the reader holds, for when it is not plugged in
        shelf::remember(&library, &data, &device, &books, 1_795_429_800).unwrap();
        let known = shelf::known(&library, &data);
        assert_eq!((known.len(), known[0].name.as_str(), &known[0].books), (1, "Kobo Libra 2", &vec![mort.id]));
        // a folder of the library that is not an author: the books are still found as before
        assert_eq!(index::book_folders(&library).unwrap().len(), 2);

        // "Update": on a Kobo the new title goes into the reader's own database; the file, and
        // with it what was read, stay as they are
        let database = reader.join(".kobo/KoboReader.sqlite");
        let row = |path: &str| {
            rusqlite::Connection::open(&database)
                .unwrap()
                .query_row("SELECT Title, ReadStatus, ___FileSize FROM content WHERE ContentID = ?1", [format!("file:///mnt/onboard/{path}")], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
                })
                .unwrap()
        };
        let updated = refresh(&library, &data, &device, 1_795_429_950, &AtomicBool::new(false), |_, _, _| {}).unwrap();
        assert_eq!((updated.sent.clone(), updated.failed.len()), (vec![mort.id], 0));
        assert_eq!(fs::read(reader.join(on_reader)).unwrap(), b"the copy calibre sent");
        assert_eq!(row(on_reader), ("Mort".to_string(), 2, 21));
        assert!(shelf::shelf(&library, &data, &device).unwrap().iter().all(|b| b.outdated.is_empty()));
        // the database was copied aside before being written
        assert_eq!(fs::read_dir(data.join("reader-backups").join(&device.key)).unwrap().count(), 1);

        // sent again, the book replaces calibre's copy where it is: one book on the reader, not two
        let report = send(&library, &data, &device, &[mort.id, sourcery.id], 1_795_430_000, &AtomicBool::new(false), |_, _, _| {}).unwrap();
        assert_eq!(report.sent.len(), 2, "{:?} {:?}", report.failed, report.no_format);
        assert_ne!(fs::read(reader.join(on_reader)).unwrap(), b"the copy calibre sent");
        assert!(!reader.join("Armarius/Terry Pratchett/Mort - Terry Pratchett.epub").exists());
        // a book calibre's list names but that is no longer there goes to Armarius's own folder
        assert!(reader.join("Armarius/Terry Pratchett/Sourcery - Terry Pratchett.epub").is_file());
        // the reader is told the size of the new file: it keeps the book it knew, read as it was
        assert_eq!(row(on_reader), ("Mort".to_string(), 2, fs::metadata(reader.join(on_reader)).unwrap().len() as i64));
        // a reader that lost what was read (its file replaced without a word) is told again
        rusqlite::Connection::open(&database).unwrap().execute("UPDATE content SET ReadStatus = 0, ___PercentRead = 0 WHERE Title = 'Mort'", []).unwrap();
        let lost = shelf::shelf(&library, &data, &device).unwrap();
        assert_eq!(lost.iter().find(|b| b.book == Some(mort.id)).unwrap().outdated, vec!["read"]);
        refresh(&library, &data, &device, 1_795_430_050, &AtomicBool::new(false), |_, _, _| {}).unwrap();
        assert_eq!(row(on_reader).1, 2);
        shelf::remember_sent(&library, &data, &device, &report.sent, 1_795_430_000).unwrap();
        let mut held = shelf::known(&library, &data)[0].books.clone();
        held.sort_unstable();
        let mut both = vec![mort.id, sourcery.id];
        both.sort_unstable();
        assert_eq!(held, both);
        let again = shelf::shelf(&library, &data, &device).unwrap();
        assert_eq!(again.iter().filter(|b| b.book.is_some()).map(|b| b.source).collect::<Vec<_>>(), vec!["armarius", "armarius"]);

        // a second copy of a book, left in Armarius's own folder by an earlier version, goes at
        // the next update: the book stays where the reader has always had it
        let twin = "Armarius/Terry Pratchett/Mort - Terry Pratchett.epub";
        fs::copy(reader.join(on_reader), reader.join(twin)).unwrap();
        let mut list = on_device(&device);
        list.books.get_mut(&mort.uuid.clone().unwrap()).unwrap().path = twin.to_string();
        Store::of(&device).unwrap().write_json(&manifest_rel(&device), &list).unwrap();
        assert_eq!(shelf::shelf(&library, &data, &device).unwrap().iter().filter(|b| b.book == Some(mort.id)).count(), 2);
        refresh(&library, &data, &device, 1_795_430_100, &AtomicBool::new(false), |_, _, _| {}).unwrap();
        assert!(!reader.join(twin).exists() && reader.join(on_reader).is_file());
        assert_eq!(on_device(&device).books[&mort.uuid.clone().unwrap()].path, on_reader);
        assert_eq!(shelf::shelf(&library, &data, &device).unwrap().iter().filter(|b| b.book == Some(mort.id)).count(), 1);

        // a book of the reader that the library does not have can be removed from the reader
        let eric = "Pratchett, Terry/Eric - Terry Pratchett.epub";
        assert_eq!(shelf::remove_book(&library, &data, &device, "../library/armarius.json").unwrap_err().code, "notFound");
        shelf::remove_book(&library, &data, &device, eric).unwrap();
        assert!(!reader.join(eric).exists());
        assert!(shelf::shelf(&library, &data, &device).unwrap().iter().all(|b| b.title != "Eric"));
        assert_eq!(shelf::remove_book(&library, &data, &device, eric).unwrap_err().code, "notFound");

        shelf::forget(&library, &device.key).unwrap();
        assert!(shelf::known(&library, &data).is_empty());
        let _ = fs::remove_dir_all(&tmp);
    }

    /// KOReader on a PocketBook: a book put there by hand, read to the end with KOReader and given
    /// stars, comes back to the library as read, with its stars; the reader is not written to.
    #[test]
    fn reading_comes_back_from_koreader() {
        let tmp = std::env::temp_dir().join(format!("armarius-koreader-shelf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("PocketBook"));
        fs::create_dir_all(&inbox).unwrap();
        fs::create_dir_all(reader.join("Books")).unwrap();
        let device = inspect(&disk(&reader, "PocketBook", true), None).unwrap();
        assert_eq!(device.profile, "pocketbook");

        folder::open(&data, &library, 0).unwrap();
        write_epub(&inbox.join("Mort.epub"), MORT_OPF, None);
        fs::write(inbox.join("Sourcery - Terry Pratchett.epub"), b"another book").unwrap();
        let view = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        let mort = view.books.iter().find(|b| b.title == "Mort").unwrap().clone();
        let sourcery = view.books.iter().find(|b| b.title == "Sourcery").unwrap().clone();
        // stars the user gave in the library are never replaced by the reader's
        let sourcery_dir = library.join(&sourcery.path);
        let mut card = Card::read(&sourcery_dir).unwrap();
        card.rating = Some(2.0);
        card.write(&sourcery_dir).unwrap();
        index::refresh(&library, &data, sourcery.id, &sourcery.path).unwrap();

        // put there by hand; KOReader's notes next to each
        fs::write(reader.join("Books/Mort.epub"), b"a copy").unwrap();
        fs::create_dir_all(reader.join("Books/Mort.sdr")).unwrap();
        fs::write(reader.join("Books/Mort.sdr/metadata.epub.lua"), koreader::tests::MORT.replace("/mnt/onboard/", "/mnt/ext1/")).unwrap();
        fs::write(reader.join("Books/Sourcery.epub"), b"a copy").unwrap();
        fs::create_dir_all(reader.join("Books/Sourcery.sdr")).unwrap();
        fs::write(
            reader.join("Books/Sourcery.sdr/metadata.epub.lua"),
            "return {\n    [\"doc_props\"] = { [\"authors\"] = \"Terry Pratchett\", [\"title\"] = \"Sourcery\" },\n    [\"percent_finished\"] = 0.25,\n    [\"summary\"] = { [\"rating\"] = 5, [\"status\"] = \"reading\" },\n}\n",
        )
        .unwrap();
        let before = fs::read(reader.join("Books/Mort.sdr/metadata.epub.lua")).unwrap();

        let books = shelf::shelf(&library, &data, &device).unwrap();
        assert_eq!(books.len(), 2, "{books:?}");
        let found = books.iter().find(|b| b.book == Some(mort.id)).unwrap();
        assert_eq!((found.source, found.path.as_str(), found.rating, found.outdated.is_empty()), ("other", "Books/Mort.epub", Some(4), true));
        assert_eq!(found.read.as_ref().map(|r| (r.status, r.date.as_deref())), Some(("read", Some("2026-11-20T12:00:00Z"))));

        assert_eq!(shelf::sync_reading(&library, &data, &device, &books, 1_795_429_800).unwrap(), vec![mort.id]);
        let card = Card::read(&library.join(&mort.path)).unwrap();
        assert_eq!((card.reading.as_ref().map(|r| (r.status.as_str(), r.source.as_deref())), card.rating), (Some(("read", Some(device.name.as_str()))), Some(4.0)));
        let indexed = index::load(&data).unwrap();
        assert_eq!(indexed.iter().find(|b| b.id == mort.id).map(|b| (b.read.as_deref(), b.rating)), Some((Some("read"), Some(8))));
        let card = Card::read(&sourcery_dir).unwrap();
        assert_eq!((card.reading.as_ref().map(|r| (r.status.as_str(), r.percent)), card.rating), (Some(("reading", Some(25))), Some(2.0)));
        // once only, and nothing written on the reader
        assert!(shelf::sync_reading(&library, &data, &device, &books, 1_795_429_900).unwrap().is_empty());
        assert_eq!(fs::read(reader.join("Books/Mort.sdr/metadata.epub.lua")).unwrap(), before);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A Kindle cannot open an EPUB, so the book is converted into AZW3, kept in the library next
    /// to its EPUB, and the AZW3 is sent.
    #[test]
    fn converts_what_a_kindle_cannot_open() {
        let tmp = std::env::temp_dir().join(format!("armarius-device-convert-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("Kindle"));
        fs::create_dir_all(&inbox).unwrap();
        fs::create_dir_all(reader.join("documents")).unwrap();
        fs::create_dir_all(reader.join("system")).unwrap();
        let device = inspect(&disk(&reader, "Kindle", true), None).unwrap();
        assert_eq!(device.profile, "kindle");
        folder::open(&data, &library, 0).unwrap();
        convert::tests::readable_epub(&inbox.join("Mort.epub"));
        let added = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        let id = added.books[0].id;

        // a tall cover: the Kindle's picture of it is made 500 pixels high
        let dir = library.join(index::by_id(&data, id).unwrap().unwrap().folder);
        fs::write(dir.join(COVER_FILE), bookfile::to_jpeg(&png(400, 800)).unwrap()).unwrap();

        // without the engine, nothing the Kindle opens
        let cancel = AtomicBool::new(false);
        let plain = send(&library, &data, &device, &[id], 1_795_429_800, &cancel, |_, _, _| {}).unwrap();
        assert_eq!((plain.sent.len(), plain.no_format.len()), (0, 1));

        let heard = std::sync::Mutex::new(Vec::new());
        let report = send_converting(&library, &data, &device, &[id], Converting { better: true, needed: true, pages: false }, 1_795_429_900, &cancel, |_, _, _| {}, &|title, to, p| {
            heard.lock().unwrap().push((title.to_string(), to.to_string(), p))
        })
        .unwrap();
        assert_eq!((report.sent.clone(), report.converted.clone(), report.no_format.len(), report.failed.len()), (vec![id], vec![id], 0, 0));
        assert!(heard.lock().unwrap().iter().any(|(title, to, _)| title == "Mort" && to == "AZW3"));
        let sent = reader.join("documents/Armarius/Terry Pratchett/Mort - Terry Pratchett.azw3");
        assert!(sent.is_file(), "{:?}", on_device(&device).books);
        let card = Card::read(&dir).unwrap();

        // the Kindle's own picture of the cover, named after what the file says, and its copy
        // against Amazon's cover bug
        let name = kindle::thumbnail_name(&fs::read(&sent).unwrap()).unwrap();
        assert_eq!(name, format!("thumbnail_{}_EBOK_portrait.jpg", card.id));
        let thumb = reader.join("system/thumbnails").join(&name);
        let kept = reader.join("amazon-cover-bug").join(&name);
        let picture = image::load_from_memory(&fs::read(&thumb).unwrap()).unwrap();
        assert_eq!((picture.width(), picture.height()), (250, 500));
        assert_eq!(fs::read(&kept).unwrap(), fs::read(&thumb).unwrap());
        assert_eq!(on_device(&device).books[&card.id].thumbnail.as_deref(), Some(name.as_str()));
        // page numbers: a map beside the book, this Kindle keeping no `.sdr` folder yet
        let folder = reader.join("documents/Armarius/Terry Pratchett");
        let beside = folder.join("Mort - Terry Pratchett.apnx");
        let inside = folder.join("Mort - Terry Pratchett.sdr/Mort - Terry Pratchett.apnx");
        let apnx = fs::read(&beside).unwrap();
        assert_eq!(&apnx[..4], &65537u32.to_be_bytes());
        let length = u32::from_be_bytes(apnx[8..12].try_into().unwrap()) as usize;
        let header = std::str::from_utf8(&apnx[12..12 + length]).unwrap();
        assert!(header.contains(&format!("\"asin\":\"{}\"", card.id)) && header.contains("\"cdeType\":\"EBOK\"") && header.contains("\"format\":\"MOBI_8\""), "{header}");
        assert!(!inside.exists());

        // the bug: a blank picture in its place, put back when the Kindle is read again
        fs::write(&thumb, b"blank").unwrap();
        let store = Store::of(&device).unwrap();
        assert_eq!(kindle::restore(&store), 1);
        assert_eq!(fs::read(&thumb).unwrap(), fs::read(&kept).unwrap());
        assert_eq!(kindle::restore(&store), 0);
        let formats: Vec<&str> = card.files.iter().map(|f| f.format.as_str()).collect();
        assert_eq!(formats, ["EPUB", "AZW3"]);
        // sent again, once the Kindle keeps `.sdr` folders by its books: the map goes inside
        fs::create_dir_all(reader.join("documents/Other.sdr")).unwrap();
        // sent again: the AZW3 the library now has is sent, nothing is converted twice
        let again = send_converting(&library, &data, &device, &[id], Converting { better: true, needed: true, pages: false }, 1_795_430_000, &cancel, |_, _, _| {}, &|_, _, _| {}).unwrap();
        assert_eq!((again.sent.len(), again.converted.len()), (1, 0));
        assert!(thumb.is_file());
        assert!(inside.is_file() && !beside.exists());

        // removed from the Kindle: its picture and the copy go with it
        let path = on_device(&device).books[&card.id].path.clone();
        shelf::remove_book(&library, &data, &device, &path).unwrap();
        assert!(!thumb.exists() && !kept.exists() && !sent.exists());
        // and its page map, with the `.sdr` folder and the author's folder left empty
        assert!(!inside.exists() && !folder.exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    /// The book "Mort" sent to a reader that has `folders`, `meanwhile` done once its conversion is
    /// `at` hundredths through. Gives what the sending says, the index's number of the book, and the
    /// files the reader then holds.
    fn sent_while(name: &str, folders: &[&str], at: f32, meanwhile: &dyn Fn(&Path, &Path, i64)) -> (SendReport, i64, Vec<String>) {
        let (report, ids, held) = all_sent_while(name, folders, &["Mort"], at, &|library, data, ids| meanwhile(library, data, ids[0]));
        (report, ids[0], held)
    }

    fn added(library: &Path, data: &Path, title: &str) -> i64 {
        let file = library.with_file_name(format!("{title}.epub"));
        convert::tests::titled_epub(&file, title);
        add::add(library, data, &[file], 0, |_, _| {}).unwrap().books.iter().find(|b| b.title == title).unwrap().id
    }

    fn removed(library: &Path, data: &Path, id: i64) {
        // (into the made-up library's own bin, never the system's)
        folder::edit::remove_with(library, data, id, &|_| Err("no bin".into())).unwrap();
    }

    /// `sent_while` with several books, `meanwhile` done during the conversion of the first.
    fn all_sent_while(name: &str, folders: &[&str], titles: &[&str], at: f32, meanwhile: &dyn Fn(&Path, &Path, &[i64])) -> (SendReport, Vec<i64>, Vec<String>) {
        let tmp = std::env::temp_dir().join(format!("armarius-device-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("reader"));
        for folder in folders {
            fs::create_dir_all(reader.join(folder)).unwrap();
        }
        let device = inspect(&disk(&reader, "Reader", true), None).unwrap();
        folder::open(&data, &library, 0).unwrap();
        let ids: Vec<i64> = titles.iter().map(|title| added(&library, &data, title)).collect();
        let done = std::cell::Cell::new(false);
        let all = Converting { better: true, needed: true, pages: false };
        let report = send_converting(&library, &data, &device, &ids, all, 1_795_429_900, &AtomicBool::new(false), |_, _, _| {}, &|_, _, percent| {
            if percent == at && !done.replace(true) {
                meanwhile(&library, &data, &ids);
            }
        })
        .unwrap();
        assert!(done.get(), "nothing was converted");
        let held = on_device(&device).books.into_values().map(|sent| sent.path).collect();
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
        (report, ids, held)
    }

    fn renamed(library: &Path, data: &Path, id: i64) {
        let book = folder::edit::details(library, data, id).unwrap().book;
        let edit = folder::edit::Edit { title: "Mortimer".into(), authors: book.authors, ..Default::default() };
        folder::edit::update_noted(library, data, id, &edit, 1_795_429_950, &mut Vec::new()).unwrap();
        assert_ne!(index::by_id(data, id).unwrap().unwrap().folder, book.path, "its folder has the new name");
    }

    /// A conversion may take minutes, the book free meanwhile: it is sent from where it is by then,
    /// under the name it has by then.
    #[test]
    fn sends_a_book_renamed_while_it_was_converted() {
        let (report, id, held) = sent_while("renamed", &["documents", "system"], 50.0, &renamed);
        assert_eq!((report.sent.as_slice(), report.converted.as_slice(), report.no_format.len(), report.failed.len()), ([id].as_slice(), [id].as_slice(), 0, 0));
        assert_eq!(held, ["documents/Armarius/Terry Pratchett/Mortimer - Terry Pratchett.azw3"]);
    }

    /// The same when the better copy could not be made: the book still goes as it is.
    #[test]
    fn sends_as_it_is_a_book_renamed_whose_conversion_failed() {
        let (report, id, held) = sent_while("renamed-as-it-is", &[".kobo"], 0.0, &renamed);
        assert_eq!((report.sent.as_slice(), report.converted.len(), report.no_format.len(), report.failed.len()), ([id].as_slice(), 0, 0, 0));
        assert_eq!(held, ["Armarius/Terry Pratchett/Mortimer - Terry Pratchett.epub"]);
    }

    /// A book taken out of the library meanwhile is not sent, and the report says so by its title.
    #[test]
    fn says_a_book_removed_while_it_was_converted() {
        for (name, folders, at) in [("removed-kindle", ["documents", "system"].as_slice(), 50.0), ("removed-kobo", [".kobo"].as_slice(), 0.0)] {
            let (report, id, held) = sent_while(name, folders, at, &removed);
            let failed: Vec<_> = report.failed.iter().map(|p| (p.book, p.code, p.detail.as_str())).collect();
            assert_eq!((report.sent.len(), report.no_format.len(), failed, held.len()), (0, 0, vec![(id, "bookNotInLibrary", "Mort")], 0), "{name}");
        }
    }

    /// The same of a book whose turn had not come; and the number it had, given to a book added
    /// since, does not send that one.
    #[test]
    fn says_a_book_removed_while_another_was_converted() {
        for (name, comes) in [("gone", None), ("replaced", Some("Sourcery"))] {
            let (report, ids, held) = all_sent_while(name, &["documents", "system"], &["Mort", "Eric"], 50.0, &|library, data, ids| {
                removed(library, data, ids[1]);
                if let Some(title) = comes {
                    assert_eq!(added(library, data, title), ids[1], "the number is given again");
                }
            });
            let failed: Vec<_> = report.failed.iter().map(|p| (p.book, p.code, p.detail.as_str())).collect();
            assert_eq!((report.sent.as_slice(), failed), ([ids[0]].as_slice(), vec![(ids[1], "bookNotInLibrary", "Eric")]), "{name}: {held:?}");
            assert_eq!(held.len(), 1, "{name}: {held:?}");
        }
    }

    /// The format wanted, come meanwhile from elsewhere (the book's page, another computer), is sent.
    #[test]
    fn sends_the_format_that_came_while_it_was_being_made() {
        let (report, id, held) = sent_while("came", &["documents", "system"], 50.0, &|library, data, id| {
            convert::convert(library, data, id, None, "AZW3", 1_795_429_950, &AtomicBool::new(false), &|_| {}).unwrap();
        });
        assert_eq!((report.sent.as_slice(), report.converted.len(), report.no_format.len(), report.failed.len()), ([id].as_slice(), 0, 0, 0));
        assert_eq!(held.len(), 1);
    }

    /// A PDF of pictures of pages, sent to a Kobo: as it is, unless the user chose a copy; then it
    /// has no text to flow, and a CBZ of its pictures is made and sent instead of the PDF.
    #[test]
    fn a_pdf_of_pictures_goes_to_a_kobo_as_a_cbz_when_chosen() {
        use convert::pdf::tests::{jpeg, jpeg_object, picture_pdf};
        let tmp = std::env::temp_dir().join(format!("armarius-device-cbz-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("kobo"));
        fs::create_dir_all(&inbox).unwrap();
        fs::create_dir_all(reader.join(".kobo")).unwrap();
        let device = inspect(&disk(&reader, "KOBOeReader", true), None).unwrap();
        assert_eq!(device.profile, "kobo");
        folder::open(&data, &library, 0).unwrap();
        let page = jpeg(64, 80, 120);
        let mut pages = vec!["q 612 0 0 792 0 0 cm /Im1 Do Q".to_string(); 3];
        // (a bubble over the second: that page is drawn)
        pages[1] += " 1 g 200 500 200 100 re f";
        fs::write(inbox.join("White Sand.pdf"), picture_pdf(&pages, &[jpeg_object(&page, 64, 80)])).unwrap();
        let added = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        let id = added.books[0].id;
        let dir = library.join(index::by_id(&data, id).unwrap().unwrap().folder);
        let cancel = AtomicBool::new(false);
        let sent_files = || -> Vec<String> { on_device(&device).books.values().map(|b| b.path.rsplit('.').next().unwrap_or_default().to_string()).collect() };

        // not chosen: the PDF as it is
        let plain = send_converting(&library, &data, &device, &[id], Converting { better: true, needed: true, pages: false }, 1_795_429_800, &cancel, |_, _, _| {}, &|_, _, _| {}).unwrap();
        assert_eq!((plain.sent.len(), plain.converted.len(), plain.failed.len()), (1, 0, 0));
        assert_eq!(sent_files(), ["pdf"]);
        shelf::remove_book(&library, &data, &device, &on_device(&device).books.values().next().unwrap().path.clone()).unwrap();

        // chosen: no KEPUB (no text), a CBZ, sent in the PDF's place
        let heard = std::sync::Mutex::new(Vec::new());
        let report = send_converting(&library, &data, &device, &[id], Converting { better: true, needed: true, pages: true }, 1_795_429_900, &cancel, |_, _, _| {}, &|_, to, _| {
            heard.lock().unwrap().push(to.to_string())
        })
        .unwrap();
        assert_eq!((report.sent.clone(), report.converted.clone(), report.failed.len()), (vec![id], vec![id], 0));
        assert_eq!(report.drawn_pages, 1);
        assert!(heard.lock().unwrap().contains(&"CBZ".to_string()));
        assert_eq!(sent_files(), ["cbz"]);
        let card = Card::read(&dir).unwrap();
        let formats: Vec<&str> = card.files.iter().map(|f| f.format.as_str()).collect();
        assert_eq!(formats, ["PDF", "CBZ"]);
        // the CBZ holds the page as the PDF does, byte for byte
        let cbz = card.files.iter().find(|f| f.format == "CBZ").unwrap();
        let mut zip = zip::ZipArchive::new(fs::File::open(dir.join(&cbz.name)).unwrap()).unwrap();
        let mut first = Vec::new();
        std::io::Read::read_to_end(&mut zip.by_name("001.jpg").unwrap(), &mut first).unwrap();
        assert_eq!((zip.len(), first), (3, page));
        // sent again: the CBZ the library has now, nothing made twice
        let again = send_converting(&library, &data, &device, &[id], Converting { better: true, needed: true, pages: true }, 1_795_430_000, &cancel, |_, _, _| {}, &|_, _, _| {}).unwrap();
        assert_eq!((again.sent.len(), again.converted.len()), (1, 0));
        assert_eq!(sent_files(), ["cbz"]);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A card that names a file outside its book's folder (session CR1 of the audit): it is not
    /// there, and nothing of it goes to the reader.
    #[test]
    fn a_file_outside_the_book_s_folder_is_not_sent() {
        let tmp = std::env::temp_dir().join(format!("armarius-device-outside-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("kobo"));
        fs::create_dir_all(reader.join(".kobo")).unwrap();
        let device = inspect(&disk(&reader, "KOBOeReader", true), None).unwrap();
        folder::open(&data, &library, 0).unwrap();
        let secret = tmp.join("secret.txt");
        fs::write(&secret, "nobody was to read this").unwrap();
        let dir = library.join("Ann Author/Alpha");
        fs::create_dir_all(&dir).unwrap();
        for name in ["../../../secret.txt".to_string(), r"..\..\..\secret.txt".into(), secret.to_string_lossy().into_owned()] {
            let files = vec![crate::folder::card::BookFile { name: name.clone(), format: "TXT".into(), size: 23, sha256: None, converted: None }];
            Card { format: crate::folder::card::CARD_FORMAT, id: "card-alpha".into(), title: "Alpha".into(), files, ..Default::default() }.write(&dir).unwrap();
            index::scan(&library, &data, |_, _| {}).unwrap();
            let id = index::by_card_id(&data, "card-alpha").unwrap().unwrap().id;
            let all = Converting { better: true, needed: true, pages: true };
            let report = send_converting(&library, &data, &device, &[id], all, 1_795_429_800, &AtomicBool::new(false), |_, _, _| {}, &|_, _, _| {}).unwrap();
            assert_eq!((report.sent.len(), report.converted.len(), on_device(&device).books.len()), (0, 0, 0), "{name}: {report:?}");
        }
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A Kobo gets a KEPUB made by Armarius, without calibre; a book it already holds as an EPUB
    /// stays an EPUB, replaced where it is.
    #[test]
    fn a_kobo_gets_a_kepub_for_a_new_book_only() {
        let tmp = std::env::temp_dir().join(format!("armarius-device-kepub-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("KOBOeReader"));
        fs::create_dir_all(inbox.join("a")).unwrap();
        fs::create_dir_all(inbox.join("b")).unwrap();
        fs::create_dir_all(reader.join(".kobo")).unwrap();
        fs::write(reader.join(".kobo/version"), "N249,4.1.15,4.38.21908,4.1.15,4.1.15,00000000-0000-0000-0000-000000000376\n").unwrap();
        let device = inspect(&disk(&reader, "KOBOeReader", true), None).unwrap();
        folder::open(&data, &library, 0).unwrap();
        convert::tests::readable_epub(&inbox.join("a/Mort.epub"));
        let added = add::add(&library, &data, std::slice::from_ref(&inbox.join("a")), 0, |_, _| {}).unwrap();
        let old = added.books[0].id;
        let cancel = AtomicBool::new(false);

        // sent before as an EPUB, without converting
        let first = send(&library, &data, &device, &[old], 1_795_429_800, &cancel, |_, _, _| {}).unwrap();
        assert_eq!((first.sent.len(), first.converted.len()), (1, 0));
        let epub_path = on_device(&device).books.values().next().unwrap().path.clone();
        assert!(epub_path.ends_with(".epub") && !epub_path.ends_with(".kepub.epub"), "{epub_path}");

        // a new book: converted by Armarius, without calibre, and sent as a KEPUB
        let opf = MORT_OPF.replace("Mort", "Eric").replace("978-0-552-13106-3", "978-0-552-15282-6").replace(">1b2c<", ">9z8y<");
        write_epub(&inbox.join("b/Eric.epub"), &opf, None);
        let added = add::add(&library, &data, std::slice::from_ref(&inbox.join("b")), 0, |_, _| {}).unwrap();
        let new = added.books.iter().find(|b| b.id != old).unwrap().id;
        let both = send_converting(&library, &data, &device, &[old, new], Converting { better: true, needed: false, pages: false }, 1_795_429_900, &cancel, |_, _, _| {}, &|_, _, _| {}).unwrap();
        assert_eq!((both.sent.len(), both.converted.clone(), both.failed.len()), (2, vec![new], 0));
        let manifest = on_device(&device);
        let paths: Vec<&str> = manifest.books.values().map(|s| s.path.as_str()).collect();
        assert!(paths.contains(&epub_path.as_str()), "{paths:?}");
        assert!(paths.iter().any(|p| p.ends_with("Eric - Terry Pratchett.kepub.epub")), "{paths:?}");
        assert!(reader.join(&epub_path).is_file());

        // the old book is given a KEPUB from its page: the reader still gets its EPUB, in place
        convert::convert(&library, &data, old, None, "KEPUB", 1_795_430_000, &cancel, &|_| {}).unwrap();
        let again = send_converting(&library, &data, &device, &[old], Converting { better: true, needed: false, pages: false }, 1_795_430_100, &cancel, |_, _, _| {}, &|_, _, _| {}).unwrap();
        assert_eq!((again.sent.len(), again.converted.len()), (1, 0));
        assert_eq!(on_device(&device).books.len(), 2);
        assert!(reader.join(&epub_path).is_file());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sends_books_to_a_reader() {
        let tmp = std::env::temp_dir().join(format!("armarius-device-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("KOBOeReader"));
        fs::create_dir_all(&inbox).unwrap();
        fs::create_dir_all(reader.join(".kobo")).unwrap();
        fs::write(reader.join(".kobo/version"), "N249,4.1.15,4.38.21908,4.1.15,4.1.15,00000000-0000-0000-0000-000000000376\n").unwrap();
        let device = inspect(&disk(&reader, "KOBOeReader", true), None).unwrap();
        fs::write(reader.join("my own notes.txt"), b"mine").unwrap();

        folder::open(&data, &library, 0).unwrap();
        let jpeg = bookfile::to_jpeg(&png(80, 120)).unwrap();
        let opf = MORT_OPF.replace("images/the%20cover.png\" media-type=\"image/png\"", "images/cover.jpg\" media-type=\"image/jpeg\"");
        write_epub(&inbox.join("Mort.epub"), &opf, Some(("images/cover.jpg", &jpeg)));
        fs::write(inbox.join("Notes - Somebody.azw3"), b"kindle only").unwrap();
        fs::write(inbox.join("Plans - Somebody.pdf"), b"a pdf").unwrap();
        let added = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        assert_eq!(added.added.len(), 3);
        let view = added;
        let ids: Vec<i64> = view.books.iter().map(|b| b.id).collect();
        let mort = view.books.iter().find(|b| b.title == "Mort").unwrap().id;

        let cancel = AtomicBool::new(false);
        let report = send(&library, &data, &device, &ids, 1_795_429_800, &cancel, |_, _, _| {}).unwrap();
        assert_eq!((report.sent.len(), report.no_format.len(), report.failed.len()), (2, 1, 0));
        assert_eq!((report.no_format[0].title.as_str(), report.no_format[0].detail.as_str()), ("Notes", "AZW3"));
        // the file says what the card says: copied as it is
        let sent = reader.join("Armarius/Terry Pratchett/Mort - Terry Pratchett.epub");
        assert_eq!(fs::read(&sent).unwrap(), fs::read(inbox.join("Mort.epub")).unwrap());
        assert_eq!(fs::read(reader.join("Armarius/Somebody/Plans - Somebody.pdf")).unwrap(), b"a pdf");
        assert_eq!(on_device(&device).books.len(), 2);

        // the book is sorted in the library (new title, series and cover), then sent again:
        // the reader gets a copy that says so, where the first one was and under its name (a
        // file that changes place is another book for the reader)
        let dir = library.join("Terry Pratchett/Mort");
        let mut card = Card::read(&dir).unwrap();
        card.title = "Mort (Discworld)".into();
        card.series.as_mut().unwrap().index = Some(4.5);
        card.write(&dir).unwrap();
        let new_cover = bookfile::to_jpeg(&png(300, 450)).unwrap();
        fs::write(dir.join(COVER_FILE), &new_cover).unwrap();
        let again = send(&library, &data, &device, &[mort], 1_795_429_900, &cancel, |_, _, _| {}).unwrap();
        assert_eq!(again.sent, vec![mort]);
        assert!(!reader.join("Armarius/Terry Pratchett/Mort (Discworld) - Terry Pratchett.epub").exists());
        let copy = bookfile::read(&sent);
        assert_eq!((copy.title.as_str(), copy.series_index), ("Mort (Discworld)", Some(4.5)));
        assert_eq!(copy.cover.as_deref(), Some(new_cover.as_slice()));
        assert_eq!(on_device(&device).books.len(), 2);
        // the library's own file did not change
        assert_eq!(fs::read(dir.join("Mort - Terry Pratchett.epub")).unwrap(), fs::read(inbox.join("Mort.epub")).unwrap());

        // a book removed from the reader by hand is no longer counted; the rest of the reader is untouched
        fs::remove_file(reader.join("Armarius/Somebody/Plans - Somebody.pdf")).unwrap();
        assert_eq!(on_device(&device).books.len(), 1);
        assert_eq!(fs::read(reader.join("my own notes.txt")).unwrap(), b"mine");

        // a Kindle takes the Kindle file, in its "documents" folder, and not the EPUB
        let kindle_root = tmp.join("Kindle");
        fs::create_dir_all(kindle_root.join("documents")).unwrap();
        fs::create_dir_all(kindle_root.join("system")).unwrap();
        let kindle = inspect(&disk(&kindle_root, "Kindle", true), None).unwrap();
        let report = send(&library, &data, &kindle, &ids, 1_795_430_000, &cancel, |_, _, _| {}).unwrap();
        assert_eq!((report.sent.len(), report.no_format.len()), (2, 1));
        assert_eq!(report.no_format[0].title, "Mort (Discworld)");
        assert_eq!(fs::read(kindle_root.join("documents/Armarius/Somebody/Notes - Somebody.azw3")).unwrap(), b"kindle only");
        assert!(kindle_root.join("documents/Armarius/armarius.json").is_file());
        assert!(!kindle_root.join("Armarius").exists());

        // the family the user gives a disk is remembered for that disk
        set_profile(&data, "1234ABCD-MY READER", "pocketbook").unwrap();
        assert_eq!(settings::load_file(&data).reader_profiles["1234ABCD-MY READER"], "pocketbook");
        set_profile(&data, "1234ABCD-MY READER", "").unwrap();
        assert!(settings::load_file(&data).reader_profiles.is_empty());

        // unplugged
        fs::remove_dir_all(&reader).unwrap();
        assert_eq!(send(&library, &data, &device, &ids, 0, &cancel, |_, _, _| {}).unwrap_err().code, "readerGone");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A Boox that speaks MTP (a device made from a folder): recognised by its maker, books sent
    /// into its "Books" folder, replaced in their place, read by KOReader, removed.
    #[test]
    fn an_mtp_reader_is_used_like_a_disk() {
        let tmp = std::env::temp_dir().join(format!("armarius-mtp-reader-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, backing) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("boox"));
        fs::create_dir_all(&inbox).unwrap();
        fs::create_dir_all(backing.join("Books/Hand.sdr")).unwrap();
        // put there by hand and read with KOReader
        fs::write(backing.join("Books/Hand.epub"), b"a copy").unwrap();
        fs::write(backing.join("Books/Hand.sdr/metadata.epub.lua"), koreader::tests::MORT).unwrap();
        fs::write(backing.join("my notes.txt"), b"mine").unwrap();

        let plugged = mtp::tests::plug(&backing, "ONYX", "NoteAir3C", "virtual-boox");
        let device = detect(&data).into_iter().find(|d| d.root == plugged.root).expect("the device is found");
        assert_eq!((device.transport, device.profile.as_str(), device.recognised, device.books_folder.as_str(), device.name.as_str()), ("mtp", "boox", "auto", "Books", "NoteAir3C"));
        let device = at(&data, Path::new(&plugged.root)).unwrap();

        folder::open(&data, &library, 0).unwrap();
        write_epub(&inbox.join("Mort.epub"), MORT_OPF, None);
        fs::write(inbox.join("Plans - Somebody.pdf"), b"a pdf").unwrap();
        let view = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        let ids: Vec<i64> = view.books.iter().map(|b| b.id).collect();
        let mort = view.books.iter().find(|b| b.title == "Mort").unwrap().id;
        let plans = view.books.iter().find(|b| b.title == "Plans").unwrap().id;

        let cancel = AtomicBool::new(false);
        let report = send(&library, &data, &device, &ids, 1_795_429_800, &cancel, |_, _, _| {}).unwrap();
        assert_eq!((report.sent.len(), report.failed.len()), (2, 0), "{:?}", report.failed);
        let sent = backing.join("Books/Armarius/Terry Pratchett/Mort - Terry Pratchett.epub");
        assert_eq!(fs::read(&sent).unwrap(), fs::read(inbox.join("Mort.epub")).unwrap());
        assert_eq!(fs::read(backing.join("Books/Armarius/Somebody/Plans - Somebody.pdf")).unwrap(), b"a pdf");
        assert_eq!(on_device(&device).books.len(), 2);

        // sorted in the library, sent again: the copy says so, in its place and under its name
        let dir = library.join("Terry Pratchett/Mort");
        let mut card = Card::read(&dir).unwrap();
        card.title = "Mort (Discworld)".into();
        card.write(&dir).unwrap();
        let again = send(&library, &data, &device, &[mort], 1_795_429_900, &cancel, |_, _, _| {}).unwrap();
        assert_eq!(again.sent, vec![mort]);
        assert_eq!(bookfile::read(&sent).title, "Mort (Discworld)");
        let names: Vec<String> = fs::read_dir(backing.join("Books/Armarius/Terry Pratchett")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["Mort - Terry Pratchett.epub"]);

        // what the reader holds: Armarius's books, and the one KOReader finished
        let books = shelf::shelf(&library, &data, &device).unwrap();
        assert_eq!(books.iter().filter(|b| b.source == "armarius").count(), 2, "{books:?}");
        let hand = books.iter().find(|b| b.path == "Books/Hand.epub").expect("KOReader's book");
        assert_eq!(hand.read.as_ref().map(|r| r.status), Some("read"));

        // removed for good, its author's folder with it; the rest of the reader untouched
        shelf::remove_book(&library, &data, &device, "Books/Armarius/Somebody/Plans - Somebody.pdf").unwrap();
        assert!(!backing.join("Books/Armarius/Somebody").exists());
        assert!(!on_device(&device).books.contains_key(&Card::read(&library.join(&view.books.iter().find(|b| b.id == plans).unwrap().path)).unwrap().id));
        assert_eq!(fs::read(backing.join("my notes.txt")).unwrap(), b"mine");

        // unplugged: the reader is gone, nothing is sent
        drop(plugged);
        assert_eq!(send(&library, &data, &device, &ids, 0, &cancel, |_, _, _| {}).unwrap_err().code, "readerGone");
        let _ = fs::remove_dir_all(&tmp);
    }
    /// A recent Kindle speaks MTP: its cover pictures are written, kept and put back the same way.
    #[test]
    fn an_mtp_kindle_gets_its_cover_pictures() {
        let tmp = std::env::temp_dir().join(format!("armarius-mtp-kindle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, backing) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("kindle"));
        fs::create_dir_all(&inbox).unwrap();
        fs::create_dir_all(backing.join("documents")).unwrap();
        fs::create_dir_all(backing.join("system/thumbnails")).unwrap();
        let plugged = mtp::tests::plug(&backing, "Amazon", "Kindle Paperwhite", "virtual-kindle");
        let device = at(&data, Path::new(&plugged.root)).unwrap();
        assert_eq!((device.profile.as_str(), device.books_folder.as_str()), ("kindle", "documents"));

        folder::open(&data, &library, 0).unwrap();
        convert::tests::readable_epub(&inbox.join("Mort.epub"));
        let id = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap().books[0].id;
        let dir = library.join(index::by_id(&data, id).unwrap().unwrap().folder);
        fs::write(dir.join(COVER_FILE), bookfile::to_jpeg(&png(300, 450)).unwrap()).unwrap();
        let cancel = AtomicBool::new(false);
        let report = send_converting(&library, &data, &device, &[id], Converting { better: true, needed: true, pages: false }, 1_795_429_900, &cancel, |_, _, _| {}, &|_, _, _| {}).unwrap();
        assert_eq!((report.sent.len(), report.failed.len()), (1, 0), "{:?}", report.failed);

        let card = Card::read(&dir).unwrap();
        let name = format!("thumbnail_{}_EBOK_portrait.jpg", card.id);
        let thumb = backing.join("system/thumbnails").join(&name);
        let kept = backing.join("amazon-cover-bug").join(&name);
        // a cover smaller than 500 pixels is not enlarged
        assert_eq!(image::load_from_memory(&fs::read(&thumb).unwrap()).unwrap().height(), 450);
        assert_eq!(fs::read(&kept).unwrap(), fs::read(&thumb).unwrap());
        // a Kindle that speaks MTP keeps a `.sdr` folder by each book: the page map goes there
        let pages = backing.join("documents/Armarius/Terry Pratchett/Mort - Terry Pratchett.sdr/Mort - Terry Pratchett.apnx");
        assert_eq!(&fs::read(&pages).unwrap()[..4], &65537u32.to_be_bytes());

        fs::write(&thumb, b"blank").unwrap();
        let store = Store::of(&device).unwrap();
        if let Store::Mtp(conn) = &store {
            conn.forget_listings();
        }
        assert_eq!(kindle::restore(&store), 1);
        assert_eq!(fs::read(&thumb).unwrap(), fs::read(&kept).unwrap());

        let path = on_device(&device).books[&card.id].path.clone();
        shelf::remove_book(&library, &data, &device, &path).unwrap();
        assert!(!thumb.exists() && !kept.exists() && !pages.exists());
        drop(plugged);
        let _ = fs::remove_dir_all(&tmp);
    }
    /// An Android phone speaks MTP like a Boox: it is only offered, until the user says to use it.
    #[test]
    fn a_phone_is_offered_not_used() {
        let tmp = std::env::temp_dir().join(format!("armarius-phone-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (data, backing) = (tmp.join("data"), tmp.join("phone"));
        fs::create_dir_all(backing.join("Documents")).unwrap();
        fs::create_dir_all(&data).unwrap();
        let plugged = mtp::tests::plug(&backing, "Google", "Pixel 9", "virtual-phone");
        let here = |list: Vec<Device>| list.into_iter().find(|d| d.root == plugged.root);

        // offered apart, not a reader: nothing can be sent to it
        assert!(here(detect(&data)).is_none());
        let offered = here(others(&data)).expect("offered");
        assert_eq!((offered.name.as_str(), offered.recognised), ("Google Pixel 9", "none"));
        assert_eq!(at(&data, Path::new(&plugged.root)).unwrap_err().code, "readerGone");

        // the user says to use it: a reader like another, its books going to "Documents"
        allow(&data, &offered.key, true).unwrap();
        assert!(here(others(&data)).is_none());
        let reader = at(&data, Path::new(&plugged.root)).unwrap();
        assert_eq!((reader.profile.as_str(), reader.books_folder.as_str()), (GENERIC, "Documents"));
        // a family given to it is forgotten with the rest when the user stops using it
        set_profile(&data, &offered.key, "boox").unwrap();
        assert_eq!(here(detect(&data)).unwrap().recognised, "chosen");
        allow(&data, &offered.key, false).unwrap();
        assert!(here(detect(&data)).is_none() && here(others(&data)).is_some());
        drop(plugged);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// What a reader holds, seen (session 65 of the audit): each book with its series, format and
    /// size; several of those the library does not have added to it (copied: the reader keeps
    /// them) and several removed, a file the reader's lists do not name never; the reader made of
    /// a folder, no real one written to.
    #[test]
    fn adds_and_removes_the_books_the_library_does_not_have() {
        let tmp = std::env::temp_dir().join(format!("armarius-strangers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("READER"));
        fs::create_dir_all(&inbox).unwrap();
        fs::create_dir_all(reader.join("Documents")).unwrap();
        folder::open(&data, &library, 0).unwrap();
        write_epub(&inbox.join("Mort.epub"), MORT_OPF, None);
        let mort = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap().books.remove(0);
        let device = inspect(&disk(&reader, "MY READER", true), None).unwrap();

        // the library's Mort, sent by calibre without its series, and eleven books it does not have
        fs::copy(inbox.join("Mort.epub"), reader.join("Documents/Mort.epub")).unwrap();
        let mut list = vec![serde_json::json!({ "lpath": "Documents/Mort.epub", "uuid": mort.uuid, "title": "Mort", "authors": ["Terry Pratchett"] })];
        let stranger = |n: usize| format!("Documents/Stranger {n} - Somebody.epub");
        for n in 1..=11 {
            fs::write(reader.join(stranger(n)), format!("the stranger {n}, {}", "x".repeat(n))).unwrap();
            list.push(serde_json::json!({ "lpath": stranger(n), "uuid": format!("elsewhere-{n}"), "title": format!("Stranger {n}"), "authors": ["Somebody"], "series": "Strangers", "series_index": n as f64 }));
        }
        fs::write(reader.join("metadata.calibre"), serde_json::to_vec(&list).unwrap()).unwrap();

        let books = shelf::shelf(&library, &data, &device).unwrap();
        assert_eq!((books.len(), books.iter().filter(|b| b.book.is_none()).count()), (12, 11));
        let first = books.iter().find(|b| b.path == stranger(1)).unwrap();
        assert_eq!((first.series.as_deref(), first.series_index, first.format.as_str()), (Some("Strangers"), Some(1.0), "EPUB"));
        assert_eq!(first.size, Some(fs::metadata(reader.join(stranger(1))).unwrap().len()));
        // a book the reader's list names without a series has the library's
        let held = books.iter().find(|b| b.book == Some(mort.id)).unwrap();
        assert_eq!((held.series.as_deref(), held.series_index), (Some("Discworld"), Some(4.0)));
        assert!(shelf::writable(&device));
        assert_eq!(fs::read_dir(&reader).unwrap().count(), 2, "the test of writing leaves nothing");

        // three added: copied into the library, still on the reader, and the library's now
        let three: Vec<String> = (1..=3).map(stranger).collect();
        let (report, missing) = shelf::add_books(&library, &data, &device, &[three.clone(), vec!["../library/armarius.json".into()]].concat(), 0, |_, _| {}).unwrap();
        assert_eq!((report.added.len(), report.moved, report.left.len()), (3, 0, 0), "{report:?}");
        assert_eq!(missing.iter().map(|m| (m.path.as_str(), m.code.as_str())).collect::<Vec<_>>(), vec![("../library/armarius.json", "notFound")]);
        assert!(three.iter().all(|p| reader.join(p).is_file()));
        let books = shelf::shelf(&library, &data, &device).unwrap();
        assert_eq!(books.iter().filter(|b| b.book.is_none()).count(), 8);

        // the eight others removed; a path the reader's lists do not name is not
        let eight: Vec<String> = (4..=11).map(stranger).collect();
        let removed = shelf::remove_books(&library, &data, &device, &[eight.clone(), vec!["../library/armarius.json".into()]].concat()).unwrap();
        assert_eq!(removed.removed, eight);
        assert_eq!(removed.failed.iter().map(|m| m.code.as_str()).collect::<Vec<_>>(), vec!["notFound"]);
        assert!(eight.iter().all(|p| !reader.join(p).exists()) && library.join("armarius.json").is_file());
        let books = shelf::shelf(&library, &data, &device).unwrap();
        assert_eq!((books.len(), books.iter().all(|b| b.book.is_some())), (4, true));

        // a reader whose disk refuses to be written to says so
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&reader, fs::Permissions::from_mode(0o555)).unwrap();
            // (as root everything can be written: the test then says nothing)
            if fs::File::create(reader.join("probe")).is_err() {
                assert!(!shelf::writable(&device));
            }
            fs::set_permissions(&reader, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Four books of one author, in a library made up in `tmp`: two volumes whose titles share
    /// their first fifty characters, then two editions of one title. Their numbers in the index.
    fn books_of_like_names(tmp: &Path) -> (PathBuf, PathBuf, [i64; 4]) {
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        let volume = |n: usize| (format!("Les aventures extraordinaires du capitaine au long cours, tome {n}"), format!("Volume {n}."));
        let edition = |n: usize| ("Mort".to_string(), format!("Edition {n}."));
        let ids = [volume(1), volume(2), edition(1), edition(2)].map(|(title, about)| {
            let opf = MORT_OPF.replace("<dc:title>Mort</dc:title>", &format!("<dc:title>{title}</dc:title>")).replace("Death takes an apprentice &amp; regrets it.", &about);
            let file = inbox.join("book.epub");
            write_epub(&file, &opf, None);
            add::add(&library, &data, std::slice::from_ref(&file), 0, |_, _| {}).unwrap().books[0].id
        });
        (library, data, ids)
    }

    /// A Kobo made of a folder.
    fn kobo_of(root: &Path) -> Device {
        fs::create_dir_all(root.join(".kobo")).unwrap();
        fs::write(root.join(".kobo/version"), "N249,4.1.15,4.38.21908,4.1.15,4.1.15,00000000-0000-0000-0000-000000000376\n").unwrap();
        inspect(&disk(root, "KOBOeReader", true), None).unwrap()
    }

    fn card_id(library: &Path, data: &Path, id: i64) -> String {
        Card::read(&library.join(index::by_id(data, id).unwrap().unwrap().folder)).unwrap().id
    }

    /// Books whose files would have one name are as many files, each noted at its own place, and a
    /// file the user put there under that name stays theirs; whatever the reader, a disk or not.
    fn each_book_has_its_file(tmp: &Path, device: &Device, root: &Path) {
        let (library, data, ids) = books_of_like_names(tmp);
        let folder = root.join(&device.books_folder).join("Armarius/Terry Pratchett");
        fs::create_dir_all(&folder).unwrap();
        // (its capitals differ: Windows, and a reader's disk, hold one file of the two)
        let mine = folder.join("mort - Terry Pratchett.epub");
        fs::write(&mine, b"put there by hand").unwrap();
        let sending = |books: &[i64], now: i64| {
            let report = send(&library, &data, device, books, now, &AtomicBool::new(false), |_, _, _| {}).unwrap();
            assert_eq!((report.sent.as_slice(), report.failed.len()), (books, 0), "{:?}", report.failed);
        };
        let places = || ids.map(|id| on_device(device).books.get(&card_id(&library, &data, id)).map(|s| s.path.clone()));
        let about = |place: &Option<String>| bookfile::read(&root.join(place.as_ref().expect("noted"))).description.unwrap_or_default();
        let files = || fs::read_dir(&folder).unwrap().count();

        sending(&ids, 1_795_429_800);
        assert_eq!(fs::read(&mine).unwrap(), b"put there by hand", "the user's file was replaced");
        assert_eq!(files(), 5, "a book took another's file");
        let first = places();
        let said: Vec<String> = first.iter().map(about).collect();
        assert_eq!(said, ["<p>Volume 1.</p>", "<p>Volume 2.</p>", "<p>Edition 1.</p>", "<p>Edition 2.</p>"]);
        // the first keeps the name it always had
        assert!(first[0].as_ref().unwrap().ends_with("/Les aventures extraordinaires du capitaine au long - Terry Pratchett.epub"), "{first:?}");
        assert!(first[1].as_ref().unwrap().ends_with("/Les aventures extraordinaires du capitaine au long - Terry Pratchett (2).epub"), "{first:?}");

        // sent again, the last first and one under a new title: each keeps its place
        let dir = library.join(index::by_id(&data, ids[1]).unwrap().unwrap().folder);
        let mut card = Card::read(&dir).unwrap();
        card.title = "Tome deux".into();
        card.write(&dir).unwrap();
        sending(&[ids[3], ids[2], ids[1], ids[0]], 1_795_429_900);
        assert_eq!((places(), files()), (first.clone(), 5));
        assert_eq!(first.iter().map(about).collect::<Vec<_>>(), said);

        // removed, a book leaves the other's file where it is, and a place that the next takes
        shelf::remove_book(&library, &data, device, first[0].as_ref().unwrap()).unwrap();
        assert_eq!(places(), [None, first[1].clone(), first[2].clone(), first[3].clone()]);
        assert_eq!((about(&first[1]), files()), ("<p>Volume 2.</p>".to_string(), 4));
        sending(&ids, 1_795_430_000);
        assert_eq!((places(), files()), (first, 5));
        assert_eq!(fs::read(&mine).unwrap(), b"put there by hand");
        crate::folder::index::close(&data);
    }

    #[test]
    fn books_of_like_names_are_as_many_files_on_a_disk() {
        let tmp = std::env::temp_dir().join(format!("armarius-like-names-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let reader = tmp.join("KOBOeReader");
        each_book_has_its_file(&tmp, &kobo_of(&reader), &reader);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn books_of_like_names_are_as_many_files_over_mtp() {
        let tmp = std::env::temp_dir().join(format!("armarius-like-names-mtp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let backing = tmp.join("boox");
        fs::create_dir_all(backing.join("Books/Armarius/Terry Pratchett")).unwrap();
        // (there before the reader is plugged in: its folders are listed once)
        fs::write(backing.join("Books/Armarius/Terry Pratchett/mort - Terry Pratchett.epub"), b"put there by hand").unwrap();
        let plugged = mtp::tests::plug(&backing, "ONYX", "NoteAir3C", "virtual-like-names");
        let device = at(&tmp.join("data"), Path::new(&plugged.root)).unwrap();
        each_book_has_its_file(&tmp, &device, &backing);
        drop(plugged);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// What an earlier version left: two books noted at one place, whose file is the last one's.
    /// Only that one is on the reader, told by when it was sent, else by what the file says; when
    /// neither tells, none is, and the file is shown as one the library does not know.
    #[test]
    fn two_books_noted_at_one_place_are_not_both_there() {
        let tmp = std::env::temp_dir().join(format!("armarius-one-place-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let reader = tmp.join("KOBOeReader");
        let device = kobo_of(&reader);
        let (library, data, ids) = books_of_like_names(&tmp);
        let cards = ids.map(|id| card_id(&library, &data, id));
        let place = "Armarius/Terry Pratchett/One name - Terry Pratchett.epub";
        // `file` is the book the file is of, `noted` when each of the two was sent
        let left = |file: i64, noted: [(usize, &str); 2]| {
            let _ = fs::remove_dir_all(reader.join("Armarius"));
            fs::create_dir_all(reader.join("Armarius/Terry Pratchett")).unwrap();
            let dir = library.join(index::by_id(&data, file).unwrap().unwrap().folder);
            fs::copy(own_file(&dir, &Card::read(&dir).unwrap().files[0].name).unwrap(), reader.join(place)).unwrap();
            let books = noted.map(|(n, at)| {
                (
                    cards[n].clone(),
                    Sent { path: place.into(), title: Card::read(&library.join(index::by_id(&data, ids[n]).unwrap().unwrap().folder)).unwrap().title, sent_at: at.into(), thumbnail: None },
                )
            });
            Store::of(&device).unwrap().write_json(&manifest_rel(&device), &Manifest { books: books.into() }).unwrap();
        };
        let there = || ids.iter().zip(&cards).filter(|(_, card)| on_device(&device).books.contains_key(*card)).map(|(id, _)| *id).collect::<Vec<_>>();
        let shown = || shelf::shelf(&library, &data, &device).unwrap().into_iter().map(|b| (b.path, b.book)).collect::<Vec<_>>();
        let (early, late) = ("2026-11-20T10:00:00Z", "2026-11-21T10:00:00Z");

        // sent one after the other: the last one's; sent together: the one the file names
        left(ids[2], [(2, late), (3, early)]);
        assert_eq!((there(), shown()), (vec![ids[2]], vec![(place.to_string(), Some(ids[2]))]));
        for n in [0, 1] {
            left(ids[n], [(0, late), (1, late)]);
            assert_eq!((there(), shown()), (vec![ids[n]], vec![(place.to_string(), Some(ids[n]))]));
        }

        // the other one sent again has a file of its own, and the first is not touched; removing
        // either leaves the other's
        let before = fs::read(reader.join(place)).unwrap();
        send(&library, &data, &device, &[ids[0]], 1_795_429_800, &AtomicBool::new(false), |_, _, _| {}).unwrap();
        assert_eq!((there(), fs::read(reader.join(place)).unwrap() == before), (vec![ids[0], ids[1]], true));
        let own = on_device(&device).books[&cards[0]].path.clone();
        shelf::remove_book(&library, &data, &device, place).unwrap();
        assert_eq!((there(), reader.join(&own).is_file()), (vec![ids[0]], true));

        // two editions of one title sent together: nothing says whose the file is
        left(ids[3], [(2, late), (3, late)]);
        assert_eq!((there(), shown()), (vec![], vec![(place.to_string(), None)]));
        let before = fs::read(reader.join(place)).unwrap();
        send(&library, &data, &device, &[ids[2], ids[3]], 1_795_429_800, &AtomicBool::new(false), |_, _, _| {}).unwrap();
        assert_eq!((there(), fs::read(reader.join(place)).unwrap() == before), (vec![ids[2], ids[3]], true));
        // still shown once the list was written again: it can be removed from the reader
        assert!(shown().contains(&(place.to_string(), None)));
        shelf::remove_book(&library, &data, &device, place).unwrap();
        assert_eq!((there(), shown().len()), (vec![ids[2], ids[3]], 2));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A book the reader's list could not note is not left there: sent again, it would find its own
    /// name taken and become a second file.
    #[test]
    fn a_book_that_cannot_be_noted_leaves_no_file() {
        let tmp = std::env::temp_dir().join(format!("armarius-not-noted-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let reader = tmp.join("KOBOeReader");
        let device = kobo_of(&reader);
        let (library, data, ids) = books_of_like_names(&tmp);
        // a folder stands where the list goes
        fs::create_dir_all(reader.join("Armarius/armarius.json/in the way")).unwrap();
        let sending = || send(&library, &data, &device, &ids[..1], 1_795_429_800, &AtomicBool::new(false), |_, _, _| {}).unwrap();
        let report = sending();
        assert_eq!((report.sent.len(), report.failed.iter().map(|f| f.code).collect::<Vec<_>>()), (0, vec!["readerWrite"]));
        assert!(!reader.join("Armarius/Terry Pratchett").exists());
        fs::remove_dir_all(reader.join("Armarius/armarius.json")).unwrap();
        assert_eq!(sending().sent, ids[..1]);
        assert_eq!(fs::read_dir(reader.join("Armarius/Terry Pratchett")).unwrap().count(), 1);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A Kindle keeps its notes and the page map under the file's name without its extension: two
    /// kinds of file under one name would share them.
    #[test]
    fn on_a_kindle_a_name_is_taken_whatever_the_kind_of_file() {
        let tmp = std::env::temp_dir().join(format!("armarius-kindle-names-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, root) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("Kindle"));
        let folder = root.join("documents/Armarius/Somebody");
        fs::create_dir_all(&inbox).unwrap();
        fs::create_dir_all(root.join("system")).unwrap();
        // (a folder the Kindle left behind takes no name)
        fs::create_dir_all(folder.join("Plans - Somebody.sdr")).unwrap();
        fs::write(folder.join("Notes - Somebody.mobi"), b"put there by hand").unwrap();
        folder::open(&data, &library, 0).unwrap();
        fs::write(inbox.join("Notes - Somebody.azw3"), b"notes").unwrap();
        fs::write(inbox.join("Plans - Somebody.azw3"), b"plans").unwrap();
        let ids = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap().added;
        let device = inspect(&disk(&root, "Kindle", true), None).unwrap();
        send(&library, &data, &device, &ids, 1_795_429_800, &AtomicBool::new(false), |_, _, _| {}).unwrap();
        assert_eq!(fs::read(folder.join("Notes - Somebody (2).azw3")).unwrap(), b"notes");
        assert_eq!(fs::read(folder.join("Plans - Somebody.azw3")).unwrap(), b"plans");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// "Update" takes off the reader the copy Armarius sent when another program had put the same
    /// book there; not for a file of another kind, which is no copy of it.
    #[test]
    fn a_pdf_put_by_hand_does_not_take_the_place_of_the_epub_sent() {
        let tmp = std::env::temp_dir().join(format!("armarius-pdf-by-hand-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("KOBOeReader"));
        fs::create_dir_all(&inbox).unwrap();
        let device = kobo_of(&reader);
        folder::open(&data, &library, 0).unwrap();
        write_epub(&inbox.join("Mort.epub"), MORT_OPF, None);
        let added = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap().added;
        let cancel = AtomicBool::new(false);
        send(&library, &data, &device, &added, 1_795_429_800, &cancel, |_, _, _| {}).unwrap();
        // the reader took both in, and its own list gives them one title and one author
        let epub = "Armarius/Terry Pratchett/Mort - Terry Pratchett.epub";
        fs::write(reader.join("Mort.pdf"), b"%PDF-1.4 mine").unwrap();
        kobo::tests::kobo_database(&reader, &[(epub, "Mort", "Terry Pratchett", 1, 10), ("Mort.pdf", "Mort", "Terry Pratchett", 0, 13)]);
        assert_eq!(shelf::shelf(&library, &data, &device).unwrap().iter().filter(|b| b.book == Some(added[0])).count(), 2);
        refresh(&library, &data, &device, 1_795_430_000, &cancel, |_, _, _| {}).unwrap();
        assert!(reader.join(epub).is_file(), "the EPUB sent was taken off the reader");
        assert_eq!(fs::read(reader.join("Mort.pdf")).unwrap(), b"%PDF-1.4 mine");
        assert_eq!(on_device(&device).books[&card_id(&library, &data, added[0])].path, epub);

        // a new cover goes into the EPUB, once: nothing puts it in the PDF, which is not said to
        // want it, or each "Update" would write the EPUB again
        let dir = library.join(index::by_id(&data, added[0]).unwrap().unwrap().folder);
        let mut card = Card::read(&dir).unwrap();
        card.changed.insert("cover".into(), "2027-01-10T00:00:00Z".into());
        card.write(&dir).unwrap();
        let wanting = || shelf::shelf(&library, &data, &device).unwrap().into_iter().filter(|b| b.outdated.contains(&"cover")).map(|b| b.path).collect::<Vec<_>>();
        assert_eq!(wanting(), [epub]);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// The files already replaced are told to the Kobo's own database, whatever becomes of her marks
    /// in the middle of an update: else the Kobo takes them for others.
    #[test]
    fn marks_away_in_the_middle_of_an_update_do_not_stop_it() {
        use folder::people;
        let tmp = std::env::temp_dir().join(format!("armarius-update-away-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox, reader) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"), tmp.join("KOBOeReader"));
        fs::create_dir_all(&inbox).unwrap();
        let device = kobo_of(&reader);
        folder::open(&data, &library, 0).unwrap();
        write_epub(&inbox.join("Mort.epub"), MORT_OPF, None);
        write_epub(&inbox.join("Sourcery.epub"), &MORT_OPF.replace("Mort", "Sourcery"), None);
        let added = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap().added;
        assert_eq!(added.len(), 2);
        let cancel = AtomicBool::new(false);
        send(&library, &data, &device, &added, 1_795_429_800, &cancel, |_, _, _| {}).unwrap();
        let sent = on_device(&device).books;
        let mut paths: Vec<(String, String)> = sent.values().map(|s| (s.title.clone(), s.path.clone())).collect();
        paths.sort();
        let size = |path: &str| fs::metadata(reader.join(path)).unwrap().len() as i64;
        kobo::tests::kobo_database(&reader, &[(&paths[0].1, "Mort", "Terry Pratchett", 1, size(&paths[0].1)), (&paths[1].1, "Sourcery", "Terry Pratchett", 0, size(&paths[1].1))]);
        shelf::remember(&library, &data, &device, &[], 0).unwrap();
        let zoe = people::add(&library, "Zoé", 0).unwrap()[1].id.clone();
        shelf::set_person(&library, &device.key, Some(&zoe)).unwrap();
        let of = |title: &str| index::load(&data).unwrap().into_iter().find(|b| b.title == title).unwrap().id;
        // she read Sourcery; Mort has a new cover
        crate::folder::card::write_json(&data.join("settings.json"), &serde_json::json!({ "person": zoe })).unwrap();
        people::follow(&library, &data).unwrap();
        folder::marks::set_read(&library, &data, of("Sourcery"), true, None, 1_795_429_900, &mut Vec::new()).unwrap();
        let dir = library.join(index::by_id(&data, of("Mort")).unwrap().unwrap().folder);
        fs::write(dir.join(COVER_FILE), bookfile::to_jpeg(&png(300, 450)).unwrap()).unwrap();
        let mut card = Card::read(&dir).unwrap();
        card.changed.insert("cover".into(), "2027-01-10T00:00:00Z".into());
        card.write(&dir).unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();
        let known = || -> i64 {
            rusqlite::Connection::open(reader.join(".kobo/KoboReader.sqlite")).unwrap().query_row("SELECT ___FileSize FROM content WHERE ContentType = 6 AND Title = 'Mort'", [], |r| r.get(0)).unwrap()
        };
        let marks = library.join(people::PEOPLE_DIR).join(&zoe).join("marks.json");
        let report = refresh(&library, &data, &device, 1_795_430_000, &cancel, |n, _, _| {
            if n == 1 && marks.exists() {
                fs::rename(&marks, tmp.join("aside")).unwrap();
            }
        })
        .unwrap();
        assert_eq!((report.sent.len(), report.failed.len(), report.failed[0].code), (1, 1, "peopleUnreadable"));
        assert_eq!(known(), size(&paths[0].1));
        // her marks are there again, and she takes this one back while the update goes on: the Kobo is
        // not told that she read it
        fs::rename(tmp.join("aside"), &marks).unwrap();
        let told = || -> i64 {
            rusqlite::Connection::open(reader.join(".kobo/KoboReader.sqlite"))
                .unwrap()
                .query_row("SELECT ReadStatus FROM content WHERE ContentType = 6 AND Title = 'Sourcery'", [], |r| r.get(0))
                .unwrap()
        };
        let says = |read: bool| folder::marks::set_read(&library, &data, of("Sourcery"), read, None, 1_795_430_050, &mut Vec::new()).map(drop).unwrap();
        refresh(&library, &data, &device, 1_795_430_060, &cancel, |_, _, _| says(false)).unwrap();
        assert_eq!(told(), 0);
        says(true);
        // the other book follows
        let again = refresh(&library, &data, &device, 1_795_430_100, &cancel, |_, _, _| {}).unwrap();
        assert!(again.sent.contains(&of("Sourcery")) && again.failed.is_empty());
        assert!(shelf::shelf(&library, &data, &device).unwrap().iter().all(|book| !book.outdated.contains(&"read")));
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A reader that speaks MTP unplugged while its list took its name: the new list is there whole,
    /// under the name it was written under, and each book keeps its place.
    #[test]
    fn a_list_unplugged_before_it_had_its_name_is_still_read() {
        let tmp = std::env::temp_dir().join(format!("armarius-list-part-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let backing = tmp.join("boox");
        fs::create_dir_all(backing.join("Books")).unwrap();
        let (library, data, ids) = books_of_like_names(&tmp);
        let sending = |serial: &str| {
            let plugged = mtp::tests::plug(&backing, "ONYX", "NoteAir3C", serial);
            let device = at(&data, Path::new(&plugged.root)).unwrap();
            let report = send(&library, &data, &device, &ids, 1_795_429_800, &AtomicBool::new(false), |_, _, _| {}).unwrap();
            assert_eq!(report.sent, ids, "{:?}", report.failed);
            fs::read_dir(backing.join("Books/Armarius/Terry Pratchett")).unwrap().count()
        };
        assert_eq!(sending("virtual-list-one"), 4);
        let list = backing.join("Books/Armarius");
        fs::rename(list.join(MANIFEST), list.join(format!(".{MANIFEST}.part"))).unwrap();
        assert_eq!(sending("virtual-list-two"), 4, "every book was sent a second time beside itself");
        assert!(list.join(MANIFEST).is_file());
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }
}
