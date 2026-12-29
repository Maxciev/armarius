//! Days as people live them: the day a moment falls on where this computer is, the day a week or a
//! year begins. A card and the journal of reading keep moments in universal time; "read on the
//! 14th" and "this week" are said in the hour of the wall.
//!
//! The time zone, and the hour it had on a day of the past, are asked of the system through SQLite,
//! which Armarius has already.

use super::card;
use rusqlite::Connection;
use std::cell::RefCell;

const DAY: i64 = 86_400;

thread_local! {
    static CLOCK: RefCell<Option<Connection>> = const { RefCell::new(None) };
}

fn ask<T: rusqlite::types::FromSql>(question: &str, of: impl rusqlite::ToSql) -> Option<T> {
    CLOCK.with_borrow_mut(|clock| {
        if clock.is_none() {
            *clock = Connection::open_in_memory().ok();
        }
        clock.as_ref()?.prepare_cached(question).ok()?.query_row([of], |r| r.get(0)).ok()
    })
}

/// The day a moment falls on here (`YYYY-MM-DD`).
pub fn day_of(secs: i64) -> String {
    ask("SELECT date(?1, 'unixepoch', 'localtime')", secs).unwrap_or_else(|| card::iso(secs)[..10].to_string())
}

/// The moment a day begins here.
pub fn starts(day: &str) -> i64 {
    ask("SELECT unixepoch(?1, 'utc')", day).or_else(|| midnight(day)).unwrap_or(0)
}

fn midnight(day: &str) -> Option<i64> {
    card::secs_of(&format!("{day}T00:00:00Z"))
}

/// A day of the calendar, written `YYYY-MM-DD`.
pub fn is_day(text: &str) -> bool {
    text.len() == 10 && midnight(text).is_some_and(|secs| card::iso(secs)[..10] == *text)
}

/// How many days there are between two, whichever is first.
pub fn apart(one: &str, other: &str) -> Option<i64> {
    Some((midnight(one)? - midnight(other)?).abs() / DAY)
}

/// The day an e-reader's date falls on; None for no date, or one after today (a reader whose clock
/// is wrong). Noon to the second is how a day said without its hour is kept (`device/koreader.rs`).
pub fn said(date: Option<&str>, now: i64) -> Option<String> {
    let date = date?;
    let day = match (date.get(..10).filter(|day| is_day(day)), card::secs_of(date)) {
        (Some(day), _) if date.len() == 10 || date.ends_with("T12:00:00Z") => day.to_string(),
        (_, Some(secs)) => day_of(secs),
        (day, None) => day?.to_string(),
    };
    (day <= day_of(now)).then_some(day)
}

/// The Monday of the week a day is in.
pub fn monday_of(day: &str) -> String {
    let secs = midnight(day).unwrap_or(0);
    // (the first day of 1970 was a Thursday)
    let since_monday = (secs.div_euclid(DAY) + 3).rem_euclid(7);
    card::iso(secs - since_monday * DAY)[..10].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_one_of_the_calendar() {
        assert!(is_day("2026-12-28") && is_day("2028-02-29"));
        for not in ["2026-02-29", "2026-13-01", "2026-1-1", "", "yesterday..", "2026-12-28T10:00:00Z", "20é6-12-2"] {
            assert!(!is_day(not), "{not}");
        }
    }

    #[test]
    fn a_day_begins_and_ends_here() {
        for day in ["2026-01-01", "2026-03-29", "2026-07-14", "2026-10-25", "2026-12-28"] {
            let begins = starts(day);
            assert_eq!((day_of(begins), day_of(begins + 3600)), (day.to_string(), day.to_string()));
            assert!(*day_of(begins - 1) < *day);
        }
    }

    #[test]
    fn a_week_begins_on_monday() {
        assert_eq!(monday_of("2026-12-28"), "2026-12-28");
        assert_eq!(monday_of("2026-12-27"), "2026-12-21");
        assert_eq!(monday_of("2027-01-01"), "2026-12-28");
    }

    #[test]
    fn the_day_a_reader_says() {
        let now = 1_795_429_800; // 2026-11-23
        assert_eq!(said(Some("2026-11-20T12:00:00Z"), now).as_deref(), Some("2026-11-20"));
        assert_eq!(said(Some("2026-11-20"), now).as_deref(), Some("2026-11-20"));
        assert_eq!(said(Some("2026-11-11T21:28:11Z"), now), Some(day_of(card::secs_of("2026-11-11T21:28:11Z").unwrap())));
        // a reader whose clock is ahead, or that says nothing one can read
        assert_eq!((said(Some("2031-01-01T00:00:00Z"), now), said(Some("soon"), now), said(None, now)), (None, None, None));
    }
}
