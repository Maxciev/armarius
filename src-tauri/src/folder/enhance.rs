//! "Sharper cover": a small cover enlarged four times by Real-ESRGAN, then brought down to a
//! useful size, as the reference script `enhance.py` does.
//!
//! The model is the compact one of the engine's release (`realesr-animevideov3`, 1.2 MB), not
//! the large `realesrgan-x4plus` (32 MB) that `enhance.py` uses. Compared blind on 14 small
//! covers of a real library (2026-11-28), at the size they are seen at, the compact one was
//! preferred 10 times out of 14; it is 3 to 10 times faster (1.2 s a cover on an NVIDIA card,
//! 1 s on an AMD Radeon 890M, against 4 s and 10.6 s) and keeps 7.5 MB on disk instead of 39.
//!
//! The engine ships with Armarius where it can (`ncnn.rs`): the ncnn library beside the program
//! and the model built in, run by Armarius itself in a separate process, on the graphics card when
//! there is one it can use and on the processor otherwise. Nothing is downloaded.
//!
//! Where Armarius was built without it, the engine is the program `realesrgan-ncnn-vulkan` (MIT
//! licence; its model and the ncnn library it is built on are under the BSD 3-Clause licence),
//! downloaded once from its authors' release page when the user agrees, checked against the
//! SHA-256 written here, and kept in Armarius's data folder (only the program and the one model:
//! the rest of the archive is not kept). It needs a graphics card it can use, through Vulkan.
//!
//! Either way the engine runs on this computer, on a copy of the cover: no image is sent online.
//!
//! A cover that came as a page (the cover and, around it, the white of the page) first loses that
//! white, and one made wider or taller with two bands, white or black, loses them (`margins.rs`):
//! what is measured, enlarged and kept is the cover alone.
//!
//! Like every change to a cover, the earlier one first goes to the book's `history/` folder, so
//! "Undo the last change" brings it back.

use super::apply::{save_spare, write_cover};
use super::card::{self, COVER_FILE, Card, Open};
use super::create::hash_file;
use super::index;
use super::margins;
use super::ncnn;
use crate::calibre::Book;
use crate::convert::bounds;
use crate::error::{AppError, AppResult};
use crate::net::{self, Client, Failure, Reply, Retry, USER_AGENT};
use crate::sorting::evidence::CoverSize;
use crate::sorting::{Cover, Message};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageFormat, RgbImage};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

/// A cover is worth enlarging when it is smaller than this in both directions: below what the
/// review of covers calls high definition.
pub const SMALL_BELOW: u32 = crate::sorting::MIN_H;
/// Below this, a cover large in pixels holds the detail of a small one: it was enlarged before it
/// got here, by its publisher or the site it comes from (see `fine_detail`). Measured on covers:
/// enlarged four times, 0.2 to 0.5; twice, 0.5 to 1.2; in high definition, 1.4 and above
/// (examples/fine_detail.rs measures any image).
pub const BLURRY_BELOW: f32 = 1.2;
/// The result is brought down to fit in this (what calibre and the e-readers make use of).
pub const MAX_HEIGHT: u32 = 2200;
pub const MAX_WIDTH: u32 = 1650;
const SCALE: u32 = 4;
/// The model, as the engine names it: with `-s 4`, it reads `models/realesr-animevideov3-x4.*`.
const MODEL: &str = "realesr-animevideov3";
const ENGINES_DIR: &str = "engines";
/// The folder of the engine in Armarius's data folder: its name says which release it is.
const ENGINE_DIR: &str = "realesrgan-20220424";
/// A cover takes seconds on a graphics card; past this, something is wrong.
const TIME_LIMIT: Duration = Duration::from_secs(15 * 60);

// ---------------------------------------------------------------- The engine

/// The engine for one kind of computer, as its authors publish it.
#[derive(Debug)]
pub struct Release {
    pub url: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
    /// The program's name in the archive.
    pub program: &'static str,
    /// What the program needs next to it, besides its model.
    pub beside: &'static [&'static str],
}

// https://github.com/xinntao/Real-ESRGAN/releases/tag/v0.2.5.0
static WINDOWS: Release = Release {
    url: "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-windows.zip",
    sha256: "abc02804e17982a3be33675e4d471e91ea374e65b70167abc09e31acb412802d",
    bytes: 45_474_481,
    program: "realesrgan-ncnn-vulkan.exe",
    beside: &["vcomp140.dll"],
};
static MACOS: Release = Release {
    url: "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-macos.zip",
    sha256: "e0ad05580abfeb25f8d8fb55aaf7bedf552c375b5b4d9bd3c8d59764d2cc333a",
    bytes: 51_817_124,
    program: "realesrgan-ncnn-vulkan",
    beside: &[],
};
static LINUX: Release = Release {
    url: "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-ubuntu.zip",
    sha256: "e5aa6eb131234b87c0c51f82b89390f5e3e642b7b70f2b9bbe95b6a285a40c96",
    bytes: 46_931_474,
    program: "realesrgan-ncnn-vulkan",
    beside: &[],
};

/// The engine for this computer; None where its authors publish none.
pub fn release() -> Option<&'static Release> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some(&WINDOWS)
    } else if cfg!(target_os = "macos") {
        Some(&MACOS)
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(&LINUX)
    } else {
        None
    }
}

/// The engine, once on this computer.
#[derive(Debug, Clone, PartialEq)]
pub enum Engine {
    /// ncnn, shipped with Armarius, which runs it in a separate process of its own.
    Bundled { library: PathBuf },
    /// `realesrgan-ncnn-vulkan`, downloaded.
    Program { program: PathBuf, models: PathBuf },
}

fn model_files() -> [String; 2] {
    [format!("models/{MODEL}-x{SCALE}.param"), format!("models/{MODEL}-x{SCALE}.bin")]
}

/// The engine downloaded earlier, if all of it is there. (An engine kept before the model changed
/// is not complete: downloading it again replaces it, and the old model goes with it.)
pub fn installed(data: &Path, release: &Release) -> Option<Engine> {
    let dir = data.join(ENGINES_DIR).join(ENGINE_DIR);
    let complete = dir.join(release.program).is_file() && release.beside.iter().all(|f| dir.join(f).is_file()) && model_files().iter().all(|f| dir.join(f).is_file());
    complete.then(|| Engine::Program { program: dir.join(release.program), models: dir.join("models") })
}

/// Brings the engine's archive to a file. Told how far it is (bytes done, bytes in all).
pub type Download<'a> = &'a dyn Fn(&Release, &Path, &AtomicBool, &dyn Fn(u64, u64)) -> AppResult<()>;

fn cancelled() -> AppError {
    AppError::new("cancelled", "")
}

/// Downloads the engine's archive from its authors' release page.
pub fn download(release: &Release, target: &Path, cancel: &AtomicBool, progress: &dyn Fn(u64, u64)) -> AppResult<()> {
    fetch_to(release.url, release.bytes, target, "enhanceDownloadFailed", cancel, progress)
}

/// Downloads `url`, which weighs `bytes`, to `target`; `failed` is the error's code.
pub fn fetch_to(url: &str, bytes: u64, target: &Path, failed: &'static str, cancel: &AtomicBool, progress: &dyn Fn(u64, u64)) -> AppResult<()> {
    let failed = |e: &dyn std::fmt::Display| AppError::new(failed, e);
    let client = Client::<&'static str>::with_timeouts(Duration::from_secs(30), Duration::from_secs(60), Duration::from_secs(45 * 60), None);
    let asked = client.ask("engine", Duration::ZERO, &Retry::ONCE, |agent| agent.get(url).header("User-Agent", USER_AGENT).call().map(Reply::of));
    let mut response = match asked {
        Ok(reply) if (200..=299).contains(&reply.status) => reply.body,
        Ok(reply) => return Err(failed(&format!("HTTP {}", reply.status))),
        Err(Failure::Stopped) => return Err(cancelled()),
        Err(Failure::Failed(e)) => return Err(failed(&e)),
    };
    // never more than the archive is known to weigh: anything longer is not the engine
    let mut body = net::body_reader(&mut response, bytes);
    let mut file = File::create(target)?;
    let mut buffer = vec![0u8; 1 << 16];
    let (mut done, mut told) = (0u64, 0u64);
    progress(0, bytes);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled());
        }
        let n = body.read(&mut buffer).map_err(|e| failed(&net::unread(e)))?;
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n])?;
        done += n as u64;
        if done - told >= 1 << 18 {
            told = done;
            progress(done, bytes);
        }
    }
    file.flush()?;
    progress(done, bytes);
    Ok(())
}

/// Takes out of the archive what the engine needs, and nothing else.
fn unpack(archive: &Path, release: &Release, target: &Path) -> AppResult<()> {
    let corrupt = |e: &dyn std::fmt::Display| AppError::new("enhanceDownloadCorrupt", e);
    let mut zip = zip::ZipArchive::new(File::open(archive)?).map_err(|e| corrupt(&e))?;
    fs::create_dir_all(target.join("models"))?;
    let wanted = [release.program.to_string()].into_iter().chain(release.beside.iter().map(|f| f.to_string())).chain(model_files());
    for name in wanted {
        // the names are ours, not the archive's: nothing is written outside the folder
        let mut entry = zip.by_name(&name).map_err(|e| corrupt(&format!("{name}: {e}")))?;
        let mut out = File::create(target.join(&name))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| corrupt(&format!("{name}: {e}")))?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(target.join(release.program), fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// Downloads the engine, checks that it is the file expected, and keeps it in the data folder.
/// Nothing is kept of a download that failed, was stopped, or is not the file expected.
pub fn install(data: &Path, release: &Release, fetch: Download, cancel: &AtomicBool, progress: &dyn Fn(u64, u64)) -> AppResult<Engine> {
    let engines = data.join(ENGINES_DIR);
    fs::create_dir_all(&engines)?;
    let archive = engines.join(format!("{ENGINE_DIR}.zip.part"));
    let unpacked = engines.join(format!("{ENGINE_DIR}.part"));
    let outcome = (|| -> AppResult<()> {
        fetch(release, &archive, cancel, progress)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled());
        }
        let (sha256, _) = hash_file(&archive)?;
        if sha256 != release.sha256 {
            return Err(AppError::new("enhanceDownloadCorrupt", release.url));
        }
        let _ = fs::remove_dir_all(&unpacked);
        unpack(&archive, release, &unpacked)?;
        let target = engines.join(ENGINE_DIR);
        let _ = fs::remove_dir_all(&target);
        fs::rename(&unpacked, &target)?;
        Ok(())
    })();
    let _ = fs::remove_file(&archive);
    if outcome.is_err() {
        let _ = fs::remove_dir_all(&unpacked);
    }
    outcome?;
    installed(data, release).ok_or_else(|| AppError::new("enhanceDownloadCorrupt", release.url))
}

// ---------------------------------------------------------------- Running it

/// "12.50%" → 12.5: how far the engine says it is. It writes numbers as the system's language
/// does: "12,50%" on a French computer.
fn percent(line: &str) -> Option<f32> {
    line.trim().strip_suffix('%')?.replace(',', ".").parse::<f32>().ok().filter(|p| (0.0..=100.0).contains(p))
}

/// Why the engine made no image: no graphics card it can use, or something else.
fn diagnose(log: &str, code: Option<i32>) -> AppError {
    // Windows' "a DLL the program needs was not found": here, vulkan-1.dll
    const DLL_NOT_FOUND: u32 = 0xC000_0135;
    let lower = log.to_lowercase();
    let no_card = ["invalid gpu device", "no vulkan device", "vkcreateinstance", "vkenumeratephysicaldevices", "vulkan-1", "libvulkan"].iter().any(|sign| lower.contains(sign))
        || code.is_some_and(|c| c as u32 == DLL_NOT_FOUND);
    let detail = match (log.trim(), code) {
        ("", Some(code)) => format!("exit code {code}"),
        ("", None) => "stopped by the system".to_string(),
        (log, _) => log.to_string(),
    };
    AppError::new(if no_card { "enhanceNoVulkan" } else { "enhanceFailed" }, detail)
}

/// On Windows, the engine cannot even start without the system's Vulkan library, which comes
/// with the drivers of the graphics card.
fn vulkan_missing() -> Option<String> {
    #[cfg(windows)]
    {
        let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let library = system.join("System32").join("vulkan-1.dll");
        if !library.is_file() {
            return Some(library.display().to_string());
        }
    }
    None
}

#[cfg(windows)]
fn spawn(command: &mut Command) -> std::io::Result<Child> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
    // SAFETY: SetErrorMode only changes a setting of this process, which the engine inherits: a
    // library it lacks, or a graphics driver that fails as the engine closes, must come back as an
    // exit code, not open a system dialog. The earlier setting is put back once the engine runs.
    unsafe {
        let earlier = SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        let child = command.spawn();
        SetErrorMode(earlier);
        child
    }
}

#[cfg(not(windows))]
fn spawn(command: &mut Command) -> std::io::Result<Child> {
    command.spawn()
}

/// The program that runs the engine shipped with Armarius: Armarius itself. (The tests name the
/// built program with ARMARIUS_WORKER, the test program not being Armarius.)
fn worker_program() -> AppResult<PathBuf> {
    #[cfg(test)]
    if let Some(program) = std::env::var_os("ARMARIUS_WORKER") {
        return Ok(PathBuf::from(program));
    }
    std::env::current_exe().map_err(|e| AppError::new("enhanceFailed", e))
}

/// Runs the engine on `input`, an image file, to make `output`, a PNG file four times as large.
/// `progress` is told how far it is, from 0 to 100. `device` is for the engine shipped with
/// Armarius; the downloaded one always uses the graphics card.
pub fn run_engine(engine: &Engine, device: ncnn::Device, input: &Path, output: &Path, cancel: &AtomicBool, progress: &dyn Fn(f32)) -> AppResult<()> {
    let mut command = match engine {
        Engine::Bundled { library } => {
            let mut command = Command::new(worker_program()?);
            command.arg(ncnn::WORKER).arg(library).arg(input).arg(output).arg(if device == ncnn::Device::Processor { "cpu" } else { "auto" });
            command
        }
        Engine::Program { program, models } => {
            if let Some(library) = vulkan_missing() {
                return Err(AppError::new("enhanceNoVulkan", library));
            }
            let mut command = Command::new(program);
            command.arg("-i").arg(input).arg("-o").arg(output).args(["-n", MODEL, "-s", &SCALE.to_string(), "-f", "png", "-m"]).arg(models);
            if let Some(dir) = program.parent() {
                command.current_dir(dir);
            }
            command
        }
    };
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = spawn(&mut command).map_err(|e| AppError::new("enhanceFailed", format!("{}: {e}", command.get_program().to_string_lossy())))?;

    // what the engine says (its progress, then its errors) is read as it comes
    let (said, heard) = mpsc::channel::<String>();
    let reader = child.stderr.take().map(|stderr| {
        std::thread::spawn(move || {
            let mut lines = BufReader::new(stderr);
            let mut line = Vec::new();
            while lines.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                if said.send(String::from_utf8_lossy(&line).trim().to_string()).is_err() {
                    break;
                }
                line.clear();
            }
        })
    });
    let mut log: Vec<String> = Vec::new();
    let listen = |log: &mut Vec<String>| {
        while let Ok(line) = heard.try_recv() {
            match percent(&line) {
                Some(p) => progress(p),
                // Armarius's own engine saying where it works
                None if line.starts_with("[cpu]") => ON_PROCESSOR.store(true, Ordering::Relaxed),
                None if line.starts_with("[gpu]") => ON_PROCESSOR.store(false, Ordering::Relaxed),
                // "[0 NVIDIA GeForce…] queueC=2[8]…": the engine describing the graphics cards
                None if line.is_empty() || line.starts_with('[') => {}
                None => log.push(line),
            }
        }
    };
    let started = Instant::now();
    let status = loop {
        listen(&mut log);
        let stop = if cancel.load(Ordering::Relaxed) {
            Some(cancelled())
        } else if started.elapsed() > TIME_LIMIT {
            Some(AppError::new("enhanceFailed", "the engine did not finish"))
        } else {
            None
        };
        if let Some(error) = stop {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(80)),
            Err(e) => {
                let _ = child.kill();
                return Err(AppError::new("enhanceFailed", e));
            }
        }
    };
    if let Some(reader) = reader {
        let _ = reader.join();
    }
    listen(&mut log);
    // The image is what counts, not the exit code: some graphics drivers fail as the engine
    // closes, once the image is written. (Whether the image is right is checked by `enhance`.)
    if fs::metadata(output).is_ok_and(|m| m.len() > 0) {
        return Ok(());
    }
    let tail = log.iter().rev().take(6).rev().cloned().collect::<Vec<_>>().join(" | ");
    Err(diagnose(&tail, status.code()))
}

// ---------------------------------------------------------------- The cover

/// Fits a size in the largest cover kept, without changing its shape.
pub fn capped(w: u32, h: u32) -> (u32, u32) {
    let ratio = (f64::from(MAX_HEIGHT) / f64::from(h)).min(f64::from(MAX_WIDTH) / f64::from(w));
    if ratio >= 1.0 {
        return (w, h);
    }
    let scaled = |side: u32| ((f64::from(side) * ratio).round() as u32).max(1);
    (scaled(w), scaled(h))
}

/// The enlarged image → the cover file: brought down to the largest size kept, as a JPEG.
fn finish(big: RgbImage) -> AppResult<(Vec<u8>, CoverSize)> {
    let (w, h) = capped(big.width(), big.height());
    let image = if (w, h) == big.dimensions() { big } else { imageops::resize(&big, w, h, FilterType::Lanczos3) };
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 95).encode_image(&image).map_err(|e| AppError::new("enhanceFailed", e))?;
    let bytes = Some(jpeg.len() as u64);
    Ok((jpeg, CoverSize { w, h, bytes }))
}

fn is_small(size: &CoverSize) -> bool {
    size.w < SMALL_BELOW && size.h < SMALL_BELOW
}

/// What there is to do for a cover.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Todo {
    /// It is on a white page, or between two bands, which are left out.
    margins: bool,
    /// Without that page, it is small.
    small: bool,
    /// Without that page it is large in pixels, but blurry.
    blurry: bool,
}

impl Todo {
    fn any(self) -> bool {
        self.margins || self.enlarge()
    }

    /// The engine is needed: leaving the white page out is done without it.
    fn enlarge(self) -> bool {
        self.small || self.blurry
    }
}

/// A picture read as a cover: the cover alone, without the white page it may be on, and what there
/// is to do for it. `enhanced`: it is Armarius's own work, which is not taken for a blurry cover
/// (see `enhanced_here`).
fn read(picture: RgbImage, enhanced: bool) -> (RgbImage, Todo) {
    let alone = margins::without(&picture);
    let margins = alone.is_some();
    let cover = alone.unwrap_or(picture);
    let small = cover.width() < SMALL_BELOW && cover.height() < SMALL_BELOW;
    let blurry = !small && !enhanced && is_blurry(&cover);
    (cover, Todo { margins, small, blurry })
}

/// How much fine detail an image holds: what it loses, on average, in levels of brightness (0 to
/// 255), when brought to half its size and back. An image that was only enlarged loses next to
/// nothing: it had no more detail than its half.
pub fn fine_detail(image: &RgbImage) -> f32 {
    let (w, h) = image.dimensions();
    if w < 32 || h < 32 {
        return f32::MAX;
    }
    let luma = DynamicImage::ImageRgb8(image.clone()).to_luma32f();
    let half = imageops::resize(&luma, w / 2, h / 2, FilterType::Lanczos3);
    let back = imageops::resize(&half, w, h, FilterType::CatmullRom);
    // the edges are left out: the filters see beyond them
    let (mut sum, mut n) = (0f64, 0u64);
    for y in 4..h - 4 {
        for x in 4..w - 4 {
            sum += f64::from((luma.get_pixel(x, y).0[0] - back.get_pixel(x, y).0[0]).abs());
            n += 1;
        }
    }
    (sum / n as f64 * 255.0) as f32
}

/// A cover large in pixels that holds the detail of a small one.
fn is_blurry(image: &RgbImage) -> bool {
    fine_detail(image) < BLURRY_BELOW
}

/// The book's cover was enlarged by Armarius already. Its engine's work scores low as well (its
/// detail is drawn, not photographed): it is not offered again.
fn enhanced_here(dir: &Path) -> bool {
    Card::read(dir).ok().is_some_and(|card| card.sources.get("cover").is_some_and(|said| said.iter().any(|m| m.code == "coverEnhanced")))
}

/// What there is to do for the book's cover; None for a book without a cover (or with one that
/// cannot be read).
fn todo_for(dir: &Path) -> Option<Todo> {
    let picture = bounds::cover_file(&dir.join(COVER_FILE)).ok()?.to_rgb8();
    Some(read(picture, enhanced_here(dir)).1)
}

/// Why a cover found online, large in pixels, is worth improving all the same.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    /// It is blurry: it was enlarged before it got there.
    pub blurry: bool,
    /// It is on a white page, or between two bands: the cover itself is smaller than the picture.
    pub margins: bool,
    /// The engine is needed for it: leaving the white page out is done without.
    pub engine: bool,
}

/// Whether a cover found online is worth improving although large: it is downloaded (by `fetch`)
/// and read. Nothing is read of a small one, which is offered for its size.
pub fn candidate_worth(cover: &Cover, fetch: super::apply::Fetch) -> AppResult<Candidate> {
    if cover.w < SMALL_BELOW && cover.h < SMALL_BELOW {
        return Ok(Candidate { engine: true, ..Default::default() });
    }
    let bytes = fetch(cover)?;
    let picture = bounds::cover_bytes(&bytes).map_err(|_| AppError::new("badImage", &cover.full))?.to_rgb8();
    let (_, todo) = read(picture, false);
    Ok(Candidate { blurry: todo.blurry, margins: todo.margins, engine: todo.enlarge() })
}

fn book_dir(library: &Path, data: &Path, id: i64) -> AppResult<(index::Location, PathBuf)> {
    let location = index::by_id(data, id)?.ok_or_else(|| AppError::new("bookNotInLibrary", id))?;
    let dir = library.join(&location.folder);
    Ok((location, dir))
}

/// The size of the book's cover; None for a book without a cover (or with one that cannot be read).
fn cover_size(dir: &Path) -> Option<CoverSize> {
    let path = dir.join(COVER_FILE);
    let (w, h) = image::ImageReader::open(&path).ok()?.with_guessed_format().ok()?.into_dimensions().ok()?;
    Some(CoverSize { w, h, bytes: fs::metadata(&path).ok().map(|m| m.len()) })
}

/// What the book page needs to offer "Sharpen this cover", or not.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// False on a kind of computer the engine does not exist for.
    pub supported: bool,
    /// The engine is already on this computer.
    pub installed: bool,
    /// What downloading the engine weighs.
    pub download_bytes: u64,
    /// The cover the book has now.
    pub cover: Option<CoverSize>,
    /// The cover is worth improving: small, blurry, or on a white page.
    pub small: bool,
    /// It is large in pixels, but blurry: it was enlarged before it got here.
    pub blurry: bool,
    /// It is on a white page, or between two bands (the cover is smaller than its picture), which
    /// would be left out.
    pub margins: bool,
    /// The engine is needed for it: leaving the white page out is done without.
    pub engine: bool,
}

/// Whether the engine is here, with nothing to download: shipped with Armarius, or downloaded
/// earlier. An error when this system has neither.
pub fn engine_here(data: &Path) -> AppResult<bool> {
    if ncnn::bundled().is_some() {
        return Ok(true);
    }
    let release = release().ok_or_else(|| AppError::new("enhanceUnsupported", std::env::consts::OS))?;
    Ok(installed(data, release).is_some())
}

pub fn status(library: &Path, data: &Path, id: i64) -> AppResult<Status> {
    let (_, dir) = book_dir(library, data, id)?;
    let cover = cover_size(&dir);
    let todo = cover.as_ref().and_then(|_| todo_for(&dir));
    let release = release();
    let bundled = ncnn::bundled().is_some();
    Ok(Status {
        supported: bundled || release.is_some(),
        installed: engine_here(data).unwrap_or(false),
        download_bytes: if bundled { 0 } else { release.map_or(0, |r| r.bytes) },
        small: todo.is_some_and(Todo::any),
        blurry: todo.is_some_and(|todo| todo.blurry),
        margins: todo.is_some_and(|todo| todo.margins),
        engine: todo.is_some_and(Todo::enlarge),
        cover,
    })
}

/// Covers are written into the library one at a time, however many are being enlarged.
static WRITING: Mutex<()> = Mutex::new(());
/// The engine is looked for, and downloaded, by one cover at a time.
static ENGINE: Mutex<()> = Mutex::new(());
/// The engine shipped with Armarius said it works on the processor (no graphics card it can use):
/// covers then go one at a time, each with all the cores, rather than several sharing them.
static ON_PROCESSOR: AtomicBool = AtomicBool::new(false);
static PROCESSOR: Mutex<()> = Mutex::new(());

/// Enlarges an image file four times, into a PNG file.
pub type Upscale<'a> = &'a dyn Fn(&Path, &Path) -> AppResult<()>;

/// A sharpened cover: the book as it is now, and the sizes of its cover before and after.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Enhanced {
    pub book: Book,
    pub before: CoverSize,
    pub after: CoverSize,
}

/// A folder for the engine's files, removed once done with.
struct Work(PathBuf);

impl Work {
    fn new(data: &Path) -> AppResult<Self> {
        let dir = data.join(ENGINES_DIR).join(format!("work-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir)?;
        Ok(Work(dir))
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Gives the book its own cover enlarged four times by `upscale` and brought down to the largest
/// size kept. The earlier cover is kept in the history. A blurry cover, large in pixels, is first
/// brought down to a quarter of that size: the engine is given the detail there is, no more.
///
/// A cover on a white page is first taken out of it; one that is then neither small nor blurry is
/// kept as it is, without that page, and `upscale` is not called.
///
/// Stopped (`cancel`) at any time before the cover is written, it changes nothing.
pub fn enhance(library: &Path, data: &Path, id: i64, now: i64, cancel: &AtomicBool, upscale: Upscale) -> AppResult<Enhanced> {
    let (_, dir) = book_dir(library, data, id)?;
    let path = dir.join(COVER_FILE);
    let earlier = fs::read(&path).map_err(|_| AppError::new("badImage", path.display()))?;
    let picture = bounds::cover_bytes(&earlier).map_err(|_| AppError::new("badImage", path.display()))?.to_rgb8();
    let before = CoverSize { w: picture.width(), h: picture.height(), bytes: fs::metadata(&path).ok().map(|m| m.len()) };
    let (cover, todo) = read(picture, enhanced_here(&dir));
    let big = if todo.enlarge() {
        let small = if todo.small {
            cover
        } else {
            let (w, h) = capped(cover.width(), cover.height());
            let (w, h) = ((w / SCALE).max(1), (h / SCALE).max(1));
            imageops::resize(&cover, w, h, FilterType::Lanczos3)
        };
        // the engine works on a copy, in Armarius's own folder: never in the library
        let work = Work::new(data)?;
        let (input, output) = (work.0.join("in.png"), work.0.join("out.png"));
        small.save_with_format(&input, ImageFormat::Png).map_err(|e| AppError::new("enhanceFailed", e))?;
        upscale(&input, &output)?;
        let big = bounds::cover_file(&output).map_err(|e| AppError::new("enhanceFailed", e))?.to_rgb8();
        if big.dimensions() != (small.width() * SCALE, small.height() * SCALE) {
            return Err(AppError::new("enhanceFailed", format!("{} × {} → {} × {}", small.width(), small.height(), big.width(), big.height())));
        }
        big
    } else if todo.margins {
        cover
    } else {
        return Err(AppError::new("enhanceNotNeeded", format!("{} × {}", before.w, before.h)));
    };
    let (jpeg, after) = finish(big)?;

    // several covers may be enlarged at the same time; they are written one at a time
    let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // the book is held while it is written; its folder may have been renamed while the engine worked
    let (location, mut open) = Open::book(library, data, id)?;
    let dir = open.dir.clone();
    // the cover enlarged must still be the book's: one given since (by hand, by a batch, by
    // another device) is not covered over with the enlarged old one
    if fs::read(dir.join(COVER_FILE)).ok().as_deref() != Some(earlier.as_slice()) {
        return Err(AppError::new("coverChanged", dir.join(COVER_FILE).display()));
    }
    // the last moment to stop: a cover only taken out of its page never went through the engine,
    // which looks at this as it works, and one that did may have waited for its turn since
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled());
    }
    open.keep(now, true)?;
    write_cover(&dir, &jpeg)?;
    // the cover as it was stays next to the book, in reserve: the two can be compared, and the
    // earlier one put back in use (the history keeps it too, should this fail)
    let _ = save_spare(&dir, &earlier);
    open.write(|card| {
        card.cover = Some(COVER_FILE.to_string());
        card.changed.insert("cover".into(), card::iso(now));
        // where the image came from stays true; that it was sharpened here is added to it
        let mut source = card.sources.remove("cover").unwrap_or_default();
        source.retain(|m| m.code != "coverEnhanced");
        source.push(Message::new("coverEnhanced").with("w", before.w).with("h", before.h));
        card.sources.insert("cover".into(), source);
    })?;
    let book = index::refresh(library, data, id, &location.folder)?;
    Ok(Enhanced { book, before, after })
}

/// How far a run is.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum Progress {
    /// The engine is being downloaded (bytes).
    Download { done: u64, total: u64 },
    /// The engine is at work (0 to 100).
    Enhance { percent: f32 },
}

/// Sharpens the cover of a book with the real engine. The engine is downloaded first when it is
/// not on this computer yet, and only if the user agreed to it (`may_download`).
pub fn run(library: &Path, data: &Path, id: i64, may_download: bool, now: i64, cancel: &AtomicBool, progress: &dyn Fn(Progress)) -> AppResult<Enhanced> {
    // a cover that will not be sharpened does not cost a download, nor one that is only taken
    // out of its white page
    let (_, dir) = book_dir(library, data, id)?;
    let todo = match (cover_size(&dir), todo_for(&dir)) {
        (Some(_), Some(todo)) if todo.any() => todo,
        (Some(size), Some(_)) => return Err(AppError::new("enhanceNotNeeded", format!("{} × {}", size.w, size.h))),
        _ => return Err(AppError::new("badImage", dir.join(COVER_FILE).display())),
    };
    let engine = if todo.enlarge() { Some(engine(data, may_download, cancel, progress)?) } else { None };
    progress(Progress::Enhance { percent: 0.0 });
    enhance(library, data, id, now, cancel, &|input, output| match &engine {
        Some(engine) => upscale_with(engine, input, output, cancel, &|percent| progress(Progress::Enhance { percent })),
        // (the cover was changed since it was read, and the one there now is to be enlarged)
        None => Err(AppError::new("coverChanged", dir.join(COVER_FILE).display())),
    })
}

/// The engine shipped with Armarius tries the graphics card, then the processor should the card
/// fail (a driver that gives up, a card without enough memory).
fn upscale_with(engine: &Engine, input: &Path, output: &Path, cancel: &AtomicBool, progress: &dyn Fn(f32)) -> AppResult<()> {
    let once = |device: ncnn::Device| {
        let alone = device == ncnn::Device::Processor || ON_PROCESSOR.load(Ordering::Relaxed);
        let _turn = alone.then(|| PROCESSOR.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
        run_engine(engine, device, input, output, cancel, progress)
    };
    match once(ncnn::Device::Auto) {
        Err(e) if matches!(engine, Engine::Bundled { .. }) && e.code != "cancelled" => {
            let _ = fs::remove_file(output);
            progress(0.0);
            once(ncnn::Device::Processor)
        }
        done => done,
    }
}

/// The engine on this computer: the one shipped with Armarius, else the one downloaded, downloaded
/// first when it is not here and the user agreed. Of several covers asked for at once, one
/// downloads it and the others wait for it.
fn engine(data: &Path, may_download: bool, cancel: &AtomicBool, progress: &dyn Fn(Progress)) -> AppResult<Engine> {
    if let Some(library) = ncnn::bundled() {
        forget_downloaded(data);
        return Ok(Engine::Bundled { library });
    }
    let release = release().ok_or_else(|| AppError::new("enhanceUnsupported", std::env::consts::OS))?;
    let _one = ENGINE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match installed(data, release) {
        Some(engine) => Ok(engine),
        None if cancel.load(Ordering::Relaxed) => Err(cancelled()),
        None if may_download => install(data, release, &download, cancel, &|done, total| progress(Progress::Download { done, total })),
        None => Err(AppError::new("enhanceEngineMissing", "")),
    }
}

/// One cover of the line (see `enhance_queue`): the book's own cover, or a cover found online
/// that first becomes the book's cover. `fetch` downloads that cover.
pub fn run_job(library: &Path, data: &Path, job: &super::enhance_queue::Job, now: i64, cancel: &AtomicBool, progress: &dyn Fn(Progress), fetch: super::apply::Fetch) -> AppResult<Enhanced> {
    // the book the job was asked for, by its card: whatever number the index gives it now
    let book = match &job.card {
        Some(card) => index::by_card_id(data, card)?.ok_or_else(|| AppError::new("bookNotInLibrary", job.book))?.id,
        None => job.book,
    };
    let Some(cover) = &job.cover else { return run(library, data, book, job.download, now, cancel, progress) };
    // the cover is read first, then the engine is looked for if that cover needs it: nothing is
    // changed for a cover that could not be improved after all, and nothing is downloaded for one
    // that is only taken out of its white page
    let bytes = fetch(cover)?;
    let picture = bounds::cover_bytes(&bytes).map_err(|_| AppError::new("badImage", &cover.full))?.to_rgb8();
    let size = picture.dimensions();
    let (_, todo) = read(picture, false);
    if !todo.any() {
        return Err(AppError::new("enhanceNotNeeded", format!("{} × {}", size.0, size.1)));
    }
    if todo.enlarge() {
        engine(data, job.download, cancel, progress)?;
    }
    {
        let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if cancel.load(Ordering::Relaxed) {
            return Err(cancelled());
        }
        super::edit::set_cover_from(library, data, book, cover, now, &|_| Ok(bytes.clone()))?;
    }
    let done = run(library, data, book, job.download, now + 1, cancel, progress)?;
    // the cover chosen is the book's own now: writing the batch must not put the small one back
    if let Some(batch) = &job.batch {
        // (the batch has its own number for the book: the one it had when the batch was made)
        let card = super::index::card_id_of(data, book).ok().flatten();
        if let Some(number) = crate::sorting::review::number_in(data, batch, card.as_deref(), job.book) {
            let _ = crate::sorting::review::keep_current_cover(data, batch, number);
        }
    }
    Ok(done)
}

/// An engine downloaded by an earlier Armarius, now that one ships with it: its folder goes (some
/// 40 MB). Only the folder Armarius made for it is touched.
fn forget_downloaded(data: &Path) {
    let old = data.join(ENGINES_DIR).join(ENGINE_DIR);
    if old.is_dir() {
        let _ = fs::remove_dir_all(old);
    }
}

/// Among these books (all the library's when none is given), those whose own cover is small
/// enough to gain from being enlarged. Only the first bytes of each cover are read: a blurry cover,
/// large in pixels, is not looked for here, nor one on a white page (each would have to be read
/// whole).
pub fn small_covers(library: &Path, data: &Path, books: Option<&[i64]>) -> AppResult<Vec<i64>> {
    use rayon::prelude::*;
    let all = index::load(data)?;
    let wanted: Vec<&Book> = all.iter().filter(|b| b.has_cover && books.is_none_or(|ids| ids.contains(&b.id))).collect();
    let mut small: Vec<i64> = wanted.par_iter().filter(|b| cover_size(&library.join(&b.path)).is_some_and(|size| is_small(&size))).map(|b| b.id).collect();
    small.sort_unstable();
    Ok(small)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bookfile::tests::{MORT_OPF, png, write_epub};
    use crate::folder::{self, add, edit};
    use std::cell::RefCell;

    fn library(name: &str) -> (PathBuf, PathBuf, PathBuf, i64) {
        let tmp = std::env::temp_dir().join(format!("armarius-enhance-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        write_epub(&inbox.join("Mort.epub"), MORT_OPF, Some(("images/the cover.png", &png(80, 120))));
        let added = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
        (tmp, library, data, added.added[0])
    }

    /// `enhance`, which nobody stops.
    fn enhance(library: &Path, data: &Path, id: i64, now: i64, upscale: Upscale) -> AppResult<Enhanced> {
        super::enhance(library, data, id, now, &AtomicBool::new(false), upscale)
    }

    /// An engine for the tests: every pixel four times as wide and as high.
    fn fake_engine(input: &Path, output: &Path) -> AppResult<()> {
        let small = image::open(input).unwrap().to_rgb8();
        imageops::resize(&small, small.width() * SCALE, small.height() * SCALE, FilterType::Nearest).save_with_format(output, ImageFormat::Png).unwrap();
        Ok(())
    }

    fn size_of(bytes: &[u8]) -> (u32, u32) {
        let image = image::load_from_memory(bytes).unwrap();
        (image.width(), image.height())
    }

    #[test]
    fn caps_the_size_like_the_script() {
        // small enough: kept as the engine made it
        assert_eq!(capped(1200, 1800), (1200, 1800));
        assert_eq!(capped(1650, 2200), (1650, 2200));
        // too high, too wide, both
        assert_eq!(capped(2000, 3000), (1467, 2200));
        assert_eq!(capped(3600, 3600), (1650, 1650));
        assert_eq!(capped(2400, 3840), (1375, 2200));
        assert_eq!(capped(3996, 1200), (1650, 495));
    }

    #[test]
    fn sharpens_a_small_cover_and_undoes() {
        let (tmp, library, data, id) = library("undo");
        let before = edit::cover(&library, &data, id).unwrap();
        let known = status(&library, &data, id).unwrap();
        assert_eq!((known.cover.as_ref().map(|c| (c.w, c.h)), known.small), (Some((80, 120)), true));
        // (where the engine ships with Armarius, nothing is to be downloaded)
        let bundled = ncnn::bundled().is_some();
        assert_eq!(known.supported, bundled || release().is_some());
        assert_eq!((known.installed, known.download_bytes == 0), (bundled, bundled || release().is_none()));
        assert!(known.engine);
        assert_eq!(engine_here(&data).unwrap_or(false), bundled);

        let done = enhance(&library, &data, id, 1_795_429_800, &fake_engine).unwrap();
        assert_eq!(((done.before.w, done.before.h), (done.after.w, done.after.h)), ((80, 120), (320, 480)));
        assert!(done.book.has_cover);
        assert_eq!(size_of(&edit::cover(&library, &data, id).unwrap()), (320, 480));
        let after = edit::details(&library, &data, id).unwrap();
        assert_eq!(after.history, 1);
        assert_eq!(after.sources["cover"].last().unwrap(), &Message::new("coverEnhanced").with("w", 80).with("h", 120));
        // the cover as it was is kept in reserve, and the cover in use says what it was made from
        let own = edit::own_covers(&library, &data, id).unwrap();
        assert_eq!(own.cover.as_ref().map(|c| ((c.w, c.h), c.enhanced_from.as_ref().map(|s| (s.w, s.h)))), Some(((320, 480), Some((80, 120)))));
        assert_eq!(own.spares.iter().map(|s| (s.name.as_str(), s.w, s.h)).collect::<Vec<_>>(), vec![("extras/cover-reserve.jpg", 80, 120)]);
        assert_eq!(edit::spare_cover(&library, &data, id, "extras/cover-reserve.jpg").unwrap(), before);
        assert_eq!(edit::spare_cover(&library, &data, id, "../cover.jpg").unwrap_err().code, "notFound");
        // the engine's files are gone, and nothing but the book's own files is in its folder
        assert!(fs::read_dir(data.join(ENGINES_DIR)).unwrap().next().is_none());

        // sharpened again: said once, with the size it had then
        enhance(&library, &data, id, 1_795_429_900, &fake_engine).unwrap();
        let again = edit::details(&library, &data, id).unwrap();
        assert_eq!(again.sources["cover"].iter().filter(|m| m.code == "coverEnhanced").count(), 1);
        assert_eq!(again.sources["cover"].last().unwrap(), &Message::new("coverEnhanced").with("w", 320).with("h", 480));
        assert_eq!(size_of(&edit::cover(&library, &data, id).unwrap()), (1280, 1920));

        // two undos: back to the first sharpening, then to the cover the book came with
        edit::undo(&library, &data, id).unwrap();
        assert_eq!(size_of(&edit::cover(&library, &data, id).unwrap()), (320, 480));
        edit::undo(&library, &data, id).unwrap();
        assert_eq!(edit::cover(&library, &data, id).unwrap(), before);
        // (a cover of the reserve that is the cover in use is not shown twice)
        let undone = edit::own_covers(&library, &data, id).unwrap();
        assert_eq!(undone.cover.as_ref().map(|c| (c.w, c.h, c.enhanced_from.is_some())), Some((80, 120, false)));
        assert_eq!(undone.spares.iter().map(|s| (s.w, s.h)).collect::<Vec<_>>(), vec![(320, 480)]);
        let restored = edit::details(&library, &data, id).unwrap();
        assert_eq!(restored.history, 0);
        assert!(restored.sources.get("cover").is_none_or(|s| s.iter().all(|m| m.code != "coverEnhanced")));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    /// A picture full of fine detail: grain, every pixel its own (in a quarter of the levels, as
    /// contrasted as a cover's detail).
    fn grain(w: u32, h: u32) -> RgbImage {
        let mut seed = 7u32;
        RgbImage::from_fn(w, h, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let v = 96 + (seed >> 26) as u8;
            image::Rgb([v, v / 2, 255 - v])
        })
    }

    #[test]
    fn sharpens_a_large_cover_that_was_only_enlarged() {
        assert!(fine_detail(&grain(250, 375)) > 2.0 * BLURRY_BELOW, "{}", fine_detail(&grain(250, 375)));
        let enlarged = imageops::resize(&grain(250, 375), 1000, 1500, FilterType::CatmullRom);
        assert!(fine_detail(&enlarged) < BLURRY_BELOW, "{}", fine_detail(&enlarged));

        let (tmp, library, data, id) = library("blurry");
        // a cover in high definition: not offered, and refused if asked
        let sharp = tmp.join("sharp.png");
        grain(1000, 1500).save(&sharp).unwrap();
        edit::set_cover(&library, &data, id, &sharp, 10).unwrap();
        let known = status(&library, &data, id).unwrap();
        assert_eq!((known.small, known.blurry), (false, false));
        assert_eq!(enhance(&library, &data, id, 20, &fake_engine).unwrap_err().code, "enhanceNotNeeded");

        // as large, but only enlarged: offered, and the engine is given a quarter of it
        let blurry = tmp.join("blurry.png");
        enlarged.save(&blurry).unwrap();
        edit::set_cover(&library, &data, id, &blurry, 30).unwrap();
        let known = status(&library, &data, id).unwrap();
        assert_eq!((known.small, known.blurry), (true, true));
        let given = RefCell::new((0, 0));
        let engine = |input: &Path, output: &Path| {
            *given.borrow_mut() = image::image_dimensions(input).unwrap();
            fake_engine(input, output)
        };
        let done = enhance(&library, &data, id, 40, &engine).unwrap();
        assert_eq!(*given.borrow(), (250, 375));
        assert_eq!(((done.before.w, done.before.h), (done.after.w, done.after.h)), ((1000, 1500), (1000, 1500)));

        // what Armarius made is not offered again, though its detail is drawn rather than seen
        let known = status(&library, &data, id).unwrap();
        assert_eq!((known.small, known.blurry), (false, false));
        assert_eq!(enhance(&library, &data, id, 50, &fake_engine).unwrap_err().code, "enhanceNotNeeded");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    /// A white page with a cover on it. (The cover begins and ends where the squares of a JPEG do:
    /// the book's cover is kept as one, and nothing of the cover then shows in the page's white.)
    fn on_a_page(page: (u32, u32), at: (u32, u32), cover: &RgbImage) -> RgbImage {
        let mut picture = RgbImage::from_pixel(page.0, page.1, image::Rgb([255, 255, 255]));
        imageops::replace(&mut picture, cover, i64::from(at.0), i64::from(at.1));
        picture
    }

    #[test]
    fn takes_a_cover_out_of_its_white_page() {
        let (tmp, library, data, id) = library("page");
        let never = |_: &Path, _: &Path| -> AppResult<()> { panic!("the engine is not needed") };

        // the first page of a PDF, as a picture: the cover is a third of it
        let page = tmp.join("page.png");
        let small = on_a_page((640, 880), (144, 16), &grain(336, 544));
        // (measured with the white, which holds no detail, a cover reads as less sharp than it is)
        assert!(fine_detail(&small) < 0.5 * fine_detail(&grain(336, 544)));
        small.save(&page).unwrap();
        edit::set_cover(&library, &data, id, &page, 10).unwrap();
        let known = status(&library, &data, id).unwrap();
        assert_eq!((known.cover.as_ref().map(|c| (c.w, c.h)), known.small, known.blurry, known.margins), (Some((640, 880)), true, false, true));
        // the engine is given the cover alone, and the book's cover is that one, enlarged
        let given = RefCell::new((0, 0));
        let engine = |input: &Path, output: &Path| {
            *given.borrow_mut() = image::image_dimensions(input).unwrap();
            fake_engine(input, output)
        };
        let done = enhance(&library, &data, id, 20, &engine).unwrap();
        assert_eq!(*given.borrow(), (336, 544));
        assert_eq!(((done.before.w, done.before.h), (done.after.w, done.after.h)), ((640, 880), (1344, 2176)));
        let cover = image::load_from_memory(&edit::cover(&library, &data, id).unwrap()).unwrap().to_rgb8();
        assert_eq!(cover.dimensions(), (1344, 2176));
        assert!(margins::found(&cover).is_none());
        // the page as it was is kept in reserve, and nothing more is offered
        let own = edit::own_covers(&library, &data, id).unwrap();
        assert!(own.spares.iter().any(|s| (s.w, s.h) == (640, 880)), "{:?}", own.spares);
        let known = status(&library, &data, id).unwrap();
        assert_eq!((known.small, known.blurry, known.margins), (false, false, false));

        // a large page with a cover in high definition: it is taken out of the page and kept as
        // it is, and the engine has nothing to do
        let large = on_a_page((768, 1808), (128, 64), &grain(512, 1504));
        let page = tmp.join("large.png");
        large.save(&page).unwrap();
        edit::set_cover(&library, &data, id, &page, 30).unwrap();
        let known = status(&library, &data, id).unwrap();
        assert_eq!((known.small, known.blurry, known.margins, known.engine), (true, false, true, false));
        // stopped while it was read: nothing is written, though no engine was there to stop
        let before = edit::cover(&library, &data, id).unwrap();
        let history = edit::details(&library, &data, id).unwrap().history;
        assert_eq!(run(&library, &data, id, false, 35, &AtomicBool::new(true), &|_| {}).unwrap_err().code, "cancelled");
        assert_eq!(edit::cover(&library, &data, id).unwrap(), before);
        assert_eq!(edit::details(&library, &data, id).unwrap().history, history);
        let done = enhance(&library, &data, id, 40, &never).unwrap();
        assert_eq!(((done.before.w, done.before.h), (done.after.w, done.after.h)), ((768, 1808), (512, 1504)));
        assert_eq!(size_of(&edit::cover(&library, &data, id).unwrap()), (512, 1504));
        assert_eq!(edit::details(&library, &data, id).unwrap().sources["cover"].last().unwrap(), &Message::new("coverEnhanced").with("w", 768).with("h", 1808));
        assert!(fs::read_dir(data.join(ENGINES_DIR)).map_or(true, |mut left| left.next().is_none()), "work files left behind");
        assert!(!status(&library, &data, id).unwrap().small);
        // the same through the line of covers: no engine is looked for, none is downloaded
        edit::undo(&library, &data, id).unwrap();
        let done = run(&library, &data, id, false, 60, &AtomicBool::new(false), &|_| {}).unwrap();
        assert_eq!((done.after.w, done.after.h), (512, 1504));

        // a cover found online: said to be on a page, or blurry; a small one is not read
        let found = |w: u32, h: u32| Cover { w, h, full: "https://example.org/cover.png".into(), ..Default::default() };
        let bytes = |picture: &RgbImage| {
            let mut out = Vec::new();
            picture.write_to(&mut std::io::Cursor::new(&mut out), ImageFormat::Png).unwrap();
            out
        };
        let on_page = bytes(&large);
        let enlarged = bytes(&imageops::resize(&grain(250, 375), 1000, 1500, FilterType::CatmullRom));
        assert_eq!(candidate_worth(&found(768, 1808), &|_| Ok(on_page.clone())).unwrap(), Candidate { blurry: false, margins: true, engine: false });
        assert_eq!(candidate_worth(&found(1000, 1500), &|_| Ok(enlarged.clone())).unwrap(), Candidate { blurry: true, margins: false, engine: true });
        assert_eq!(candidate_worth(&found(600, 900), &|_| panic!("a small cover is not downloaded")).unwrap(), Candidate { engine: true, ..Default::default() });
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn a_cover_found_online_asks_for_the_engine_only_when_it_needs_it() {
        let (tmp, library, data, id) = library("online");
        let jpeg = |picture: &RgbImage| {
            let mut out = Vec::new();
            JpegEncoder::new_with_quality(&mut out, 95).encode_image(picture).unwrap();
            out
        };
        let on_page = jpeg(&on_a_page((768, 1808), (128, 64), &grain(512, 1504)));
        let sharp = jpeg(&grain(1000, 1500));
        let small = jpeg(&grain(400, 600));
        let before = edit::cover(&library, &data, id).unwrap();
        let job = |w: u32, h: u32| {
            let mut job = crate::folder::enhance_queue::Job::own(id, false);
            job.cover = Some(Cover { w, h, full: "https://example.org/cover.jpg".into(), ..Default::default() });
            job
        };
        let ask = |job: &crate::folder::enhance_queue::Job, bytes: &[u8], stop: bool| run_job(&library, &data, job, 10, &AtomicBool::new(stop), &|_| {}, &|_| Ok(bytes.to_vec()));

        // stopped, or with nothing to improve: the book keeps the cover it had
        assert_eq!(ask(&job(768, 1808), &on_page, true).unwrap_err().code, "cancelled");
        assert_eq!(ask(&job(1000, 1500), &sharp, false).unwrap_err().code, "enhanceNotNeeded");
        // one to enlarge, without the engine and without the user's agreement to download it
        // (where the engine ships with Armarius, or exists for no such computer, not to be seen)
        if ncnn::bundled().is_none() && release().is_some() {
            assert_eq!(ask(&job(400, 600), &small, false).unwrap_err().code, "enhanceEngineMissing");
        }
        assert_eq!(edit::cover(&library, &data, id).unwrap(), before);
        assert_eq!(edit::details(&library, &data, id).unwrap().history, 0);

        // one only to be taken out of its page: done without the engine, which is not asked for
        let done = ask(&job(768, 1808), &on_page, false).unwrap();
        assert_eq!(((done.before.w, done.before.h), (done.after.w, done.after.h)), ((768, 1808), (512, 1504)));
        assert_eq!(size_of(&edit::cover(&library, &data, id).unwrap()), (512, 1504));
        assert!(!data.join(ENGINES_DIR).join(ENGINE_DIR).exists());
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn keeps_where_the_cover_came_from_and_caps_the_result() {
        let (tmp, library, data, id) = library("cap");
        let image = tmp.join("found.png");
        fs::write(&image, png(600, 900)).unwrap();
        edit::set_cover(&library, &data, id, &image, 10).unwrap();

        let done = enhance(&library, &data, id, 1_795_429_800, &fake_engine).unwrap();
        // 2400 × 3600 from the engine, brought down to 2200 high
        assert_eq!((done.after.w, done.after.h), (1467, 2200));
        assert_eq!(size_of(&edit::cover(&library, &data, id).unwrap()), (1467, 2200));
        let sources = edit::details(&library, &data, id).unwrap().sources;
        assert_eq!(sources["cover"], vec![Message::new("manual"), Message::new("coverEnhanced").with("w", 600).with("h", 900)]);

        // large enough now: not offered, and refused if asked
        assert!(!status(&library, &data, id).unwrap().small);
        assert_eq!(enhance(&library, &data, id, 20, &fake_engine).unwrap_err().code, "enhanceNotNeeded");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn changes_nothing_when_the_engine_fails() {
        let (tmp, library, data, id) = library("fails");
        let before = edit::cover(&library, &data, id).unwrap();
        let unchanged = || {
            assert_eq!(edit::cover(&library, &data, id).unwrap(), before);
            assert_eq!(edit::details(&library, &data, id).unwrap().history, 0);
            assert!(fs::read_dir(data.join(ENGINES_DIR)).unwrap().next().is_none(), "work files left behind");
        };

        // no graphics card the engine can use
        let no_card = enhance(&library, &data, id, 10, &|_, _| Err(diagnose("invalid gpu device", Some(-1))));
        assert_eq!(no_card.unwrap_err().code, "enhanceNoVulkan");
        unchanged();
        // stopped by the user
        assert_eq!(enhance(&library, &data, id, 10, &|_, _| Err(cancelled())).unwrap_err().code, "cancelled");
        unchanged();
        // an engine that says all went well and wrote nothing
        assert_eq!(enhance(&library, &data, id, 10, &|_, _| Ok(())).unwrap_err().code, "enhanceFailed");
        unchanged();
        // a file that is not an image
        let garbage = enhance(&library, &data, id, 10, &|_, output| Ok(fs::write(output, b"not an image")?));
        assert_eq!(garbage.unwrap_err().code, "enhanceFailed");
        unchanged();
        // an image, but not this cover four times as large
        let wrong = enhance(&library, &data, id, 10, &|_, output| Ok(fs::write(output, png(100, 100))?));
        assert_eq!(wrong.unwrap_err().code, "enhanceFailed");
        unchanged();

        // a book without a cover, a book that is not there
        let dir = PathBuf::from(edit::details(&library, &data, id).unwrap().folder);
        fs::remove_file(dir.join(COVER_FILE)).unwrap();
        assert_eq!(enhance(&library, &data, id, 10, &fake_engine).unwrap_err().code, "badImage");
        let known = status(&library, &data, id).unwrap();
        assert!(known.cover.is_none() && !known.small);
        assert_eq!(enhance(&library, &data, id + 99, 10, &fake_engine).unwrap_err().code, "bookNotInLibrary");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    /// An archive like the engine's: what is needed, and more that must stay in the archive.
    fn archive(path: &Path, with_model: bool) -> String {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        let mut names = vec!["engine.exe", "beside.dll", "input.jpg", "../outside.txt", "models/other.bin", "models/realesrgan-x4plus.bin", "models/realesr-animevideov3-x4.param"];
        if with_model {
            names.push("models/realesr-animevideov3-x4.bin");
        }
        for name in names {
            zip.start_file(name, options).unwrap();
            zip.write_all(name.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        hash_file(path).unwrap().0
    }

    fn test_release(sha256: String, bytes: u64) -> Release {
        Release { url: "https://example.org/engine.zip", sha256: sha256.leak(), bytes, program: "engine.exe", beside: &["beside.dll"] }
    }

    #[test]
    fn installs_the_engine_only_when_it_is_the_file_expected() {
        let tmp = std::env::temp_dir().join(format!("armarius-enhance-install-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data = tmp.join("data");
        fs::create_dir_all(&tmp).unwrap();
        let (good, incomplete) = (tmp.join("good.zip"), tmp.join("incomplete.zip"));
        let release = test_release(archive(&good, true), fs::metadata(&good).unwrap().len());
        let never = AtomicBool::new(false);
        let copies = |from: PathBuf| {
            move |_: &Release, target: &Path, _: &AtomicBool, progress: &dyn Fn(u64, u64)| -> AppResult<()> {
                let bytes = fs::copy(&from, target)?;
                progress(bytes, bytes);
                Ok(())
            }
        };
        let nothing_kept = || fs::read_dir(data.join(ENGINES_DIR)).unwrap().next().is_none();
        assert!(installed(&data, &release).is_none());

        // the download fails
        let down = install(&data, &release, &|_, _, _, _| Err(AppError::new("enhanceDownloadFailed", "no network")), &never, &|_, _| {});
        assert_eq!(down.unwrap_err().code, "enhanceDownloadFailed");
        assert!(nothing_kept());
        // another file than the one expected
        let other = test_release("0".repeat(64), release.bytes);
        assert_eq!(install(&data, &other, &copies(good.clone()), &never, &|_, _| {}).unwrap_err().code, "enhanceDownloadCorrupt");
        assert!(nothing_kept());
        // the file expected, but a part of the engine is not in it
        let partial = test_release(archive(&incomplete, false), 0);
        assert_eq!(install(&data, &partial, &copies(incomplete.clone()), &never, &|_, _| {}).unwrap_err().code, "enhanceDownloadCorrupt");
        assert!(nothing_kept());
        // stopped by the user
        let stopped = AtomicBool::new(true);
        assert_eq!(install(&data, &release, &copies(good.clone()), &stopped, &|_, _| {}).unwrap_err().code, "cancelled");
        assert!(nothing_kept());
        assert!(installed(&data, &release).is_none());

        // the file expected
        let told = RefCell::new(Vec::new());
        let engine = install(&data, &release, &copies(good.clone()), &never, &|done, total| told.borrow_mut().push((done, total))).unwrap();
        assert_eq!(told.borrow().last(), Some(&(release.bytes, release.bytes)));
        let dir = data.join(ENGINES_DIR).join(ENGINE_DIR);
        assert_eq!(engine, Engine::Program { program: dir.join("engine.exe"), models: dir.join("models") });
        assert_eq!(fs::read(dir.join("engine.exe")).unwrap(), b"engine.exe");
        assert!(installed(&data, &release).is_some());
        // only what the engine needs came out of the archive, and the archive is gone
        let mut kept: Vec<String> = fs::read_dir(&dir).unwrap().chain(fs::read_dir(dir.join("models")).unwrap()).map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        kept.sort();
        assert_eq!(kept, ["beside.dll", "engine.exe", "models", "realesr-animevideov3-x4.bin", "realesr-animevideov3-x4.param"]);
        assert_eq!(fs::read_dir(data.join(ENGINES_DIR)).unwrap().count(), 1);
        assert!(!tmp.join("outside.txt").exists() && !data.join("outside.txt").exists());

        // a part of the engine deleted since: it is no longer counted as there
        fs::remove_file(dir.join("models").join("realesr-animevideov3-x4.bin")).unwrap();
        assert!(installed(&data, &release).is_none());
        // an engine kept with the earlier model only: not counted as there, replaced when downloaded
        fs::remove_file(dir.join("models").join("realesr-animevideov3-x4.param")).unwrap();
        fs::write(dir.join("models").join("realesrgan-x4plus.bin"), b"old").unwrap();
        fs::write(dir.join("models").join("realesrgan-x4plus.param"), b"old").unwrap();
        assert!(installed(&data, &release).is_none());
        install(&data, &release, &copies(good.clone()), &never, &|_, _| {}).unwrap();
        assert!(installed(&data, &release).is_some());
        assert!(!dir.join("models").join("realesrgan-x4plus.bin").exists());
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn a_download_that_never_ends_is_stopped_at_the_size_of_the_archive() {
        let (url, _) = crate::net::testing::endless();
        let tmp = std::env::temp_dir().join(format!("armarius-enhance-endless-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        let told = RefCell::new(0u64);
        let error = fetch_to(&url, 1 << 20, &tmp.join("engine.zip.part"), "enhanceDownloadFailed", &AtomicBool::new(false), &|done, _| *told.borrow_mut() = done).unwrap_err();
        assert_eq!((error.code, error.detail.as_str()), ("enhanceDownloadFailed", "the answer is larger than 1 MB: the download was stopped there"));
        assert!(*told.borrow() <= 1 << 20);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn tells_a_missing_graphics_card_from_another_failure() {
        assert_eq!(diagnose("invalid gpu device", Some(-1)).code, "enhanceNoVulkan");
        assert_eq!(diagnose("vkCreateInstance failed -9", Some(1)).code, "enhanceNoVulkan");
        assert_eq!(diagnose("error while loading shared libraries: libvulkan.so.1", Some(127)).code, "enhanceNoVulkan");
        // Windows: vulkan-1.dll was not found
        let missing = diagnose("", Some(0xC000_0135u32 as i32));
        assert_eq!(missing.code, "enhanceNoVulkan");
        assert!(missing.detail.starts_with("exit code"));
        let other = diagnose("decode image in.png failed", Some(0));
        assert_eq!((other.code, other.detail.as_str()), ("enhanceFailed", "decode image in.png failed"));
        assert_eq!(diagnose("", None).code, "enhanceFailed");

        assert_eq!(percent("12.50%\r"), Some(12.5));
        assert_eq!(percent("100.00%"), Some(100.0));
        assert_eq!(percent("8,33%"), Some(8.33));
        assert_eq!(percent("[0 AMD Radeon]  queueC=1[2]"), None);
        assert_eq!(percent("250%"), None);
    }

    #[test]
    fn says_so_when_the_engine_cannot_start() {
        let tmp = std::env::temp_dir().join(format!("armarius-enhance-start-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let engine = Engine::Program { program: tmp.join("not-there").join("engine"), models: tmp.join("models") };
        let error = run_engine(&engine, ncnn::Device::Auto, &tmp.join("in.png"), &tmp.join("out.png"), &AtomicBool::new(false), &|_| {}).unwrap_err();
        // (a computer without Vulkan says that first)
        assert!(["enhanceFailed", "enhanceNoVulkan"].contains(&error.code), "{error}");
        assert!(!tmp.join("out.png").exists());
        let _ = fs::remove_dir_all(tmp);
    }

    /// The real engine on a real cover, in a temporary library. Downloads the engine (about
    /// 45 MB) unless ARMARIUS_ENHANCE_DATA names a data folder that already holds it.
    /// `ARMARIUS_ENHANCE_COVER=<image> cargo test --lib real_engine -- --ignored --nocapture`
    #[test]
    #[ignore = "downloads and runs the real engine"]
    fn real_engine_sharpens_a_real_cover() {
        let image = PathBuf::from(std::env::var_os("ARMARIUS_ENHANCE_COVER").expect("ARMARIUS_ENHANCE_COVER: the image to sharpen"));
        let (tmp, library, own_data, id) = library("real");
        // the index of the temporary library is in `own_data`; the engine may be kept elsewhere
        let kept = std::env::var_os("ARMARIUS_ENHANCE_DATA").map(PathBuf::from);
        if let Some(kept) = &kept {
            let engines = kept.join(ENGINES_DIR);
            if engines.is_dir() {
                copy_dir(&engines, &own_data.join(ENGINES_DIR));
            }
        }
        edit::set_cover(&library, &own_data, id, &image, 10).unwrap();
        let known = status(&library, &own_data, id).unwrap();
        println!("before: {:?}; on a white page: {}; blurry: {}; engine already here: {}", known.cover, known.margins, known.blurry, known.installed);
        assert!(known.supported && known.small);

        // without the user's agreement, nothing is downloaded
        if !known.installed {
            let refused = run(&library, &own_data, id, false, 20, &AtomicBool::new(false), &|_| {});
            assert_eq!(refused.unwrap_err().code, "enhanceEngineMissing");
        }
        let started = Instant::now();
        let last = RefCell::new(None);
        let done = run(&library, &own_data, id, true, 1_795_429_800, &AtomicBool::new(false), &|p| {
            let phase = std::mem::discriminant(&p);
            if last.borrow().as_ref().map(std::mem::discriminant) != Some(phase) {
                println!("{p:?}");
            }
            *last.borrow_mut() = Some(p);
        })
        .unwrap();
        println!("last progress: {:?}", last.borrow());
        println!("after: {:?} in {:.1} s", done.after, started.elapsed().as_secs_f32());
        // (a cover on a white page is enlarged without it: its size does not come from the page's)
        if !known.margins {
            assert_eq!(capped(done.before.w * SCALE, done.before.h * SCALE), (done.after.w, done.after.h));
        }
        assert_eq!(size_of(&edit::cover(&library, &own_data, id).unwrap()), (done.after.w, done.after.h));
        assert_eq!(edit::details(&library, &own_data, id).unwrap().sources["cover"].last().unwrap().code, "coverEnhanced");
        if let Some(out) = std::env::var_os("ARMARIUS_ENHANCE_OUT") {
            fs::write(out, edit::cover(&library, &own_data, id).unwrap()).unwrap();
        }
        if let Some(kept) = kept.filter(|kept| !kept.join(ENGINES_DIR).join(ENGINE_DIR).is_dir()) {
            copy_dir(&own_data.join(ENGINES_DIR), &kept.join(ENGINES_DIR));
        }
        edit::undo(&library, &own_data, id).unwrap();
        assert_eq!(size_of(&edit::cover(&library, &own_data, id).unwrap()), (done.before.w, done.before.h));
        crate::folder::index::close(&own_data);
        let _ = fs::remove_dir_all(tmp);
    }

    fn copy_dir(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap().flatten() {
            let target = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy_dir(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }
}
