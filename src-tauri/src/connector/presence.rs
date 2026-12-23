//! Whether an Armarius is open, and whether it is on this data folder: known without asking it
//! anything, nor bringing its window forward. The relay looks when it finds no door. The system
//! knows one Armarius by the application's name, whatever its data folder: another one started
//! beside it only shows the window that is there, and ends.
//!
//! What says so ends with the program, however it ends: on Windows two names given by the system
//! (mutexes, of this session of the user's), elsewhere a file held locked in the user's own folder.

use super::door::mark;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub use system::{Here, here, who};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Who {
    Nobody,
    OnThisFolder,
    /// On another data folder, or on this one written another way that is not known for it.
    OnAnother,
}

/// Says it to the very end of the program, which the system tells: one started before that would
/// find this one still there. One started again (an update) says it once the one before is gone.
pub fn say(identifier: String, data: PathBuf) {
    std::thread::spawn(move || {
        let until = Instant::now() + GONE_IN;
        loop {
            match here(&identifier, &data) {
                Ok(here) => return std::mem::forget(here),
                Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(100)),
                Err(error) => return crate::faults::note("connector", &format!("that Armarius is open could not be said: {error}")),
            }
        }
    });
}

/// How long the one before has to be gone.
const GONE_IN: Duration = Duration::from_secs(20);

#[cfg(windows)]
mod system {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, GetLastError, HANDLE};
    use windows_sys::Win32::System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};

    /// Said for as long as this is held.
    pub struct Here(Vec<HANDLE>);

    // SAFETY: handles of the process, that are only closed
    unsafe impl Send for Here {}
    // SAFETY: as above
    unsafe impl Sync for Here {}

    impl Drop for Here {
        fn drop(&mut self) {
            for handle in &self.0 {
                // SAFETY: made below, and closed once
                unsafe { CloseHandle(*handle) };
            }
        }
    }

    /// The name of any Armarius of this identifier, then of one on this folder.
    fn names(identifier: &str, data: &Path) -> [Vec<u16>; 2] {
        let any = format!(r"Local\{identifier}-is-open");
        let this = format!("{any}-{}", mark(data));
        [any, this].map(|name| name.encode_utf16().chain([0]).collect())
    }

    pub fn here(identifier: &str, data: &Path) -> io::Result<Here> {
        let mut held = Here(Vec::new());
        // (the folder first: whoever sees the other name then finds this one)
        for name in names(identifier, data).into_iter().rev() {
            // SAFETY: a string ended by a zero; the handle is closed when `Here` is dropped
            let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            held.0.push(handle);
        }
        Ok(held)
    }

    pub fn who(identifier: &str, data: &Path) -> Who {
        let said = |name: &[u16]| {
            // SAFETY: a string ended by a zero; the handle is closed at once
            unsafe {
                let handle = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
                // (one that may not be opened is there: an Armarius started as the computer's administrator)
                if handle.is_null() { GetLastError() != ERROR_FILE_NOT_FOUND } else { CloseHandle(handle) != 0 }
            }
        };
        let [any, this] = names(identifier, data);
        // (in this order: one that says it between the two looks is not taken for another)
        match said(&any) {
            false => Who::Nobody,
            true if said(&this) => Who::OnThisFolder,
            true => Who::OnAnother,
        }
    }
}

#[cfg(unix)]
mod system {
    use super::*;
    use crate::connector::door::own_folder;
    use std::fs::{File, OpenOptions, TryLockError};

    /// Said for as long as this is held.
    pub struct Here {
        _locked: File,
        file: PathBuf,
    }

    impl Drop for Here {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.file);
        }
    }

    const END: &str = ".open";

    pub fn here(identifier: &str, data: &Path) -> io::Result<Here> {
        let file = own_folder()?.join(format!("{identifier}-{}{END}", mark(data)));
        let locked = OpenOptions::new().create(true).truncate(false).write(true).open(&file)?;
        locked.try_lock().map_err(io::Error::from)?;
        Ok(Here { _locked: locked, file })
    }

    pub fn who(identifier: &str, data: &Path) -> Who {
        let held = |file: &Path| File::open(file).is_ok_and(|file| matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock)));
        let Ok(folder) = own_folder() else { return Who::Nobody };
        let (start, this) = (format!("{identifier}-"), format!("{identifier}-{}{END}", mark(data)));
        if held(&folder.join(&this)) {
            return Who::OnThisFolder;
        }
        // (a file left by an Armarius cut short is locked by nobody)
        let others = std::fs::read_dir(folder).into_iter().flatten().flatten();
        // (this one is left out: it may have been said since the look above)
        // (the mark after the name is of 32 letters: `app.armarius-…` is not `app.armarius-trial-…`)
        let of_ours = |name: &str| name.starts_with(&start) && name.len() == this.len() && name.ends_with(END) && name != this;
        let open = others.filter(|other| other.file_name().to_str().is_some_and(of_ours)).any(|other| held(&other.path()));
        if open { Who::OnAnother } else { Who::Nobody }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_that_is_open_is_known_and_so_is_its_folder() {
        let identifier = format!("app.armarius.presence{}", std::process::id());
        let (one, other) = (std::env::temp_dir().join("presence-one"), std::env::temp_dir().join("presence-other"));
        assert_eq!(who(&identifier, &one), Who::Nobody);
        let open = here(&identifier, &one).unwrap();
        assert_eq!((who(&identifier, &one), who(&identifier, &one.join("")), who(&identifier, &other)), (Who::OnThisFolder, Who::OnThisFolder, Who::OnAnother));
        // (a trial's build is another application)
        assert_eq!(who(&format!("{identifier}-trial"), &one), Who::Nobody);
        assert_eq!(who(identifier.trim_end_matches(|c: char| c.is_ascii_digit()), &one), Who::Nobody);
        drop(open);
        assert_eq!((who(&identifier, &one), who(&identifier, &other)), (Who::Nobody, Who::Nobody));
        // one that opens on this folder is not taken for one on another, whenever it is looked at
        for _ in 0..500 {
            std::thread::scope(|scope| {
                // (elsewhere than on Windows, a look may hold the file for a moment)
                let opening = scope.spawn(|| {
                    loop {
                        if let Ok(open) = here(&identifier, &one) {
                            return open;
                        }
                    }
                });
                loop {
                    match who(&identifier, &one) {
                        Who::Nobody => {}
                        seen => break assert_eq!(seen, Who::OnThisFolder),
                    }
                }
                drop(opening.join().unwrap());
            });
        }
        // one started again while the one before is still there: it is said once that one is gone
        let before = here(&identifier, &one).unwrap();
        say(identifier.clone(), one.clone());
        std::thread::sleep(Duration::from_millis(300));
        drop(before);
        let until = Instant::now() + Duration::from_secs(5);
        while who(&identifier, &one) != Who::OnThisFolder {
            assert!(Instant::now() < until, "it was never said");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
