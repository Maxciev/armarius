//! Readers that speak MTP instead of showing up as a disk: recent Kindles, Android readers such as
//! the Boox, the latest Nook, Supernote, and any Android phone or tablet.
//!
//! An MTP device has no paths: it hands out objects, each with a number, a name and a parent, one
//! folder listing at a time. This module gives Armarius the reader as it gives a disk: files named
//! by their path from the root (`documents/Armarius/Pratchett/Mort.azw3`), read, written, listed
//! and removed. Folder listings are kept until something changes in the folder, so that resolving
//! many paths costs one listing per folder.
//!
//! The work is done by `mtp-rs`: Windows' own MTP stack on Windows (nothing to install), the USB
//! device itself on macOS and Linux. Its calls are async; they are waited for here, on the
//! blocking threads Armarius's commands already run on.
//!
//! A device is opened once, when it is first seen plugged in, and kept open until it is unplugged
//! or ejected. A device that refuses to be opened (another kind of USB device, an Android phone
//! still locked) is tried again a little later, not on every look.
//!
//! On Linux a device may be there and refuse: the system lets an ordinary user open it only once
//! told that it is a reader (the rules that come with libmtp), and a desktop's file manager that
//! has opened it keeps it to itself. Both are said (`refused`), with what to do.
//!
//! A device can stop answering in the middle of a call (an Android phone does, after a transfer
//! cut short) and Windows' MTP stack then waits for ever. No call is waited for longer than the
//! device stays silent: past `CALL_LIMIT` without an answer, or without taking any more of a file
//! being sent, the call is given up, and the device is no longer used until it is unplugged.

use futures::executor::block_on;
use futures::future::{Either, select};
use mtp_rs::{MtpDevice, MtpDeviceInfo, NewObjectInfo, ObjectHandle, ObjectInfo, Storage, UtcOffset};
use serde::Serialize;
use std::collections::HashMap;
use std::future::Future;
use std::io::Read;
use std::path::Path;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

/// What a reader's `root` starts with when it is an MTP device: `mtp:<serial number>`.
pub const PREFIX: &str = "mtp:";
/// A device that refused to be opened is tried again after this long.
const RETRY_AFTER: Duration = Duration::from_secs(20);
/// A device silent for this long during a call has stopped answering.
const CALL_LIMIT: Duration = Duration::from_secs(45);
/// Opening a device takes no longer than this.
const OPEN_LIMIT: Duration = Duration::from_secs(20);
/// A file read from the device is given this much longer per megabyte (what it has read so far
/// is not seen).
const READ_PER_MB: Duration = Duration::from_secs(1);
/// How often a call waited for is looked at.
const TICK: Duration = Duration::from_millis(250);
/// The error of a call given up: the device stopped answering.
pub const STALLED: &str = "the reader stopped answering";
/// What is sent at a time while a file goes to the device.
const CHUNK: usize = 1 << 20;

/// A file or folder of the device.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Seconds since 1970, when the device says.
    pub modified: Option<i64>,
}

/// An MTP device kept open.
pub struct Conn {
    /// Where it is on the USB bus: what tells it from another while it stays plugged in.
    location: u64,
    pub vendor_id: u16,
    pub product_id: u16,
    pub maker: String,
    pub model: String,
    pub serial: String,
    /// The device's own version ("5.17.1" on a Kindle).
    pub version: String,
    device: MtpDevice,
    /// The storage books go to: the first one that can be written to (a phone's internal storage
    /// rather than its memory card).
    storage: Storage,
    pub total_bytes: u64,
    free_bytes: AtomicU64,
    /// Folder listings, by the folder's path in lower case ("" is the root).
    listings: Mutex<HashMap<String, Vec<ObjectInfo>>>,
    opened: Instant,
    /// When the device last answered or took part of a file, in milliseconds after `opened`.
    heard: AtomicU64,
    /// It stopped answering: nothing more is asked of it.
    stalled: AtomicBool,
}

/// A device plugged in that stopped answering.
struct Stuck {
    location: u64,
    name: String,
    /// Kept until the device is unplugged: letting it go waits for the call it is stuck in.
    conn: Option<Arc<Conn>>,
}

/// A device plugged in that the user can do something about, and what is in the way.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Refused {
    pub name: String,
    /// "denied": the system does not let this user open it. "held": another program has it open.
    pub why: &'static str,
}

#[derive(Default)]
struct Registry {
    open: Vec<Arc<Conn>>,
    /// USB locations that refused to be opened, when, and why when it is worth saying.
    refused: HashMap<u64, (Instant, Option<Refused>)>,
    stuck: Vec<Stuck>,
}

fn registry() -> &'static Mutex<Registry> {
    static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

fn lock() -> std::sync::MutexGuard<'static, Registry> {
    registry().lock().unwrap_or_else(|e| e.into_inner())
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Why a device was not opened, when the user can do something about it. (Not on Windows, whose
/// own MTP stack opens the devices for every program.)
fn in_the_way(e: &mtp_rs::Error) -> Option<&'static str> {
    match e {
        _ if cfg!(windows) => None,
        // (what to do is Linux's: elsewhere no rule of the user's is in the way)
        e if e.is_permission_denied() => cfg!(target_os = "linux").then_some("denied"),
        e if e.is_exclusive_access() => Some("held"),
        _ => None,
    }
}

/// "Pixel 11 Pro XL" with its maker when the model does not say it.
fn label(maker: &str, model: &str) -> String {
    match (maker.trim(), model.trim()) {
        ("", model) => model.to_string(),
        (maker, "") => maker.to_string(),
        (maker, model) if model.to_lowercase().contains(&maker.to_lowercase()) => model.to_string(),
        (maker, model) => format!("{maker} {model}"),
    }
}

/// The name a device gives on the USB bus, before it is opened.
fn name(info: &MtpDeviceInfo) -> String {
    let name = label(info.manufacturer.as_deref().unwrap_or(""), info.product.as_deref().unwrap_or(""));
    if name.is_empty() { format!("USB {:04x}:{:04x}", info.vendor_id, info.product_id) } else { name }
}

/// What `work` gives, unless it takes longer than `limit`: it is then left to finish on its own.
fn within<T: Send + 'static>(limit: Duration, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    rx.recv_timeout(limit).ok()
}

/// "documents/Armarius" → ["documents", "Armarius"]; "" → [].
fn parts(path: &str) -> Vec<&str> {
    path.split('/').filter(|p| !p.is_empty() && *p != ".").collect()
}

fn key(path: &str) -> String {
    parts(path).join("/").to_lowercase()
}

/// The name a file is written under before it takes the place of `name` (`Conn::put`).
pub(super) fn beside(name: &str) -> String {
    format!(".{name}.part")
}

/// The folder of a path and the name in it.
fn split(path: &str) -> (String, String) {
    let mut all = parts(path);
    let name = all.pop().unwrap_or_default().to_string();
    (all.join("/"), name)
}

/// The device's dates carry no time zone: they are the device's local time, taken here as the
/// computer's (both are usually set to the same place).
fn local_offset() -> UtcOffset {
    static OFFSET: OnceLock<UtcOffset> = OnceLock::new();
    *OFFSET.get_or_init(|| {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
            // SAFETY: the structure is plain data, filled in by the call.
            let mut info: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
            let state = unsafe { GetTimeZoneInformation(&mut info) };
            // 2: daylight saving time is in force
            let bias = info.Bias + if state == 2 { info.DaylightBias } else { info.StandardBias };
            UtcOffset::from_minutes(-(bias as i16)).unwrap_or(UtcOffset::UTC)
        }
        #[cfg(not(windows))]
        {
            UtcOffset::UTC
        }
    })
}

fn entry(o: &ObjectInfo) -> Entry {
    Entry { name: o.filename.clone(), is_dir: o.is_folder(), size: o.size, modified: o.modified.and_then(|m| m.to_unix_seconds_with_fallback(local_offset())) }
}

/// Opens the device at this USB location, if it is an MTP device ready to be used; else what is in
/// the way (`in_the_way`).
fn open(info: &mtp_rs::MtpDeviceInfo) -> Result<Conn, Option<&'static str>> {
    // by its place on the bus: on Windows the USB serial number is not always the one Windows'
    // MTP stack knows the device by (a Pixel's differs)
    let device = block_on(MtpDevice::open_by_location(info.location_id)).map_err(|e| in_the_way(&e))?;
    let storages = block_on(device.storages()).map_err(|e| in_the_way(&e))?;
    // (an Android device shows no storage until it is unlocked and set to "File transfer")
    let storage = storages.into_iter().find(|s| s.info().is_writable).ok_or(None)?;
    let d = device.device_info();
    let serial =
        [d.serial_number.trim(), info.serial_number.as_deref().unwrap_or("").trim()].into_iter().find(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| format!("{:x}", info.location_id));
    Ok(Conn {
        location: info.location_id,
        vendor_id: info.vendor_id,
        product_id: info.product_id,
        maker: d.manufacturer.trim().to_string(),
        model: d.model.trim().to_string(),
        serial,
        version: d.device_version.trim().to_string(),
        total_bytes: storage.info().total_capacity,
        free_bytes: AtomicU64::new(storage.info().free_space),
        storage,
        device,
        listings: Mutex::new(HashMap::new()),
        opened: Instant::now(),
        heard: AtomicU64::new(0),
        stalled: AtomicBool::new(false),
    })
}

/// The MTP devices plugged in and ready, opened once and kept open.
pub fn plugged() -> Vec<Arc<Conn>> {
    plugged_within(OPEN_LIMIT)
}

fn plugged_within(open_limit: Duration) -> Vec<Arc<Conn>> {
    let listed = MtpDevice::list_devices().unwrap_or_default();
    let mut reg = lock();
    // a device unplugged is forgotten
    reg.open.retain(|c| listed.iter().any(|l| l.location_id == c.location && l.vendor_id == c.vendor_id && l.product_id == c.product_id));
    reg.refused.retain(|location, (when, _)| listed.iter().any(|l| l.location_id == *location) && when.elapsed() < RETRY_AFTER);
    // one that stopped answering too, on a thread of its own (letting it go may wait)
    let (gone, stuck): (Vec<Stuck>, Vec<Stuck>) = std::mem::take(&mut reg.stuck).into_iter().partition(|s| !listed.iter().any(|l| l.location_id == s.location));
    reg.stuck = stuck;
    for conn in gone.into_iter().filter_map(|s| s.conn) {
        std::thread::spawn(move || drop(conn));
    }
    for info in &listed {
        let location = info.location_id;
        if reg.open.iter().any(|c| c.location == location) || reg.refused.contains_key(&location) || reg.stuck.iter().any(|s| s.location == location) {
            continue;
        }
        let asked: MtpDeviceInfo = info.clone();
        match within(open_limit, move || open(&asked)) {
            Some(Ok(conn)) => reg.open.push(Arc::new(conn)),
            Some(Err(why)) => {
                reg.refused.insert(location, (Instant::now(), why.map(|why| Refused { name: name(info), why })));
            }
            None => reg.stuck.push(Stuck { location, name: name(info), conn: None }),
        }
    }
    reg.open.clone()
}

/// The names of the devices plugged in that stopped answering: they are to be unplugged and
/// plugged in again.
pub fn stuck() -> Vec<String> {
    lock().stuck.iter().map(|s| s.name.clone()).collect()
}

/// The devices plugged in that could not be opened, and why.
pub fn refused() -> Vec<Refused> {
    let mut all: Vec<Refused> = lock().refused.values().filter_map(|(_, why)| why.clone()).collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

/// The device whose root is `root` (`mtp:<serial>`), if it is still open.
pub fn by_root(root: &str) -> Option<Arc<Conn>> {
    let serial = root.strip_prefix(PREFIX)?;
    lock().open.iter().find(|c| c.serial == serial).cloned()
}

/// Closes the device: it can be unplugged. It is opened again if it stays plugged in and is
/// looked for.
pub fn release(root: &str) {
    let mut reg = lock();
    if let Some(at) = reg.open.iter().position(|c| root.strip_prefix(PREFIX) == Some(c.serial.as_str())) {
        let conn = reg.open.remove(at);
        // not opened again at once: the user is about to unplug it
        reg.refused.insert(conn.location, (Instant::now(), None));
    }
}

impl Conn {
    pub fn root(&self) -> String {
        format!("{PREFIX}{}", self.serial)
    }

    pub fn free_bytes(&self) -> u64 {
        self.free_bytes.load(Ordering::Relaxed)
    }

    pub fn supports_rename(&self) -> bool {
        self.device.supports_rename()
    }

    /// The device answered, or took part of a file.
    fn heard(&self) {
        self.heard.store(self.opened.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    fn silent_for(&self) -> Duration {
        self.opened.elapsed().saturating_sub(Duration::from_millis(self.heard.load(Ordering::Relaxed)))
    }

    /// Waits for a call to the device as long as the device is not silent for `limit`. Past that
    /// the call is given up (`STALLED`), and the device is no longer used: it is kept apart until
    /// it is unplugged.
    fn wait<F: Future>(&self, call: F, limit: Duration) -> Result<F::Output, String> {
        if self.stalled.load(Ordering::Relaxed) {
            return Err(STALLED.into());
        }
        self.heard();
        let watch = async {
            while self.silent_for() < limit {
                futures_timer::Delay::new(TICK).await;
            }
        };
        match block_on(select(pin!(call), pin!(watch))) {
            Either::Left((done, _)) => {
                self.heard();
                Ok(done)
            }
            Either::Right(_) => {
                self.stall();
                Err(STALLED.into())
            }
        }
    }

    /// A call to the device that gives a result, waited for as long as the device answers.
    fn call<T, E: std::fmt::Display>(&self, call: impl Future<Output = Result<T, E>>) -> Result<T, String> {
        self.wait(call, CALL_LIMIT)?.map_err(text)
    }

    fn stall(&self) {
        if self.stalled.swap(true, Ordering::Relaxed) {
            return;
        }
        let mut reg = lock();
        if let Some(at) = reg.open.iter().position(|c| std::ptr::eq(Arc::as_ptr(c), self)) {
            let conn = reg.open.remove(at);
            let name = label(&conn.maker, &conn.model);
            reg.stuck.push(Stuck { location: conn.location, name, conn: Some(conn) });
        }
    }

    /// Forgets the folder listings: the device is read afresh (it may have been changed by hand).
    pub fn forget_listings(&self) {
        self.listings.lock().unwrap_or_else(|e| e.into_inner()).clear();
        if let Ok(fresh) = self.call(self.device.storage(self.storage.id())) {
            self.free_bytes.store(fresh.info().free_space, Ordering::Relaxed);
        }
    }

    fn forget(&self, folder: &str) {
        let folder = key(folder);
        let prefix = format!("{folder}/");
        self.listings.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| *k != folder && !(k.starts_with(&prefix) && !folder.is_empty()));
    }

    /// What a folder holds (the root for ""), listed once.
    fn children(&self, folder: &str) -> Result<Vec<ObjectInfo>, String> {
        let k = key(folder);
        if let Some(kept) = self.listings.lock().unwrap_or_else(|e| e.into_inner()).get(&k) {
            return Ok(kept.clone());
        }
        let parent = if k.is_empty() {
            None
        } else {
            let found = self.find(folder)?.ok_or_else(|| format!("{folder}: not found"))?;
            if !found.is_folder() {
                return Err(format!("{folder}: not a folder"));
            }
            Some(found.handle)
        };
        let listed = self.call(self.storage.list_objects(parent))?;
        self.listings.lock().unwrap_or_else(|e| e.into_inner()).insert(k, listed.clone());
        Ok(listed)
    }

    /// The object at `path`: the name as written first, else the same name in other letter case.
    fn find(&self, path: &str) -> Result<Option<ObjectInfo>, String> {
        let all = parts(path);
        let mut folder = String::new();
        let mut found: Option<ObjectInfo> = None;
        for (n, part) in all.iter().enumerate() {
            let listed = self.children(&folder)?;
            let Some(object) = listed.iter().find(|o| o.filename == *part).or_else(|| listed.iter().find(|o| o.filename.eq_ignore_ascii_case(part))).cloned() else { return Ok(None) };
            if n + 1 < all.len() && !object.is_folder() {
                return Ok(None);
            }
            if !folder.is_empty() {
                folder.push('/');
            }
            folder.push_str(&object.filename);
            found = Some(object);
        }
        Ok(found)
    }

    pub fn stat(&self, path: &str) -> Option<Entry> {
        if parts(path).is_empty() {
            return Some(Entry { name: String::new(), is_dir: true, size: 0, modified: None });
        }
        self.find(path).ok().flatten().map(|o| entry(&o))
    }

    pub fn list(&self, folder: &str) -> Vec<Entry> {
        self.entries(folder).unwrap_or_default()
    }

    /// `list`, or why the folder cannot be listed.
    pub fn entries(&self, folder: &str) -> Result<Vec<Entry>, String> {
        self.children(folder).map(|l| l.iter().map(entry).collect())
    }

    pub fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        let found = self.find(path)?.filter(|o| !o.is_folder()).ok_or_else(|| format!("{path}: not found"))?;
        let limit = CALL_LIMIT + READ_PER_MB * (found.size >> 20) as u32;
        self.wait(self.storage.download_to_vec(found.handle), limit)?.map_err(text)
    }

    /// The folder at `path`, made if it is not there (and the folders above it).
    pub fn create_dir_all(&self, path: &str) -> Result<Option<ObjectHandle>, String> {
        let mut parent: Option<ObjectHandle> = None;
        let mut folder = String::new();
        for part in parts(path) {
            let listed = self.children(&folder)?;
            let existing = listed.iter().find(|o| o.filename == part).or_else(|| listed.iter().find(|o| o.filename.eq_ignore_ascii_case(part))).cloned();
            let (handle, name) = match existing {
                Some(o) if o.is_folder() => (o.handle, o.filename),
                Some(_) => return Err(format!("{part}: a file has that name")),
                None => {
                    let made = self.call(self.storage.create_folder(parent, part))?;
                    self.forget(&folder);
                    (made, part.to_string())
                }
            };
            parent = Some(handle);
            if !folder.is_empty() {
                folder.push('/');
            }
            folder.push_str(&name);
        }
        Ok(parent)
    }

    /// Writes a file of `size` bytes, read from `data`, at `path`. A file already there is
    /// replaced: the new one is written under another name first and takes the old one's place
    /// once complete, when the device can rename; otherwise the old one goes first.
    fn put(&self, path: &str, size: u64, data: impl Read + Send, cancel: &AtomicBool) -> Result<u64, String> {
        let (folder, name) = split(path);
        if name.is_empty() {
            return Err(format!("{path}: no file name"));
        }
        let parent = self.create_dir_all(&folder)?;
        let old = self.children(&folder)?.into_iter().find(|o| !o.is_folder() && o.filename.eq_ignore_ascii_case(&name));
        let staged = old.is_some() && self.supports_rename();
        if let (Some(old), false) = (&old, staged) {
            self.call(self.storage.delete(old.handle))?;
            self.forget(&folder);
        }
        let upload_name = if staged { beside(&name) } else { name.clone() };
        let chunks = Chunks { data, cancel, left: size, conn: self };
        // (each part of the file the device takes counts as an answer)
        let uploaded = self.wait(self.storage.upload(parent, NewObjectInfo::file(upload_name, size), futures::stream::iter(chunks)), CALL_LIMIT)?;
        self.forget(&folder);
        let handle = match uploaded {
            Ok(handle) => handle,
            Err(e) => {
                if let Some(partial) = e.partial {
                    let _ = self.call(self.storage.delete(partial));
                }
                return Err(if cancel.load(Ordering::Relaxed) { "cancelled".into() } else { text(e.source) });
            }
        };
        // the device says how much it holds: a file cut short is not left there
        let written = self.call(self.storage.get_object_info(handle))?;
        if written.size != size {
            let _ = self.call(self.storage.delete(handle));
            return Err(format!("{path}: {} bytes written of {size}", written.size));
        }
        if staged {
            if let Some(old) = &old {
                self.call(self.storage.delete(old.handle))?;
            }
            self.call(self.storage.rename(handle, &name))?;
            self.forget(&folder);
        }
        let free = self.free_bytes().saturating_sub(size) + old.map_or(0, |o| o.size);
        self.free_bytes.store(free, Ordering::Relaxed);
        Ok(size)
    }

    pub fn write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.put(path, bytes.len() as u64, bytes, &AtomicBool::new(false)).map(|_| ())
    }

    pub fn put_file(&self, path: &str, local: &Path, cancel: &AtomicBool) -> Result<u64, String> {
        let file = std::fs::File::open(local).map_err(|e| format!("{}: {e}", local.display()))?;
        let size = file.metadata().map_err(text)?.len();
        self.put(path, size, file, cancel)
    }

    pub fn remove_file(&self, path: &str) -> Result<(), String> {
        let found = self.find(path)?.filter(|o| !o.is_folder()).ok_or_else(|| format!("{path}: not found"))?;
        self.call(self.storage.delete(found.handle))?;
        self.forget(&split(path).0);
        self.free_bytes.fetch_add(found.size, Ordering::Relaxed);
        Ok(())
    }

    /// Removes a folder only when it holds nothing.
    pub fn remove_dir_if_empty(&self, path: &str) {
        if parts(path).is_empty() {
            return;
        }
        let Ok(Some(found)) = self.find(path) else { return };
        if found.is_folder() && self.children(path).is_ok_and(|inside| inside.is_empty()) && self.call(self.storage.delete(found.handle)).is_ok() {
            self.forget(&split(path).0);
            self.forget(path);
        }
    }
}

/// A file read in chunks while it goes to the device; it stops when the user cancels.
struct Chunks<'a, R> {
    data: R,
    cancel: &'a AtomicBool,
    left: u64,
    /// Told each time the device takes a part.
    conn: &'a Conn,
}

impl<R: Read> Iterator for Chunks<'_, R> {
    type Item = Result<bytes::Bytes, std::io::Error>;

    fn next(&mut self) -> Option<Self::Item> {
        self.conn.heard();
        if self.left == 0 {
            return None;
        }
        if self.cancel.load(Ordering::Relaxed) {
            self.left = 0;
            return Some(Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled")));
        }
        let mut buffer = vec![0u8; CHUNK.min(self.left as usize)];
        match self.data.read(&mut buffer) {
            Ok(0) => {
                self.left = 0;
                Some(Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "the file is shorter than it was")))
            }
            Ok(n) => {
                buffer.truncate(n);
                self.left -= n as u64;
                Some(Ok(bytes::Bytes::from(buffer)))
            }
            Err(e) => {
                self.left = 0;
                Some(Err(e))
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    use std::path::PathBuf;

    /// A device made from a folder, plugged in until the guard goes.
    pub struct Virtual {
        pub location: u64,
        pub root: String,
    }

    impl Drop for Virtual {
        fn drop(&mut self) {
            release(&self.root);
            unregister_virtual_device(self.location);
        }
    }

    pub fn plug(dir: &Path, maker: &str, model: &str, serial: &str) -> Virtual {
        let config = VirtualDeviceConfig {
            manufacturer: maker.into(),
            model: model.into(),
            serial: serial.into(),
            storages: vec![VirtualStorageConfig { description: "Internal storage".into(), capacity: 8 << 30, backing_dir: PathBuf::from(dir), read_only: false }],
            supports_rename: true,
            watch_backing_dirs: false,
            ..Default::default()
        };
        let info = register_virtual_device(&config);
        let conn = plugged().into_iter().find(|c| c.location == info.location_id).expect("the virtual device is opened");
        Virtual { location: info.location_id, root: conn.root() }
    }

    #[test]
    fn reads_and_writes_files_by_their_path() {
        let dir = std::env::temp_dir().join(format!("armarius-mtp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Documents")).unwrap();
        std::fs::write(dir.join("Documents/old.txt"), "old").unwrap();
        let plugged = plug(&dir, "Google", "Pixel", "virtual-files");
        let conn = by_root(&plugged.root).unwrap();
        assert_eq!(conn.root(), "mtp:virtual-files");
        assert_eq!(conn.model, "Pixel");

        // other letter case, folders made on the way, a file replaced in its place
        assert_eq!(conn.read("documents/OLD.txt").unwrap(), b"old");
        conn.write("Documents/Armarius/Pratchett/Mort.epub", b"a book").unwrap();
        assert_eq!(std::fs::read(dir.join("Documents/Armarius/Pratchett/Mort.epub")).unwrap(), b"a book");
        conn.write("Documents/Armarius/Pratchett/Mort.epub", b"a better book").unwrap();
        assert_eq!(conn.read("Documents/Armarius/Pratchett/Mort.epub").unwrap(), b"a better book");
        let names: Vec<String> = conn.list("Documents/Armarius/Pratchett").into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["Mort.epub"]);
        assert!(conn.stat("Documents/Armarius").unwrap().is_dir);
        assert!(conn.stat("Documents/nothing").is_none());

        // a cancelled copy leaves nothing behind
        let cancel = AtomicBool::new(true);
        let local = dir.join("local.bin");
        std::fs::write(&local, vec![7u8; 3 << 20]).unwrap();
        assert_eq!(conn.put_file("Documents/big.bin", &local, &cancel).unwrap_err(), "cancelled");
        assert!(conn.stat("Documents/big.bin").is_none());

        // removed, and the folder left empty with it
        conn.remove_file("Documents/Armarius/Pratchett/Mort.epub").unwrap();
        conn.remove_dir_if_empty("Documents/Armarius/Pratchett");
        assert!(!dir.join("Documents/Armarius/Pratchett").exists());
        drop(plugged);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn slow_work_is_left_behind() {
        assert_eq!(within(Duration::from_secs(5), || 5), Some(5));
        let started = Instant::now();
        assert_eq!(within(Duration::from_millis(100), || std::thread::sleep(Duration::from_secs(3))), None);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_device_that_stops_answering_is_set_aside_until_unplugged() {
        let dir = std::env::temp_dir().join(format!("armarius-mtp-stall-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Documents")).unwrap();
        std::fs::write(dir.join("Documents/a.txt"), "a").unwrap();
        let plugged = plug(&dir, "Google", "Pixel Stall", "virtual-stall");
        let conn = by_root(&plugged.root).unwrap();
        let location = plugged.location;

        // a call that takes long but hears from the device all along is waited for
        let limit = Duration::from_millis(400);
        let talking = async {
            for _ in 0..6 {
                futures_timer::Delay::new(Duration::from_millis(150)).await;
                conn.heard();
            }
            "done"
        };
        assert_eq!(conn.wait(talking, limit), Ok("done"));

        // a call the device never answers is given up
        let started = Instant::now();
        assert_eq!(conn.wait(futures::future::pending::<()>(), limit).unwrap_err(), STALLED);
        assert!(started.elapsed() < Duration::from_secs(2));
        // and the device is no longer used: nothing more is asked of it, it is not opened again
        assert!(by_root(&plugged.root).is_none());
        assert_eq!(conn.read("Documents/a.txt").unwrap_err(), STALLED);
        assert_eq!(super::super::store::write_error(STALLED.into()).code, "readerStalled");
        assert!(plugged_within(OPEN_LIMIT).iter().all(|c| c.location != location));
        assert!(stuck().contains(&"Google Pixel Stall".to_string()));

        // unplugged, it is forgotten; plugged in again, it is opened afresh
        unregister_virtual_device(location);
        plugged_within(OPEN_LIMIT);
        assert!(!stuck().contains(&"Google Pixel Stall".to_string()));
        drop(conn);
        drop(plugged);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
