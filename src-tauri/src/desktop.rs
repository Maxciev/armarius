//! The desktop Armarius is opened on, where it asks something of the window (Linux only; a
//! Windows or a Mac is none of these).
//!
//! Two things, both read from what the session says of itself, before any window is made:
//!
//! - **A desktop that lays its windows out itself** (Hyprland, Sway, i3, niri and the like) gives
//!   a window the size of its place, whatever the window asks. A smallest size is then a size the
//!   window keeps drawing at while the desktop shows it in a smaller place: seen on Omarchy
//!   (Hyprland) on 2026-12-28, the window in half a screen was drawn 900 wide and squeezed into
//!   735, and every click fell beside what it aimed at. On such a desktop the window has no
//!   smallest size: it is drawn at the size it is given, and the pages narrow with it.
//! - **Omarchy** has a theme of its own in Armarius (`src/readyMade/omarchy.json`): the window is
//!   told, and wears it until the user chooses another (`src/host.ts`).

use std::path::Path;

/// The desktops that lay their windows out themselves, by the names they give in
/// `XDG_CURRENT_DESKTOP` or `XDG_SESSION_DESKTOP` (small letters).
const TILING: &[&str] = &["hyprland", "sway", "i3", "niri", "river", "dwl", "bspwm", "awesome", "xmonad", "qtile", "herbstluftwm", "leftwm", "spectrwm", "dwm"];

/// What such a desktop sets for its own programs, whatever the two names above say.
const TILING_SIGNS: &[&str] = &["HYPRLAND_INSTANCE_SIGNATURE", "SWAYSOCK", "I3SOCK", "NIRI_SOCKET"];

/// Where Omarchy is: the folder it is installed in (version 4), or the one its earlier versions
/// were cloned into, under the user's home.
const OMARCHY_INSTALLED: &str = "/usr/share/omarchy";
const OMARCHY_CLONED: &str = ".local/share/omarchy";

/// Whether the desktop lays the windows out itself, by what the session says (`said`: a
/// variable of the environment, nothing when it is not set or empty).
fn lays_out(said: impl Fn(&str) -> Option<String>) -> bool {
    if TILING_SIGNS.iter().any(|sign| said(sign).is_some()) {
        return true;
    }
    // (several names, the session's own first: "sway:wlroots", "ubuntu:GNOME")
    ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP"].iter().filter_map(|name| said(name)).any(|names| names.split(':').any(|name| TILING.contains(&name.trim().to_lowercase().as_str())))
}

/// Whether this is Omarchy: its session says where it is (`OMARCHY_PATH`, set for every program
/// it starts), or its folder is there.
fn is_omarchy(said: impl Fn(&str) -> Option<String>, there: impl Fn(&Path) -> bool) -> bool {
    if said("OMARCHY_PATH").is_some() || there(Path::new(OMARCHY_INSTALLED)) {
        return true;
    }
    said("HOME").is_some_and(|home| there(&Path::new(&home).join(OMARCHY_CLONED)))
}

fn environment(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.trim().is_empty())
}

/// True on a desktop where a window's smallest size cannot hold.
pub fn lays_windows_out() -> bool {
    cfg!(target_os = "linux") && lays_out(environment)
}

/// The desktop's name for the window, where it has a look of its own there.
pub fn name() -> Option<&'static str> {
    (cfg!(target_os = "linux") && is_omarchy(environment, Path::is_dir)).then_some("omarchy")
}

/// What the window's pages read before their own scripts: the desktop's name, when it has one.
pub fn script() -> Option<String> {
    name().map(|name| format!(r#"Object.defineProperty(window, "__ARMARIUS_DESKTOP__", {{ value: "{name}" }});"#))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session<'a>(set: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| set.iter().find(|(is, _)| *is == name).map(|(_, value)| (*value).to_owned())
    }

    #[test]
    fn a_desktop_that_lays_its_windows_out_is_known_by_its_name_or_its_sign() {
        // Omarchy's own session, as `default/hypr/envs.lua` sets it
        assert!(lays_out(session(&[("XDG_CURRENT_DESKTOP", "Hyprland"), ("XDG_SESSION_DESKTOP", "Hyprland")])));
        assert!(lays_out(session(&[("XDG_CURRENT_DESKTOP", "sway:wlroots")])));
        assert!(lays_out(session(&[("XDG_SESSION_DESKTOP", "i3")])));
        // (a program started from a shell that lost the names still has the desktop's sign)
        assert!(lays_out(session(&[("HYPRLAND_INSTANCE_SIGNATURE", "abc_1")])));
        assert!(lays_out(session(&[("XDG_CURRENT_DESKTOP", "GNOME"), ("NIRI_SOCKET", "/run/user/1000/niri.sock")])));
        // the desktops where the user sizes a window keep its smallest size
        for name in ["GNOME", "ubuntu:GNOME", "KDE", "XFCE", "X-Cinnamon", "MATE", "LXQt", "Pantheon"] {
            assert!(!lays_out(session(&[("XDG_CURRENT_DESKTOP", name)])), "{name}");
        }
        assert!(!lays_out(session(&[])));
    }

    #[test]
    fn omarchy_is_known_by_what_its_session_says_or_by_its_folder() {
        let nowhere = |_: &Path| false;
        assert!(is_omarchy(session(&[("OMARCHY_PATH", "/usr/share/omarchy")]), nowhere));
        assert!(is_omarchy(session(&[]), |folder: &Path| folder == Path::new("/usr/share/omarchy")));
        assert!(is_omarchy(session(&[("HOME", "/home/reader")]), |folder: &Path| folder == Path::new("/home/reader/.local/share/omarchy")));
        // Hyprland alone is not Omarchy
        assert!(!is_omarchy(session(&[("XDG_CURRENT_DESKTOP", "Hyprland"), ("HOME", "/home/reader")]), nowhere));
    }
}
