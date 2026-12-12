//! Replays the first opening after an update, outside the window, and says each step the window
//! would be told and how long nothing was told.
//!
//!   cargo run --release --example update_opening -- "<data folder>"
//!
//! The data folder is a copy of one an earlier version left (its `config.json` names the library
//! folder, which is only read): the copy is changed, its index made anew, so give a copy made for
//! it, never Armarius's own data folder nor the only copy. `library::load` opens it as
//! `get_library` does, and every "library-reading" event it sends is printed with its time: the
//! first of each step, then one line every second of a step (with how far it is), and its last.
//! At the end, the longest stretch with nothing new told, the start and the end included.

use armarius_lib::library;
use std::sync::Mutex;
use std::time::Instant;

/// What was told, as the window would show it: the step, how far, and when (seconds from the start).
struct Told {
    last: Option<(&'static str, usize, usize)>,
    at: f64,
    printed: f64,
    longest: (f64, f64, String),
}

fn main() {
    let Some(data) = std::env::args().nth(1).map(std::path::PathBuf::from) else {
        eprintln!("usage: update_opening <data folder>");
        std::process::exit(2);
    };
    let started = Instant::now();
    let told = Mutex::new(Told { last: None, at: 0.0, printed: -1.0, longest: (0.0, 0.0, String::new()) });
    let seen = |t: &mut Told, now: f64, what: String| {
        if now - t.at > t.longest.0 - t.longest.1 || t.longest.2.is_empty() {
            t.longest = (now, t.at, what);
        }
        t.at = now;
    };
    let told: &'static Mutex<Told> = Box::leak(Box::new(told));
    library::report_readings(move |p| {
        let now = started.elapsed().as_secs_f64();
        let mut t = told.lock().unwrap();
        let new_step = t.last.is_none_or(|(step, _, _)| step != p.step);
        if t.last != Some((p.step, p.done, p.total)) {
            let before = t.last.map_or("(the start)".to_string(), |(s, d, n)| format!("{s} {d} of {n}"));
            seen(&mut t, now, before);
        }
        if new_step || now - t.printed >= 1.0 || p.done == p.total {
            println!("{now:7.2} s  {} {} of {}", p.step, p.done, p.total);
            t.printed = now;
        }
        t.last = Some((p.step, p.done, p.total));
    });
    let view = library::load(&data).expect("the opening").expect("a library");
    let now = started.elapsed().as_secs_f64();
    let mut t = told.lock().unwrap();
    let before = t.last.map_or("(the start)".to_string(), |(s, d, n)| format!("{s} {d} of {n}"));
    seen(&mut t, now, before);
    println!("{now:7.2} s  open: {} books{}", view.books, view.reading_failed.map_or(String::new(), |e| format!(", the reading failed: {}", e.detail)));
    let (end, start, what) = &t.longest;
    println!("longest with nothing new told: {:.2} s, from {start:.2} to {end:.2} s, after \"{what}\"", end - start);
}
