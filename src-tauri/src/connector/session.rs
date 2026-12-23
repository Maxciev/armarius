//! On Linux, what the user's session is and the relay was not told. An assistant may start its
//! programs with a handful of variables (the protocol's own kits pass six: HOME, LOGNAME, PATH,
//! SHELL, TERM, USER), and there is no desktop to ask to open Armarius, as there is on Windows and
//! on a Mac: without the screen's name no window opens. The user's own manager of services knows
//! it, in the desktops that tell it (GNOME, KDE and others do as the session starts).

use std::path::Path;

/// What is taken of the session when it was not given.
const TAKEN: [&str; 9] = ["DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR", "XDG_DATA_HOME", "XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP", "LANG"];

type Variables = Vec<(String, String)>;

/// The variables of the user's session this program was not given.
#[cfg(target_os = "linux")]
pub fn missing() -> &'static Variables {
    static ASKED: std::sync::OnceLock<Variables> = std::sync::OnceLock::new();
    ASKED.get_or_init(|| {
        let given = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").filter(|folder| !folder.is_empty()).map(std::path::PathBuf::from).or_else(super::door::runtime_folder);
        found(given, &told(runtime.as_deref()), runtime.as_deref())
    })
}

/// Whether there is a screen to open a window on, with these beside what was given.
#[cfg(target_os = "linux")]
pub fn has_a_screen(missing: &Variables) -> bool {
    ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()) || missing.iter().any(|(is, _)| is == name))
}

/// What the user's manager of services says of the session, a variable a line; nothing when there
/// is none, or when it does not answer within two seconds.
#[cfg(target_os = "linux")]
fn told(runtime: Option<&Path>) -> String {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let Some(runtime) = runtime else { return String::new() };
    let mut command = Command::new("systemctl");
    command.args(["--user", "show-environment"]).env("XDG_RUNTIME_DIR", runtime).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(mut asked) = command.spawn() else { return String::new() };
    let (says, said) = std::sync::mpsc::channel();
    let output = asked.stdout.take();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = output.map(|mut output| output.read_to_string(&mut text));
        let _ = says.send(text);
    });
    let text = said.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or_default();
    let _ = asked.kill();
    let _ = asked.wait();
    text
}

fn found(given: impl Fn(&str) -> bool, told: &str, runtime: Option<&Path>) -> Variables {
    let wanted = |name: &str| TAKEN.contains(&name) && !given(name);
    // (a value written `$'…'` holds what no name of a screen or of a folder does)
    let lines = told.lines().filter_map(|line| line.split_once('=')).filter(|(name, value)| wanted(name) && !value.is_empty() && !value.starts_with("$'"));
    let mut out: Variables = lines.map(|(name, value)| (name.to_string(), value.to_string())).collect();
    let mut add = |name: &str, value: Option<String>, unless: &[&str]| {
        let there = unless.iter().any(|name| given(name) || out.iter().any(|(is, _)| is == name));
        if let (false, Some(value)) = (there, value) {
            out.push((name.to_string(), value));
        }
    };
    // where the manager says nothing, what every session has in the user's folder
    let in_it = |file: &str| runtime.map(|folder| folder.join(file)).filter(|file| file.exists());
    add("XDG_RUNTIME_DIR", runtime.map(|folder| folder.to_string_lossy().into_owned()), &["XDG_RUNTIME_DIR"]);
    add("DBUS_SESSION_BUS_ADDRESS", in_it("bus").map(|bus| format!("unix:path={}", bus.display())), &["DBUS_SESSION_BUS_ADDRESS"]);
    add("WAYLAND_DISPLAY", in_it("wayland-0").map(|_| "wayland-0".into()), &["WAYLAND_DISPLAY", "DISPLAY"]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_not_given_is_taken_from_the_session() {
        let told = "HOME=/home/ada\nDISPLAY=:0\nDBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus\nXDG_DATA_HOME=/data/ada\nXAUTHORITY=$'/odd\\n'\nSSH_AUTH_SOCK=/run/ssh\nLANG=\n";
        let names = |out: &Variables| out.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>();
        assert_eq!(names(&found(|_| false, told, None)), ["DISPLAY=:0", "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus", "XDG_DATA_HOME=/data/ada"]);
        // what was given is left as it is
        assert_eq!(names(&found(|name| name != "DISPLAY", told, None)), ["DISPLAY=:0"]);
        // nobody to ask: the user's folder has the bus and the screen
        let folder = std::env::temp_dir().join(format!("armarius-session-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(!has_the_screen(&found(|_| false, "", Some(&folder))));
        std::fs::write(folder.join("bus"), "").unwrap();
        std::fs::write(folder.join("wayland-0"), "").unwrap();
        let out = found(|_| false, "", Some(&folder));
        assert!(has_the_screen(&out) && names(&out).contains(&format!("DBUS_SESSION_BUS_ADDRESS=unix:path={}", folder.join("bus").display())), "{out:?}");
        assert!(!has_the_screen(&found(|name| name == "DISPLAY", "", Some(&folder))), "the screen given is the one");
        let _ = std::fs::remove_dir_all(&folder);
    }

    fn has_the_screen(out: &Variables) -> bool {
        out.iter().any(|(name, _)| name == "DISPLAY" || name == "WAYLAND_DISPLAY")
    }
}
