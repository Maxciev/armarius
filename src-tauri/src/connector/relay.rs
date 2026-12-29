//! `Armarius --mcp`, which an assistant starts and talks to on its standard input and output. It
//! carries what comes in to the Armarius that is open, through its door, and the answers back. None
//! open, it opens none until a tool is called: an assistant starts its relays with itself, and
//! starts again those that end, so that an Armarius opened then could not be kept closed. Until a
//! call it answers by itself what an assistant asks before any question (`carry`).
//!
//! It opens no library. Of the settings it reads one thing, and only when it finds no door, as it
//! starts and at a call: whether the connector is on. Off as it starts, it says so and ends; off at
//! a call, it says so to the assistant and opens nothing. What it tells of the tools depends on no
//! setting.
//!
//! It may be started with a handful of variables, inside another application's package, or while
//! another Armarius is open: it finds the data folder as the application does (`usual`), the user's
//! session where it was not told of it (`session`), and who is open (`presence`) before it starts
//! anything.
//!
//! What it cannot do is said to the assistant in answer to its call, and in one line on its error
//! output, which the assistants keep in their journals: a code of docs/CONNECTOR.md, then a few words.

use super::carry::{Door, Refusal, carry};
use super::door::{self, Knocked, Name};
use super::presence::{Who, who};
use crate::settings;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long an Armarius that was just started has to open its door (a first opening after an
/// update reads the library's folder again, and the door does not wait for it).
const OPENS_IN: Duration = Duration::from_secs(45);
/// How long one that is open already has to open it: it may have been opened just now.
const OPEN_ALREADY: Duration = Duration::from_secs(10);
/// How long one that ended as soon as it was started is given to be another's fault: the one that
/// was open, or was opening, is then seen.
const ENDED: Duration = Duration::from_secs(3);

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
    // (named now: the file may be replaced by an update while the relay stays, which is then no longer
    // the program of that name)
    let program = super::hosts::program();
    Some(run(&data, &identifier, OPENS_IN, move || start(&program, chosen.as_deref())))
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
type Started = Result<Option<Child>, Refusal>;

pub(super) fn run(data: &Path, identifier: &str, opens_in: Duration, start: impl Fn() -> Started + Send + Sync + 'static) -> i32 {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
        return refuse("io", "the relay could not start");
    };
    let code = runtime.block_on(async {
        // (one that is open is joined at once: its own list of tools is then the one told, and
        // Settings shows the assistant as it comes)
        let door = match door::knock(&Name::of(data)).await {
            Ok(door) => Some(Box::new(door) as Door),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                let (code, why) = failed(error);
                return refuse(code, &why);
            }
            Err(_) if !settings::load_file(data).connector.on => return refuse("connectorOff", OFF),
            Err(_) => None,
        };
        let (data, identifier, start) = (data.to_path_buf(), identifier.to_string(), Arc::new(start));
        let find = || {
            let (data, identifier, start) = (data.clone(), identifier.clone(), start.clone());
            async move { find(&data, &identifier, opens_in, || start()).await.map(|door| Box::new(door) as Door) }
        };
        carry(tokio::io::stdin(), tokio::io::stdout(), door, find).await;
        0
    });
    // (the standard input may still be read by a thread nothing can stop: it is not waited for)
    runtime.shutdown_background();
    code
}

const OFF: &str = "turn it on in Armarius, Settings, Assistant";

fn failed(error: io::Error) -> Refusal {
    match error.kind() {
        io::ErrorKind::PermissionDenied => ("connectorNotYours", "the connection of this name belongs to another user".to_string()),
        _ => ("io", format!("the connection could not be opened: {error}")),
    }
}

/// Lets a program live its own life. Its end is waited for by a thread and nobody else: some systems
/// keep a program that ended until then, and the relay may outlive several.
fn let_go(mut child: Child) {
    std::thread::spawn(move || child.wait());
}

/// The door of the Armarius that is open, or of the one it starts.
async fn find(data: &Path, identifier: &str, opens_in: Duration, start: impl FnOnce() -> Started) -> Result<Knocked, Refusal> {
    let mut started: Option<Child> = None;
    let found = look(data, identifier, opens_in, start, &mut started).await;
    if let Some(started) = started {
        let_go(started);
    }
    found
}

async fn look(data: &Path, identifier: &str, opens_in: Duration, start: impl FnOnce() -> Started, started: &mut Option<Child>) -> Result<Knocked, Refusal> {
    let name = Name::of(data);
    match door::knock(&name).await {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        other => return other.map_err(failed),
    }
    if !settings::load_file(data).connector.on {
        return Err(("connectorOff", OFF.into()));
    }
    // one that is open is not started again: that would bring its window forward, for nothing. (It
    // may be closing: the next is started once it is gone)
    let mut start = Some(start);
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
            let why = "another Armarius is open, on another data folder (or on this one, written another way): close it, then ask again";
            return Err(("connectorNoDoor", why.into()));
        }
        if open == Who::Nobody
            && let Some(start) = start.take()
        {
            // (it may have been turned off since, in the one that was closing)
            if !settings::load_file(data).connector.on {
                return Err(("connectorOff", OFF.into()));
            }
            *started = start()?;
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
            return Err(("connectorNoDoor", format!("Armarius was started, but stopped at once ({how})")));
        }
        let (long, why) = match start {
            Some(_) => (opens_in.min(OPEN_ALREADY), "Armarius is open, but its connector could not start: Settings, Assistant, says why"),
            None => (opens_in, "Armarius was started, but its connector did not answer"),
        };
        if since.elapsed() >= long {
            return Err(("connectorNoDoor", why.into()));
        }
    }
}

/// Starts Armarius, so that it lives its own life: it is the user's application, that the
/// assistant only caused to open, and must not close with it, nor hold its pipes.
fn start(program: &Path, data: Option<&Path>) -> Started {
    let failed = |error: io::Error| ("io", format!("Armarius could not be started: {error}"));
    // (an Armarius with a data folder of its own is told of it by a variable, which the desktop
    // would not pass on)
    let by_the_desktop = match data {
        Some(_) => Err("it has a data folder of its own".to_string()),
        None => opener(program).and_then(|mut opener| apart(quiet(&mut opener)).map_err(|error| error.to_string())),
    };
    match by_the_desktop {
        Ok(opener) => {
            let_go(opener);
            return Ok(None);
        }
        // (elsewhere there is no such way, and nothing to say of it)
        Err(why) if cfg!(any(windows, target_os = "macos")) => {
            let _ = writeln!(io::stderr(), "Armarius is started by the assistant's own program, not by the desktop ({why}): it may be closed with the assistant.");
        }
        Err(_) => {}
    }
    let mut command = Command::new(program);
    if let Some(data) = data {
        command.env("ARMARIUS_DATA_DIR", data);
    }
    #[cfg(target_os = "linux")]
    {
        let missing = super::session::missing();
        if !super::session::has_a_screen(missing) {
            let why = "no window can be opened from here: this program was given no screen (DISPLAY, WAYLAND_DISPLAY), and the user's session names none. Open Armarius, then ask again";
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
    let bundle = program.ancestors().find(|folder| folder.extension().is_some_and(|extension| extension == "app")).ok_or("it is not inside a Mac application")?;
    let mut command = Command::new("/usr/bin/open");
    command.arg(bundle);
    Ok(command)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn opener(_: &Path) -> Result<Command, String> {
    Err("this system has no such way".into())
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
}
