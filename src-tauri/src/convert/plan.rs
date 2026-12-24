//! Which file of a book goes to a reader: one it has, or one to make first.
//!
//! Pure functions: the reader's formats (best first), the book's formats, the format of the copy
//! already on the reader, and what Armarius can write give the plan. See `docs/CONVERSION.md`.

use serde::Serialize;

/// Formats Armarius makes: what e-readers open (EPUB everywhere, KEPUB on a Kobo, AZW3 on a
/// Kindle). Old Mobipocket (MOBI 6) is not made: every Kindle since 2012 opens AZW3. Formats for
/// other programs (DOCX, RTF, TXT, PDF) have no use on a reader.
pub const WRITABLE: [&str; 3] = ["EPUB", "KEPUB", "AZW3"];

/// The comic's file Armarius makes: a zip of pictures, one a page, which every reader of comics
/// opens (a Kobo; never a Kindle, which opens no comic file).
pub const COMIC: &str = "CBZ";

/// What a PDF of pictures of pages, which has no text to flow, is made into instead, and only
/// when the user chose it (`Plan::Convert::instead`).
pub const FROM_PAGES: &str = COMIC;

/// The files a CBZ is made from, best first: a CBR, whose pictures are copied as they are
/// (`cbr.rs`); a PDF, whose pictures are copied or whose pages are drawn (`pdf/cbz.rs`).
pub const COMIC_SOURCES: [&str; 2] = ["CBR", "PDF"];

/// Comic files a reader may open: pictures of pages, shown one a screen.
const COMICS: [&str; 2] = ["CBZ", "CBR"];

/// Formats Armarius reads to convert from, best first: a reflowable book is converted from a
/// reflowable file; PDF, whose pages have to be made into text again, comes last.
pub const SOURCES: [&str; 15] = ["EPUB", "KEPUB", "AZW3", "AZW", "MOBI", "PRC", "FB2", "FBZ", "DOCX", "ODT", "HTMLZ", "HTML", "RTF", "TXT", "PDF"];

/// Formats that hold pages rather than text: never converted without the user's say, since the
/// result has to be checked. A PDF is asked about when the book is sent (`Why::Pages`); a DjVu is
/// not read by the engine; a comic's pictures are only ever put from a CBR into a CBZ.
const PAGE_FORMATS: [&str; 4] = ["PDF", "DJVU", "CBZ", "CBR"];

/// A plan for one book and one reader.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Plan {
    /// The book has a format the reader opens well.
    Send { format: String },
    /// A file is to be made first. `instead`: what to make when the PDF turns out to have no
    /// text to flow, only pictures of pages (`FROM_PAGES`, on a reader that opens it).
    Convert {
        from: String,
        to: String,
        why: Why,
        #[serde(skip_serializing_if = "Option::is_none")]
        instead: Option<String>,
    },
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
    /// The book's only text is a PDF's pages, which the reader shows as they were printed: a
    /// flowing copy is made only when the user chooses it when sending (the result is to be
    /// checked); otherwise, or when it fails, the PDF is sent. A PDF of pictures of pages, with no
    /// text to flow, is made into a CBZ instead on a reader that opens comics.
    Pages,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Blocked {
    /// The book has no file at all, or none the engine reads.
    NoSource,
    /// The book's only files are pages the engine does not read (DjVu) or comics.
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
        Plan::Send { format } if profile == "kobo" && format == "EPUB" && kept.is_none() => Plan::Convert { from: format, to: "KEPUB".into(), why: Why::Better, instead: None },
        plan => plan,
    }
}

/// A CBR on a reader that opens comics as CBZ only (a Supernote): the same pictures, put into a
/// CBZ first. Nothing is lost in it, so it is made like any file the reader cannot open.
fn comic_made(reader: &[&str], book_upper: &[String]) -> Option<Plan> {
    (has(book_upper, "CBR") && !has(book_upper, COMIC) && reader.contains(&COMIC) && !reader.contains(&"CBR")).then(|| Plan::Convert {
        from: "CBR".into(),
        to: COMIC.into(),
        why: Why::Unreadable,
        instead: None,
    })
}

/// The plan for a book the reader does not hold yet (formats in upper case).
fn first_time(profile: &str, reader: &[&str], book_upper: &[String]) -> Plan {
    let book_upper = book_upper.to_vec();
    let sendable = reader.iter().find(|format| has(&book_upper, format));
    let source = SOURCES.iter().find(|format| has(&book_upper, format));
    // a book whose only text is a PDF's pages: made into the reader's best format only if the
    // user chooses it on sending, else sent as it is
    if let Some(source) = source.filter(|source| PAGE_FORMATS.contains(source)) {
        // a comic file beside it, which the reader opens: the pages as they are, fitted to the screen
        if let Some(comic) = reader.iter().find(|f| COMICS.contains(f) && has(&book_upper, f)) {
            return Plan::Send { format: comic.to_string() };
        }
        if let Some(made) = comic_made(reader, &book_upper) {
            return made;
        }
        // (a PDF of pictures of pages has no text to flow: a comic's file is made instead, where
        // the reader opens one)
        let instead = (*source == "PDF" && reader.contains(&FROM_PAGES)).then(|| FROM_PAGES.to_string());
        return match (reader.iter().find(|f| WRITABLE.contains(f)), sendable) {
            (Some(to), _) => Plan::Convert { from: source.to_string(), to: to.to_string(), why: Why::Pages, instead },
            (None, Some(format)) => Plan::Send { format: format.to_string() },
            (None, None) => Plan::Impossible { why: Blocked::NoTarget },
        };
    }
    if let Some(format) = sendable.filter(|f| !poor_on(profile, f, &book_upper)) {
        return Plan::Send { format: format.to_string() };
    }
    let why = if sendable.is_some() { Why::Poor } else { Why::Unreadable };
    let Some(source) = source else {
        return match sendable {
            Some(format) => Plan::Send { format: format.to_string() },
            None => comic_made(reader, &book_upper).unwrap_or(Plan::Impossible { why: if PAGE_FORMATS.iter().any(|f| has(&book_upper, f)) { Blocked::PagesOnly } else { Blocked::NoSource } }),
        };
    };
    let writable = |f: &&&str| WRITABLE.contains(f) && !f.eq_ignore_ascii_case(source);
    let target = reader.iter().find(writable);
    match (target, sendable) {
        // converting to something as poor as what the book has gains nothing
        (Some(to), Some(format)) if poor_on(profile, to, &book_upper) => Plan::Send { format: format.to_string() },
        (Some(to), _) => Plan::Convert { from: source.to_string(), to: to.to_string(), why, instead: None },
        (None, Some(format)) => Plan::Send { format: format.to_string() },
        (None, None) => Plan::Impossible { why: Blocked::NoTarget },
    }
}

/// The formats a book can be given from its page: those Armarius writes and the book lacks,
/// with the file each would be made from. A PDF can be made into any of them (the page says the
/// result is to be checked), and, when it is the book's only text and no comic file is beside
/// it, into a CBZ (`FROM_PAGES`): whether its pages are pictures alone is only known by trying,
/// and a page that is not is drawn. A CBR can be made into a CBZ, its pictures as they are, when
/// the book has no CBZ; a comic is made into nothing else, as it has no text.
pub fn offers(book: &[String]) -> Vec<(String, String)> {
    let mut offered: Vec<(String, String)> = Vec::new();
    if let Some(source) = SOURCES.iter().find(|format| has(book, format)) {
        offered.extend(WRITABLE.iter().filter(|to| !has(book, to) && *to != source).map(|to| (source.to_string(), to.to_string())));
        if *source == "PDF" && !COMICS.iter().any(|f| has(book, f)) {
            offered.push((source.to_string(), FROM_PAGES.to_string()));
        }
    }
    if has(book, "CBR") && !has(book, COMIC) {
        offered.push(("CBR".to_string(), COMIC.to_string()));
    }
    offered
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
        Plan::Convert { from: from.into(), to: to.into(), why, instead: None }
    }

    /// A PDF to convert, or to make into a CBZ when it has no text.
    fn pages_or_cbz(to: &str) -> Plan {
        Plan::Convert { from: "PDF".into(), to: to.into(), why: Why::Pages, instead: Some("CBZ".into()) }
    }

    #[test]
    fn a_format_the_reader_opens_is_sent_as_it_is() {
        assert_eq!(plan_for("kobo", &["EPUB", "KEPUB"]), Plan::Send { format: "KEPUB".into() });
        assert_eq!(plan_for("kindle", &["MOBI", "EPUB"]), Plan::Send { format: "MOBI".into() });
        assert_eq!(plan_for("kindle", &["azw3"]), Plan::Send { format: "AZW3".into() });
        assert_eq!(plan_for("kobo", &["CBZ"]), Plan::Send { format: "CBZ".into() });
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
    fn a_pdf_alone_is_converted_only_if_the_user_chooses_it() {
        // a Kobo opens comics: a PDF of pictures of pages goes as a CBZ instead
        assert_eq!(plan_for("kobo", &["PDF"]), pages_or_cbz("KEPUB"));
        assert_eq!(plan_for("pocketbook", &["PDF"]), pages_or_cbz("EPUB"));
        // a Kindle opens no comic file: nothing changes for it
        assert_eq!(plan_for("kindle", &["PDF"]), convert("PDF", "AZW3", Why::Pages));
        assert_eq!(plan_for("tolino", &["pdf"]), convert("PDF", "EPUB", Why::Pages));
        // with a comic beside it, the comic, on a reader that opens it; the PDF elsewhere
        assert_eq!(plan_for("kobo", &["PDF", "CBZ"]), Plan::Send { format: "CBZ".into() });
        assert_eq!(plan_for("kobo", &["CBR", "PDF"]), Plan::Send { format: "CBR".into() });
        assert_eq!(plan_for("kindle", &["PDF", "CBZ"]), convert("PDF", "AZW3", Why::Pages));
        // a DjVu is not read: nothing to make a CBZ from
        assert_eq!(plan_for("kobo", &["DJVU"]), Plan::Impossible { why: Blocked::PagesOnly });
        // already on the reader as a PDF: it stays one (another format would be another book)
        assert_eq!(kept_on("kobo", &["PDF"], Some("PDF")), Plan::Send { format: "PDF".into() });
        // a reader that opens nothing Armarius writes gets the PDF
        assert_eq!(plan("custom", &["PDF", "TXT"], &["PDF".to_string()], None), Plan::Send { format: "PDF".into() });
        assert_eq!(plan("custom", &["TXT"], &["PDF".to_string()], None), Plan::Impossible { why: Blocked::NoTarget });
    }

    #[test]
    fn pages_and_comics_are_not_converted_on_sending() {
        assert_eq!(plan_for("kindle", &["CBZ"]), Plan::Impossible { why: Blocked::PagesOnly });
        assert_eq!(plan_for("tolino", &["DJVU"]), Plan::Impossible { why: Blocked::PagesOnly });
        // a PDF next to a reflowable file: the reflowable one is converted
        assert_eq!(plan_for("nook", &["PDF", "MOBI"]), convert("MOBI", "EPUB", Why::Poor));
        assert_eq!(plan_for("tolino", &["PDF", "AZW3"]), convert("AZW3", "EPUB", Why::Poor));
        assert_eq!(plan_for("tolino", &["CBR"]), Plan::Impossible { why: Blocked::PagesOnly });
    }

    #[test]
    fn a_cbr_becomes_a_cbz_where_the_reader_opens_only_that() {
        // a Supernote opens a CBZ, not a CBR: the same pictures, put into a CBZ first
        assert_eq!(plan_for("supernote", &["CBR"]), convert("CBR", "CBZ", Why::Unreadable));
        assert_eq!(plan_for("supernote", &["cbr", "PDF"]), convert("CBR", "CBZ", Why::Unreadable));
        // the book has the CBZ already
        assert_eq!(plan_for("supernote", &["CBR", "CBZ"]), Plan::Send { format: "CBZ".into() });
        // a reader that opens a CBR gets it as it is; one that opens no comic gets nothing
        assert_eq!(plan_for("kobo", &["CBR"]), Plan::Send { format: "CBR".into() });
        assert_eq!(plan_for("pocketbook", &["CBR"]), Plan::Send { format: "CBR".into() });
        assert_eq!(plan_for("kindle", &["CBR"]), Plan::Impossible { why: Blocked::PagesOnly });
        // a book that flows beside the comic goes as it did
        assert_eq!(plan_for("supernote", &["CBR", "EPUB"]), Plan::Send { format: "EPUB".into() });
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
        assert_eq!(offered, ["MOBI>EPUB", "MOBI>KEPUB", "MOBI>AZW3"]);
        let pdf: Vec<String> = offers(&["PDF".to_string()]).into_iter().map(|(from, to)| format!("{from}>{to}")).collect();
        // a lone PDF may be pictures of pages (a comic): a CBZ is offered too
        assert_eq!(pdf, ["PDF>EPUB", "PDF>KEPUB", "PDF>AZW3", "PDF>CBZ"]);
        // what the PDF already gave is not offered again
        let some: Vec<String> = offers(&["PDF".to_string(), "EPUB".to_string()]).into_iter().map(|(from, to)| format!("{from}>{to}")).collect();
        assert_eq!(some, ["EPUB>KEPUB", "EPUB>AZW3"]);
        let comic: Vec<String> = offers(&["PDF".to_string(), "CBZ".to_string()]).into_iter().map(|(from, to)| format!("{from}>{to}")).collect();
        assert_eq!(comic, ["PDF>EPUB", "PDF>KEPUB", "PDF>AZW3"]);
        let cbr: Vec<String> = offers(&["PDF".to_string(), "CBR".to_string()]).into_iter().map(|(from, to)| format!("{from}>{to}")).collect();
        // a CBR's pictures can be put into a CBZ, whatever else the book has but a CBZ
        assert_eq!(cbr, ["PDF>EPUB", "PDF>KEPUB", "PDF>AZW3", "CBR>CBZ"]);
        assert_eq!(offers(&["CBR".to_string()]), [("CBR".to_string(), "CBZ".to_string())]);
        assert_eq!(offers(&["EPUB".to_string(), "CBR".to_string()]).last(), Some(&("CBR".to_string(), "CBZ".to_string())));
        assert!(offers(&["CBR".to_string(), "CBZ".to_string()]).is_empty());
        // a CBZ is made into nothing, and a format that is not read gives nothing
        assert!(offers(&["CBZ".to_string()]).is_empty());
        assert!(offers(&["KFX".to_string()]).is_empty());
    }
}
