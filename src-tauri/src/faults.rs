//! The journal of faults: what went wrong, kept on this computer in the data folder
//! (`faults.log`), so that a tester can send it when they choose. Armarius has no account and no
//! analytics: this file is never sent anywhere, and nothing reads it but the window, when the user
//! asks to copy it.
//!
//! One line for each fault: a command that failed (its code and its detail), a panic (a hook set
//! at the start), a fault of the folder's watcher or of a job in the background, a rename that
//! fell back to the plain one; with the date (UTC) and the version. The file stays under `LIMIT`:
//! past it, the oldest lines go. No book's text is written, and a detail is cut at `DETAIL`
//! characters; the paths under the library are written from its root (`<library>`), those of the
//! data folder from it (`<data>`), and the user's own folder is `~`, so that the account's name is
//! not in the file. A mail address is written `<address>`, whatever the fault and whoever says it
//! (the user who mistyped it, a server's own words); the window shows it all the same.

use crate::error::AppError;
use std::cell::Cell;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The journal's name in the data folder.
pub const FILE: &str = "faults.log";
/// The journal stays under this many bytes: past it, the oldest lines go, down to three quarters
/// of it, so that it is not cut again at the next line.
pub const LIMIT: u64 = 256 * 1024;
/// A detail is cut here (characters): a system's message and a path, never a page of a book.
pub const DETAIL: usize = 500;
/// Lines noted before the journal knows its folder (the start, before the window), kept until it does.
const WAITING: usize = 50;

struct Journal {
    data: Option<PathBuf>,
    waiting: Vec<String>,
}

static JOURNAL: Mutex<Journal> = Mutex::new(Journal { data: None, waiting: Vec::new() });

thread_local! {
    /// Set while this thread writes the journal: a fault met while writing it (a panic, a rename
    /// that falls back) is not written into it again, which would wait for itself.
    static WRITING: Cell<bool> = const { Cell::new(false) };
}

/// The journal of the data folder `data`.
pub fn file(data: &Path) -> PathBuf {
    data.join(FILE)
}

/// Gives the journal its folder: what was noted before is written now.
pub fn start(data: &Path) {
    let mut journal = JOURNAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    journal.data = Some(data.to_path_buf());
    clean(data);
    let waiting = std::mem::take(&mut journal.waiting);
    for line in waiting {
        append(data, &line);
    }
}

/// Notes a fault: `kind` says where it comes from (`command`, `panic`, `watch`, `job`, `rename`,
/// `start`), `what` says what it was.
pub fn note(kind: &str, what: &str) {
    if WRITING.with(Cell::get) {
        return;
    }
    WRITING.with(|w| w.set(true));
    let mut journal = JOURNAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match journal.data.clone() {
        Some(data) => {
            let line = line(kind, what, &data);
            append(&data, &line);
        }
        None if journal.waiting.len() < WAITING => {
            let line = line(kind, what, Path::new(""));
            journal.waiting.push(line);
        }
        None => {}
    }
    drop(journal);
    WRITING.with(|w| w.set(false));
}

/// Notes an error: its code and its detail. A stop the user asked for is not a fault.
pub fn note_error(kind: &str, error: &AppError) {
    if error.code != "cancelled" {
        note(kind, &format!("{}: {}", error.code, error.detail));
    }
}

/// The journal as it is, for the user to copy; empty when nothing has gone wrong.
pub fn read(data: &Path) -> String {
    fs::read_to_string(file(data)).unwrap_or_default()
}

/// One line: date, version, where it comes from, what it was (on one line, cut, the paths and the addresses hidden).
fn line(kind: &str, what: &str, data: &Path) -> String {
    let flat: String = what.split(['\r', '\n']).filter(|part| !part.trim().is_empty()).collect::<Vec<_>>().join(" / ");
    // (the paths first: a folder may be named after an address)
    let mut what = hide_addresses(&hide_paths(&flat, data));
    if let Some((cut, _)) = what.char_indices().nth(DETAIL) {
        what.truncate(cut);
        what.push('…');
    }
    format!("{} {} {kind}: {what}\n", stamp(now()), env!("CARGO_PKG_VERSION"))
}

fn append(data: &Path, line: &str) {
    let path = file(data);
    let written = fs::create_dir_all(data).and_then(|()| fs::OpenOptions::new().create(true).append(true).open(&path)).and_then(|mut journal| journal.write_all(line.as_bytes()));
    if written.is_err() {
        // (nowhere else to say it: the journal is the place where faults are said)
        return;
    }
    if fs::metadata(&path).is_ok_and(|m| m.len() > LIMIT) {
        let _ = trim(&path);
    }
}

/// Takes the mail addresses out of the lines an earlier version wrote.
fn clean(data: &Path) {
    let text = read(data);
    let cleaned: String = text.lines().map(|line| hide_addresses(line) + "\n").collect();
    if cleaned != text {
        let _ = replace(&file(data), cleaned.as_bytes());
    }
}

/// Drops the oldest lines, down to three quarters of the limit.
fn trim(path: &Path) -> std::io::Result<()> {
    let text = fs::read(path)?;
    let keep = (LIMIT * 3 / 4) as usize;
    let mut from = text.len().saturating_sub(keep);
    // from the start of a line
    if from > 0 {
        from = text[from..].iter().position(|b| *b == b'\n').map_or(text.len(), |at| from + at + 1);
    }
    replace(path, &text[from..])
}

/// Written beside and renamed, so that a cut leaves the journal whole, the one before or the one
/// after.
fn replace(path: &Path, text: &[u8]) -> std::io::Result<()> {
    let kept = path.with_extension("log.part");
    fs::write(&kept, text)?;
    fs::rename(&kept, path)
}

/// The places whose paths are written from their root: the library, the data folder, the user's
/// own folder (the account's name), the longest first.
fn places(data: &Path) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &'static str)> = Vec::new();
    if !data.as_os_str().is_empty() {
        if let Some(library) = crate::library::read_config(data).and_then(|c| c.library_folder).filter(|l| !l.is_empty()) {
            out.push((library, "<library>"));
        }
        out.push((data.to_string_lossy().into_owned(), "<data>"));
    }
    for var in ["USERPROFILE", "HOME"] {
        if let Some(home) = std::env::var_os(var).filter(|h| h.len() > 3) {
            out.push((home.to_string_lossy().into_owned(), "~"));
        }
    }
    let mut spelled: Vec<(String, &'static str)> = Vec::new();
    for (place, name) in out {
        let place = place.trim_end_matches(['/', '\\']).to_string();
        let plain = place.strip_prefix(r"\\?\").unwrap_or(&place).to_string();
        // as the system writes it, with its long-path prefix, and with the other slash
        for spelling in [format!(r"\\?\{plain}"), plain.clone(), plain.replace('\\', "/"), plain.replace('/', "\\")] {
            if !spelled.iter().any(|(s, _)| *s == spelling) {
                spelled.push((spelling, name));
            }
        }
    }
    spelled.sort_by_key(|(place, _)| std::cmp::Reverse(place.len()));
    spelled
}

/// `text` with the paths under the library, the data folder and the user's folder written from
/// their root. The letters' case is not looked at (Windows does not), and a place is only taken
/// where it ends ("C:\Users\Ann" is not taken out of "C:\Users\Anna").
fn hide_paths(text: &str, data: &Path) -> String {
    let mut text = text.to_string();
    for (place, name) in places(data) {
        text = replace_place(&text, &place, name);
    }
    text
}

fn replace_place(text: &str, place: &str, name: &str) -> String {
    let (hay, needle) = (text.as_bytes(), place.as_bytes());
    if needle.is_empty() || hay.len() < needle.len() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let (mut copied, mut at) = (0, 0);
    while at + needle.len() <= hay.len() {
        let ends = hay.get(at + needle.len()).is_none_or(|next| !next.is_ascii_alphanumeric() && *next < 0x80);
        if ends && hay[at..at + needle.len()].eq_ignore_ascii_case(needle) {
            out.push_str(&text[copied..at]);
            out.push_str(name);
            at += needle.len();
            copied = at;
        } else {
            at += 1;
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// What a mail address is written as.
const ADDRESS: &str = "<address>";

/// The fault whose detail is what was typed for an address: it may look like none
/// ("ada lovelace@example.org", "ada.example.org"), so that all of it is hidden.
const MISTYPED: &str = "mailBadAddress: ";

/// `text` with every mail address written `<address>`: what stands on both sides of an "@" (or of
/// its "%40" in a link), up to a space, a bracket, a quote or a slash. More may be hidden than an
/// address, never a part of one alone: "ada@", cut before its end, is hidden too.
fn hide_addresses(text: &str) -> String {
    if let Some(at) = text.find(MISTYPED) {
        return hide_addresses(&text[..at]) + MISTYPED + ADDRESS;
    }
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for (at, sign) in text.match_indices(['@', '＠', '%']) {
        let sign = if sign == "%" { "%40" } else { sign };
        if at < copied || !text[at..].starts_with(sign) {
            continue;
        }
        let (before, after) = (&text[copied..at], &text[at + sign.len()..]);
        let start = match before.strip_suffix('"').and_then(|quoted| quoted.rfind('"')) {
            // "ada lovelace"@example.org
            Some(quote) => quote,
            None => {
                let word = before.rsplit(ends_address).next().unwrap_or_default();
                before.len() - word.trim_start_matches(|c: char| !c.is_alphanumeric()).len()
            }
        };
        if !before[start..].contains(char::is_alphanumeric) {
            continue;
        }
        let end = match after.strip_prefix('[').and_then(|number| number.find(']')) {
            // ada@[192.0.2.1]
            Some(bracket) => bracket + 2,
            None => after.split(ends_address).next().unwrap_or_default().trim_end_matches(|c: char| !c.is_alphanumeric()).len(),
        };
        let (mut kept, mut next) = (&before[..start], at + sign.len() + end);
        if let Some(opened) = kept.strip_suffix('<')
            && text[next..].starts_with('>')
        {
            (kept, next) = (opened, next + 1);
        }
        out.push_str(kept);
        out.push_str(ADDRESS);
        copied = next;
    }
    out.push_str(&text[copied..]);
    out
}

/// Whether an address stops at this letter.
fn ends_address(c: char) -> bool {
    c.is_whitespace() || c.is_control() || "<>()[]{}\",;:|/\\«»“”„‹›（）「」【】《》、。，；：".contains(c)
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// "YYYY-MM-DD HH:MM:SSZ" for a time in seconds since 1970 (UTC).
fn stamp(seconds: u64) -> String {
    let time = seconds % 86_400;
    format!("{} {:02}:{:02}:{:02}Z", crate::releases::ymd(seconds), time / 3600, time / 60 % 60, time % 60)
}

// ---------------------------------------------------------------- Panics

/// Sets the hook that writes each panic in the journal, where it happened and on which thread,
/// before what the program did with it already (said on the console). Set once, at the start.
pub fn watch_panics() {
    static SET: std::sync::Once = std::sync::Once::new();
    SET.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let message = info.payload_as_str().unwrap_or("(no message)");
            let place = info.location().map(|l| format!(" at {}:{}", l.file(), l.line())).unwrap_or_default();
            let thread = std::thread::current().name().map(str::to_string).unwrap_or_else(|| "a thread with no name".into());
            note("panic", &format!("{message}{place} ({thread})"));
            before(info);
        }));
    });
}

/// What a panic said, from what it left.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_else(|| "(no message)".into())
}

/// The commands, given to Tauri: a command that panics on the window's thread (the commands
/// that are not `async`) answers the window with a failure, code `panic`, instead of leaving it
/// waiting or taking the program down. A command that is `async` runs in a task of its own,
/// which Tauri starts and this cannot reach: its work given to `spawn_blocking` that panics comes
/// back as `internal` (see `join_error`), and a panic in the command's own body leaves the
/// window waiting, written in the journal all the same.
pub fn guarded<R: tauri::Runtime>(commands: impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        let resolver = invoke.resolver.clone();
        let command = invoke.message.command().to_string();
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| commands(invoke))) {
            Ok(handled) => handled,
            Err(payload) => {
                let failure = AppError::new("panic", format!("{command}: {}", panic_message(payload.as_ref())));
                // (an answer already given, before the panic, cannot be given twice)
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| resolver.invoke_error(failure.to_window())));
                true
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The tests that write in the journal of the program take their turn.
    pub(crate) static TURN: Mutex<()> = Mutex::new(());

    /// A test's own journal: its data folder, the program's journal for as long as this lives;
    /// then the journal knows no folder again, and the folder is removed. The tests that run beside
    /// it note their own faults in it all the while, of any kind: look for your own line in it, never
    /// for the first of a kind nor for all of them (`write` is for a test that reads the whole file).
    pub(crate) struct Turn {
        pub(crate) data: PathBuf,
        _turn: std::sync::MutexGuard<'static, ()>,
    }

    impl Drop for Turn {
        fn drop(&mut self) {
            JOURNAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner).data = None;
            let _ = fs::remove_dir_all(&self.data);
        }
    }

    pub(crate) fn journal_in(name: &str) -> Turn {
        let turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let data = std::env::temp_dir().join(format!("armarius-faults-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        fs::create_dir_all(&data).unwrap();
        start(&data);
        Turn { data, _turn: turn }
    }

    /// A folder whose journal nothing but `write` writes in: it is not the program's.
    fn alone_in(name: &str) -> PathBuf {
        let data = std::env::temp_dir().join(format!("armarius-faults-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        fs::create_dir_all(&data).unwrap();
        data
    }

    /// Writes a fault in the journal of `data`, as `note` does in the program's.
    fn write(data: &Path, kind: &str, what: &str) {
        append(data, &line(kind, what, data));
    }

    #[test]
    fn a_line_says_when_which_version_and_what() {
        let turn = journal_in("line");
        let data = turn.data.clone();
        note("job", "covers: enhanceFailed: the engine stopped\nat its second step");
        let text = read(&data);
        let line = text.lines().find(|l| l.contains(" job: covers: enhanceFailed")).unwrap();
        // "2026-12-07 10:22:01Z 0.6.0 job: …", on one line
        assert_eq!(line.as_bytes()[10], b' ');
        assert!(line.contains(&format!(" {} job: covers: enhanceFailed: the engine stopped / at its second step", env!("CARGO_PKG_VERSION"))), "{line}");
    }

    #[test]
    fn the_journal_stays_under_its_limit_and_keeps_the_newest() {
        let data = alone_in("limit");
        let lines = 2 * LIMIT as usize / 100;
        for n in 0..lines {
            write(&data, "command", &format!("io: fault number {n:06} {}", "x".repeat(60)));
        }
        let size = fs::metadata(file(&data)).unwrap().len();
        assert!(size <= LIMIT, "{size} bytes");
        let text = read(&data);
        let noted: Vec<&str> = text.lines().collect();
        assert!(noted.last().unwrap().contains(&format!("fault number {:06}", lines - 1)), "the newest is kept");
        assert!(!text.contains("fault number 000000"), "the oldest went");
        // whole lines only
        assert!(noted.iter().all(|l| l.contains(" command: io: fault number ")));
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn a_detail_is_cut_and_the_paths_are_written_from_their_root() {
        let data = alone_in("paths");
        let library = data.join("Books");
        fs::create_dir_all(&library).unwrap();
        crate::library::write_config(&data, &crate::library::Config { calibre_library: String::new(), imported_at: 0, library_folder: Some(library.to_string_lossy().into_owned()) }).unwrap();
        let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap();
        let in_library = library.join("Ann Author").join("A Book (12)").join("book.epub");
        write(&data, "command", &format!("io: {} could not be read", in_library.display()));
        write(&data, "command", &format!("io: {}", Path::new(&home).join("Downloads").join("book.epub").display()));
        write(&data, "command", &format!("io: {}", data.join("thumbs").display()));
        write(&data, "command", &format!("io: {}", "a".repeat(DETAIL * 3)));
        let text = read(&data);
        let lines: Vec<&str> = text.lines().collect();
        let sep = std::path::MAIN_SEPARATOR;
        assert!(lines[0].ends_with(&format!("io: <library>{sep}Ann Author{sep}A Book (12){sep}book.epub could not be read")), "{}", lines[0]);
        assert!(lines[1].ends_with(&format!("io: ~{sep}Downloads{sep}book.epub")), "{}", lines[1]);
        assert!(lines[2].ends_with(&format!("io: <data>{sep}thumbs")), "{}", lines[2]);
        assert!(lines[3].chars().count() < DETAIL + 60 && lines[3].ends_with('…'));
        assert!(!text.contains(&home), "the account's name is not in the journal");
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn a_place_is_taken_only_where_it_ends() {
        assert_eq!(replace_place(r"C:\Users\Ann\x and C:\users\ann and C:\Users\Anna\y", r"C:\Users\Ann", "~"), r"~\x and ~ and C:\Users\Anna\y");
        assert_eq!(replace_place("é C:/Users/Ann/é", "C:/Users/Ann", "~"), "é ~/é");
    }

    #[test]
    fn what_is_noted_before_the_start_is_written_at_it() {
        let turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let data = std::env::temp_dir().join(format!("armarius-faults-early-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        // (what other tests noted while no journal was open waits too, and only so many lines do)
        *JOURNAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Journal { data: None, waiting: Vec::new() };
        note("start", "the old data folder could not be moved");
        assert!(!file(&data).exists());
        start(&data);
        let _turn = Turn { data: data.clone(), _turn: turn };
        assert!(read(&data).contains(" start: the old data folder could not be moved"));
    }

    #[test]
    fn a_stop_asked_for_is_not_a_fault() {
        let turn = journal_in("cancelled");
        let data = turn.data.clone();
        note_error("command", &AppError::new("cancelled", ""));
        note_error("command", &AppError::new("readerGone", "E:\\"));
        let text = read(&data);
        assert!(text.lines().any(|l| l.ends_with(" command: readerGone: E:\\")), "{text}");
        assert!(!text.contains(" command: cancelled"), "{text}");
    }

    /// What a fault writes in the journal, after its date, its version and its kind.
    fn noted(name: &str, code: &'static str, detail: &str) -> String {
        let data = alone_in(name);
        let error = AppError::new(code, detail);
        write(&data, "command", &format!("{}: {}", error.code, error.detail));
        assert_eq!(error.said().detail, detail, "the window is given the whole of it");
        let text = read(&data);
        let _ = fs::remove_dir_all(&data);
        text.trim_end().split_once(" command: ").unwrap().1.to_string()
    }

    #[test]
    fn an_address_mistyped_is_not_in_the_journal() {
        let turn = journal_in("mistyped");
        for typed in
            ["ada lovelace@example.org", "ada.lovelace.example.org", "Ada Lovelace <ada@example.org>", "ada @ example.org", "lovelace@", "ada@example.org, lovelace@example.org", "adé@example.org"]
        {
            let error = crate::mail::address(typed).unwrap_err();
            assert_eq!((error.code, error.said().detail), ("mailBadAddress", typed), "the window shows what was typed");
            note_error("command", &error);
        }
        let text = read(&turn.data);
        let lines: Vec<&str> = text.lines().filter(|l| l.contains("mailBadAddress")).collect();
        assert_eq!(lines.len(), 7);
        for line in lines {
            assert!(line.ends_with(" command: mailBadAddress: <address>"), "{line}");
        }
    }

    #[test]
    fn no_fault_writes_an_address_in_the_journal() {
        for (code, detail, written) in [
            ("mailNoPassword", "ada@example.org", "<address>"),
            ("mailSignInLost", "ada.lovelace+books@mail.example.org", "<address>"),
            // servers' own words
            (
                "mailSenderRefused",
                "553 5.7.1 <ada@example.org>: Sender address rejected: not owned by user bob@example.org",
                "553 5.7.1 <address>: Sender address rejected: not owned by user <address>",
            ),
            (
                "mailRecipientRefused",
                "550-5.1.1 The account ada_1@kindle.com.\r\n550 5.1.1 (mailto:ada_1@kindle.com) does not exist",
                "550-5.1.1 The account <address>. / 550 5.1.1 (mailto:<address>) does not exist",
            ),
            (
                "mailRefused",
                "535 'ada@example.org' or \"o'brien@example.org\"; see https://example.org/help?user=ada%40example.org",
                "535 '<address>' or \"<address>\"; see https://example.org/<address>",
            ),
            // letters of any script, a name between quotes, a server by its number, a domain cut away
            ("mailFailed", "no such user: zoé.brontë@exämple.org, ада@пример.рф or ada＠example.org", "no such user: <address>, <address> or <address>"),
            ("mailFailed", "\"ada lovelace\"@example.org at ada@[192.0.2.1], ada@localhost and ada@", "<address> at <address>, <address> and <address>"),
            // other faults than the mail's: a folder an online drive named after its account
            ("io", "/Volumes/GoogleDrive-ada@example.org/Books/Mort.epub: not found", "/Volumes/<address>/Books/Mort.epub: not found"),
        ] {
            assert_eq!(noted("address", code, detail), format!("{code}: {written}"));
        }
    }

    #[test]
    fn what_is_no_address_stays_in_the_journal() {
        for detail in ["Love @ First Sight.epub: not found", "@import is not taken", "smtp.example.org:465: refused", "50 % done, 40 left"] {
            assert_eq!(noted("no-address", "io", detail), format!("io: {detail}"));
        }
    }

    /// A journal kept by a version that wrote addresses in it.
    #[test]
    fn addresses_written_before_are_taken_out_at_the_start() {
        let turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let data = alone_in("address-before");
        fs::write(file(&data), "2026-12-01 10:00:00Z 0.9.3 command: mailBadAddress: ada lovelace@example.org\n2026-12-01 10:00:01Z 0.9.3 command: mailNoPassword: ada@example.org\n2026-12-01 10:00:02Z 0.9.3 job: covers: io: gone\n").unwrap();
        start(&data);
        let _turn = Turn { data: data.clone(), _turn: turn };
        // (other tests' faults may follow)
        let text = read(&data);
        assert!(
            text.starts_with(
                "2026-12-01 10:00:00Z 0.9.3 command: mailBadAddress: <address>\n2026-12-01 10:00:01Z 0.9.3 command: mailNoPassword: <address>\n2026-12-01 10:00:02Z 0.9.3 job: covers: io: gone\n"
            ),
            "{text}"
        );
    }
}
