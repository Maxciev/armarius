//! calibre's converter, downloaded for Librarian when the user asks and has no calibre.
//!
//! What is downloaded is calibre's own portable installer, from calibre's site, checked against
//! the SHA-512 calibre publishes for it (written here). It is unpacked into Librarian's data
//! folder, then everything the converter does not use is taken away: the grammar checker of
//! calibre's editor, its web engine (used to show books and to write PDF), speech, video, the
//! translations of its windows… About 270 MB stay on the disk instead of 930 MB for calibre
//! installed. calibre is free software under the GPL v3, as Librarian is.
//!
//! Only on Windows for now: on macOS and Linux, Librarian finds calibre where the user installed
//! it (see `docs/CONVERSION.md`).

use crate::error::{AppError, AppResult};
use serde::Serialize;
use sha2::{Digest, Sha512};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const ENGINES_DIR: &str = "engines";
/// Unpacking takes a minute or two; past this, something is wrong.
const UNPACK_LIMIT: Duration = Duration::from_secs(15 * 60);

/// calibre for one kind of computer, as calibre publishes it.
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: &'static str,
    #[serde(skip)]
    pub url: &'static str,
    #[serde(skip)]
    pub sha512: &'static str,
    /// What the download weighs.
    pub bytes: u64,
    /// What stays on the disk once unpacked and lightened.
    pub kept_bytes: u64,
}

// https://calibre-ebook.com/download_portable, SHA-512 from https://calibre-ebook.com/signatures/
static WINDOWS: Release = Release {
    version: "9.19.0",
    url: "https://download.calibre-ebook.com/9.19.0/calibre-portable-installer-9.19.0.exe",
    sha512: "77a642ab75e7ec486f2e0cf4706f62f86a51c18c01e747876d49cf9af6abd3a6e6589591aab2308d14c7d4764cb1c89a6815e603c053d4f94195ee7593f83651",
    bytes: 259_843_848,
    kept_bytes: 282_000_000,
};

/// The converter Librarian can download for this computer; None where it only finds the user's.
pub fn release() -> Option<&'static Release> {
    cfg!(all(target_os = "windows", target_arch = "x86_64")).then_some(&WINDOWS)
}

fn home(data: &Path, release: &Release) -> PathBuf {
    data.join(ENGINES_DIR).join(format!("calibre-{}", release.version))
}

/// Librarian's own converter, if it was downloaded: the program, and the folder for its settings.
pub fn own(data: &Path) -> Option<(PathBuf, PathBuf)> {
    found_in(&home(data, release()?))
}

fn found_in(home: &Path) -> Option<(PathBuf, PathBuf)> {
    let program = home.join("Calibre").join(if cfg!(windows) { "ebook-convert.exe" } else { "ebook-convert" });
    program.is_file().then(|| (program, home.join("settings")))
}

/// What the converter never uses, under calibre's folder: `*` ends a name's beginning.
const NOT_NEEDED: &[&str] = &[
    // the web engine: showing books, writing PDF
    "app/bin/Qt6WebEngineCore.dll",
    "app/bin/Qt6WebEngineWidgets.dll",
    "app/bin/QtWebEngineProcess.exe",
    "app/bin/Qt6WebChannel.dll",
    "app/bin/pyqt6.QtWebEngine*",
    "app/resources/qtwebengine_*",
    "app/resources/icudtl.dat",
    "app/translations",
    // the editor's grammar checker and spelling dictionaries
    "app/resources/langtool",
    "app/resources/dictionaries",
    // reading aloud, video, sound
    "app/bin/onnxruntime.dll",
    "app/bin/DirectML.dll",
    "app/bin/avcodec*",
    "app/bin/avdevice*",
    "app/bin/avfilter*",
    "app/bin/avformat*",
    "app/bin/avutil*",
    "app/bin/swresample*",
    "app/bin/swscale*",
    "app/bin/Qt6Multimedia*",
    "app/bin/Qt6SpatialAudio.dll",
    "app/bin/Qt6TextToSpeech.dll",
    "app/bin/pyqt6.QtMultimedia*",
    "app/bin/pyqt6.QtTextToSpeech*",
    "app/share/espeak-ng-data",
    // windows drawn with Qt Quick, OpenGL drawn without a graphics card
    "app/bin/Qt6Quick*",
    "app/bin/Qt6Qml*",
    "app/bin/pyqt6.QtQuick*",
    "app/bin/pyqt6.QtQml*",
    "app/bin/Qt6Positioning.dll",
    "app/bin/Qt6Sensors.dll",
    "app/bin/opengl32sw.dll",
    "app/bin/d3dcompiler_47.dll",
    // the library's server, news downloads, the viewer, the windows' icons and languages
    "app/resources/content-server",
    "app/resources/builtin_recipes.zip",
    "app/resources/viewer.js",
    "app/resources/mathjax",
    "app/resources/icons.rcc",
    "app/resources/localization/locales.zip",
    // calibre's own library and settings, made by the portable installer
    "../Calibre Library",
    "../Calibre Settings",
];

/// Takes away from calibre's folder what the converter never uses.
pub fn lighten(calibre: &Path) -> AppResult<()> {
    for pattern in NOT_NEEDED {
        let (dir, name) = pattern.rsplit_once('/').unwrap_or(("", pattern));
        let dir = calibre.join(dir);
        let matches: Vec<PathBuf> = match name.strip_suffix('*') {
            Some(start) => fs::read_dir(&dir).map(|entries| entries.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(start)).map(|e| e.path()).collect()).unwrap_or_default(),
            None => vec![dir.join(name)],
        };
        for path in matches {
            if path.is_dir() {
                fs::remove_dir_all(&path)?;
            } else if path.is_file() {
                fs::remove_file(&path)?;
            }
        }
    }
    Ok(())
}

fn sha512_of(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha512::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Brings the installer to a file. Told how far it is (bytes done, bytes in all).
pub type Fetch<'a> = &'a dyn Fn(&Release, &Path, &AtomicBool, &dyn Fn(u64, u64)) -> AppResult<()>;
/// Unpacks the installer at the first path into the folder at the second.
pub type Unpack<'a> = &'a dyn Fn(&Path, &Path, &AtomicBool) -> AppResult<()>;

/// Downloads calibre's portable installer from calibre's site.
pub fn fetch(release: &Release, target: &Path, cancel: &AtomicBool, progress: &dyn Fn(u64, u64)) -> AppResult<()> {
    crate::folder::enhance::fetch_to(release.url, release.bytes, target, "convertDownloadFailed", cancel, progress)
}

/// Runs calibre's portable installer, which unpacks calibre into `target/Calibre Portable` when
/// given a folder (it asks nothing then).
pub fn unpack(installer: &Path, target: &Path, cancel: &AtomicBool) -> AppResult<()> {
    let failed = |e: &dyn std::fmt::Display| AppError::new("convertDownloadCorrupt", e);
    let mut child = Command::new(installer).arg(target).spawn().map_err(|e| failed(&e))?;
    let started = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) || started.elapsed() > UNPACK_LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if cancel.load(Ordering::Relaxed) { AppError::new("cancelled", "") } else { failed(&"the installer did not finish") });
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(failed(&format!("the installer stopped ({status})"))),
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(e) => return Err(failed(&e)),
        }
    }
}

/// Downloads calibre, checks that it is the file calibre published, unpacks and lightens it in
/// Librarian's data folder. Nothing is kept of a download that failed, was stopped, or is not the
/// file expected. Returns the program and its settings folder.
pub fn install(data: &Path, release: &Release, fetch: Fetch, unpack: Unpack, cancel: &AtomicBool, progress: &dyn Fn(u64, u64)) -> AppResult<(PathBuf, PathBuf)> {
    let engines = data.join(ENGINES_DIR);
    let work = engines.join(format!("calibre-{}.part", release.version));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(work.join("unpacked"))?;
    let outcome = (|| -> AppResult<()> {
        let installer = work.join("calibre-portable-installer.exe");
        fetch(release, &installer, cancel, progress)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(AppError::new("cancelled", ""));
        }
        if sha512_of(&installer)? != release.sha512 {
            return Err(AppError::new("convertDownloadCorrupt", release.url));
        }
        unpack(&installer, &work.join("unpacked"), cancel)?;
        let calibre = work.join("unpacked").join("Calibre Portable").join("Calibre");
        if !calibre.join("ebook-convert.exe").is_file() && !calibre.join("ebook-convert").is_file() {
            return Err(AppError::new("convertDownloadCorrupt", "ebook-convert is not in the installer"));
        }
        lighten(&calibre)?;
        let home = home(data, release);
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("settings"))?;
        fs::rename(&calibre, home.join("Calibre"))?;
        Ok(())
    })();
    let _ = fs::remove_dir_all(&work);
    outcome?;
    found_in(&home(data, release)).ok_or_else(|| AppError::new("convertDownloadCorrupt", release.url))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_release(sha512: String) -> Release {
        Release { version: "0.0.1", url: "https://example.org/calibre.exe", sha512: sha512.leak(), bytes: 5, kept_bytes: 1 }
    }

    /// A pretend installer: a calibre folder with a converter, what it needs and what it does not.
    fn fake_unpack(_: &Path, target: &Path, _: &AtomicBool) -> AppResult<()> {
        let calibre = target.join("Calibre Portable").join("Calibre");
        for file in ["ebook-convert.exe", "app/bin/python314.dll", "app/bin/Qt6Core.dll", "app/bin/Qt6WebEngineCore.dll", "app/bin/avcodec-61.dll", "app/bin/avif.dll", "app/resources/langtool/lt.jar", "app/resources/localization/iso639.calibre_msgpack", "app/resources/localization/locales.zip"] {
            let path = calibre.join(file);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, b"x")?;
        }
        fs::create_dir_all(target.join("Calibre Portable").join("Calibre Library"))?;
        Ok(())
    }

    #[test]
    fn installs_a_lighter_calibre_only_when_it_is_the_file_published() {
        let data = std::env::temp_dir().join(format!("librarian-calibre-download-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        fs::create_dir_all(&data).unwrap();
        let bytes = b"hello";
        let fetch = |_: &Release, target: &Path, _: &AtomicBool, progress: &dyn Fn(u64, u64)| -> AppResult<()> {
            progress(5, 5);
            fs::write(target, bytes)?;
            Ok(())
        };
        let digest: String = Sha512::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();

        // not the file published: nothing is kept
        let wrong = test_release("0".repeat(128));
        let error = install(&data, &wrong, &fetch, &fake_unpack, &AtomicBool::new(false), &|_, _| {}).unwrap_err();
        assert_eq!(error.code, "convertDownloadCorrupt");
        assert_eq!(fs::read_dir(data.join(ENGINES_DIR)).unwrap().count(), 0);

        let right = test_release(digest);
        install(&data, &right, &fetch, &fake_unpack, &AtomicBool::new(false), &|_, _| {}).unwrap();
        let calibre = home(&data, &right).join("Calibre");
        assert!(calibre.join("ebook-convert.exe").is_file());
        assert!(calibre.join("app/bin/Qt6Core.dll").is_file());
        assert!(calibre.join("app/bin/avif.dll").is_file(), "pictures in AVIF are still read");
        assert!(calibre.join("app/resources/localization/iso639.calibre_msgpack").is_file());
        assert!(!calibre.join("app/bin/Qt6WebEngineCore.dll").exists());
        assert!(!calibre.join("app/bin/avcodec-61.dll").exists());
        assert!(!calibre.join("app/resources/langtool").exists());
        assert!(!calibre.join("app/resources/localization/locales.zip").exists());
        assert!(home(&data, &right).join("settings").is_dir());
        // the installer's leftovers are gone
        assert_eq!(fs::read_dir(data.join(ENGINES_DIR)).unwrap().count(), 1);

        // stopped: nothing changes
        let stop = AtomicBool::new(true);
        let fresh = data.join("other");
        assert_eq!(install(&fresh, &right, &fetch, &fake_unpack, &stop, &|_, _| {}).unwrap_err().code, "cancelled");
        assert!(!fresh.join(ENGINES_DIR).join("calibre-0.0.1").exists());
        fs::remove_dir_all(&data).unwrap();
    }
}
