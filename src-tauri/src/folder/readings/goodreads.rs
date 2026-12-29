//! Goodreads' file ("goodreads_library_export.csv", My Books › Import and export): UTF-8, commas,
//! thirty-one columns, of which these are read:
//!
//! ```text
//! Book Id,Title,Author,Author l-f,Additional Authors,ISBN,ISBN13,My Rating,…,Date Read,…,Bookshelves,…,Exclusive Shelf,My Review,…,Read Count,…
//! 42036538,"Gideon the Ninth (The Locked Tomb, #1)",Tamsyn Muir,"Muir, Tamsyn",,="1250313198",="9781250313195",3,…,2020/10/25,…,read,,…,1,…
//! ```
//!
//! A title ends with its series and its number. The exclusive shelf is the mark: "read",
//! "currently-reading", "to-read", or one the member made, whose name says whether the book was given
//! up. A book read several times has the day of the last one alone.

use super::compare::words;
use super::table::{self, Table, cell, names};
use super::{Left, Line, Status};
use crate::titles::norm;
use std::collections::BTreeSet;

fn status(shelf: &str) -> Option<Status> {
    match norm(shelf).as_str() {
        "read" => Some(Status::Read),
        "currently reading" => Some(Status::Reading),
        "to read" => Some(Status::ToRead),
        // the names members give the shelf of the books they gave up, or left for later
        "did not finish" | "didn t finish" | "didnt finish" | "dnf" | "abandoned" | "gave up" | "given up" | "unfinished" | "on hold" | "paused" | "set aside" => Some(Status::Aside),
        _ => None,
    }
}

/// "Mort (Discworld, #4; Death, #1)": the title, and the first series with its number. The number
/// of an omnibus ("#1-3") is none.
fn taken_apart(title: &str) -> (&str, Option<(String, f64)>) {
    let whole = (title, None);
    let Some(body) = title.strip_suffix(')') else { return whole };
    // (the bracket that opens the last one: a series may have some in its name)
    let mut depth = 1;
    let open = body.char_indices().rev().find(|(_, c)| {
        depth += i32::from(*c == ')') - i32::from(*c == '(');
        depth == 0
    });
    let Some((at, _)) = open else { return whole };
    let (plain, inside) = (title[..at].trim(), &body[at + 1..]);
    if plain.is_empty() || !inside.contains('#') {
        return whole;
    }
    let first = inside.split(';').next().unwrap_or(inside);
    let volume = first.rsplit_once('#').and_then(|(series, number)| Some((norm(series), number.trim().parse::<f64>().ok()?)));
    (plain, volume.filter(|(series, number)| !series.is_empty() && number.is_finite()))
}

/// The file's lines, and what is left in it; None when it is not Goodreads'.
pub fn lines(table: &Table) -> Option<(Vec<Line>, Left)> {
    let (title, author, shelf) = (table.column("title")?, table.column("author")?, table.column("exclusive shelf")?);
    let of = |name: &str| table.column(name);
    let (long, short, stars, read, others, shelves, review) = (of("isbn13"), of("isbn"), of("my rating"), of("date read"), of("additional authors"), of("bookshelves"), of("my review"));
    let (mut left, mut own) = (Left::default(), BTreeSet::new());
    let lines = table.rows.iter().map(|row| {
        let get = |at| cell(row, at);
        let (named, said) = (get(Some(title)), get(Some(shelf)));
        let (plain, volume) = taken_apart(&named);
        let mut line = Line::new(table::isbn(&get(long)).or_else(|| table::isbn(&get(short))), plain.to_string(), get(Some(author)), status(&said)).rated(table::stars(&get(stars)));
        line.named.volume = line.named.volume.or(volume);
        line.title = named;
        line.people.extend(names(&get(others)).map(words));
        if line.status == Some(Status::Read) {
            line.finished.extend(table::day(&get(read)));
        }
        left.reviews += usize::from(!get(review).is_empty());
        own.extend(names(&get(shelves)).filter(|name| *name != said && !["read", "currently-reading", "to-read"].contains(name)).map(str::to_string));
        line
    });
    let lines = lines.collect();
    left.shelves = own.len();
    Some((lines, left))
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::parse;
    use super::*;
    use crate::folder::readings::Service;

    /// The first line of a real file, as BookWyrm's own tests have it (read on 2026-12-29).
    pub const HEAD: &str = "Book Id,Title,Author,Author l-f,Additional Authors,ISBN,ISBN13,My Rating,Average Rating,Publisher,Binding,Number of Pages,Year Published,Original Publication Year,Date Read,Date Added,Bookshelves,Bookshelves with positions,Exclusive Shelf,My Review,Spoiler,Private Notes,Read Count,Recommended For,Recommended By,Owned Copies,Original Purchase Date,Original Purchase Location,Condition,Condition Description,BCID\n";

    /// A line of such a file: title, author, others, ISBN, stars, day, shelves, exclusive shelf, review.
    pub fn line(of: [&str; 9]) -> String {
        let [title, author, others, isbn, stars, day, shelves, shelf, review] = of;
        format!(
            "1,\"{title}\",{author},\"x, y\",\"{others}\",\"=\"\"\"\"\",\"=\"\"{isbn}\"\"\",{stars},4.20,Tor,Hardcover,448,2019,2019,{day},2019/07/08,\"{shelves}\",,{shelf},\"{review}\",,,1,,,0,,,,,\n"
        )
    }

    #[test]
    fn reads_the_file_goodreads_writes() {
        let text = [
            HEAD.to_string(),
            line(["Mort (Discworld, #4; Death, #1)", "Terry Pratchett", "", "9780552131063", "4", "2020/10/25", "", "read", "\"\"Good\"\", he said,<br/>twice"]),
            line(["Dune Messiah (Dune, #2)", "Frank Herbert", "Someone Else, A. Translator", "", "0", "", "to-read, paper, science-fiction", "to-read", ""]),
            line(["Emma", "Jane Austen", "", "", "2", "2021/01/02", "dnf, paper", "dnf", "No"]),
            line(["Persuasion", "Jane Austen", "", "", "0", "2021/01/02", "currently-reading", "currently-reading", ""]),
            line(["Lent", "Jo Walton", "", "", "0", "", "lent", "lent", ""]),
        ];
        let (service, lines, left) = parse(text.concat().as_bytes()).unwrap();
        assert_eq!((service, left), (Service::Goodreads, Left { reviews: 2, shelves: 2 }));
        let said: Vec<_> = lines.iter().map(|l| (l.named.own.as_str(), l.status, l.rating, l.finished.join(" "))).collect();
        assert_eq!(
            said,
            [
                ("mort", Some(Status::Read), Some(4.0), "2020-10-25".to_string()),
                ("dune messiah", Some(Status::ToRead), None, String::new()),
                // (given up: the day the file has is not one it was finished)
                ("emma", Some(Status::Aside), Some(2.0), String::new()),
                ("persuasion", Some(Status::Reading), None, String::new()),
                ("lent", None, None, String::new()),
            ]
        );
        assert_eq!((lines[0].isbn.as_deref(), lines[0].title.as_str()), (Some("9780552131063"), "Mort (Discworld, #4; Death, #1)"));
        assert_eq!((lines[1].isbn.as_deref(), lines[1].people.len()), (None, 3));
        // as written before the cells were quoted, on Windows, and saved again by a spreadsheet
        let plain = "Title,Author,ISBN,ISBN13,My Rating,Date Read,Exclusive Shelf\r\nMort,Terry Pratchett,=\"0552131067\",=\"\",5,2020-10-25,read\r\n";
        for text in [plain.to_string(), plain.replace(',', ";")] {
            let (_, lines, _) = parse(text.as_bytes()).unwrap();
            assert_eq!((lines[0].isbn.as_deref(), lines[0].rating, lines[0].finished.join(" ").as_str()), (Some("9780552131063"), Some(5.0), "2020-10-25"));
        }
    }

    #[test]
    fn takes_the_series_out_of_a_title() {
        let volume = |series: &str, number| Some((series.to_string(), number));
        for (title, plain, expected) in [
            ("Mort (Discworld, #4; Death, #1)", "Mort", volume("discworld", 4.0)),
            ("Gideon the Ninth (The Locked Tomb #1)", "Gideon the Ninth", volume("locked tomb", 1.0)),
            ("Edgedancer (The Stormlight Archive, #2.5)", "Edgedancer", volume("stormlight archive", 2.5)),
            ("Foundation (Foundation (Publication Order), #1)", "Foundation", volume("foundation publication order", 1.0)),
            ("The Trilogy (Foundation, #1-3)", "The Trilogy", None),
            ("Fahrenheit (451)", "Fahrenheit (451)", None),
            ("(#1)", "(#1)", None),
            ("Odd) (one #1)", "Odd)", volume("one", 1.0)),
            ("Odd one #1)", "Odd one #1)", None),
            ("É (É, #1)", "É", volume("e", 1.0)),
        ] {
            assert_eq!(taken_apart(title), (plain, expected), "{title}");
        }
    }
}
