//! Where the window opens, and how large.
//!
//! The first time, it takes a share of the free area of its screen (what the taskbar or the dock
//! leaves) and stands in the middle of it: a window of one fixed size was larger than a small
//! screen, and stood out of it at the bottom. From then on it opens where it was left and as
//! large as it was left, when that place still is on a screen; what stands out of the screen is
//! brought back into it.
//!
//! The place left is kept in the data folder (`window-place.json`), written when the window
//! closes. The window is made unseen, put in its place, then shown: it is never seen to jump.
//!
//! Lengths are the screen's own pixels and take the window's frame in, unless said otherwise.

use crate::durable;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent};

/// The file of the place the window was left at, in the data folder.
const FILE: &str = "window-place.json";

/// The share of the screen's free area the window takes the first time: its width, its height.
const SHARE: (f64, f64) = (0.85, 0.88);

/// The largest the window is the first time, in the points of the interface: on a very large
/// screen a share of it would be more than the pages have a use for.
const MOST: (f64, f64) = (1680.0, 1050.0);

/// The smallest the window is the first time, in points and without its frame: what the pages
/// were drawn for. From there the user makes it as small as `tauri.conf.json` lets it be, where
/// the pages are those of a tile (`src/narrow.ts`).
const FIRST_LEAST: (f64, f64) = (900.0, 600.0);

/// How far a window left may stand out of its screen at the left, the right and the bottom, in
/// points: Windows gives a window an edge that is not drawn, and a window put against the side
/// of the screen stands out by it.
const EDGE: f64 = 8.0;

/// A rectangle of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    fn holds(&self, (x, y): (i64, i64)) -> bool {
        let (left, top) = (i64::from(self.x), i64::from(self.y));
        x >= left && x < left + i64::from(self.width) && y >= top && y < top + i64::from(self.height)
    }

    fn middle(&self) -> (i64, i64) {
        (i64::from(self.x) + i64::from(self.width / 2), i64::from(self.y) + i64::from(self.height / 2))
    }
}

/// A screen: what it leaves free for windows, and how many of its pixels make a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub free: Area,
    pub scale: f64,
}

/// The place the window was left at, as the file keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Left {
    /// Where it was when it was neither maximized, nor minimized, nor on the whole screen.
    #[serde(flatten)]
    pub place: Area,
    /// The scale of the screen it was on.
    pub scale: f64,
    pub maximized: bool,
}

/// A length of so many points, in the pixels of a screen (or a share of a length).
fn pixels(points: f64, scale: f64) -> u32 {
    // (a length of a screen: far below what a u32 holds)
    (points * scale).round().max(0.0) as u32
}

/// The window's place the first time on a screen: a share of what is free, in the middle of it.
/// `least` is the smallest the window is then, in points and with its frame.
pub fn first(screen: &Screen, least: (f64, f64)) -> Area {
    let free = screen.free;
    let length = |free: u32, share: f64, most: f64, least: f64| pixels(f64::from(free), share).min(pixels(most, screen.scale)).max(pixels(least, screen.scale)).min(free);
    let (width, height) = (length(free.width, SHARE.0, MOST.0, least.0), length(free.height, SHARE.1, MOST.1, least.1));
    // (a window that cannot be as small as its screen starts at the screen's corner)
    let before = |free: u32, taken: u32| (free.saturating_sub(taken) / 2) as i32;
    Area { x: free.x + before(free.width, width), y: free.y + before(free.height, height), width, height }
}

/// The smallest the window is the first time, with its frame of `frame` points. On a desktop
/// that lays its windows out (`laid_out`) the window is given its place: nothing is asked there.
fn least_first(laid_out: bool, frame: (f64, f64)) -> (f64, f64) {
    let asked = if laid_out { (0.0, 0.0) } else { FIRST_LEAST };
    (asked.0 + frame.0, asked.1 + frame.1)
}

/// The place the window opens at when it was left at `left`: the same, on the screen that holds
/// its middle, brought into what that screen leaves free. None when it is on no screen any more
/// (a screen unplugged): it opens as the first time.
pub fn again(left: &Left, screens: &[Screen]) -> Option<Area> {
    let screen = screens.iter().find(|screen| screen.free.holds(left.place.middle()))?;
    // (a screen whose scale was changed since: the window keeps its size in points)
    let ratio = if left.scale.is_finite() && left.scale > 0.0 { screen.scale / left.scale } else { 1.0 };
    let place = Area { width: pixels(f64::from(left.place.width), ratio), height: pixels(f64::from(left.place.height), ratio), ..left.place };
    Some(within(place, screen))
}

/// A place brought into what a screen leaves free. One that stands out by no more than the edge
/// that is not drawn is left as it is: nothing of it is seen out of the screen.
fn within(place: Area, screen: &Screen) -> Area {
    let free = screen.free;
    let edge = i64::from(pixels(EDGE, screen.scale));
    let (left, top) = (i64::from(free.x), i64::from(free.y));
    let (right, bottom) = (left + i64::from(free.width), top + i64::from(free.height));
    let (x, y) = (i64::from(place.x), i64::from(place.y));
    if x >= left - edge && x + i64::from(place.width) <= right + edge && y >= top && y + i64::from(place.height) <= bottom + edge {
        return place;
    }
    let (width, height) = (place.width.min(free.width), place.height.min(free.height));
    // (a screen's pixels: an i32 holds them)
    Area { x: x.clamp(left, right - i64::from(width)) as i32, y: y.clamp(top, bottom - i64::from(height)) as i32, width, height }
}

/// Whether a place takes all that a screen leaves free and more, on every side: that of a window
/// maximized, which is not a place to open at.
fn covers(place: &Area, free: &Area) -> bool {
    let ends = |area: &Area| (i64::from(area.x) + i64::from(area.width), i64::from(area.y) + i64::from(area.height));
    let ((right, bottom), (free_right, free_bottom)) = (ends(place), ends(free));
    place.x < free.x && place.y < free.y && right > free_right && bottom > free_bottom
}

/// The place kept in a data folder, when there is one that reads.
pub fn kept(data: &Path) -> Option<Left> {
    let left: Left = serde_json::from_slice(&std::fs::read(data.join(FILE)).ok()?).ok()?;
    (left.place.width > 0 && left.place.height > 0).then_some(left)
}

/// Keeps the place the window was left at.
pub fn keep(data: &Path, left: &Left) -> std::io::Result<()> {
    std::fs::create_dir_all(data)?;
    durable::write(&data.join(FILE), &serde_json::to_vec(left)?)
}

fn screen_of(monitor: &Monitor) -> Screen {
    let free = monitor.work_area();
    Screen { free: Area { x: free.position.x, y: free.position.y, width: free.size.width, height: free.size.height }, scale: monitor.scale_factor() }
}

/// Puts the window, made unseen, in its place, shows it, and from then on follows where it is
/// left. `data` is the data folder, when there is one. Whatever fails, the window is shown.
pub fn open(window: &WebviewWindow, data: Option<PathBuf>) {
    let left = data.as_deref().and_then(kept);
    if let Err(e) = put(window, left.as_ref()) {
        crate::faults::note("start", &format!("the window could not be put in its place: {e}"));
    }
    let _ = window.show();
    let _ = window.set_focus();
    if let Some(data) = data {
        follow(window, data);
    }
}

fn put(window: &WebviewWindow, left: Option<&Left>) -> tauri::Result<()> {
    let screens: Vec<Screen> = window.available_monitors()?.iter().map(screen_of).collect();
    // the frame (the title bar, the edges), in points: what the window is larger by than its page
    let (inside, outside, scale) = (window.inner_size()?, window.outer_size()?, window.scale_factor()?);
    let frame = (f64::from(outside.width.saturating_sub(inside.width)) / scale, f64::from(outside.height.saturating_sub(inside.height)) / scale);
    let again = left.and_then(|left| again(left, &screens));
    let place = match again {
        Some(place) => place,
        None => {
            // the first time: on the screen the system made the window on
            let Some(screen) = window.current_monitor()?.or(window.primary_monitor()?).as_ref().map(screen_of).or_else(|| screens.first().copied()) else {
                return Ok(());
            };
            first(&screen, least_first(crate::desktop::lays_windows_out(), frame))
        }
    };
    // the scale of the screen the place is on, which may not be the one the window was made on
    let on = screens.iter().find(|screen| screen.free.holds(place.middle())).map_or(scale, |screen| screen.scale);
    let page = PhysicalSize::new(place.width.saturating_sub(pixels(frame.0, on)), place.height.saturating_sub(pixels(frame.1, on)));
    let at = PhysicalPosition::new(place.x, place.y);
    // (moved first: a window that changes screen is given that screen's scale, then its size)
    window.set_position(at)?;
    window.set_size(page)?;
    window.set_position(at)?;
    if again.is_some() && left.is_some_and(|left| left.maximized) {
        window.maximize()?;
    }
    Ok(())
}

/// What is known of the window's place while it is open.
#[derive(Default)]
struct Seen {
    place: Option<Area>,
    scale: f64,
    maximized: bool,
}

/// Notes where the window is each time it is moved or sized, and keeps it when it closes.
fn follow(window: &WebviewWindow, data: PathBuf) {
    let seen = Mutex::new(Seen::default());
    let (app, label) = (window.app_handle().clone(), window.label().to_string());
    let look = move |seen: &mut Seen| {
        let Some(window) = app.get_webview_window(&label) else { return };
        // (minimized, or on the whole screen for a book being read: not a place to open at)
        if window.is_minimized().unwrap_or(false) || window.is_fullscreen().unwrap_or(false) {
            return;
        }
        seen.maximized = window.is_maximized().unwrap_or(false);
        if seen.maximized {
            return;
        }
        if let (Ok(at), Ok(size), Ok(scale)) = (window.outer_position(), window.outer_size(), window.scale_factor())
            && size.width > 0
            && size.height > 0
        {
            let place = Area { x: at.x, y: at.y, width: size.width, height: size.height };
            // (a window being maximized is moved before it is said to be so: seen on Windows)
            if window.current_monitor().ok().flatten().is_some_and(|monitor| covers(&place, &screen_of(&monitor).free)) {
                return;
            }
            seen.place = Some(place);
            seen.scale = scale;
        }
    };
    look(&mut seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    window.on_window_event(move |event| {
        let mut seen = seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match event {
            WindowEvent::Moved(_) | WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => look(&mut seen),
            WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                if let Some(place) = seen.place
                    && let Err(e) = keep(&data, &Left { place, scale: seen.scale, maximized: seen.maximized })
                {
                    crate::faults::note("start", &format!("the window's place could not be kept: {e}"));
                }
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAST: (f64, f64) = (900.0, 632.0);

    fn screen(x: i32, y: i32, width: u32, height: u32, scale: f64) -> Screen {
        Screen { free: Area { x, y, width, height }, scale }
    }

    fn area(x: i32, y: i32, width: u32, height: u32) -> Area {
        Area { x, y, width, height }
    }

    #[test]
    fn the_first_time_the_window_takes_a_share_of_its_screen_and_stands_in_the_middle() {
        // a laptop of 2,880 by 1,800 at 200 %, its taskbar at the bottom: where the window of
        // 1,280 by 820 points and its title bar stood out of the screen
        let laptop = screen(0, 0, 2880, 1704, 2.0);
        let place = first(&laptop, LEAST);
        assert_eq!(place, area(216, 102, 2448, 1500));
        // as much left free on one side as on the other, above as below
        assert_eq!(place.x * 2 + place.width as i32, 2880);
        assert_eq!(place.y * 2 + place.height as i32, 1704);

        // a plain screen of 1,920 by 1,080 at 100 %
        assert_eq!(first(&screen(0, 0, 1920, 1032, 1.0), LEAST), area(144, 62, 1632, 908));
        // a second screen, at the left of the first and higher
        let beside = first(&screen(-1920, -200, 1920, 1032, 1.0), LEAST);
        assert_eq!((beside.x, beside.y), (-1920 + 144, -200 + 62));
    }

    #[test]
    fn the_first_time_the_window_is_neither_larger_than_the_pages_want_nor_than_the_screen() {
        // a very large screen: no more than the pages have a use for, still in the middle
        let large = first(&screen(0, 0, 3840, 2112, 1.0), LEAST);
        assert_eq!(large, area(1080, 531, 1680, 1050));
        // the same screen at 150 %: the same points, more pixels
        assert_eq!(first(&screen(0, 0, 3840, 2112, 1.5), LEAST), area(660, 268, 2520, 1575));

        // a small screen: the window is not smaller than the pages were drawn for
        assert_eq!(first(&screen(0, 0, 1024, 720, 1.0), LEAST), area(62, 43, 900, 634));
        assert_eq!(first(&screen(0, 0, 1000, 700, 1.0), LEAST), area(50, 34, 900, 632));
        // a screen smaller than the window can be: all of it, from its corner
        assert_eq!(first(&screen(0, 40, 800, 560, 1.0), LEAST), area(0, 40, 800, 560));
    }

    #[test]
    fn the_first_time_the_window_is_as_large_as_the_pages_were_drawn_for() {
        // a title bar of 32 points: 900 by 600 inside, though the window can then be made smaller
        assert_eq!(least_first(false, (0.0, 32.0)), LEAST);
        assert_eq!(first(&screen(0, 0, 1024, 720, 1.0), least_first(false, (0.0, 32.0))).width, 900);
        // on a desktop that lays its windows out, the share of the screen and nothing more
        assert_eq!(least_first(true, (0.0, 0.0)), (0.0, 0.0));
        assert_eq!(first(&screen(0, 0, 1024, 720, 1.0), least_first(true, (0.0, 0.0))), area(77, 43, 870, 634));
    }

    #[test]
    fn the_window_opens_again_where_it_was_left() {
        let screens = [screen(0, 0, 1920, 1032, 1.0), screen(1920, 0, 2560, 1392, 1.0)];
        let left = |place| Left { place, scale: 1.0, maximized: false };
        assert_eq!(again(&left(area(300, 120, 1200, 800)), &screens), Some(area(300, 120, 1200, 800)));
        // on the second screen
        assert_eq!(again(&left(area(2400, 200, 1400, 900)), &screens), Some(area(2400, 200, 1400, 900)));
        // put against the left side by Windows: it stands out by the edge that is not drawn
        assert_eq!(again(&left(area(-7, 0, 974, 1039)), &screens), Some(area(-7, 0, 974, 1039)));

        // on a screen that is no longer there: as the first time
        assert_eq!(again(&left(area(5000, 100, 1200, 800)), &screens), None);
        assert_eq!(again(&left(area(300, 120, 1200, 800)), &[]), None);
    }

    #[test]
    fn a_window_left_out_of_its_screen_is_brought_back_into_it() {
        let screens = [screen(0, 0, 2880, 1704, 2.0)];
        let left = |place| Left { place, scale: 2.0, maximized: false };
        // out at the bottom, as the window of one fixed size was: moved up, its size kept
        let back = again(&left(area(160, 90, 2560, 1704)), &screens).unwrap();
        assert_eq!(back, area(160, 0, 2560, 1704));
        // out at the right and above
        assert_eq!(again(&left(area(1000, -300, 2000, 1200)), &screens), Some(area(880, 0, 2000, 1200)));
        // larger than the screen (left on a larger one, since replaced): the whole of it
        assert_eq!(again(&left(area(-200, -100, 3400, 2000)), &screens), Some(area(0, 0, 2880, 1704)));
        // out by the edge that is not drawn and no more: as it was left
        assert_eq!(again(&left(area(-16, 0, 1456, 1720)), &screens), Some(area(-16, 0, 1456, 1720)));
        assert_eq!(again(&left(area(-17, 0, 1456, 1720)), &screens), Some(area(0, 0, 1456, 1704)));
    }

    #[test]
    fn the_place_of_a_maximized_window_is_not_one_to_open_at() {
        let free = area(0, 0, 2880, 1704);
        // maximized on Windows at 200 %: out of the screen by its edge on every side
        assert!(covers(&area(-13, -13, 2906, 1730), &free));
        // against the left side, or as large as the screen leaves free: a place like another
        assert!(!covers(&area(-11, 0, 1462, 1715), &free));
        assert!(!covers(&area(0, 0, 2880, 1704), &free));
        assert!(!covers(&area(216, 102, 2448, 1500), &free));
    }

    #[test]
    fn a_screen_whose_scale_changed_keeps_the_window_its_size_in_points() {
        // left at 200 %, the screen now at 150 %
        let left = Left { place: area(400, 200, 2000, 1200), scale: 2.0, maximized: false };
        assert_eq!(again(&left, &[screen(0, 0, 2880, 1728, 1.5)]), Some(area(400, 200, 1500, 900)));
        // a scale that reads as nothing: the size as it is
        let odd = Left { scale: 0.0, ..left };
        assert_eq!(again(&odd, &[screen(0, 0, 2880, 1728, 1.5)]), Some(area(400, 200, 2000, 1200)));
    }

    #[test]
    fn the_place_left_is_kept_in_the_data_folder_and_read_from_it() {
        let data = std::env::temp_dir().join(format!("armarius-window-place-{}", std::process::id())).join("data");
        let _ = std::fs::remove_dir_all(&data);
        // nothing kept yet, in a folder that is not there
        assert_eq!(kept(&data), None);

        let left = Left { place: area(-1700, 40, 1500, 900), scale: 1.25, maximized: true };
        keep(&data, &left).unwrap();
        assert_eq!(kept(&data), Some(left));
        let text = std::fs::read_to_string(data.join(FILE)).unwrap();
        assert_eq!(text, r#"{"x":-1700,"y":40,"width":1500,"height":900,"scale":1.25,"maximized":true}"#);

        // a file that does not read, or says a window of no size: as the first time
        std::fs::write(data.join(FILE), b"{ cut").unwrap();
        assert_eq!(kept(&data), None);
        std::fs::write(data.join(FILE), br#"{"x":0,"y":0,"width":0,"height":900,"scale":1.0,"maximized":false}"#).unwrap();
        assert_eq!(kept(&data), None);
        let _ = std::fs::remove_dir_all(data.parent().unwrap());
    }
}
