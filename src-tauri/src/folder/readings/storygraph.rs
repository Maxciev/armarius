//! The StoryGraph's file (Manage Account › Export): UTF-8, commas, twenty-three columns, of which
//! these are read:
//!
//! ```text
//! Title,Authors,Contributors,ISBN/UID,Format,Read Status,Date Added,Last Date Read,Dates Read,Read Count,…,Star Rating,Review,…,Tags,Owned?
//! Subprime Attention Crisis,Tim Hwang,"",0374538654,,read,2021/05/10,2021/06/02,"2021/05/20-2021/06/02",1,…,3.75,"",…,"",No
//! ```
//!
//! Its stars go by quarters: they are rounded to the half. "Dates Read" has a stretch for each time
//! the book was read, parted by commas; a stretch without an end, or whose end is a month alone,
//! says no day.

use super::compare::words;
use super::table::{self, Table, cell, names};
use super::{Left, Line, Status};
use crate::titles::norm;
use std::collections::BTreeSet;

fn status(text: &str) -> Option<Status> {
    match norm(text).as_str() {
        "read" => Some(Status::Read),
        "currently reading" => Some(Status::Reading),
        "to read" => Some(Status::ToRead),
        "did not finish" | "paused" => Some(Status::Aside),
        _ => None,
    }
}

/// The days the stretches end: "2021/05/20-2021/06/02, 2023/01/08".
fn ends(stretches: &str) -> impl Iterator<Item = String> {
    names(stretches).filter_map(|stretch| {
        // (a day a spreadsheet wrote with hyphens is a day, not a stretch)
        let end = if stretch.contains('/') { stretch.rsplit('-').next().unwrap_or(stretch) } else { stretch };
        table::day(end)
    })
}

/// The file's lines, and what is left in it; None when it is not The StoryGraph's.
pub fn lines(table: &Table) -> Option<(Vec<Line>, Left)> {
    let (title, authors, said) = (table.column("title")?, table.column("authors")?, table.column("read status")?);
    let of = |name: &str| table.column(name);
    let (number, stars, stretches, last, tags, review) = (of("isbn uid"), of("star rating"), of("dates read"), of("last date read"), of("tags"), of("review"));
    let (mut left, mut own) = (Left::default(), BTreeSet::new());
    let lines = table.rows.iter().map(|row| {
        let get = |at| cell(row, at);
        let people = get(Some(authors));
        let mut line = Line::new(table::isbn(&get(number)), get(Some(title)), people.clone(), status(&get(Some(said)))).rated(table::stars(&get(stars)));
        line.people = names(&people).map(words).collect();
        if line.status == Some(Status::Read) {
            line.finished.extend(ends(&get(stretches)));
            if line.finished.is_empty() {
                line.finished.extend(table::day(&get(last)));
            }
        }
        left.reviews += usize::from(!get(review).is_empty());
        own.extend(names(&get(tags)).map(str::to_string));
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
    pub const HEAD: &str = "Title,Authors,Contributors,ISBN/UID,Format,Read Status,Date Added,Last Date Read,Dates Read,Read Count,Moods,Pace,Character- or Plot-Driven?,Strong Character Development?,Loveable Characters?,Diverse Characters?,Flawed Characters?,Star Rating,Review,Content Warnings,Content Warning Description,Tags,Owned?\n";

    /// A line of such a file: title, authors, ISBN, status, last day, stretches, stars, review, tags.
    pub fn line(of: [&str; 9]) -> String {
        let [title, authors, isbn, status, last, stretches, stars, review, tags] = of;
        format!("\"{title}\",\"{authors}\",\"\",{isbn},,{status},2021/05/10,{last},\"{stretches}\",1,\"dark, tense\",fast,,,,,,{stars},\"{review}\",\"\",\"\",\"{tags}\",No\n")
    }

    #[test]
    fn reads_the_file_the_storygraph_writes() {
        let text = [
            HEAD.to_string(),
            line(["Always Coming Home", "Ursula K. Le Guin, Todd Barton", "9780520227354", "read", "2023/01/08", "2021/05/20-2021/06/02, 2023/01/08", "3.25", "Long, and good", "sf, home"]),
            line(["Emma", "Jane Austen", "", "did-not-finish", "2021/01/02", "2021/01/01-2021/01/02", "1.75", "", "home"]),
            line(["Persuasion", "Jane Austen", "6f2b8c1d-9a73-4e05-8b64-1c0d9e7f3a52", "paused", "", "2021/01/01-", "", "", ""]),
            line(["Sanditon", "Jane Austen", "", "currently-reading", "2020/01/09", "2020/01/01-2020/01/09, 2024/01/01-", "", "", ""]),
            line(["Lady Susan", "Jane Austen", "", "to-read", "", "", "", "", ""]),
            line(["Mansfield Park", "Jane Austen", "", "read", "2022/03/04", "", "5.0", "", ""]),
            line(["Northanger Abbey", "Jane Austen", "", "read", "", "2024/11", "0.25", "", ""]),
        ];
        let (service, lines, left) = parse(text.concat().as_bytes()).unwrap();
        assert_eq!((service, left), (Service::StoryGraph, Left { reviews: 1, shelves: 2 }));
        let said: Vec<_> = lines.iter().map(|l| (l.status, l.rating, l.rounded, l.finished.join(" "))).collect();
        assert_eq!(
            said,
            [
                (Some(Status::Read), Some(3.5), true, "2021-06-02 2023-01-08".to_string()),
                (Some(Status::Aside), Some(2.0), true, String::new()),
                (Some(Status::Aside), None, false, String::new()),
                (Some(Status::Reading), None, false, String::new()),
                (Some(Status::ToRead), None, false, String::new()),
                (Some(Status::Read), Some(5.0), false, "2022-03-04".to_string()),
                // (the month alone is no day)
                (Some(Status::Read), Some(0.5), true, String::new()),
            ]
        );
        assert_eq!((lines[0].people.len(), lines[0].author.as_str(), lines[2].isbn.as_deref()), (2, "Ursula K. Le Guin, Todd Barton", None));
    }
}
