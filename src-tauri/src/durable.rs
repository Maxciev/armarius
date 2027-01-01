//! Writing a file so that a power cut leaves either the file as it was or the whole new one.
//!
//! The bytes go to a file beside the target (`book.json.<writer>.part`), they are forced out of
//! the system's memory onto the disk, and only then does the file take its name. Without the second
//! step the name can reach the disk before the bytes do, and a cut in between leaves a file of the
//! right name and size with nothing in it.
//!
//! What cannot be checked from here is said plainly: a disk that answers "written" while the
//! bytes are still in its own cache is believed.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// What every file being written ends with: a file of that name found later was left by a cut.
pub const PART: &str = ".part";

/// `book.json` → `book.json.<writer>.part`: the name of a file being written. Each writer has a
/// name of its own (this program's process and a count), so that two writers of one file never
/// write into the same file, nor take away each other's.
pub fn tmp_path(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".{}-{}{PART}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    path.with_file_name(name)
}

/// Forces what was written to a file onto the disk.
///
/// A disk that has no such request (some network and virtual disks) is not a failure: what was
/// written there is as safe as that disk makes anything.
pub fn sync(file: &File) -> io::Result<()> {
    match file.sync_all() {
        Err(e) if no_such_request(&e) => Ok(()),
        outcome => outcome,
    }
}

fn no_such_request(e: &io::Error) -> bool {
    // Windows' ERROR_INVALID_FUNCTION has no kind of its own
    matches!(e.kind(), io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput) || (cfg!(windows) && e.raw_os_error() == Some(1))
}

/// Writes `bytes` to `path`: on the disk first, under its name afterwards. A failure leaves the
/// file that was there untouched, and no `.part` file behind.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_unless_changed(path, bytes, || true).map(|_| ())
}

/// `write`, with a last look: once the bytes are on the disk and just before they take the name,
/// `still` is asked whether the file there is still the one the writer read. When it is not,
/// nothing is written and false is returned. (Between that look and the new name there is still
/// a moment in which another program can write: no file system offers more to a program.)
pub fn write_unless_changed(path: &Path, bytes: &[u8], still: impl FnOnce() -> bool) -> io::Result<bool> {
    let tmp = tmp_path(path);
    let outcome = (|| {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        sync(&file)?;
        drop(file);
        if !still() {
            return Ok(false);
        }
        rename(&tmp, path).map(|()| true)
    })();
    if !matches!(outcome, Ok(true)) {
        let _ = fs::remove_file(&tmp);
    }
    outcome
}

/// Gives a file that is complete on the disk its name, replacing the file that had it, and asks
/// that the new name reach the disk too.
#[cfg(windows)]
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW};

    let wide = |path: &Path| -> Option<Vec<u16>> {
        let units: Vec<u16> = path.as_os_str().encode_wide().collect();
        // a name is cut at its first zero by the system: such a path is left to `fs::rename`, which refuses it
        (!units.contains(&0)).then(|| units.into_iter().chain(Some(0)).collect())
    };
    let refused = match (wide(from), wide(to)) {
        (Some(from_w), Some(to_w)) => {
            // SAFETY: both are zero-terminated UTF-16 strings that outlive the call
            if unsafe { MoveFileExW(from_w.as_ptr(), to_w.as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) } != 0 {
                return Ok(());
            }
            io::Error::last_os_error()
        }
        _ => io::Error::new(io::ErrorKind::InvalidInput, "a zero in the name"),
    };
    // the standard library's way copes with more (a very long path, a target another program
    // holds open); it gives the name without waiting for the disk, and the journal of faults says so
    fs::rename(from, to)?;
    crate::faults::note("rename", &format!("given its name without waiting for the disk, the system's way having refused ({refused}): {} to {}", from.display(), to.display()));
    Ok(())
}

/// Gives a file that is complete on the disk its name, replacing the file that had it, and asks
/// that the new name reach the disk too.
#[cfg(not(windows))]
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)?;
    if to.ends_with(".armarius/fields.json") {
        crate::folder::fields::trace("named");
    }
    // the name is kept in the folder, which is written out in its turn; a folder that cannot be
    // opened for that (some network disks) is left to the system
    if let Some(folder) = to.parent() {
        let _ = File::open(folder).and_then(|folder| folder.sync_all());
    }
    Ok(())
}

/// The pauses between two tries at a folder's name, in milliseconds: a third of a second in all.
const PAUSES: [u64; 6] = [5, 10, 20, 40, 80, 160];

/// Whether the system refused because something has the file, or one in the folder, open (Windows:
/// 5, access denied; 32, used by another process; 33, part of it locked).
pub fn in_use(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::PermissionDenied || matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Gives a folder (or a file) another name or place. Windows refuses while any file in it is open, were it only read,
/// and what reads one mostly has it for a moment (a cover for its thumbnail, an antivirus): with
/// `wait`, the name is asked for again a few times before the refusal is taken for an answer.
pub fn rename_folder(from: &Path, to: &Path, wait: bool) -> io::Result<()> {
    asked_again(wait, || fs::rename(from, to))
}

/// `rename`, asked for again as `rename_folder` is: a file open elsewhere, on Windows, mostly is for
/// a moment. What has the name `to` by then (a sync tool brought it meanwhile) is not replaced.
pub fn rename_waiting(from: &Path, to: &Path, wait: bool) -> io::Result<()> {
    let lower = |path: &Path| path.to_string_lossy().to_lowercase();
    asked_again(wait, || if to.exists() && lower(from) != lower(to) { Err(io::ErrorKind::AlreadyExists.into()) } else { rename(from, to) })
}

fn asked_again(wait: bool, rename: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let mut pauses = PAUSES.iter().filter(|_| cfg!(windows) && wait);
    loop {
        match rename() {
            Err(error) if in_use(&error) => match pauses.next() {
                Some(pause) => std::thread::sleep(std::time::Duration::from_millis(*pause)),
                None => return Err(error),
            },
            outcome => return outcome,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("armarius-durable-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    #[test]
    fn writes_a_new_file_and_replaces_one() {
        let dir = folder("write");
        let path = dir.join("book.json");
        write(&path, b"first").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first");
        write(&path, b"second, and longer").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second, and longer");
        // a shorter text leaves nothing of the longer one
        write(&path, b"3").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"3");
        assert_eq!(names(&dir), ["book.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_write_that_fails_changes_nothing() {
        let dir = folder("fail");
        // no such folder: the file cannot even be started
        assert!(write(&dir.join("missing/book.json"), b"x").is_err());
        // a folder has the name: the bytes are written, then the name is refused
        let path = dir.join("book.json");
        fs::create_dir_all(path.join("inside")).unwrap();
        assert!(write(&path, b"x").is_err());
        assert!(path.join("inside").is_dir());
        assert_eq!(names(&dir), ["book.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_writer_has_its_own_part_and_a_changed_file_is_left_alone() {
        let dir = folder("unless");
        let path = dir.join("book.json");
        let (a, b) = (tmp_path(&path), tmp_path(&path));
        assert_ne!(a, b);
        assert!(a.to_string_lossy().ends_with(PART) && b.to_string_lossy().ends_with(PART));
        write(&path, b"read").unwrap();
        // another program wrote in the meantime: the file it wrote stays
        assert!(!write_unless_changed(&path, b"mine", || fs::read(&path).unwrap() == b"other").unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"read");
        assert!(write_unless_changed(&path, b"mine", || fs::read(&path).unwrap() == b"read").unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"mine");
        assert_eq!(names(&dir), ["book.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_replaces_the_file_that_had_the_name() {
        let dir = folder("rename");
        let (from, to) = (dir.join("a.part"), dir.join("a"));
        fs::write(&to, b"old").unwrap();
        fs::write(&from, b"new").unwrap();
        rename(&from, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"new");
        assert_eq!(names(&dir), ["a"]);
        // a name the system's short form cannot hold (long, and not in Latin letters)
        // (Linux holds a name to 255 bytes, three for each of these letters, the part's end counted;
        // Windows and macOS to 255 characters)
        let long = dir.join(format!("{}.epub", "日本語の本".repeat(if cfg!(target_os = "linux") { 14 } else { 30 })));
        write(&long, b"book").unwrap();
        assert_eq!(fs::read(&long).unwrap(), b"book");
        assert!(rename(&dir.join("absent.part"), &to).is_err());
        assert_eq!(fs::read(&to).unwrap(), b"new");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A path longer than the system's own way of renaming takes (260 characters, for a program
    /// that has not said it knows longer ones): the plain rename gives the name, and the journal
    /// of faults says that it did, and why.
    #[cfg(windows)]
    #[test]
    fn a_rename_that_falls_back_says_so_in_the_journal_of_faults() {
        let turn = crate::faults::tests::journal_in("rename");
        let mut deep = turn.data.join("library");
        while deep.as_os_str().len() < 280 {
            deep = deep.join("a folder with a long name");
        }
        // (the folder is made the standard library's way, which knows long paths)
        fs::create_dir_all(&deep).unwrap();
        let (from, to) = (deep.join("book.epub.part"), deep.join("book.epub"));
        fs::write(&from, b"book").unwrap();
        rename(&from, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"book");
        let journal = crate::faults::read(&turn.data);
        let line = journal.lines().find(|l| l.contains(" rename: ") && l.contains(": <data>")).expect("the fallback is in the journal");
        assert!(line.contains(" rename: given its name without waiting for the disk, the system's way having refused ("), "{line}");
    }

    #[test]
    fn a_name_taken_meanwhile_is_not_replaced() {
        let dir = folder("taken");
        let [from, to] = ["old.epub", "new.epub"].map(|name| dir.join(name));
        fs::write(&from, "mine").unwrap();
        fs::write(&to, "brought").unwrap();
        assert!(rename_waiting(&from, &to, true).is_err());
        assert_eq!([&from, &to].map(|path| fs::read_to_string(path).unwrap()), ["mine", "brought"]);
        fs::remove_file(&to).unwrap();
        rename_waiting(&from, &to, true).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "mine");
        fs::remove_dir_all(&dir).unwrap();
    }
}
