//! `Armarius --mcp`, which an assistant starts and talks to on its standard input and output. A
//! relay and nothing else: it carries what comes in to the Armarius that is open, through its
//! door, and the answers back, without reading a word of them. None open, it starts one and waits
//! for its door.
//!
//! It opens no library. Of the settings it reads one thing, and only when it finds no door:
//! whether the connector is on. Without it, a connector turned off would open Armarius's window
//! each time the assistant starts, for nothing.
//!
//! It may be started with a handful of variables, inside another application's package, or while
//! another Armarius is open: it finds the data folder as the application does (`usual`), the user's
//! session where it was not told of it (`session`), and who is open (`presence`) before it starts
//! anything.
//!
//! What it cannot do is said in one line on its error output, which the assistants keep in their
//! journals: a code of docs/CONNECTOR.md, then a few words.

use super::door::{self, Knocked, Name};
use super::presence::{Who, who};
use crate::settings;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// How long an Armarius that was just started has to open its door (a first opening after an
/// update reads the library's folder again, and the door does not wait for it).
const OPENS_IN: Duration = Duration::from_secs(45);
/// How long one that is open already has to open it: it may have been opened just now.
const OPEN_ALREADY: Duration = Duration::from_secs(10);
/// How long one that ended as soon as it was started is given to be another's fault: the one that
/// was open, or was opening, is then seen.
const ENDED: Duration = Duration::from_secs(3);
/// Once the assistant has said its last word, the answers still coming are carried until none
/// has come for so long, and no longer than so long in all.
const QUIET: Duration = Duration::from_secs(1);
const LAST_ANSWERS: Duration = Duration::from_secs(5);

/// Runs the relay when the program was started with `--mcp`, and gives its exit code. Asked by
/// `main` before anything else, as `folder::ncnn::worker` is.
pub fn asked(args: &[OsString]) -> Option<i32> {
    if args.get(1)? != "--mcp" {
        return None;
    }
    let chosen = chosen(&args[2..], std::env::var_os("ARMARIUS_DATA_DIR"));
    let identifier = crate::context().config().identifier.clone();
    let Some(data) = chosen.clone().or_else(|| usual(&identifier)) else {
        return Some(refuse("io", "the data folder is not known"));
    };
    Some(run(&data, &identifier, OPENS_IN, || start(chosen.as_deref())))
}

/// The usual data folder, as the application finds it (Tauri's `app_data_dir`): the system is asked,
/// not the variables an assistant happened to pass on. On Linux the system is a variable of the
/// user's session, looked for there when it was not given.
pub(super) fn usual(identifier: &str) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some((_, folder)) = super::session::missing().iter().find(|(name, folder)| name == "XDG_DATA_HOME" && Path::new(folder).is_absolute()) {
        return Some(Path::new(folder).join(identifier));
    }
    Some(crate::migrate::system_folders().first()?.join(identifier))
}

/// The data folder that was chosen: on the line (`--data-dir`, as `connector_host` writes it for
/// an Armarius that has one), or as Armarius itself is told of it.
fn chosen(args: &[OsString], variable: Option<OsString>) -> Option<PathBuf> {
    let said = args.iter().position(|arg| arg == "--data-dir").and_then(|at| args.get(at + 1).cloned());
    said.or(variable).filter(|folder| !folder.is_empty()).map(PathBuf::from)
}

fn refuse(code: &str, why: &str) -> i32 {
    let _ = writeln!(io::stderr(), "{code}: {why}");
    1
}

/// What the relay started: the program, when it is one of its own and not the desktop's; or why
/// nothing was, by its code.
type Started = Result<Option<Child>, (&'static str, String)>;

pub(super) fn run(data: &Path, identifier: &str, opens_in: Duration, start: impl FnOnce() -> Started) -> i32 {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        return refuse("io", "the relay could not start");
    };
    let code = runtime.block_on(async {
        match find(data, identifier, opens_in, start).await {
            Ok(door) => match carry(door, tokio::io::stdin(), tokio::io::stdout()).await {
                End::Assistant => 0,
                End::Armarius => {
                    let _ = writeln!(io::stderr(), "Armarius closed the door: it was closed, or its connector was turned off.");
                    0
                }
            },
            Err((code, why)) => refuse(code, &why),
        }
    });
    // (the standard input may still be read by a thread nothing can stop: it is not waited for)
    runtime.shutdown_background();
    code
}

/// The door of the Armarius that is open, or of the one it starts.
async fn find(data: &Path, identifier: &str, opens_in: Duration, start: impl FnOnce() -> Started) -> Result<Knocked, (&'static str, String)> {
    let name = Name::of(data);
    let failed = |error: io::Error| match error.kind() {
        io::ErrorKind::PermissionDenied => ("connectorNotYours", "the door of this name is another user's".to_string()),
        _ => ("io", format!("the door did not open: {error}")),
    };
    match door::knock(&name).await {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        other => return other.map_err(failed),
    }
    if !settings::load_file(data).connector.on {
        return Err(("connectorOff", "turn it on in Armarius, Settings, Assistant".into()));
    }
    // one that is open is not started again: that would bring its window forward, for nothing. (It
    // may be closing: the next is started once it is gone)
    let mut start = Some(start);
    let mut started: Option<Child> = None;
    let mut since = Instant::now();
    let mut ended: Option<(Instant, String)> = None;
    loop {
        let mut open = who(identifier, data);
        if open == Who::OnAnother {
            // (looked at twice: the names of one that is closing do not go at the same instant)
            tokio::time::sleep(Duration::from_millis(50)).await;
            open = who(identifier, data);
        }
        if open == Who::OnAnother {
            let why = "another Armarius is open, on another data folder (or on this one, written another way): close it, then start the assistant again";
            return Err(("connectorNoDoor", why.into()));
        }
        if open == Who::Nobody
            && let Some(start) = start.take()
        {
            started = start()?;
            since = Instant::now();
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        match door::knock(&name).await {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            other => return other.map_err(failed),
        }
        if ended.is_none()
            && let Some(Ok(Some(status))) = started.as_mut().map(Child::try_wait)
        {
            ended = Some((Instant::now(), status.to_string()));
        }
        if let Some((when, how)) = &ended
            && when.elapsed() > ENDED
            && open == Who::Nobody
        {
            return Err(("connectorNoDoor", format!("Armarius was started, and ended at once ({how})")));
        }
        let (long, why) = match start {
            Some(_) => (opens_in.min(OPEN_ALREADY), "Armarius is open, and its connector could not be: Settings, Assistant, says why"),
            None => (opens_in, "Armarius was started, and its connector did not answer"),
        };
        if since.elapsed() >= long {
            return Err(("connectorNoDoor", why.into()));
        }
    }
}

/// Who ended it.
#[derive(Debug, PartialEq)]
enum End {
    Assistant,
    Armarius,
}

/// Carries bytes both ways until either side is done.
async fn carry(door: impl AsyncRead + AsyncWrite, mut input: impl AsyncRead + Unpin, mut output: impl AsyncWrite + Unpin) -> End {
    let (mut answers, mut words) = tokio::io::split(door);
    let sending = async {
        // (an error is a door that closed: the answers' side sees it too)
        let _ = tokio::io::copy(&mut input, &mut words).await;
        let _ = words.flush().await;
    };
    tokio::pin!(sending);
    let mut said_all: Option<Instant> = None;
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let wait = said_all.map_or(Duration::MAX, |since| QUIET.min(LAST_ANSWERS.saturating_sub(since.elapsed())));
        tokio::select! {
            _ = &mut sending, if said_all.is_none() => said_all = Some(Instant::now()),
            read = answers.read(&mut buffer) => match read {
                Ok(0) | Err(_) => return if said_all.is_some() { End::Assistant } else { End::Armarius },
                Ok(length) => {
                    if output.write_all(&buffer[..length]).await.is_err() || output.flush().await.is_err() {
                        return End::Assistant;
                    }
                }
            },
            _ = tokio::time::sleep(wait), if said_all.is_some() => return End::Assistant,
        }
    }
}

/// Starts Armarius, so that it lives its own life: it is the user's application, that the
/// assistant only caused to open, and must not close with it, nor hold its pipes.
fn start(data: Option<&Path>) -> Started {
    let program = super::hosts::program();
    let failed = |error: io::Error| ("io", format!("Armarius could not be started: {error}"));
    // (an Armarius with a data folder of its own is told of it by a variable, which the desktop
    // would not pass on)
    let by_the_desktop = match data {
        Some(_) => Err("it has a data folder of its own".to_string()),
        None => opener(&program).and_then(|mut opener| apart(quiet(&mut opener)).map_err(|error| error.to_string())),
    };
    match by_the_desktop {
        Ok(_) => return Ok(None),
        // (elsewhere there is no such way, and nothing to say of it)
        Err(why) if cfg!(any(windows, target_os = "macos")) => {
            let _ = writeln!(io::stderr(), "Armarius is started by the assistant's own program, not by the desktop ({why}): it may be closed with the assistant.");
        }
        Err(_) => {}
    }
    let mut command = Command::new(&program);
    if let Some(data) = data {
        command.env("ARMARIUS_DATA_DIR", data);
    }
    #[cfg(target_os = "linux")]
    {
        let missing = super::session::missing();
        if !super::session::has_a_screen(missing) {
            let why =
                "no window can be opened from here: this program was told of no screen (DISPLAY, WAYLAND_DISPLAY), and the user's session says none. Open Armarius, then start the assistant again";
            return Err(("connectorNoDoor", why.into()));
        }
        command.envs(missing.iter().map(|(name, value)| (name, value)));
    }
    #[cfg(target_os = "linux")]
    if let Ok(appdir) = std::env::var("APPDIR") {
        // (the relay runs from an AppImage: what it starts is another, and is not given its folders)
        let variables = std::env::vars_os().filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)));
        for (name, left) in crate::without_the_appimage(variables, &appdir) {
            match left {
                Some(left) => command.env(name, left),
                None => command.env_remove(name),
            };
        }
    }
    apart(quiet(&mut command)).map(Some).map_err(failed)
}

/// Nothing of what the assistant speaks through is given to it.
fn quiet(command: &mut Command) -> &mut Command {
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
}

/// The system's own way of opening an application, as a double click does. On Windows an
/// assistant may be a packaged application, whose programs are shown their own copy of the
/// application folders, and are ended with it: an Armarius it started itself would keep the user's
/// settings and index in that copy. The desktop is asked instead, whose programs are nobody's.
/// Why it cannot be, otherwise.
#[cfg(windows)]
fn opener(program: &Path) -> Result<Command, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    let mut folder = [0u16; 512];
    // SAFETY: a buffer as long as is said; what is longer is only told by its length
    let length = unsafe { GetSystemWindowsDirectoryW(folder.as_mut_ptr(), folder.len() as u32) } as usize;
    let explorer = PathBuf::from(OsString::from_wide(folder.get(..length).filter(|name| !name.is_empty()).ok_or("the system does not say where Windows is")?)).join("explorer.exe");
    if !explorer.is_file() {
        return Err(format!("{} is not there", explorer.display()));
    }
    let mut command = Command::new(explorer);
    command.arg(program);
    Ok(command)
}

#[cfg(target_os = "macos")]
fn opener(program: &Path) -> Result<Command, String> {
    let bundle = program.ancestors().find(|folder| folder.extension().is_some_and(|extension| extension == "app")).ok_or("it is not in an application of the Mac's")?;
    let mut command = Command::new("/usr/bin/open");
    command.arg(bundle);
    Ok(command)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn opener(_: &Path) -> Result<Command, String> {
    Err("there is no such way here".into())
}

/// Starts a program that neither ends with the assistant's, nor holds what it speaks through.
#[cfg(windows)]
pub(super) fn apart(command: &mut Command) -> io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    use windows_sys::Win32::System::Threading::CREATE_BREAKAWAY_FROM_JOB;
    // a program started is given every handle that can be handed on, the assistant's pipes among
    // them: it would wait for their end until Armarius is closed
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: handles of this process; one that is not there is refused, which changes nothing
        unsafe { SetHandleInformation(GetStdHandle(which), HANDLE_FLAG_INHERIT, 0) };
    }
    // out of the group of programs the assistant ends with it, where the system lets it
    command.creation_flags(CREATE_BREAKAWAY_FROM_JOB).spawn().or_else(|_| command.creation_flags(0).spawn())
}

#[cfg(unix)]
pub(super) fn apart(command: &mut Command) -> io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt;
    command.process_group(0).spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_mcp_makes_a_relay_and_its_data_folder_is_the_one_said() {
        let args = |args: &[&str]| args.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!((asked(&args(&["Armarius"])), asked(&args(&["Armarius", "a book.epub"])), asked(&args(&["Armarius", "book", "--mcp"]))), (None, None, None));
        let folder = |line: &[&str], variable: Option<&str>| chosen(&args(line), variable.map(OsString::from));
        assert_eq!(folder(&["--data-dir", "said"], Some("variable")), Some("said".into()));
        assert_eq!(folder(&[], Some("variable")), Some("variable".into()));
        assert_eq!((folder(&[], None), folder(&[], Some("")), folder(&["--data-dir"], None)), (None, None, None));
    }

    /// What `carry` gives the assistant, and who ended it, when Armarius answers each line after
    /// `slow`, and either side ends.
    fn carried(lines: &'static str, slow: Duration, closes: bool) -> (String, End) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let (ours, theirs) = tokio::io::duplex(64);
            tokio::spawn(async move {
                let (read, mut write) = tokio::io::split(theirs);
                let mut lines = tokio::io::AsyncBufReadExt::lines(tokio::io::BufReader::new(read));
                while let Ok(Some(line)) = lines.next_line().await {
                    tokio::time::sleep(slow).await;
                    let _ = write.write_all(format!("{line}!\n").as_bytes()).await;
                    if closes {
                        return;
                    }
                }
                std::future::pending::<()>().await;
            });
            let (mut assistant, input) = tokio::io::duplex(1024);
            assistant.write_all(lines.as_bytes()).await.unwrap();
            if !closes {
                drop(assistant);
            }
            let mut output = Vec::new();
            let end = carry(ours, input, &mut output).await;
            (String::from_utf8(output).unwrap(), end)
        })
    }

    #[test]
    fn the_last_answers_are_carried_after_the_last_word() {
        let long: &'static str = Box::leak(format!("{}\ntwo\n", "x".repeat(200)).into_boxed_str());
        let (said, end) = carried(long, Duration::from_millis(100), false);
        assert_eq!((said, end), (format!("{}!\ntwo!\n", "x".repeat(200)), End::Assistant));
        // and the relay ends with Armarius when it is Armarius that goes
        assert_eq!(carried("one\n", Duration::ZERO, true), ("one!\n".into(), End::Armarius));
    }
}
