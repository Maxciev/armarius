//! Title comparison: decides whether a volume listed by a source is a book the
//! user already owns, despite subtitles, punctuation, articles or numbering words.

use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;

const ARTICLES: &[&str] = &["the ", "a ", "an ", "le ", "la ", "les ", "l ", "der ", "die ", "das ", "el ", "los ", "las ", "il ", "lo ", "gli "];

/// Lower case, no accents, punctuation turned into spaces, leading article removed.
/// Letters of every script are kept.
pub fn norm(text: &str) -> String {
    let decomposed: String = text
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
        .replace('&', " and ");
    let mut out = String::with_capacity(decomposed.len());
    let mut space = false;
    for c in decomposed.chars() {
        if c == '\'' || c == '’' {
            // French-style elision (l', d', j'…) separates words; an English possessive does not.
            let last_word = out.rsplit(' ').next().unwrap_or("");
            if last_word.chars().count() == 1 && "ldjmnstc".contains(last_word) {
                out.push(' ');
                space = true;
            }
            continue;
        }
        if c.is_alphanumeric() {
            out.push(c);
            space = false;
        } else if !space && !out.is_empty() {
            out.push(' ');
            space = true;
        }
    }
    let mut out = out.trim_end().to_string();
    for article in ARTICLES {
        if out.len() > article.len() + 2 && out.starts_with(article) {
            out = out[article.len()..].to_string();
            break;
        }
    }
    out
}

fn number_word(word: &str) -> Option<&'static str> {
    Some(match word {
        "one" | "i" => "1",
        "two" | "ii" => "2",
        "three" | "iii" => "3",
        "four" | "iv" => "4",
        "five" | "v" => "5",
        "six" | "vi" => "6",
        "seven" | "vii" => "7",
        "eight" | "viii" => "8",
        "nine" | "ix" => "9",
        "ten" | "x" => "10",
        _ => return None,
    })
}

/// "Part One" = "Part 1"; also for "Book" and "Volume".
fn numbers_as_digits(normalized: &str) -> String {
    let words: Vec<&str> = normalized.split(' ').collect();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    for (i, word) in words.iter().enumerate() {
        let after_marker = i > 0 && matches!(words[i - 1], "part" | "book" | "volume" | "vol" | "tome");
        match number_word(word) {
            Some(digit) if after_marker => out.push(digit.to_string()),
            _ => out.push((*word).to_string()),
        }
    }
    out.join(" ")
}

/// The ways a title may be written: whole, before or after the colon (subtitle,
/// "Mistborn: The Final Empire"), without a trailing ", or …" alternative title or a
/// parenthesis, with numbers as digits.
pub fn forms(title: &str) -> HashSet<String> {
    // calibre imports often carry the series number: "Royal Assassin [2]".
    let title = strip_bracket_number(title);
    let title = title.as_str();
    let mut raw: Vec<String> = vec![title.to_string()];
    if let Some((before, after)) = title.split_once(':') {
        raw.push(before.to_string());
        raw.push(after.to_string());
    }
    if let Some(index) = title.to_lowercase().find(", or ") {
        raw.push(title[..index].to_string());
    }
    if let Some(index) = title.find(" (") {
        raw.push(title[..index].to_string());
    }
    raw.iter()
        .map(|t| numbers_as_digits(&norm(t)))
        .filter(|t| t.chars().count() >= 2)
        .collect()
}

/// Removes a trailing series number in brackets: "Royal Assassin [2]", "Mort [4.5]".
pub fn strip_bracket_number(title: &str) -> String {
    let trimmed = title.trim_end();
    if let Some(open) = trimmed.rfind('[') {
        let inside = &trimmed[open + 1..];
        if let Some(inner) = inside.strip_suffix(']')
            && !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
                return trimmed[..open].trim_end().to_string();
            }
    }
    trimmed.to_string()
}

/// True when two titles name the same work.
pub fn same_work(a: &str, b: &str) -> bool {
    let fa = forms(a);
    let fb = forms(b);
    if fa.intersection(&fb).next().is_some() {
        return true;
    }
    let (a, b) = (strip_bracket_number(a), strip_bracket_number(b));
    let (na, nb) = (numbers_as_digits(&norm(&a)), numbers_as_digits(&norm(&b)));
    if na.is_empty() || nb.is_empty() {
        return false;
    }
    // One title ends with the other ("Star Wars Darth Plagueis" / "Darth Plagueis"). A title that
    // merely starts with another is a different work ("The Way of Kings Prime").
    let long_enough = na.chars().count() > 6 && nb.chars().count() > 6;
    if long_enough && (na.ends_with(&format!(" {nb}")) || nb.ends_with(&format!(" {na}"))) {
        return true;
    }
    // A small spelling difference ("Tattooine" / "Tatooine").
    long_enough && strsim::normalized_levenshtein(&na, &nb) >= 0.92
}

/// For a split edition ("The Way of Kings, Part 1", "Oathbringer (Part Two)"), the
/// normalized title of the whole work; None for an ordinary title.
pub fn split_edition_base(title: &str) -> Option<String> {
    let lower = title.to_lowercase();
    let cut = [", part ", " (part ", ": part ", " - part "].iter().filter_map(|marker| lower.rfind(marker)).max()?;
    let tail = &lower[cut..];
    let mentions_number = tail.chars().any(|c| c.is_ascii_digit())
        || ["one", "two", "three", "four", "five", " i", " ii", " iii"].iter().any(|w| tail.contains(w));
    if !mentions_number {
        return None;
    }
    // "Royal Assassin (Split Edition), Part 1 of 2" → "royal assassin"
    let mut head = lower[..cut].trim_end();
    if head.ends_with(')')
        && let Some(open) = head.rfind(" (") {
            head = &head[..open];
        }
    let base = norm(head);
    (!base.is_empty()).then_some(base)
}

/// The volumes a book holding several of them covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Omnibus {
    /// The whole series ("The Complete … Series", "Omnibus", "L'Intégrale").
    Whole,
    /// Volumes `from` to `to` ("Books 1-3", "Tomes 1 à 3").
    Range(f64, f64),
}

/// Words before a range of volume numbers ("Books 1-3", "Tomes 4 à 6", "Band 1 bis 3").
const RANGE_MARKERS: &[&str] = &["book", "books", "volume", "volumes", "vol", "vols", "tome", "tomes", "livre", "livres", "band", "bande", "libro", "libros", "libri", "boek", "boeken"];
/// Words between the two numbers of a range ("1 to 3", "1 à 3"); a dash leaves none.
const RANGE_LINKS: &[&str] = &["to", "through", "thru", "a", "au", "bis", "al", "tot", "do"];
/// Words that name a book holding the whole series.
const WHOLE_WORDS: &[&str] = &["omnibus", "integrale", "gesamtausgabe", "coffret"];
const WHOLE_PHRASES: &[&str] = &["box set", "boxed set"];
/// "Complete" names the whole series only next to one of these ("The Complete Malazan … Series").
const COMPLETE_WITH: &[&str] = &["series", "saga", "collection", "set", "cycle", "trilogy", "quartet", "books", "novels"];

/// When a title names a book that holds several volumes of its series, which ones.
pub fn omnibus(title: &str) -> Option<Omnibus> {
    let normalized = norm(&strip_bracket_number(title));
    let words: Vec<&str> = normalized.split(' ').collect();
    let has = |w: &str| words.contains(&w);
    let whole = WHOLE_WORDS.iter().any(|w| has(w))
        || WHOLE_PHRASES.iter().any(|p| format!(" {normalized} ").contains(&format!(" {p} ")))
        || (has("complete") && COMPLETE_WITH.iter().any(|w| has(w)));
    let number = |w: &str| w.parse::<u32>().ok();
    for i in 0..words.len() {
        let Some(from) = number(words[i]) else { continue };
        let to = match (words.get(i + 1), words.get(i + 2)) {
            (Some(next), _) if number(next).is_some() => number(next),
            (Some(link), Some(next)) if RANGE_LINKS.contains(link) => number(next),
            _ => None,
        };
        let Some(to) = to else { continue };
        let marked = i > 0 && RANGE_MARKERS.contains(&words[i - 1]);
        let lower = title.to_lowercase();
        let dashed = ["-", "–", "—", " - ", " – "].iter().any(|d| lower.contains(&format!("{from}{d}{to}")));
        if to > from && to - from <= 30 && (marked || whole || dashed) {
            return Some(Omnibus::Range(from as f64, to as f64));
        }
    }
    whole.then_some(Omnibus::Whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_books_holding_several_volumes() {
        assert_eq!(omnibus("The Malazan Empire [Complete Malazan Book Of The Fallen Series]"), Some(Omnibus::Whole));
        assert_eq!(omnibus("Discworld Omnibus"), Some(Omnibus::Whole));
        assert_eq!(omnibus("L'Intégrale"), Some(Omnibus::Whole));
        assert_eq!(omnibus("The Wheel of Time Box Set"), Some(Omnibus::Whole));
        assert_eq!(omnibus("The Farseer Trilogy: Books 1-3"), Some(Omnibus::Range(1.0, 3.0)));
        assert_eq!(omnibus("Les Rois maudits, tomes 4 à 7"), Some(Omnibus::Range(4.0, 7.0)));
        assert_eq!(omnibus("The Expanse 1–3"), Some(Omnibus::Range(1.0, 3.0)));
        assert_eq!(omnibus("Omnibus 2: Books 4 to 6 [2]"), Some(Omnibus::Range(4.0, 6.0)));
        // Ordinary titles.
        assert_eq!(omnibus("The Sword of Shannara"), None);
        assert_eq!(omnibus("The Complete Guide to Middle-earth"), None);
        assert_eq!(omnibus("Fahrenheit 451"), None);
        assert_eq!(omnibus("Word and The Void 1_Running With the Demon [1]"), None);
        assert_eq!(omnibus("2001 2010"), None);
        assert_eq!(omnibus("Royal Assassin [2]"), None);
    }

    #[test]
    fn normalizes_articles_accents_and_punctuation() {
        assert_eq!(norm("The Colour of Magic"), "colour of magic");
        assert_eq!(norm("Guards! Guards!"), "guards guards");
        assert_eq!(norm("L’Élue"), "elue");
        assert_eq!(norm("Мастер и Маргарита"), "мастер и маргарита");
    }

    #[test]
    fn recognizes_the_same_work() {
        assert!(same_work("Mistborn: The Final Empire", "The Final Empire"));
        assert!(same_work("The Hobbit, or There and Back Again", "The Hobbit"));
        assert!(same_work("The Two Towers (The Lord of the Rings, Part Two)", "The Two Towers"));
        assert!(same_work("Trouble on Tattooine", "Trouble on Tatooine"));
        assert!(same_work("Thud!", "Thud"));
        assert!(same_work("The Fellowship of the Ring: Part One", "Fellowship of the Ring: Part 1"));
        assert!(same_work("Royal Assassin", "Royal assassin [2]"));
        assert!(same_work("Mort", "Mort [4]"));
    }

    #[test]
    fn spots_split_editions() {
        assert_eq!(split_edition_base("The Way of Kings, Part 1").as_deref(), Some("way of kings"));
        assert_eq!(split_edition_base("The Hero of Ages, Part 1 of 3").as_deref(), Some("hero of ages"));
        assert_eq!(split_edition_base("Oathbringer (Part Two)").as_deref(), Some("oathbringer"));
        assert_eq!(split_edition_base("Royal Assassin (Split Edition), Part 1 of 2").as_deref(), Some("royal assassin"));
        assert_eq!(split_edition_base("Words of Radiance"), None);
    }

    #[test]
    fn keeps_different_works_apart() {
        assert!(!same_work("The Way of Kings Prime", "The Way of Kings"));
        assert!(!same_work("The Way of Kings", "Words of Radiance"));
        assert!(!same_work("Mort", "Thud!"));
        assert!(!same_work("Dragonflight", "Dragonquest"));
        assert!(!same_work("The Light Fantastic", "The Colour of Magic"));
    }
}
