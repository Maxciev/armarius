//! The catalogue of the Deutsche Nationalbibliothek, asked about books in German.
//!
//! Its SRU service "can be accessed free of charge and without registration", and its records are
//! under CC0 (<https://www.dnb.de/EN/sru>, read on 2026-12-30). No limit of speed is written there,
//! yet it answers "too many requests" now and then, once to the first question after minutes of
//! silence, and has the answer seconds later (`collect::RETRY` asks again). Hence one question a
//! book when that is enough, and two seconds between two.
//!
//! Everything published in Germany since 1913 is in it by legal deposit. Records come in MARC 21,
//! and tell a series from a publisher's collection, which few catalogues do:
//!
//! - a series is under its author's name (800: "Neuhaus, Nele", "Ein Bodenstein-Kirchhoff-Krimi",
//!   "Band 4"), or the book is a part of a whole (245: "Das Lied von Eis und Feuer", "1.", "Die
//!   Herren von Winterfell"). The same two hold an author's collected works, told by their name;
//! - what is under no one's name (830: "dtv", "8637") is nearly always a collection, never read as
//!   a series.
//!
//! The number is in words ("1. Tag", "Bd. 1", "[Band] 1"). The original title is the uniform one
//! (240) or, in older records, that of the work the book holds (700, `$t`). There is no summary: the
//! records only link to the publishers' texts, whose terms are not said: they are not asked for.

use super::catalogue::{Editions, Field, both_lengths, isbns, most_said, sub, subs};
use super::collect::{Net, Service, before, encode, norm, part_number, person, same_person};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

const SRU: &str = "https://services.dnb.de/sru/dnb";
/// How many records are read for one question, the newest first: they say the series best.
const MOST: usize = 50;
/// How many of the oldest are read, of a book with more: the first one dates it.
const OLDEST: usize = 20;
const OLDEST_FIRST: &str = " sortby jhr/sort.ascending";

/// Words in quotation marks, as the service wants them: without the signs of its own language.
fn quoted(text: &str) -> String {
    let plain: String = text.nfc().map(|c| if matches!(c, '"' | '\\' | '*' | '?') { ' ' } else { c }).collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sru_url(query: &str, most: usize) -> String {
    format!("{SRU}?version=1.1&operation=searchRetrieve&recordSchema=MARC21-xml&maximumRecords={most}&query={}", encode(query))
}

// ---------------------------------------------------------------- A record

/// A text as it is read: without the signs around the article that is not sorted by, nor the space
/// they leave after an Italian or a French one ("L' amica geniale").
fn tidy(text: &str) -> String {
    static ELIDED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([LlDd]['’]) ").expect("regex"));
    let plain: String = text.nfc().filter(|c| !c.is_control()).collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    ELIDED.replace_all(&plain, "$1").trim_end_matches([',', ';', ':', '/', '=']).trim_end().to_string()
}

/// "Rothfuss, Patrick" → "Patrick Rothfuss".
fn name(field: &Field) -> Option<String> {
    let written = tidy(sub(field, 'a')?);
    Some(match written.split_once(", ") {
        Some((last, first)) => format!("{first} {last}"),
        None => written,
    })
}

/// "1. Tag", "Bd. 1", "[Band] 1", "Teil II" → the number. "Bd. 1/2" is two volumes: none.
fn figure(text: &str) -> Option<String> {
    static FIGURE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d{1,3}(?:[.,]\d{1,2})?\b").expect("regex"));
    static SEVERAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d\s*[-–/+&]\s*\d").expect("regex"));
    static ROMAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:(?i:Band|Bd\.?|Teil|Buch)\s+)?([IVX]+)\.?$").expect("regex"));
    if SEVERAL.is_match(text) {
        return None;
    }
    FIGURE.find(text).map(|m| m.as_str().replace(',', ".")).or_else(|| part_number(&format!("vol {}", &ROMAN.captures(text.trim())?[1])).map(|n| n.to_string()))
}

/// The title of a part of a whole and its number: the fields after the whole's name. None for a
/// book that is no such part, or something that goes with it ("Teil 1. Die Gefährten. Begleitbuch").
fn part(head: &Field) -> Option<(String, Option<String>)> {
    let at = head.iter().rposition(|(code, _)| *code == 'p')?;
    if head[at..].iter().any(|(code, _)| *code == 'n') {
        return None;
    }
    // ("Die Herren von Winterfell / [aus dem Amerikan. von …]", "Rubinrot : mit Bonusszene")
    let title = head[at].1.split(" / ").next().and_then(|t| t.split(" : ").next()).map(tidy)?;
    let number = head[..at].iter().rev().find(|(code, _)| *code == 'n').and_then(|(_, n)| figure(n));
    Some((title, number)).filter(|(title, _)| !title.is_empty())
}

/// The year of a record (its field 008), unless the date printed says it is a guess ("[2009 ?]").
/// Nor is a book in German printed abroad a first edition, but in the years of exile: "Das Parfum"
/// is of 1985 in Zurich, and a printing of Larousse, in France, is filed under 1984.
fn year(coded: Option<&str>, printed: Option<&str>) -> Option<String> {
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\?|\bca\.|\bcirca\b|\bum\b|\bnach\b|\bvor\b").expect("regex"));
    let coded = coded?;
    let abroad = coded.get(15..17).is_some_and(|country| country.chars().all(char::is_alphabetic) && !matches!(country, "gw" | "ge" | "au" | "sz" | "lh" | "lu" | "xx"));
    if abroad && coded.get(7..11).is_some_and(|y| y > "1950") {
        return None;
    }
    let known = coded.get(6..7).is_some_and(|kind| !matches!(kind, "q" | "n" | "b" | "|")) && !printed.is_some_and(|date| ABOUT.is_match(date));
    coded.get(7..11).filter(|y| known && y.chars().all(|c| c.is_ascii_digit())).map(str::to_string)
}

/// A record read into the facts Armarius uses, in the shape of the BnF's; None without a title.
fn read(record: roxmltree::Node) -> Option<Value> {
    static TRANSLATED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bübers|\bübertr|\baus (?:dem|d\.) \p{L}+|\bdt\. von\b").expect("regex"));
    let of = |kind: &'static str| record.children().filter(move |n| n.tag_name().name() == kind);
    let control = |tag: &'static str| of("controlfield").find(|n| n.attribute("tag") == Some(tag)).and_then(|n| n.text());
    let leader = of("leader").next().and_then(|n| n.text()).unwrap_or("");
    let fields: Vec<(&str, Field)> = of("datafield")
        .map(|node| {
            let subfields = node.children().filter(|n| n.tag_name().name() == "subfield");
            (node.attribute("tag").unwrap_or(""), subfields.filter_map(|n| Some((n.attribute("code")?.chars().next()?, n.text().unwrap_or("").trim().to_string()))).collect())
        })
        .collect();
    let all = |tag: &'static str| fields.iter().filter(move |(t, _)| *t == tag).map(|(_, f)| f);
    let first = |tag: &'static str| all(tag).next();
    let head = first("245")?;
    let whole = tidy(sub(head, 'a')?);
    let printed = all("264").find_map(|f| sub(f, 'c'));

    // the people: the first is the author; the others say what they did
    let does = |f: &Field, role: &str| subs(f, '4').any(|r| r == role);
    let writers = all("100").filter(|f| sub(f, '4').is_none() || does(f, "aut")).chain(all("700").filter(|f| sub(f, 't').is_none() && does(f, "aut")));
    let authors: Vec<String> = writers.filter_map(name).collect();
    let mut translators: Vec<String> = all("700").filter(|f| does(f, "trl")).filter_map(name).collect();
    let language = first("041").and_then(|f| sub(f, 'a'));
    let original_language = first("041").and_then(|f| sub(f, 'h'));
    // the language it is from decides; without it, a translator, or the words of the title page
    let translated = match original_language {
        Some(from) => Some(from) != language,
        None => !translators.is_empty() || sub(head, 'c').is_some_and(|said| TRANSLATED.is_match(said)),
    };
    if !translated {
        translators.clear();
    }

    let mut series: Vec<Value> =
        all("800").filter_map(|f| Some(json!({ "name": tidy(sub(f, 't')?), "number": sub(f, 'v').and_then(figure), "by": name(f).into_iter().collect::<Vec<_>>() }))).collect();
    let has_part = head.iter().any(|(code, _)| *code == 'p');
    let part = part(head);
    let title = match &part {
        Some((title, number)) => {
            series.push(json!({ "name": whole, "number": number, "by": authors }));
            title.clone()
        }
        None => whole,
    };

    // the works in it, by their own title: several are no title of this book
    let mut works: Vec<String> = Vec::new();
    for work in all("240").filter_map(|f| sub(f, 'a')).chain(all("700").filter_map(|f| sub(f, 't'))).map(|t| tidy(t).trim_end_matches('.').to_string()) {
        if !works.iter().any(|known| norm(known) == norm(&work)) {
            works.push(work);
        }
    }
    let original: Vec<&String> = works.iter().filter(|t| translated && works.len() == 1 && norm(t) != norm(&title)).collect();
    let content: Vec<&str> = all("336").flat_map(|f| subs(f, 'b')).collect();
    Some(json!({
        "id": control("001"),
        "title": title,
        "subtitle": sub(head, 'b').map(tidy),
        // printed or electronic text: not a recording, a film, nor what goes with a book
        "text": leader.get(6..8) == Some("am") && (content.is_empty() || content.contains(&"txt")) && (part.is_some() || !has_part),
        "isbns": isbns(all("020")),
        "authors": authors,
        "translators": translators,
        "translated": translated,
        "year": year(control("008"), printed),
        "publisher": all("264").find_map(|f| sub(f, 'b')).map(tidy),
        "language": language,
        "original_language": original_language,
        "original_titles": original,
        "series": series,
        "collections": all("490").chain(all("830")).filter_map(|f| sub(f, 'a')).map(tidy).collect::<Vec<_>>(),
        "summary": null,
    }))
}

/// How many records an answer counts, and those it gives.
fn parse(xml: &str) -> Result<(usize, Vec<Value>), String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let count = doc.descendants().find(|n| n.tag_name().name() == "numberOfRecords").and_then(|n| n.text()).and_then(|n| n.trim().parse().ok());
    // (what it refuses comes without a count, as a page of excuses does)
    let count = count.ok_or("no answer to the question")?;
    Ok((count, doc.descendants().filter(|n| n.tag_name().name() == "record" && n.attribute("type") == Some("Bibliographic")).filter_map(read).collect()))
}

// ---------------------------------------------------------------- The book

/// The same person, or the same single name ("Janosch").
fn same_author(ours: &str, theirs: &str) -> bool {
    let (o, t) = (person(ours), person(theirs));
    same_person(ours, theirs) || (o.len() == 1 && o == t)
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().replace('ß', "ss").replace('&', " und ").split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// A series' name without what editions put around it: "Die Harry-Potter-Serie", "Harry Potter".
fn bare(name: &str) -> String {
    let all = words(name);
    let mut kept = &all[..];
    if kept.len() > 1 && ["der", "die", "das", "ein", "eine"].contains(&kept[0].as_str()) {
        kept = &kept[1..];
    }
    if kept.len() > 1 && ["trilogie", "tetralogie", "reihe", "serie", "saga", "zyklus", "romane", "krimi", "krimis", "bücher", "werke"].contains(&kept[kept.len() - 1].as_str()) {
        kept = &kept[..kept.len() - 1];
    }
    kept.join(" ")
}

/// Whether what a record names is a series: not an author's works put together ("Gesammelte Werke
/// in Einzelausgaben", "Das erzählerische Werk", "Kästner für Kinder"), nor the book itself, nor a
/// sentence with a hole ("Der ... Band der Tintenwelt-Reihe").
fn is_series(whole: &Value, title: &str, authors: &[String]) -> bool {
    static WORKS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:^|\s)(?:\p{L}*(?:werke?|werken|schriften|ausgaben?)|romane|erzählungen|dramen|stücke|novellen|gedichte|(?:in|den) \p{L}+ bänden)(?:\s|$)").expect("regex")
    });
    let name = whole["name"].as_str().unwrap_or("");
    let by_them = whole["by"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|by| authors.is_empty() || authors.iter().any(|a| same_author(a, by)));
    let named_after = || authors.iter().filter_map(|a| words(a).pop()).any(|last| words(name).iter().any(|w| *w == last || *w == format!("{last}s")));
    by_them && !words(name).is_empty() && !name.contains("...") && !WORKS.is_match(name) && words(name) != words(title) && !named_after()
}

/// The answer: the editions, and the series and the original title they agree on.
fn weighed(mut editions: Vec<Value>, authors: &[String]) -> Value {
    for edition in &mut editions {
        let title = edition["title"].as_str().unwrap_or("").to_string();
        if let Some(series) = edition["series"].as_array_mut() {
            series.retain(|whole| is_series(whole, &title, authors));
        }
    }
    let all: Vec<(String, Option<String>)> =
        editions.iter().flat_map(|e| e["series"].as_array().into_iter().flatten()).map(|s| (s["name"].as_str().unwrap_or("").to_string(), s["number"].as_str().map(str::to_string))).collect();
    let mine: Vec<String> = editions.iter().filter(|e| e["mine"] == json!(true)).flat_map(|e| e["series"].as_array().into_iter().flatten()).filter_map(|s| s["name"].as_str()).map(bare).collect();
    // the series of the user's own edition, else the one most give; then its name as most write it
    let most = most_said(mine.iter().map(String::as_str), str::to_string).or_else(|| most_said(all.iter().map(|(name, _)| name.as_str()), bare)).map(|(name, _)| bare(name));
    let series = most.and_then(|key| {
        let same: Vec<&(String, Option<String>)> = all.iter().filter(|(name, _)| bare(name) == key).collect();
        let number = most_said(same.iter().filter_map(|(_, n)| n.as_deref()), str::to_string).map(|(n, _)| n);
        let name = most_said(same.iter().map(|(name, _)| name.as_str()), |name| words(name).join(" "))?.0;
        // one edition among many is believed when it gives a number
        (number.is_some() || !mine.is_empty() || same.len() >= 2 || editions.len() <= 3).then(|| json!({ "name": name, "number": number }))
    });
    if series.is_none() {
        for edition in &mut editions {
            edition["series"] = json!([]);
        }
    }
    let originals: Vec<&str> = editions.iter().flat_map(|e| e["original_titles"].as_array().into_iter().flatten()).filter_map(Value::as_str).collect();
    let original = most_said(originals.into_iter(), norm).map(|(title, _)| title.to_string());
    json!({ "series": series, "original_title": original, "editions": editions })
}

/// The titles to look for: "Eragon - Der Auftrag des Ältesten" is filed as "Der Auftrag des
/// Ältesten", of the whole "Eragon". What follows the dash or the colon goes first; when it is a
/// subtitle ("Der Schwarm - Roman"), no book has it as its title.
fn each_title(titles: &[String]) -> Vec<String> {
    let after = |title: &String| [" - ", " \u{2013} ", ": "].iter().filter_map(|sign| title.rsplit_once(sign)).map(|(_, rest)| rest.trim().to_string()).min_by_key(String::len);
    let mut out: Vec<String> = Vec::new();
    for title in titles.iter().filter_map(after).filter(|rest| rest.chars().count() >= 3 && !words(rest).is_empty()).chain(titles.iter().cloned()) {
        if !out.contains(&title) {
            out.push(title);
        }
    }
    out
}

/// The editions of the book in the catalogue, by its ISBNs, and by title and author, with the series
/// and the original title they agree on.
pub fn lookup(net: &Net, titles: &[String], authors: &[String], isbns: &[String]) -> Value {
    let titles = each_title(titles);
    let known: Vec<String> = isbns.iter().flat_map(|isbn| both_lengths(isbn)).collect();
    let mut editions = Editions { titles: &titles, authors, isbns: &known, same_author, found: Vec::new() };
    let mut asked = 0;
    let ask = |query: &str, most: usize| net.get(Service::Dnb, &sru_url(query, most)).and_then(|bytes| parse(&String::from_utf8_lossy(&bytes)));
    let last = authors.first().and_then(|a| a.split_whitespace().last()).map(quoted).unwrap_or_default();
    let by = if last.is_empty() { String::new() } else { format!(" and per=\"{last}\"") };
    let searched: Vec<String> = titles.iter().take(3).map(|title| quoted(&before(title, &[':', '(']))).filter(|title| !title.is_empty()).collect();
    // on paper first: the electronic ones are as many again, and say less. A book that is only
    // electronic is then looked for as such, under its first title
    let mut questions: Vec<String> =
        searched.iter().map(|title| (title, "books")).chain(searched.first().map(|title| (title, "online"))).map(|(title, kind)| format!("tit=\"{title}\"{by} and spr=ger and mat={kind}")).collect();
    let numbers = isbns.iter().take(4).map(|i| format!("num={}", quoted(i))).collect::<Vec<_>>().join(" or ");
    if questions.is_empty() && !numbers.is_empty() {
        questions.push(numbers.clone());
    }
    for (n, question) in questions.iter().enumerate() {
        // the book's own ISBN is asked with its first title
        let with_numbers = n == 0 && !numbers.is_empty() && *question != numbers;
        let query = if with_numbers { format!("({numbers}) or ({question})") } else { question.clone() };
        asked += 1;
        let (count, records) = match ask(&query, MOST) {
            Ok(found) => found,
            Err(e) if editions.found.is_empty() => return json!({ "error": e }),
            Err(_) => break,
        };
        let has_number = |record: &Value| record["isbns"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|i| known.iter().any(|k| k == i));
        editions.add(records.iter().filter(|record| has_number(record)).cloned().collect(), true);
        if editions.add(records, false) == 0 {
            continue;
        }
        if count > MOST {
            // the user's own edition may be further than those read
            if with_numbers
                && !editions.found.iter().any(|e| e["mine"] == json!(true))
                && let Ok((_, own)) = ask(&numbers, MOST)
            {
                editions.add(own, true);
            }
            // a translation is not dated by its editions: nothing more is asked
            if !editions.found.iter().any(|e| e["translated"] == json!(true))
                && let Ok((_, oldest)) = ask(&format!("{question}{OLDEST_FIRST}"), OLDEST)
            {
                editions.add(oldest, false);
            }
        }
        break;
    }
    if editions.found.is_empty() {
        return json!({ "error": "no matching record", "asked": asked });
    }
    weighed(editions.sorted(), authors)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record as the service writes one: its leader's kind ("am"), its field 008 from the seventh
    /// sign on ("s2008"), and its fields ("245 $a… $b…", a "$" before each subfield).
    fn record(kind: &str, coded: &str, fields: &[(&str, &str)]) -> String {
        let fields: String = fields
            .iter()
            .map(|(tag, text)| {
                let subfields: String =
                    text.split('$').filter(|s| !s.is_empty()).map(|s| format!("<subfield code=\"{}\">{}</subfield>", &s[..1], s[1..].replace('&', "&amp;").replace('<', "&lt;"))).collect();
                format!("<datafield tag=\"{tag}\" ind1=\" \" ind2=\" \">{subfields}</datafield>\n")
            })
            .collect();
        format!(
            "<record><recordData><record xmlns=\"http://www.loc.gov/MARC21/slim\" type=\"Bibliographic\"><leader>00000n{kind} a2200000 c 4500</leader>\
             <controlfield tag=\"001\">{}</controlfield><controlfield tag=\"008\">080502{coded}    gw ||||| |||| 00||||ger  </controlfield>\n{fields}</record></recordData></record>",
            fields.len()
        )
    }

    fn answer(records: &[String]) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><searchRetrieveResponse xmlns=\"http://www.loc.gov/zing/srw/\"><version>1.1</version><numberOfRecords>{}</numberOfRecords><records>{}</records></searchRetrieveResponse>",
            records.len(),
            records.concat()
        )
    }

    fn one(kind: &str, coded: &str, fields: &[(&str, &str)]) -> Value {
        parse(&answer(&[record(kind, coded, fields)])).unwrap().1.remove(0)
    }

    /// What a book's records say of it.
    fn of(title: &str, author: &str, isbns: &[&str], records: &[String]) -> Value {
        let (titles, authors) = ([title.to_string()], [author.to_string()]);
        let isbns: Vec<String> = isbns.iter().map(|i| i.to_string()).collect();
        let mut editions = Editions { titles: &titles, authors: &authors, isbns: &isbns, same_author, found: Vec::new() };
        editions.add(parse(&answer(records)).unwrap().1, false);
        weighed(editions.sorted(), &authors)
    }

    // The records below are the catalogue's, as it gave them on 2026-12-30, shortened.

    fn wind_2020() -> String {
        record(
            "am",
            "s2020",
            &[
                ("020", "$a9783608938159$cFesteinband$9978-3-608-93815-9"),
                ("041", "$ager$heng"),
                ("100", "$aRothfuss, Patrick$d1973-$eVerfasser$4aut$2gnd"),
                ("240", "$a\u{98}The\u{9c} name of the wind"),
                ("245", "$a\u{98}Der\u{9c} Name des Windes$bRoman$cPatrick Rothfuss ; aus dem Englischen von Jochen Schwarzer"),
                ("264", "$aStuttgart$bKlett-Cotta$c2020"),
                ("336", "$aText$btxt$2rdacontent"),
                ("490", "$a\u{98}Die\u{9c} Königsmörder-Chronik$v1. Tag"),
                ("490", "$aHobbit Presse"),
                ("700", "$aSchwarzer, Jochen$eÜbersetzer$4trl$2gnd"),
                ("800", "$aRothfuss, Patrick$d1973-$4aut$t\u{98}Die\u{9c} Königsmörder-Chronik$v1. Tag$w(DE-101)991081390"),
            ],
        )
    }

    fn wind_2008() -> String {
        record(
            "am",
            "s2008",
            &[
                ("020", "$a9783608938159$cPp. : EUR 24.90"),
                ("041", "$ager$heng"),
                ("100", "$aRothfuss, Patrick$d1973-$eVerfasser$4aut$2gnd"),
                ("245", "$a\u{98}Die\u{9c} Königsmörder-Chronik$nTag 1.$p\u{98}Der\u{9c} Name des Windes$cPatrick Rothfuss ; aus dem Englischen von Jochen Schwarzer"),
                ("264", "$aStuttgart$bKlett-Cotta$c2008"),
                ("336", "$aText$btxt"),
            ],
        )
    }

    #[test]
    fn reads_a_record() {
        let (count, records) = parse(&answer(&[wind_2020(), wind_2008()])).unwrap();
        assert_eq!((count, records.len()), (2, 2));
        let series = json!([{ "name": "Die Königsmörder-Chronik", "number": "1", "by": ["Patrick Rothfuss"] }]);
        for (r, year) in records.iter().zip(["2020", "2008"]) {
            assert_eq!((&r["title"], &r["authors"], &r["isbns"]), (&json!("Der Name des Windes"), &json!(["Patrick Rothfuss"]), &json!(["9783608938159"])));
            assert_eq!((&r["year"], &r["publisher"], &r["text"], &r["translated"]), (&json!(year), &json!("Klett-Cotta"), &json!(true), &json!(true)));
            assert_eq!(r["series"], series);
        }
        assert_eq!((&records[0]["original_titles"], &records[0]["translators"]), (&json!(["The name of the wind"]), &json!(["Jochen Schwarzer"])));
        // an answer without any, and what is no answer
        assert_eq!(parse(&answer(&[])).unwrap().0, 0);
        assert!(parse("<html><body>Wartungsarbeiten</body></html>").is_err() && parse("busy").is_err() && parse("").is_err());
    }

    #[test]
    fn only_the_text_of_the_book_is_the_book() {
        assert_eq!(one("im", "s2012", &[("245", "$aDer Name des Windes"), ("336", "$bspw")])["text"], false);
        assert_eq!(one("am", "s2021", &[("245", "$aVerblendung"), ("336", "$bspw")])["text"], false);
        assert_eq!(one("am", "s2021", &[("245", "$aVerblendung")])["text"], true);
        // a booklet that goes with a volume has the volume's title
        assert_eq!(one("am", "s2008", &[("245", "$aDer Herr der Ringe$nTeil 1.$pDie Gefährten$nBegleitbuch.")])["text"], false);
        // what follows the title in its own field is not of it
        assert_eq!(one("am", "s1997", &[("245", "$aDas Lied von Eis und Feuer$n1.$pDie Herren von Winterfell / [aus dem Amerikan. von Jörn Ingwersen]")])["title"], "Die Herren von Winterfell");
    }

    #[test]
    fn a_year_that_was_guessed_is_no_year() {
        for (coded, printed, known) in
            [("s2009", "[2009 ?]", None), ("s1958", "[um 1958]", None), ("q1950", "1950", None), ("n    ", "", None), ("s2025", "[2025]", Some("2025")), ("s2001", "c 2001", Some("2001"))]
        {
            assert_eq!(one("am", coded, &[("245", "$aMomo"), ("264", &format!("$bThienemann$c{printed}"))])["year"].as_str(), known, "{printed}");
        }
    }

    #[test]
    fn an_edition_from_abroad_does_not_date_the_book() {
        let said = |year: &str, country: &str| super::year(Some(&format!("191209s{year}    {country} ||||| |||| 00||||ger  ")), Some(year));
        assert_eq!([said("1984", "fr"), said("1985", "sz"), said("1985", "gw"), said("1985", "  ")], [None, Some("1985".into()), Some("1985".into()), Some("1985".into())]);
        // Amsterdam, where a German publisher in exile was
        assert_eq!(said("1934", "ne"), Some("1934".into()));
    }

    #[test]
    fn a_number_is_read_out_of_words() {
        for (said, number) in [("1. Tag", "1"), ("Bd. 1", "1"), (" [Band] 1", "1"), ("[1]", "1"), ("Buch 1.", "1"), ("2. Band", "2"), ("Band 2,5", "2.5"), ("Teil II", "2"), ("IV.", "4")] {
            assert_eq!(figure(said).as_deref(), Some(number), "{said}");
        }
        for said in ["[...]", "Bd. 1/2", "1 - 3", "Hauptbd.", "Saison 2017", ""] {
            assert_eq!(figure(said), None, "{said}");
        }
    }

    fn krimi(year: &str, more: &[(&str, &str)]) -> String {
        let coded = format!("s{year}");
        record("am", &coded, &[&[("041", "$ager"), ("100", "$aNeuhaus, Nele$4aut"), ("245", "$aSchneewittchen muss sterben$bKriminalroman")], more].concat())
    }

    #[test]
    fn a_publisher_s_collection_is_no_series() {
        let paperback = krimi("2010", &[("490", "$aList-Taschenbuch$v60982"), ("830", "$aList-Taschenbuch$v60982")]);
        let named = krimi("2024", &[("490", "$aEin Bodenstein-Kirchhoff-Krimi$vBand 4"), ("800", "$aNeuhaus, Nele$4aut$tEin Bodenstein-Kirchhoff-Krimi$vBand 4")]);
        let plain: Vec<String> = (2011..2016).map(|y| krimi(&y.to_string(), &[])).collect();
        let shelf = [vec![paperback], plain].concat();
        // the title was written otherwise before 1996
        assert_eq!(of("Schneewittchen muß sterben", "Nele Neuhaus", &[], &shelf)["series"], Value::Null);
        // one edition is believed when it gives a number
        let found = of("Schneewittchen muss sterben", "Nele Neuhaus", &[], &[&shelf[..], &[named]].concat());
        assert_eq!(found["series"], json!({ "name": "Ein Bodenstein-Kirchhoff-Krimi", "number": "4" }));
        // written in German: the oldest edition is there to date it
        assert_eq!((&found["editions"][0]["year"], &found["editions"][0]["translated"], &found["original_title"]), (&json!("2010"), &json!(false), &Value::Null));
    }

    #[test]
    fn the_names_of_one_series_are_put_together() {
        let ink = |year: &str, name: &str, number: &str| {
            record(
                "am",
                &format!("s{year}"),
                &[("020", &format!("$a978375130{year}")), ("100", "$aFunke, Cornelia$4aut"), ("245", "$aTintenherz"), ("800", &format!("$aFunke, Cornelia$t{name}{number}"))],
            )
        };
        let shelf = [
            ink("2018", "Tintenwelt", "$v1. Band"),
            ink("2021", "Tintenwelt-Trilogie", "$vBand 1"),
            ink("2022", "Tintenwelt", ""),
            ink("2024", "Bücher, die man kennt", "$v7"),
            ink("2025", "Der ... Band der Tintenwelt-Reihe", "$v1"),
        ];
        assert_eq!(of("Tintenherz", "Cornelia Funke", &[], &shelf)["series"], json!({ "name": "Tintenwelt", "number": "1" }));
        // the user's own edition is asked first
        assert_eq!(of("Tintenherz", "Cornelia Funke", &["9783751302024"], &shelf)["series"], json!({ "name": "Bücher, die man kennt", "number": "7" }));
        for (one, other) in [
            ("Die Harry-Potter-Serie", "Harry Potter"),
            ("Das Lied von Eis & Feuer", "Das Lied von Eis und Feuer"),
            ("Neapolitanische Saga", "Die neapolitanische Saga"),
            ("Die Kingsbridge Saga", "Kingsbridge-Romane"),
        ] {
            assert_eq!(bare(one), bare(other));
        }
        assert_eq!((bare("Die Saga"), bare("Serie")), ("saga".into(), "serie".into()));
    }

    #[test]
    fn an_author_s_works_put_together_are_no_series() {
        let is = |name: &str, title: &str, author: &str| is_series(&json!({ "name": name, "by": [author] }), title, &[author.to_string()]);
        for works in [
            "Gesammelte Werke",
            "Gesammelte Werke in Einzelausgaben",
            "Stockholmer Gesamtausgabe der Werke",
            "Das erzählerische Werk",
            "Die erzählenden Schriften",
            "Werkausgabe",
            "Die Romane",
            "Ausgewählte Romane",
            "Romane und Erzählungen in acht Bänden",
        ] {
            assert!(!is(works, "Buddenbrooks", "Thomas Mann"), "{works}");
        }
        assert!(!is("Kästner für Kinder", "Emil und die Detektive", "Erich Kästner") && !is("Karl Mays Werke", "Winnetou", "Karl May"));
        assert!(!is("Die Säulen der Erde", "Die Säulen der Erde", "Ken Follett"));
        for (name, title, author) in [
            ("Die Gereon-Rath-Romane", "Der nasse Fisch", "Volker Kutscher"),
            ("Die Känguru-Werke", "Die Känguru-Chroniken", "Marc-Uwe Kling"),
            ("Der Herr der Ringe", "Die Gefährten", "J. R. R. Tolkien"),
            ("Neapolitanische Saga", "Meine geniale Freundin", "Elena Ferrante"),
        ] {
            assert!(is(name, title, author), "{name}");
        }
        // a comic drawn from the book has its own authors
        assert!(!is_series(&json!({ "name": "Kingsbridge", "by": ["Alcante"] }), "Die Säulen der Erde", &["Ken Follett".to_string()]));
    }

    #[test]
    fn a_translation_says_its_first_title() {
        let larsson = |year: &str, more: (&str, &str)| {
            record("am", &format!("s{year}"), &[("041", "$ager$hswe"), ("100", "$aLarsson, Stieg$4aut"), ("245", "$aVerblendung$bRoman$cStieg Larsson. Aus dem Schwed. von Wibke Kuhn"), more])
        };
        let shelf = [larsson("2023", ("240", "$aMän som hatar kvinnor")), larsson("2007", ("700", "$aLarsson, Stieg$tMän som hatar kvinnor$gdt."))];
        let found = of("Verblendung", "Stieg Larsson", &[], &shelf);
        assert_eq!((&found["original_title"], &found["editions"][0]["translated"]), (&json!("Män som hatar kvinnor"), &json!(true)));
        // "Die Verwandlung", from the German into German, by a translator: a slip, not a translation
        let kafka = one("am", "s2023", &[("041", "$ager$hger"), ("245", "$aDie Verwandlung"), ("700", "$aFernandes, Cláudia$4trl")]);
        assert_eq!((&kafka["translated"], &kafka["translators"]), (&json!(false), &json!([])));
        // two works in one volume: neither is its title
        let two = one("am", "s2019", &[("041", "$ager$heng"), ("245", "$aGevatter Tod"), ("700", "$aPratchett, Terry$tMort"), ("700", "$aPratchett, Terry$tEqual rites")]);
        assert_eq!((&two["original_titles"], &two["authors"]), (&json!([]), &json!([])));
        let ferrante = one("am", "s2018", &[("041", "$ager$hita"), ("240", "$a\u{98}L'\u{9c} amica geniale"), ("245", "$aMeine geniale Freundin")]);
        assert_eq!(ferrante["original_titles"], json!(["L'amica geniale"]));
        // a book in its own language has no other title
        assert_eq!(one("am", "s2020", &[("041", "$ager"), ("240", "$aDer nasse Fisch, Roman"), ("245", "$aDer nasse Fisch")])["original_titles"], json!([]));
    }

    #[test]
    fn a_title_after_its_series_is_looked_for_alone() {
        let of = |title: &str| each_title(&[title.to_string()]);
        assert_eq!(of("Eragon - Der Auftrag des Ältesten"), ["Der Auftrag des Ältesten", "Eragon - Der Auftrag des Ältesten"]);
        assert_eq!(of("Die Tribute von Panem 1: Tödliche Spiele"), ["Tödliche Spiele", "Die Tribute von Panem 1: Tödliche Spiele"]);
        assert_eq!((of("Der nasse Fisch"), of("Panem - 1")), (vec!["Der nasse Fisch".to_string()], vec!["Panem - 1".to_string()]));
    }

    #[test]
    fn a_question_has_none_of_the_signs_of_the_service() {
        assert_eq!(quoted("Wer \"hat\"  Angst*\\ vor Virginia Woolf?"), "Wer hat Angst vor Virginia Woolf");
        assert!(sru_url("tit=\"Süß\"", 5).ends_with("&maximumRecords=5&query=tit%3D%22S%C3%BC%C3%9F%22"));
    }
}
