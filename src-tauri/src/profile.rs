//! The window's own profile: where the web view keeps the look and the layout (the theme, the
//! imported themes and wallpapers, the covers' size, the columns, the language).
//!
//! The usual Armarius leaves it where Tauri puts it, in the system's local folder. An Armarius
//! given a data folder of its own (`ARMARIUS_DATA_DIR`) keeps it there too, in `window`: what is
//! tried on one folder touches nothing of the other, and a folder carried elsewhere has its look
//! with it. The first time, what was set in the usual place is copied, since that is where such an
//! Armarius kept it before.
//!
//! On the Mac the system alone says where a web view keeps this: nothing changes there.

use crate::connector::door::whole;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{fs, thread};

/// The profile's folder in a data folder.
const FOLDER: &str = "window";

/// What holds the look and the layout in a profile, and all that is copied of it: the page's two
/// stores. The rest (caches, the browser's own settings, cookies, of which Armarius has none) is
/// made again by the web view. On Linux the usual profile is in the usual data folder, whose
/// settings and index are not to be taken for a part of it.
const STORES: &[&str] = if cfg!(windows) { &["EBWebView/Default/Local Storage", "EBWebView/Default/IndexedDB"] } else { &["localstorage", "databases", "storage"] };

/// A profile being written to (an Armarius just closed, whose web view is still ending) is read
/// again so many times, so long after.
const TRIES: usize = 10;
const BETWEEN: Duration = Duration::from_millis(300);

/// The data folder this Armarius was given, when it is to hold the window's profile.
pub fn chosen() -> Option<PathBuf> {
    let given = |name: &str| std::env::var_os(name).filter(|folder| !folder.is_empty());
    // (a profile named by itself is where WebView2 goes, whatever it is told)
    if cfg!(target_os = "macos") || (cfg!(windows) && given("WEBVIEW2_USER_DATA_FOLDER").is_some()) {
        return None;
    }
    given("ARMARIUS_DATA_DIR").map(PathBuf::from)
}

/// The profile's folder in the data folder `data`, made ready; the first time, with the look set
/// in `usual`. None where it cannot be: the usual place is then kept, as before.
pub fn of(data: &Path, usual: &Path) -> Option<PathBuf> {
    let data = whole(data);
    // (WebView2 does not hold its profile on another computer's disk)
    if far(&data) {
        return None;
    }
    let folder = data.join(FOLDER);
    if !folder.is_dir()
        && let Err(e) = copy_look(usual, &folder)
    {
        crate::faults::note("start", &format!("the window's look could not be copied to {}: {e}", folder.display()));
    }
    match fs::create_dir_all(&folder) {
        Ok(()) => Some(folder),
        Err(e) => {
            crate::faults::note("start", &format!("the window's profile cannot be in {}: {e}", folder.display()));
            None
        }
    }
}

/// Copies the stores of the profile `usual` to `folder`, which is there whole or not at all.
/// Nothing is changed in `usual`.
fn copy_look(usual: &Path, folder: &Path) -> io::Result<()> {
    let partial = folder.with_extension("copying");
    let mut last = Ok(());
    for again in 0..TRIES {
        if again > 0 {
            thread::sleep(BETWEEN);
        }
        let _ = fs::remove_dir_all(&partial);
        last = copy_once(usual, &partial);
        if last.is_ok() {
            fs::create_dir_all(&partial)?;
            return fs::rename(&partial, folder);
        }
    }
    let _ = fs::remove_dir_all(&partial);
    last
}

fn copy_once(usual: &Path, partial: &Path) -> io::Result<()> {
    let before = files_of(usual)?;
    for (file, ..) in &before {
        let target = partial.join(file);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(usual.join(file), target)?;
    }
    // (files that go together, written meanwhile: what was copied may be neither one state nor the other)
    if files_of(usual)? != before { Err(io::Error::other("it was being written")) } else { Ok(()) }
}

/// The files of a profile's stores, by their path in it, with their size and date.
fn files_of(profile: &Path) -> io::Result<Vec<(PathBuf, u64, Option<SystemTime>)>> {
    let mut found = Vec::new();
    let mut folders: Vec<PathBuf> = STORES.iter().map(PathBuf::from).collect();
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(profile.join(&folder)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = entry?;
            let path = folder.join(entry.file_name());
            let kind = entry.file_type()?;
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() && entry.file_name() != "LOCK" {
                // (LOCK is held by the store's owner, and says nothing)
                let about = fs::metadata(entry.path())?;
                found.push((path, about.len(), about.modified().ok()));
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Whether a folder is on another computer.
#[cfg(windows)]
fn far(folder: &Path) -> bool {
    use std::path::{Component, Prefix};
    const REMOTE: u32 = 4;
    match folder.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
                // SAFETY: a plain Win32 call, given a NUL-terminated UTF-16 string that outlives it
                (unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) }) == REMOTE
            }
            _ => false,
        },
        _ => false,
    }
}

#[cfg(not(windows))]
fn far(_folder: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("armarius-profile-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (usual, data) = (base.join("usual"), base.join("data"));
        for store in STORES {
            fs::create_dir_all(usual.join(store).join("deep")).unwrap();
            fs::write(usual.join(store).join("deep/000003.log"), b"a look").unwrap();
            fs::write(usual.join(store).join("LOCK"), b"").unwrap();
        }
        fs::write(usual.join("settings.json"), b"not the window's").unwrap();
        fs::create_dir_all(usual.join("EBWebView/Default/Cache")).unwrap();
        fs::write(usual.join("EBWebView/Default/Cache/data_0"), b"a cache").unwrap();
        fs::create_dir_all(&data).unwrap();
        (base, usual, data)
    }

    #[test]
    fn the_look_already_set_is_copied_the_first_time_and_no_other() {
        let (base, usual, data) = folders("first");
        let before = files_of(&usual).unwrap();
        let folder = of(&data, &usual).unwrap();
        assert_eq!(folder, whole(&data).join("window"));
        let look = |profile: &Path| fs::read(profile.join(STORES[0]).join("deep/000003.log")).unwrap();
        for store in STORES {
            assert_eq!(fs::read(folder.join(store).join("deep/000003.log")).unwrap(), b"a look");
            assert!(!folder.join(store).join("LOCK").exists());
        }
        // the two stores and nothing else: no cache, no file of the usual data folder
        assert!(!folder.join("settings.json").exists() && !folder.join("EBWebView/Default/Cache").exists());
        assert!(!data.join("window.copying").exists());
        assert_eq!(files_of(&usual).unwrap(), before, "the usual place is only read");

        // from then on each has its own
        fs::write(usual.join(STORES[0]).join("deep/000003.log"), b"another").unwrap();
        assert_eq!(of(&data, &usual).unwrap(), folder);
        assert_eq!(look(&folder), b"a look");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_profile_there_already_or_no_usual_one_is_nothing_to_copy() {
        let (base, usual, data) = folders("none");
        // an empty folder made by hand: a look that is nobody's, as the trials want it
        fs::create_dir_all(data.join("window")).unwrap();
        let folder = of(&data, &usual).unwrap();
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);

        // a data folder that is not there yet, and an Armarius never opened before
        let folder = of(&base.join("new/data"), &base.join("nowhere")).unwrap();
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);

        // a copy cut short by the computer turned off is begun again
        let cut = base.join("cut");
        fs::create_dir_all(cut.join("window.copying/half")).unwrap();
        let folder = of(&cut, &usual).unwrap();
        assert!(!folder.join("half").exists() && folder.join(STORES[0]).is_dir() && !cut.join("window.copying").exists());

        // a data folder that takes none: the usual place, as before
        fs::write(base.join("a file"), b"").unwrap();
        assert_eq!(of(&base.join("a file"), &usual), None);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    #[cfg(windows)]
    fn a_folder_of_another_computer_does_not_hold_the_profile() {
        assert!(far(Path::new(r"\\server\share\data")) && far(Path::new(r"\\?\UNC\server\share\data")));
        assert!(!far(&std::env::temp_dir()));
    }
}
