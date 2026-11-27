//! calibre's converter, `ebook-convert`, run as a program of its own.
//!
//! Librarian ships none of calibre: it uses the copy the user has installed, found in the usual
//! places, or the program a path in the settings (or `LIBRARIAN_EBOOK_CONVERT`) names, or the
//! converter Librarian downloaded from calibre's site when the user asked (`download.rs`).

use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A large illustrated book can take minutes; a converter that has said nothing for this long is
/// stopped.
const TIME_LIMIT: Duration = Duration::from_secs(20 * 60);

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Engine {
    pub program: PathBuf,
    /// "calibre 9.19.0".
    pub version: String,
    /// Librarian's own copy, downloaded for it: its settings are kept in Librarian's data folder,
    /// not in the user's.
    pub own: bool,
    #[serde(skip)]
    pub config: Option<PathBuf>,
}

#[cfg(windows)]
const PROGRAM: &str = "ebook-convert.exe";
#[cfg(not(windows))]
const PROGRAM: &str = "ebook-convert";

/// Where calibre puts `ebook-convert` when it is installed, on this system.
fn usual_places() -> Vec<PathBuf> {
    let mut places = Vec::new();
    #[cfg(windows)]
    {
        for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Some(dir) = std::env::var_os(var) {
                places.push(PathBuf::from(dir).join("Calibre2").join(PROGRAM));
            }
        }
        // calibre Portable, unpacked in the user's folder or next to Librarian
        let mut bases: Vec<PathBuf> = ["USERPROFILE", "LOCALAPPDATA"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
        if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
            bases.push(dir);
        }
        for base in bases {
            places.push(base.join("Calibre Portable").join("Calibre").join(PROGRAM));
        }
    }
    #[cfg(target_os = "macos")]
    {
        places.push(PathBuf::from("/Applications/calibre.app/Contents/MacOS").join(PROGRAM));
        if let Some(home) = std::env::var_os("HOME") {
            places.push(PathBuf::from(home).join("Applications/calibre.app/Contents/MacOS").join(PROGRAM));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        places.push(PathBuf::from("/opt/calibre").join(PROGRAM));
        places.push(PathBuf::from("/usr/bin").join(PROGRAM));
        places.push(PathBuf::from("/usr/local/bin").join(PROGRAM));
    }
    places
}

fn on_path() -> Vec<PathBuf> {
    std::env::var_os("PATH").map(|path| std::env::split_paths(&path).map(|dir| dir.join(PROGRAM)).collect()).unwrap_or_default()
}

#[cfg(windows)]
fn spawn(command: &mut Command) -> std::io::Result<Child> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW).spawn()
}

#[cfg(not(windows))]
fn spawn(command: &mut Command) -> std::io::Result<Child> {
    command.spawn()
}

/// "ebook-convert.exe (calibre 9.19.0)" → "calibre 9.19.0".
fn version_of(program: &Path, config: Option<&Path>) -> Option<String> {
    let mut command = Command::new(program);
    if let Some(config) = config {
        command.env("CALIBRE_CONFIG_DIRECTORY", config);
    }
    command.arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let output = spawn(&mut command).ok()?.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let start = text.find("calibre")?;
    let rest = &text[start..];
    Some(rest[..rest.find(')').unwrap_or(rest.len())].trim().to_string())
}

/// The converter, if there is one: `chosen` (a path the user gave) first, then calibre where it is
/// installed (kept up to date by the user), then Librarian's own copy (`own`: its program and the
/// folder for its settings), then the system's `PATH`.
pub fn find(chosen: Option<&Path>, own: Option<(PathBuf, PathBuf)>) -> Option<Engine> {
    let env = std::env::var_os("LIBRARIAN_EBOOK_CONVERT").map(PathBuf::from);
    let theirs = chosen.map(Path::to_path_buf).into_iter().chain(env).chain(usual_places()).map(|p| (p, None));
    let ours = own.into_iter().map(|(program, config)| (program, Some(config)));
    theirs.chain(ours).chain(on_path().into_iter().map(|p| (p, None))).filter(|(p, _)| p.is_file()).find_map(|(program, config)| {
        let version = version_of(&program, config.as_deref())?;
        Some(Engine { program, version, own: config.is_some(), config })
    })
}

/// The card's details, given to the converter so that the new file says what the card says.
#[derive(Clone, Debug, Default)]
pub struct Details {
    pub title: String,
    pub authors: Vec<String>,
    pub series: Option<(String, f64)>,
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub published: Option<String>,
    pub isbn: Option<String>,
    pub tags: Vec<String>,
    pub description: Option<String>,
    pub cover: Option<PathBuf>,
}

impl Details {
    fn args(&self) -> Vec<String> {
        let mut args = vec!["--title".into(), self.title.clone()];
        if !self.authors.is_empty() {
            // calibre separates authors with "&"
            args.extend(["--authors".into(), self.authors.join(" & ")]);
        }
        if let Some((name, index)) = &self.series {
            args.extend(["--series".into(), name.clone(), "--series-index".into(), index.to_string()]);
        }
        let optional = [("--language", &self.language), ("--publisher", &self.publisher), ("--pubdate", &self.published), ("--isbn", &self.isbn), ("--comments", &self.description)];
        for (flag, value) in optional {
            if let Some(value) = value.as_ref().filter(|v| !v.trim().is_empty()) {
                args.extend([flag.to_string(), value.clone()]);
            }
        }
        if !self.tags.is_empty() {
            args.extend(["--tags".into(), self.tags.join(",")]);
        }
        if let Some(cover) = &self.cover {
            args.extend(["--cover".into(), cover.to_string_lossy().into_owned()]);
        }
        args
    }
}

/// "34% Running transforms on e-book…" → 34.
fn percent(line: &str) -> Option<f32> {
    let digits = line.trim_start().split('%').next()?;
    digits.trim().parse::<f32>().ok().filter(|p| (0.0..=100.0).contains(p))
}

/// Why the converter made nothing, from what it said.
fn diagnose(log: &[String], code: Option<i32>) -> AppError {
    let all = log.join("\n");
    if all.contains("DRMError") || all.contains(" DRM") {
        return AppError::new("convertDrm", "");
    }
    // a page too long to be cut where the converter wants (EPUB and KEPUB are cut in pieces of
    // 260 KB for old readers): done again in one piece
    if all.contains("SplitError") {
        return AppError::new(SPLIT, "");
    }
    let said: Vec<&String> = log.iter().filter(|l| !l.trim().is_empty()).collect();
    let tail = said[said.len().saturating_sub(4)..].iter().map(|l| l.as_str()).collect::<Vec<_>>().join(" | ");
    AppError::new("convertFailed", if tail.is_empty() { format!("exit code {}", code.unwrap_or(-1)) } else { tail })
}

const SPLIT: &str = "convertSplit";

/// Converts `input` into `output`, whose extension gives the format (`.kepub` for KEPUB).
/// `progress` is told how far it is, from 0 to 100.
pub fn run(engine: &Engine, input: &Path, output: &Path, details: &Details, cancel: &AtomicBool, progress: &dyn Fn(f32)) -> AppResult<()> {
    match run_with(engine, input, output, details, &[], cancel, progress) {
        Err(e) if e.code == SPLIT => run_with(engine, input, output, details, &["--flow-size", "0"], cancel, progress).map_err(|e| {
            if e.code == SPLIT { AppError::new("convertFailed", "a page cannot be cut") } else { e }
        }),
        other => other,
    }
}

#[allow(clippy::too_many_arguments)]
fn run_with(engine: &Engine, input: &Path, output: &Path, details: &Details, extra: &[&str], cancel: &AtomicBool, progress: &dyn Fn(f32)) -> AppResult<()> {
    let mut command = Command::new(&engine.program);
    command.arg(input).arg(output).args(details.args()).args(extra);
    if let Some(config) = &engine.config {
        command.env("CALIBRE_CONFIG_DIRECTORY", config);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // (the converter speaks the system's language; its progress lines start with a number all the same)
    let mut child = spawn(&mut command).map_err(|e| AppError::new("convertFailed", format!("{}: {e}", engine.program.display())))?;

    let (said, heard) = mpsc::channel::<String>();
    let readers: Vec<_> = [child.stdout.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>), child.stderr.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>)]
        .into_iter()
        .flatten()
        .map(|stream| {
            let said = said.clone();
            std::thread::spawn(move || {
                let mut lines = BufReader::new(stream);
                let mut line = Vec::new();
                while lines.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                    if said.send(String::from_utf8_lossy(&line).trim_end().to_string()).is_err() {
                        break;
                    }
                    line.clear();
                }
            })
        })
        .collect();
    drop(said);
    let mut log: Vec<String> = Vec::new();
    let mut last_heard = Instant::now();
    let listen = |log: &mut Vec<String>, last_heard: &mut Instant| {
        while let Ok(line) = heard.try_recv() {
            *last_heard = Instant::now();
            if let Some(p) = percent(&line) {
                progress(p);
            }
            log.push(line);
            if log.len() > 400 {
                log.drain(..200);
            }
        }
    };
    let status = loop {
        listen(&mut log, &mut last_heard);
        let stop = if cancel.load(Ordering::Relaxed) {
            Some(AppError::new("cancelled", ""))
        } else if last_heard.elapsed() > TIME_LIMIT {
            Some(AppError::new("convertFailed", "the converter did not finish"))
        } else {
            None
        };
        if let Some(error) = stop {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(output);
            return Err(error);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(80)),
            Err(e) => {
                let _ = child.kill();
                return Err(AppError::new("convertFailed", e));
            }
        }
    };
    for reader in readers {
        let _ = reader.join();
    }
    listen(&mut log, &mut last_heard);
    if status.success() && fs::metadata(output).is_ok_and(|m| m.len() > 0) {
        return Ok(());
    }
    let _ = fs::remove_file(output);
    Err(diagnose(&log, status.code()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_converters_progress_in_any_language() {
        assert_eq!(percent("34% Running transforms on e-book..."), Some(34.0));
        assert_eq!(percent("1% Conversion de l’entrée en HTML…"), Some(1.0));
        assert_eq!(percent("  67% Exécution de l'extension AZW3 Output"), Some(67.0));
        assert_eq!(percent("Split into 2 parts"), None);
        assert_eq!(percent("InputFormatPlugin: EPUB Input running"), None);
    }

    #[test]
    fn gives_the_cards_details() {
        let details = Details {
            title: "Mort".into(),
            authors: vec!["Terry Pratchett".into(), "Someone Else".into()],
            series: Some(("Discworld".into(), 4.0)),
            language: Some("eng".into()),
            description: Some("  ".into()),
            tags: vec!["Fantasy".into(), "Humour".into()],
            ..Details::default()
        };
        let args = details.args();
        assert_eq!(args, ["--title", "Mort", "--authors", "Terry Pratchett & Someone Else", "--series", "Discworld", "--series-index", "4", "--language", "eng", "--tags", "Fantasy,Humour"]);
    }

    #[test]
    fn says_when_a_file_is_protected() {
        let log = vec!["Traceback…".to_string(), "calibre.ebooks.DRMError: This file is locked with DRM.".to_string()];
        assert_eq!(diagnose(&log, Some(1)).code, "convertDrm");
        assert_eq!(diagnose(&["".into()], Some(2)).detail, "exit code 2");
        let split = vec!["calibre.ebooks.oeb.transforms.split.SplitError: Could not find reasonable point at which to split".to_string()];
        assert_eq!(diagnose(&split, Some(1)).code, SPLIT);
    }
}
