//! Which file of a book goes to a reader: one it has, or one to make first.
//!
//! Pure functions: the reader's formats (best first), the book's formats, the format of the copy
//! already on the reader, and what the engine can write give the plan. See `docs/CONVERSION.md`.

use serde::Serialize;

/// Formats a book is converted into: EPUB and KEPUB by Librarian itself (from each other) or by
/// calibre's `ebook-convert`, the others by calibre. KFX needs a third-party plugin and Amazon's
/// Kindle Previewer; AZW4, PRC and the comic formats are not written by calibre at all; PDF is
/// left out: a book made into pages loses what a reader does with text, and calibre needs its
/// web engine (200 MB) to write one.
pub const WRITABLE: [&str; 8] = ["EPUB", "KEPUB", "AZW3", "MOBI", "FB2", "DOCX", "RTF", "TXT"];

/// Formats a target is never chosen in by itself: they lose the book's layout. Only used when the
/// reader opens nothing better.
const LOSSY_TARGETS: [&str; 2] = ["RTF", "TXT"];

/// Formats to convert from, best first: a reflowable book is converted from a reflowable file;
/// pages (PDF, DjVu) and comics come last.
pub const SOURCES: [&str; 17] = ["EPUB", "KEPUB", "AZW3", "AZW", "MOBI", "PRC", "FB2", "DOCX", "ODT", "HTMLZ", "RTF", "LIT", "TXT", "PDF", "DJVU", "CBZ", "CBR"];

/// Formats that hold pages rather than text: not converted on sending (the user decides, on the
/// book's page), since the result has to be checked.
const PAGE_FORMATS: [&str; 4] = ["PDF", "DJVU", "CBZ", "CBR"];

/// A plan for one book and one reader.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Plan {
    /// The book has a format the reader opens well.
    Send { format: String },
    /// A file is to be made first.
    Convert { from: String, to: String, why: Why },
    /// Nothing can be sent.
    Impossible { why: Blocked },
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// The reader opens none of the book's formats.
    Unreadable,
    /// The reader opens the book's format poorly (MOBI on a Kobo, plain text…).
    Poor,
    /// The reader opens the book's format, and its own is better: a KEPUB on a Kobo (its reading
    /// statistics, faster pages). When the conversion fails, the book is sent as it is.
    Better,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Blocked {
    /// The book has no file at all, or none the engine reads.
    NoSource,
    /// The book's only files are pages (PDF, DjVu) or comics, which are not converted on sending.
    PagesOnly,
    /// The reader opens nothing the engine writes.
    NoTarget,
}

fn has(list: &[String], format: &str) -> bool {
    list.iter().any(|f| f.eq_ignore_ascii_case(format))
}

/// Whether `format` is a poor choice on this reader for a book that also has `formats`.
fn poor_on(profile: &str, format: &str, formats: &[String]) -> bool {
    // a file the book could be converted from that keeps more of it than `format` does
    let reflowable = formats.iter().any(|f| SOURCES.contains(&f.as_str()) && !PAGE_FORMATS.contains(&f.as_str()) && !["TXT", "RTF"].contains(&f.as_str()));
    match format {
        // a Kobo opens old Mobipocket files without their layout, and never Kindle's KF8
        "MOBI" | "PRC" => profile == "kobo",
        // pages on a small screen, or text without its layout, when the book has better
        "TXT" | "RTF" | "PDF" | "DJVU" => reflowable,
        _ => false,
    }
}

/// The plan for a book (its formats, in any case) on a reader (its profile id and formats, best
/// first), `kept` being the format of the copy already on the reader, if there is one. The plan
/// does not depend on the engine being there: without one, a book that needs converting is still
/// planned as such, so that the interface can say what the engine would do.
pub fn plan(profile: &str, reader: &[&str], book: &[String], kept: Option<&str>) -> Plan {
    let book_upper: Vec<String> = book.iter().map(|f| f.to_uppercase()).collect();
    // A book already on the reader keeps its format: a file whose name or type changes is another
    // book for the reader, and what was read in it would be lost.
    if let Some(kept) = kept.map(str::to_uppercase)
        && has(&book_upper, &kept)
        && reader.iter().any(|f| f.eq_ignore_ascii_case(&kept))
        && !poor_on(profile, &kept, &book_upper)
    {
        return Plan::Send { format: kept };
    }
    match first_time(profile, reader, &book_upper) {
        // a new book on a Kobo goes as a KEPUB
        Plan::Send { format } if profile == "kobo" && format == "EPUB" && kept.is_none() => Plan::Convert { from: format, to: "KEPUB".into(), why: Why::Better },
        plan => plan,
    }
}

/// The plan for a book the reader does not hold yet (formats in upper case).
fn first_time(profile: &str, reader: &[&str], book_upper: &[String]) -> Plan {
    let book_upper = book_upper.to_vec();
    let sendable = reader.iter().find(|format| has(&book_upper, format));
    if let Some(format) = sendable.filter(|f| !poor_on(profile, f, &book_upper)) {
        return Plan::Send { format: format.to_string() };
    }
    let why = if sendable.is_some() { Why::Poor } else { Why::Unreadable };
    let source = SOURCES.iter().find(|format| has(&book_upper, format));
    let Some(source) = source else {
        return match sendable {
            Some(format) => Plan::Send { format: format.to_string() },
            None => Plan::Impossible { why: Blocked::NoSource },
        };
    };
    if PAGE_FORMATS.contains(source) {
        return match sendable {
            Some(format) => Plan::Send { format: format.to_string() },
            None => Plan::Impossible { why: Blocked::PagesOnly },
        };
    }
    let writable = |f: &&&str| WRITABLE.contains(f) && !f.eq_ignore_ascii_case(source);
    let target = reader.iter().filter(writable).find(|f| !LOSSY_TARGETS.contains(f)).or_else(|| reader.iter().find(|f| writable(f)));
    match (target, sendable) {
        // converting to something as poor as what the book has gains nothing
        (Some(to), Some(format)) if poor_on(profile, to, &book_upper) || LOSSY_TARGETS.contains(to) => Plan::Send { format: format.to_string() },
        (Some(to), _) => Plan::Convert { from: source.to_string(), to: to.to_string(), why },
        (None, Some(format)) => Plan::Send { format: format.to_string() },
        (None, None) => Plan::Impossible { why: Blocked::NoTarget },
    }
}

/// The formats a book can be given from its page: those the engine writes and the book lacks,
/// with the file each would be made from. Pages and comics can be made into an EPUB from here.
pub fn offers(book: &[String]) -> Vec<(String, String)> {
    let Some(source) = SOURCES.iter().find(|format| has(book, format)) else { return Vec::new() };
    // pages are made into an EPUB first, to be checked; the other formats are made from it
    let targets: &[&str] = if PAGE_FORMATS.contains(source) { &["EPUB"] } else { &WRITABLE };
    targets.iter().filter(|to| !has(book, to) && *to != source).map(|to| (source.to_string(), to.to_string())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::profile;

    fn plan_for(reader: &str, formats: &[&str]) -> Plan {
        kept_on(reader, formats, None)
    }

    fn kept_on(reader: &str, formats: &[&str], kept: Option<&str>) -> Plan {
        let p = profile(reader).expect("a profile");
        plan(p.id, p.formats, &formats.iter().map(|f| f.to_string()).collect::<Vec<_>>(), kept)
    }

    fn convert(from: &str, to: &str, why: Why) -> Plan {
        Plan::Convert { from: from.into(), to: to.into(), why }
    }

    #[test]
    fn a_format_the_reader_opens_is_sent_as_it_is() {
        assert_eq!(plan_for("kobo", &["EPUB", "KEPUB"]), Plan::Send { format: "KEPUB".into() });
        assert_eq!(plan_for("kindle", &["MOBI", "EPUB"]), Plan::Send { format: "MOBI".into() });
        assert_eq!(plan_for("kindle", &["azw3"]), Plan::Send { format: "AZW3".into() });
        assert_eq!(plan_for("kobo", &["PDF"]), Plan::Send { format: "PDF".into() });
    }

    #[test]
    fn a_book_the_reader_cannot_open_is_converted_into_its_best_format() {
        assert_eq!(plan_for("kindle", &["EPUB"]), convert("EPUB", "AZW3", Why::Unreadable));
        assert_eq!(plan_for("kindle", &["KEPUB", "FB2"]), convert("KEPUB", "AZW3", Why::Unreadable));
        assert_eq!(plan_for("tolino", &["MOBI"]), convert("MOBI", "EPUB", Why::Unreadable));
        assert_eq!(plan_for("tolino", &["AZW3", "MOBI"]), convert("AZW3", "EPUB", Why::Unreadable));
        assert_eq!(plan_for("nook", &["FB2"]), convert("FB2", "EPUB", Why::Unreadable));
        // the best format of a Kobo is its own KEPUB
        assert_eq!(plan_for("kobo", &["AZW3"]), convert("AZW3", "KEPUB", Why::Unreadable));
    }

    #[test]
    fn a_format_the_reader_opens_poorly_is_replaced() {
        assert_eq!(plan_for("kobo", &["MOBI"]), convert("MOBI", "KEPUB", Why::Poor));
        assert_eq!(plan_for("kobo", &["TXT", "AZW3"]), convert("AZW3", "KEPUB", Why::Poor));
        assert_eq!(plan_for("tolino", &["TXT", "MOBI"]), convert("MOBI", "EPUB", Why::Poor));
        // plain text alone stays plain text: there is nothing richer to make it from
        assert_eq!(plan_for("tolino", &["TXT"]), Plan::Send { format: "TXT".into() });
        // MOBI is fine on readers that know it
        assert_eq!(plan_for("pocketbook", &["MOBI"]), Plan::Send { format: "MOBI".into() });
    }

    #[test]
    fn a_kobo_gets_its_own_kepub_unless_it_holds_the_book_already() {
        assert_eq!(plan_for("kobo", &["EPUB"]), convert("EPUB", "KEPUB", Why::Better));
        // already there as an EPUB: it stays one, even when the book has a KEPUB since
        assert_eq!(kept_on("kobo", &["EPUB"], Some("EPUB")), Plan::Send { format: "EPUB".into() });
        assert_eq!(kept_on("kobo", &["EPUB", "KEPUB"], Some("epub")), Plan::Send { format: "EPUB".into() });
        assert_eq!(kept_on("kobo", &["EPUB", "KEPUB"], Some("KEPUB")), Plan::Send { format: "KEPUB".into() });
        // a MOBI on a Kobo is poor: replaced all the same
        assert_eq!(kept_on("kobo", &["MOBI"], Some("MOBI")), convert("MOBI", "KEPUB", Why::Poor));
        // the copy on the reader is of a format the book no longer has
        assert_eq!(kept_on("kobo", &["EPUB"], Some("PDF")), Plan::Send { format: "EPUB".into() });
        // other readers are not concerned
        assert_eq!(plan_for("tolino", &["EPUB"]), Plan::Send { format: "EPUB".into() });
        assert_eq!(kept_on("kindle", &["MOBI", "EPUB"], Some("MOBI")), Plan::Send { format: "MOBI".into() });
    }

    #[test]
    fn pages_and_comics_are_not_converted_on_sending() {
        assert_eq!(plan_for("kindle", &["CBZ"]), Plan::Impossible { why: Blocked::PagesOnly });
        assert_eq!(plan_for("tolino", &["DJVU"]), Plan::Impossible { why: Blocked::PagesOnly });
        assert_eq!(plan_for("kindle", &["PDF"]), Plan::Send { format: "PDF".into() });
        // a PDF next to a reflowable file: the reflowable one is converted
        assert_eq!(plan_for("nook", &["PDF", "MOBI"]), convert("MOBI", "EPUB", Why::Poor));
        assert_eq!(plan_for("tolino", &["PDF", "AZW3"]), convert("AZW3", "EPUB", Why::Poor));
        assert_eq!(plan_for("tolino", &["CBR"]), Plan::Impossible { why: Blocked::PagesOnly });
    }

    #[test]
    fn nothing_to_convert_from() {
        assert_eq!(plan_for("kindle", &[]), Plan::Impossible { why: Blocked::NoSource });
        assert_eq!(plan_for("kindle", &["KFX"]), Plan::Send { format: "KFX".into() });
        assert_eq!(plan_for("tolino", &["KFX"]), Plan::Impossible { why: Blocked::NoSource });
    }

    #[test]
    fn what_a_book_page_offers() {
        let book = vec!["MOBI".to_string(), "PDF".to_string()];
        let offered: Vec<String> = offers(&book).into_iter().map(|(from, to)| format!("{from}>{to}")).collect();
        assert_eq!(offered, ["MOBI>EPUB", "MOBI>KEPUB", "MOBI>AZW3", "MOBI>FB2", "MOBI>DOCX", "MOBI>RTF", "MOBI>TXT"]);
        assert_eq!(offers(&["PDF".to_string()]), [("PDF".to_string(), "EPUB".to_string())]);
        assert_eq!(offers(&["CBR".to_string()]), [("CBR".to_string(), "EPUB".to_string())]);
        assert!(offers(&["KFX".to_string()]).is_empty());
    }
}
