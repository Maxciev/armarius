//! What a book's own first pages say of its place in a series.

use super::text::parse_num;
use crate::folder::find::fold;

/// The words that announce a number, "Book Two", "tome 2": without one, a figure is a page's.
const BEFORE_A_NUMBER: &[&str] = &["book", "volume", "vol", "no", "nr", "tome", "livre", "band", "buch", "libro", "volumen", "livro", "deel", "boek", "tom"];
/// What may stand on the line around the series, its number and the title, and says nothing more.
const AROUND: &[&str] = &[
    "the", "a", "an", "of", "in", "series", "saga", "trilogy", "cycle", "novel", "le", "la", "les", "l", "de", "du", "des", "d", "dans", "serie", "trilogie", "roman", "der", "die", "das", "aus",
    "von", "el", "los", "las", "del", "il", "lo", "gli", "della", "di", "o", "os", "as", "do", "da", "het", "een", "van",
];
/// From such a line on, the pages speak of other books.
const OTHER_BOOKS: &[&str] = &[
    "also by",
    "also available",
    "other books",
    "other titles",
    "other novels",
    "other works",
    "books by",
    "novels by",
    "works by",
    "by the same author",
    "du meme auteur",
    "de la meme autrice",
    "de la meme auteure",
    "dans la meme",
    "des memes auteurs",
    "von demselben",
    "vom selben",
    "von derselben",
    "weitere",
    "del mismo autor",
    "de la misma autora",
    "otros libros",
    "dello stesso autore",
    "della stessa autrice",
    "do mesmo autor",
    "da mesma autora",
    "van dezelfde",
];
const IN_WORDS: &[&[&str]] = &[
    &["zero"],
    &["one", "un", "une", "premier", "first", "i"],
    &["two", "deux", "ii"],
    &["three", "trois", "iii"],
    &["four", "quatre", "iv"],
    &["five", "cinq", "v"],
    &["six", "vi"],
    &["seven", "sept", "vii"],
    &["eight", "huit", "viii"],
    &["nine", "neuf", "ix"],
    &["ten", "dix", "x"],
    &["eleven", "onze", "xi"],
    &["twelve", "douze", "xii"],
    &["thirteen", "treize", "xiii"],
    &["fourteen", "quatorze", "xiv"],
    &["fifteen", "quinze", "xv"],
    &["sixteen", "seize", "xvi"],
    &["seventeen", "xvii"],
    &["eighteen", "xviii"],
    &["nineteen", "xix"],
    &["twenty", "vingt", "xx"],
];

/// The words of a line, without capitals, accents or signs; "#2" and "n° 2" say "no 2", "2,5" is 2.5.
fn words(line: &str) -> Vec<String> {
    let line = fold(&line.replace('#', " no ").replace(['°', 'º'], "o "));
    let mut out: Vec<String> = Vec::new();
    let all: Vec<char> = line.chars().collect();
    let mut word = String::new();
    for (at, c) in all.iter().enumerate() {
        let figure = |at: Option<usize>| at.and_then(|at| all.get(at)).is_some_and(char::is_ascii_digit);
        if c.is_alphanumeric() {
            word.push(*c);
        } else if matches!(c, '.' | ',') && figure(at.checked_sub(1)) && figure(Some(at + 1)) {
            word.push('.');
        } else if !matches!(c, '\'' | '’') || word.chars().count() == 1 {
            out.push(std::mem::take(&mut word));
        }
    }
    out.push(word);
    out.retain(|word| !word.is_empty());
    out
}

fn number(word: &str) -> Option<f64> {
    if word.starts_with(|c: char| c.is_ascii_digit()) {
        // (a year is no place in a series)
        return parse_num(word).filter(|n| *n < 1000.0);
    }
    IN_WORDS.iter().position(|said| said.contains(&word)).map(|n| n as f64)
}

/// Takes `some` out of `line`, where its words follow each other. Says whether they were there.
fn take(line: &mut Vec<String>, some: &[String]) -> bool {
    let found = (!some.is_empty()).then(|| line.windows(some.len()).position(|part| part == some)).flatten();
    if let Some(at) = found {
        line.drain(at..at + some.len());
    }
    found.is_some()
}

/// The number a line gives the book in `series`, when the line says that and nothing else, but for
/// the book's title: one that names another book, a chapter or an edition is not about it.
fn said_by(line: &str, series: &[String], title: &[String]) -> Option<f64> {
    let mut line = words(line);
    // (the longer first: one often holds the other)
    let named = if title.len() > series.len() {
        take(&mut line, title);
        take(&mut line, series)
    } else {
        let named = take(&mut line, series);
        take(&mut line, title);
        named
    };
    if !named {
        return None;
    }
    let announced = line.iter().position(|word| BEFORE_A_NUMBER.contains(&word.as_str()))?;
    let n = line.get(announced + 1).and_then(|word| number(word))?;
    line.drain(announced..announced + 2);
    line.iter().all(|word| AROUND.contains(&word.as_str())).then_some(n)
}

/// The number the first pages (`head`, a line each) give the book in `series`: its name and a number
/// on one line, before any list of other books. None when they give two.
pub(super) fn number_in_series(head: &str, series: &str, title: &str) -> Option<f64> {
    // (the article a series' name begins with is often left out)
    let mut series = words(series);
    if series.len() > 1 && ["the", "a", "an", "le", "la", "les", "l", "der", "die", "das"].contains(&series[0].as_str()) {
        series.remove(0);
    }
    let title = words(title);
    let own = head.lines().take_while(|line| {
        let line = words(line).join(" ");
        !OTHER_BOOKS.iter().any(|said| line.starts_with(said) || line.contains(&format!(" {said}")))
    });
    let mut found = own.filter_map(|line| said_by(line, &series, &title));
    let first = found.next()?;
    found.all(|n| n == first).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(lines: &[&str]) -> Option<f64> {
        number_in_series(&lines.join("\n"), "Salt Marsh", "The Winter Orchard")
    }

    #[test]
    fn the_series_and_a_number_on_one_line() {
        for (line, n) in [
            ("Salt Marsh, Book Two", 2.0),
            ("SALT MARSH BOOK 2", 2.0),
            ("Book Two of Salt Marsh", 2.0),
            ("Book II of the Salt Marsh Trilogy", 2.0),
            ("The Winter Orchard: Salt Marsh, Volume 12", 12.0),
            ("The Winter Orchard (Salt Marsh #3)", 3.0),
            ("Salt Marsh, tome 2,5", 2.5),
            ("Salt Marsh – n° 4", 4.0),
            ("Salt Marsh, livre premier", 1.0),
        ] {
            assert_eq!(read(&["THE WINTER ORCHARD", line, "Ada Vale"]), Some(n), "{line}");
        }
        assert_eq!(number_in_series("Les Veilleurs du gué, tome 2", "Les veilleurs du gue", "Le Phare"), Some(2.0));
        assert_eq!(number_in_series("L’Épée de l’eau, tome 2", "L'Épée de l'eau", "Le Phare"), Some(2.0));
        assert_eq!(number_in_series("Watchers, Book Two", "The Watchers", "Watchers Rising"), Some(2.0));
        // the series bears the title, or a number of its own
        assert_eq!(number_in_series("DUNE\nDune, Book One", "Dune", "Dune"), Some(1.0));
        assert_eq!(number_in_series("Book Three of The First Law", "The First Law", "Last Argument"), Some(3.0));
        assert_eq!(number_in_series("Хроники, Book 2", "Хроники", "Путь"), Some(2.0));
    }

    #[test]
    fn a_list_of_other_books_is_not_about_this_one() {
        assert_eq!(read(&["THE WINTER ORCHARD", "Also by Ada Vale", "Salt Marsh, Book One"]), None);
        assert_eq!(read(&["Le Verger", "Du même auteur :", "Salt Marsh, tome 1"]), None);
        // said by no heading: each line names its own book, or the numbers are several
        assert_eq!(read(&["Salt Marsh, Book One: The Road", "THE WINTER ORCHARD"]), None);
        assert_eq!(read(&["Salt Marsh, Book One", "The Road", "Salt Marsh, Book Two", "The Crown"]), None);
        // what stands before the list is the book's own
        assert_eq!(read(&["Salt Marsh, Book Two", "Also by Ada Vale", "Salt Marsh, Book One"]), Some(2.0));
    }

    #[test]
    fn another_series_is_not_this_one() {
        assert_eq!(read(&["The Lighthouse Trilogy, Book 2"]), None);
        assert_eq!(read(&["The Second Salt Marsh Trilogy, Book One"]), None);
        assert_eq!(read(&["Tales of Salt Marsh, Book One"]), None);
        assert_eq!(read(&["Salt Marshes, Book One"]), None);
        // the same one, named otherwise by the source: nothing is said
        assert_eq!(number_in_series("The Marsh Books, Book One", "Salt Marsh", "The Road"), None);
        assert_eq!(number_in_series("Book One", "", "The Road"), None);
    }

    #[test]
    fn a_number_that_is_the_edition_s_the_chapter_s_or_the_page_s() {
        for line in [
            "Salt Marsh, second edition",
            "Salt Marsh, Book Two, 3rd printing",
            "Salt Marsh, Chapter 2",
            "Salt Marsh 214",
            "Salt Marsh, 1987",
            "Salt Marsh, Book 1987",
            "Book Two",
            "Salt Marsh, Books 1-3",
            "Salt Marsh, Volume 1, Book 2",
        ] {
            assert_eq!(read(&[line]), None, "{line}");
        }
    }

    #[test]
    fn the_same_number_twice_is_one() {
        assert_eq!(read(&["Salt Marsh, Book Two", "Ada Vale", "Book 2 of Salt Marsh"]), Some(2.0));
        assert_eq!(read(&["Salt Marsh, Book Two", "Ada Vale", "Book 3 of Salt Marsh"]), None);
    }
}
