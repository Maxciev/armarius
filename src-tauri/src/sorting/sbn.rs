//! OPAC SBN, the catalogue of Italy's libraries, asked about books in Italian.
//!
//! The Servizio Bibliotecario Nazionale (ICCU) opens it to programs by Z39.50, without an account:
//! "può essere acceduto da sistemi esterni allo scopo di effettuare ricerche e reperire riferimenti
//! bibliografici" (<https://opac.sbn.it/protocollo-z39.50>, read on 2026-12-30). Its newer API wants
//! an account for each program, and its search pages are for people: neither is asked.
//!
//! Records come in UNIMARC, as the BnF's do, but cataloguers of thousands of libraries wrote them,
//! and one book has dozens. Hence three differences. A volume of a series is a record of level 2,
//! which names the whole (461) and often begins its own title with its number ("1: Eragon"). The
//! number of a publisher's collection ("La memoria ; 303", field 410) is never a series'. And what
//! the editions disagree on is weighed: the series and the original title most of them give.

use super::catalogue::{Editions, Field, isbns, name, people, sub, subs, year};
use super::collect::{Net, Service, before, norm, part_number, person, same_person};
use crate::z3950::{Attributes, Door, Query};
use regex::Regex;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

const DOOR: Door = Door { host: "opac.sbn.it", ports: &[3950, 2100], database: "nopac" };
/// How many records are read for one question: a classic has hundreds, all alike.
const MOST: u32 = 40;

const TITLE: Attributes = &[(1, 4), (4, 1)];
const AUTHOR: Attributes = &[(1, 1003)];
const ISBN: Attributes = &[(1, 7)];
const YEAR_AT_MOST: Attributes = &[(1, 31), (2, 2), (4, 4)];
/// How many times editions older than those read are asked for.
const OLDER: usize = 3;

/// The words of a question: the catalogue asks for no accents, and an apostrophe parts two words.
fn words(text: &str) -> String {
    let bare: String = text.nfkd().filter(|c| !is_combining_mark(*c)).map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    bare.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// An ISBN in its other length too: the catalogue holds the one its book has printed.
fn both_lengths(isbn: &str) -> Vec<String> {
    let mut out = vec![isbn.to_string()];
    if let Some(nine) = isbn.strip_prefix("978").filter(|rest| rest.len() == 10).and_then(|rest| rest.get(..9)) {
        let sum: u32 = nine.chars().filter_map(|c| c.to_digit(10)).zip((2..=10).rev()).map(|(d, weight)| d * weight).sum();
        let check = match (11 - sum % 11) % 11 {
            10 => "X".to_string(),
            n => n.to_string(),
        };
        out.push(format!("{nine}{check}"));
    }
    out
}

// ---------------------------------------------------------------- A record

/// The fields of a record of ISO 2709, each with its tag; None of what is not one.
fn fields(record: &[u8]) -> Option<Vec<(String, Field)>> {
    let figures = |from: usize, to: usize| -> Option<usize> { std::str::from_utf8(record.get(from..to)?).ok()?.parse().ok() };
    let base = figures(12, 17)?;
    let mut out = Vec::new();
    let mut at = 24;
    while at + 12 <= base.checked_sub(1)? {
        let tag = std::str::from_utf8(record.get(at..at + 3)?).ok()?.to_string();
        let (length, start) = (figures(at + 3, at + 7)?, figures(at + 7, at + 12)?);
        let bytes = record.get(base + start..base + start + length.checked_sub(1)?)?;
        let text: String = String::from_utf8_lossy(bytes).nfc().collect();
        // (a control field has no subfields: its whole text, under no letter)
        let field = match text.split_once('\u{1f}') {
            None => vec![(' ', text)],
            Some((_, subfields)) => subfields.split('\u{1f}').filter_map(|s| Some((s.chars().next()?, s[s.chars().next()?.len_utf8()..].to_string()))).collect(),
        };
        out.push((tag, field));
        at += 12;
    }
    Some(out)
}

/// A text as it is read: without the signs around what is not sorted by ("\u{88}La \u{89}storia"), and one
/// space between words.
fn tidy(text: &str) -> String {
    let plain: String = text.chars().filter(|c| !c.is_control()).collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ").replace("' ", "'").trim_end_matches([',', ';', ':', '/']).trim_end().to_string()
}

/// "1: Eragon", "Vol. 2: Storia del nuovo cognome", "[1]: …", "Parte 1: La compagnia dell'anello",
/// "2" → the volume's number, and its title when it has one.
fn volume(title: &str) -> Option<(String, String)> {
    static NUMBERED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\[?(?:vol(?:ume)?\.?|v\.|parte|libro|tomo|t\.|n\.)?\s*(\d{1,3}|[ivxl]+)\]?\s*(?::\s*(.*))?$").expect("regex"));
    let m = NUMBERED.captures(title)?;
    Some((m[1].to_string(), m.get(2).map(|t| t.as_str().trim().to_string()).unwrap_or_default()))
}

/// A volume's number as a figure: "v. 2" → "2", "II" → "2".
fn figure(text: &str) -> Option<String> {
    static FIGURE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{1,3}(?:[.,]\d{1,2})?").expect("regex"));
    FIGURE.find(text).map(|m| m.as_str().replace(',', ".")).or_else(|| part_number(&format!("vol {}", text.trim())).map(|n| n.to_string()))
}

/// The fields of the record a linking field holds ("$1" + "461", "200"…): those with this tag.
fn linked(field: &Field, tag: &str) -> Vec<Field> {
    let mut out: Vec<Field> = Vec::new();
    let mut inside = false;
    for (code, text) in field {
        if *code == '1' {
            inside = text.starts_with(tag);
            if inside {
                out.push(Vec::new());
            }
        } else if inside && let Some(last) = out.last_mut() {
            last.push((*code, text.clone()));
        }
    }
    out
}

/// "The Lord of the rings, 1. The fellowship of the ring" → "The fellowship of the ring".
fn work_title(text: &str) -> String {
    static OF_A_WHOLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^.+[,.]\s*\d{1,3}\.\s+(\S.*)$").expect("regex"));
    let title = tidy(text);
    let title = OF_A_WHOLE.captures(&title).map(|m| m[1].to_string()).unwrap_or(title);
    title.trim_end_matches('.').trim_end().to_string()
}

/// A record read into the facts Armarius uses, in the shape of the BnF's; None without a title.
fn parse(record: &[u8]) -> Option<Value> {
    static TRANSLATED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\btradu(?:zion|tt|c)|\bversione italiana\b").expect("regex"));
    let kind = record.get(5..9)?;
    let fields = fields(record)?;
    let all = |tag: &'static str| fields.iter().filter(move |(t, _)| t == tag).map(|(_, f)| f);
    let first = |tag: &'static str| all(tag).next();
    let head = first("200")?;
    let mut title = tidy(sub(head, 'a')?);
    let mut number = None;
    // a volume of a whole: its number may stand before its title, or in its place
    if kind[3] == b'2'
        && let Some((n, rest)) = volume(&title)
    {
        title = if rest.is_empty() { tidy(sub(head, 'e')?) } else { rest };
        number = Some(n);
    }
    let person_of = |names: Vec<String>| -> Vec<String> { names.iter().map(|n| tidy(&n.replace(" ,", ","))).collect() };
    let translators = person_of(people(first_names(all("700").chain(all("701")).chain(all("702"))).iter(), &["730"]));
    let language = first("101").and_then(|f| sub(f, 'a')).map(str::to_string);
    let original_language = first("101").and_then(|f| sub(f, 'c')).map(str::to_string);
    let translated = !translators.is_empty() || original_language.is_some() && original_language != language || subs(head, 'g').any(|said| TRANSLATED.is_match(said));
    // the uniform title: the work's own, in its first language. Two of them are two works, and one
    // in brackets says what it is ("<film ; 2016>")
    let uniform: Vec<String> = all("500").filter_map(|f| sub(f, 'a')).map(work_title).collect();
    let original: Vec<&String> = uniform.iter().filter(|t| translated && uniform.len() == 1 && !t.contains('<') && norm(t) != norm(&title)).collect();
    let series: Vec<Value> = all("461").filter_map(|f| whole(f, number.as_deref())).collect();
    let collections: Vec<String> = all("410").flat_map(|f| linked(f, "200")).filter_map(|f| sub(&f, 'a').map(tidy)).collect();
    Some(json!({
        "id": first("001").and_then(|f| sub(f, ' ')).map(|id| id.trim_start_matches("IT\\ICCU\\").replace('\\', "")),
        "title": title,
        "subtitle": sub(head, 'e').map(tidy),
        // printed or electronic text, a book or a volume of one: not a recording, a film, a review
        "text": kind[1] == b'a' && kind[2] == b'm',
        "isbns": isbns(all("010")),
        "authors": person_of(people(first_names(all("700").chain(all("701"))).iter(), &["070"])),
        "translators": translators,
        "translated": translated,
        "year": year(first("100")).filter(|y| !guessed(y, all("210").chain(all("214")).find_map(|f| sub(f, 'd')))),
        "publisher": all("210").chain(all("214")).find_map(|f| sub(f, 'c')).map(|p| tidy(p.trim_matches(['[', ']', ' ']))),
        "language": language,
        "original_language": original_language,
        "original_titles": original,
        "series": series,
        "collections": collections,
        "summary": all("330").filter_map(|f| sub(f, 'a')).map(tidy).max_by_key(|t| t.chars().count()),
    }))
}

/// Whether a record's year is a guess, by the date printed: "19.." is coded 1900, as no date at all
/// often is, and "[dopo il 1957]" 1957.
fn guessed(year: &str, printed: Option<&str>) -> bool {
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\?|\bdopo\b|\bcirca\b|\bca\.").expect("regex"));
    printed.is_none_or(|date| !date.contains(year) || ABOUT.is_match(date))
}

/// "Rowling" + ", J. K." → its first names without the comma they are written after.
fn first_names<'a>(fields: impl Iterator<Item = &'a Field>) -> Vec<Field> {
    fields.map(|f| f.iter().map(|(code, text)| (*code, if *code == 'b' { text.trim_start_matches([',', ' ']).to_string() } else { text.clone() })).collect()).collect()
}

/// The whole a volume is of, as a series: its name, who wrote it, and the volume's number.
fn whole(field: &Field, number: Option<&str>) -> Option<Value> {
    let title = linked(field, "200").into_iter().next()?;
    let mut by: Vec<String> = subs(&title, 'f').map(tidy).collect();
    by.extend(linked(field, "700").iter().chain(linked(field, "701").iter()).filter_map(name).map(|n| tidy(&n)));
    let name = tidy(sub(&title, 'a')?);
    Some(json!({ "name": name.trim_end_matches('.'), "number": sub(&title, 'v').or(number).and_then(figure), "by": by }))
}

// ---------------------------------------------------------------- The book

/// The same person, or the same single name ("Zerocalcare"): many authors of comics have one.
fn same_author(ours: &str, theirs: &str) -> bool {
    let (o, t) = (person(ours), person(theirs));
    same_person(ours, theirs) || (o.len() == 1 && o == t)
}

/// Whether a whole is a series, not the book itself in several parts (large print, Braille) nor an
/// author's works put together.
fn is_series(whole: &Value, titles: &[String], last: &str) -> bool {
    static WORKS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?:(?:tutt[eio]|i|le|gli) )*(?:grandi |piu bei )?(?:opere?|romanzi|racconti|scritti|teatro|poesie|novelle|capolavori)\b").expect("regex"));
    let name = words(whole["name"].as_str().unwrap_or(""));
    let by_them = whole["by"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|by| words(by).split(' ').any(|word| word == last));
    !name.is_empty() && by_them && !WORKS.is_match(&name) && !titles.iter().any(|t| words(t) == name || words(&before(t, &[':', '('])) == name)
}

/// What most say: the first of those said most often.
fn most_said<'a>(said: impl Iterator<Item = &'a str>, same: impl Fn(&str) -> String) -> Option<(&'a str, usize)> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for one in said {
        let n = *at.entry(same(one)).or_insert_with(|| {
            counts.push((one, 0));
            counts.len() - 1
        });
        counts[n].1 += 1;
    }
    counts.into_iter().rev().max_by_key(|(_, count)| *count)
}

/// The editions of the book in the catalogue, by its ISBNs, and by title and author, with the series
/// and the original title they agree on.
pub fn lookup(net: &Net, titles: &[String], authors: &[String], isbns: &[String]) -> Value {
    let isbns: Vec<String> = isbns.iter().flat_map(|isbn| both_lengths(isbn)).collect();
    let mut editions = Editions { titles, authors, isbns: &isbns, same_author, found: Vec::new() };
    let mut asked = 0;
    let ask = |query: Query| -> Result<(u32, Vec<Value>), String> {
        let in_italian = |record: &Value| record["language"].as_str().is_none_or(|language| language == "ita");
        net.records(Service::Sbn, &DOOR, &query, MOST).map(|(count, records)| (count, records.iter().filter_map(|record| parse(record)).filter(in_italian).collect()))
    };
    let last = authors.first().map(|a| words(a)).and_then(|a| a.split(' ').next_back().map(str::to_string)).unwrap_or_default();
    if let Some(query) = Query::any(isbns.iter().take(8).map(|isbn| Query::Term(ISBN, isbn.clone()))) {
        asked += 1;
        match ask(query) {
            Ok((_, records)) => {
                editions.add(records, true);
            }
            Err(e) => return json!({ "error": e }),
        }
    }
    for title in titles.iter().take(3).map(|title| words(&before(title, &[':', '(']))).filter(|title| !title.is_empty()) {
        let query = || {
            let by_title = Query::Term(TITLE, title.clone());
            if last.is_empty() { by_title } else { by_title.and(Query::Term(AUTHOR, last.clone())) }
        };
        asked += 1;
        match ask(query()) {
            Ok((count, records)) => {
                if editions.add(records, false) > 0 {
                    if count > MOST {
                        older(&mut editions, |year| ask(query().and(Query::Term(YEAR_AT_MOST, year.to_string()))));
                    }
                    break;
                }
            }
            Err(e) if editions.found.is_empty() => return json!({ "error": e }),
            Err(_) => break,
        }
    }
    if editions.found.is_empty() {
        return json!({ "error": "no matching record", "asked": asked });
    }
    weighed(editions.sorted(), titles, &last)
}

/// The editions older than those read of a classic, which has hundreds in no order: its first one
/// dates the book. A translation is not dated by its editions: nothing is asked.
fn older(editions: &mut Editions, ask: impl Fn(u32) -> Result<(u32, Vec<Value>), String>) {
    for _ in 0..OLDER {
        let oldest = editions.found.iter().filter_map(|e| e["year"].as_str()?.parse::<u32>().ok()).min();
        let Some(oldest) = oldest.filter(|_| !editions.found.iter().any(|e| e["translated"] == json!(true))) else { return };
        let Ok((count, records)) = ask(oldest.saturating_sub(1)) else { return };
        if editions.add(records, false) == 0 || count <= MOST {
            return;
        }
    }
}

/// The answer: the editions, and what they agree on.
fn weighed(mut editions: Vec<Value>, titles: &[String], last: &str) -> Value {
    for edition in &mut editions {
        if let Some(series) = edition["series"].as_array_mut() {
            series.retain(|whole| is_series(whole, titles, last));
        }
    }
    let of = |edition: &Value| edition["series"].as_array().cloned().unwrap_or_default();
    // the user's own edition first, when it says one; else the one most give, by several of them
    let mine: Vec<Value> = editions.iter().filter(|e| e["mine"] == json!(true)).flat_map(of).collect();
    let all: Vec<Value> = editions.iter().flat_map(of).collect();
    let text = |whole: &Value, key: &str| whole[key].as_str().unwrap_or("").to_string();
    let names: Vec<String> = if mine.is_empty() { &all } else { &mine }.iter().map(|whole| text(whole, "name")).collect();
    let series = most_said(names.iter().map(String::as_str), words).filter(|(_, count)| !mine.is_empty() || *count >= 2 || editions.len() <= 3).map(|(name, _)| {
        let numbers: Vec<String> = all.iter().filter(|whole| words(&text(whole, "name")) == words(name)).map(|whole| text(whole, "number")).filter(|n| !n.is_empty()).collect();
        json!({ "name": name, "number": most_said(numbers.iter().map(String::as_str), str::to_string).map(|(number, _)| number) })
    });
    if series.is_none() {
        // (one edition among many is not believed, here nor by who reads the answer)
        for edition in &mut editions {
            edition["series"] = json!([]);
        }
    }
    let originals: Vec<&str> = editions.iter().flat_map(|e| e["original_titles"].as_array().into_iter().flatten()).filter_map(Value::as_str).collect();
    let original = most_said(originals.into_iter(), words).map(|(title, _)| title.to_string());
    json!({ "series": series, "original_title": original, "editions": editions })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::z3950::testing::record;

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// What a book's records say of it, as the catalogue gave them on 2026-12-30.
    fn of(titles: &[&str], authors: &[&str], isbns: &[&str], records: &[Vec<u8>]) -> Value {
        let (titles, authors, isbns) = (strings(titles), strings(authors), strings(isbns));
        let mut editions = Editions { titles: &titles, authors: &authors, isbns: &isbns, same_author, found: Vec::new() };
        editions.add(records.iter().filter_map(|r| parse(r)).collect(), false);
        weighed(editions.sorted(), &titles, words(&authors[0]).split(' ').next_back().unwrap())
    }

    /// A volume of Eragon's series: its record is of level 2, its number before its title.
    fn eragon(id: &str, year: &str, whole: &str, translator: bool) -> Vec<u8> {
        let mut fields = vec![
            ("001", format!("IT\\ICCU\\{id}")),
            ("100", format!("  $a20100101d{year}    ||||0itac50      ba")),
            ("101", "  $aita".to_string()),
            ("200", "1 $a\u{88}1: \u{89}Eragon$fChristopher Paolini$gtraduzione di Maria Concetta Scotto di Santillo".to_string()),
            ("210", format!("  $aMilano$cRizzoli$d{year}")),
            ("461", format!(" 1$1001IT\\ICCU\\TO0\\1297406$12001 $a{whole}$fChristopher Paolini$v1$1700 1$aPaolini$b, Christopher$4070")),
            ("500", "10$aEragon$3IT\\ICCU\\LO1\\0836586$9Paolini, Christopher".to_string()),
            ("700", " 1$aPaolini$b, Christopher$4070".to_string()),
        ];
        if translator {
            fields.push(("702", " 1$aScotto di Santillo$b, Maria Concetta$4730".to_string()));
        }
        record("nam2", &fields.iter().map(|(tag, text)| (*tag, text.as_str())).collect::<Vec<_>>())
    }

    #[test]
    fn reads_a_record() {
        let montalbano = record(
            "nam0",
            &[
                ("001", "IT\\ICCU\\CFI\\0318077"),
                ("010", "  $a88-389-1057-6"),
                ("100", "  $a20190101d1997    ||||0itac50      ba"),
                ("101", "  $aita"),
                ("200", "1 $a\u{88}La \u{89}forma dell'acqua$fAndrea Camilleri"),
                ("210", "  $aPalermo$c[Sellerio]$d1997"),
                ("330", "  $aIl primo caso del commissario."),
                ("410", " 0$1001IT\\ICCU\\CFI\\0000165$12001 $a\u{88}La \u{89}memoria$v303"),
                ("500", "10$a\u{88}La \u{89}forma dell'acqua$3IT\\ICCU\\PAL\\0178996$9Camilleri, Andrea"),
                ("700", " 1$aCamilleri$b, Andrea$4070"),
            ],
        );
        let r = parse(&montalbano).unwrap();
        assert_eq!((&r["id"], &r["title"], &r["authors"], &r["isbns"]), (&json!("CFI0318077"), &json!("La forma dell'acqua"), &json!(["Andrea Camilleri"]), &json!(["8838910576"])));
        assert_eq!((&r["year"], &r["publisher"], &r["summary"]), (&json!("1997"), &json!("Sellerio"), &json!("Il primo caso del commissario.")));
        // the publisher's collection and its number are no series; a book in its own language has no other title
        assert_eq!((&r["series"], &r["collections"]), (&json!([]), &json!(["La memoria"])));
        assert_eq!((&r["original_titles"], &r["translated"], &r["text"]), (&json!([]), &json!(false), &json!(true)));
        // a book read aloud, a film, a chapter: not the book
        for kind in ["nim0", "ngm2", "naa2", "nas1"] {
            assert_eq!(parse(&record(kind, &[("200", "1 $aEragon")])).unwrap()["text"], false, "{kind}");
        }
        // a year that was guessed is no year
        for (coded, printed, known) in [("1900", "19..", false), ("1957", "[dopo il 1957]", false), ("2005", "[2005?]", false), ("1959", "[1959]", true), ("1994", "stampa 1994", true)] {
            let r = record("nam0", &[("100", &format!("  $a20190101d{coded}    ||||0itac50      ba")), ("200", "1 $aIl gattopardo"), ("210", &format!("  $aMilano$cFeltrinelli$d{printed}"))]);
            assert_eq!(parse(&r).unwrap()["year"], if known { json!(coded) } else { Value::Null }, "{printed}");
        }
        assert_eq!(parse(&record("nam0", &[("100", "  $a20130806d1900    ||||0itac50      ba"), ("200", "1 $aIl gattopardo")])).unwrap()["year"], Value::Null);
        // what is not a record is none, wherever it is cut
        for cut in 0..montalbano.len() - 1 {
            let _ = parse(&montalbano[..cut]);
        }
        assert!(parse(b"").is_none() && parse(b"00000nam0 2299999   450 garbage").is_none());
    }

    #[test]
    fn a_volume_is_told_from_its_number() {
        let said = volume;
        for (title, number, alone) in [
            ("1: Eragon", "1", "Eragon"),
            ("Vol. 2: Storia del nuovo cognome", "2", "Storia del nuovo cognome"),
            ("[1]: Uomini", "1", "Uomini"),
            ("Parte 1: La compagnia", "1", "La compagnia"),
            ("2", "2", ""),
        ] {
            assert_eq!(said(title), Some((number.into(), alone.into())), "{title}");
        }
        for title in ["1984", "Il nome della rosa", "2001: odissea nello spazio", "Io, robot"] {
            assert_eq!(said(title), None, "{title}");
        }
        assert_eq!([figure("v. 2"), figure("II"), figure("2,5"), figure("unico")], [Some("2".into()), Some("2".into()), Some("2.5".into()), None]);
        assert_eq!(work_title("\u{88}The \u{89}Lord of the rings, 1. The fellowship of the ring"), "The fellowship of the ring");
        assert_eq!(both_lengths("9788845292613"), ["9788845292613", "8845292614"]);
        assert_eq!(both_lengths("8845292614"), ["8845292614"]);
        assert_eq!(words("L\u{2019}età dell'oro: perché?"), "l eta dell oro perche");
    }

    #[test]
    fn the_series_is_the_one_most_editions_give() {
        let shelf = [eragon("A1", "2009", "Inheritance", true), eragon("A2", "2005", "\u{88}L'\u{89}eredit\u{e0}", true), eragon("A3", "2004", "\u{88}L'\u{89}eredit\u{e0}", false)];
        let found = of(&["Eragon"], &["Christopher Paolini"], &[], &shelf);
        assert_eq!(found["series"], json!({ "name": "L'eredità", "number": "1" }));
        assert_eq!((&found["editions"][0]["year"], &found["editions"][0]["title"]), (&json!("2004"), &json!("Eragon")));
        // (the same title in both languages is no news)
        assert_eq!((&found["original_title"], &found["editions"][0]["translated"]), (&Value::Null, &json!(true)));
        // one edition among many is not enough
        let alone: Vec<Vec<u8>> = (0..5).map(|n| record("nam0", &[("001", &format!("B{n}")), ("200", "1 $aEragon"), ("700", " 1$aPaolini$b, Christopher$4070")])).chain([shelf[0].clone()]).collect();
        let found = of(&["Eragon"], &["Christopher Paolini"], &[], &alone);
        assert_eq!(found["series"], Value::Null);
        assert!(found["editions"].as_array().unwrap().iter().all(|e| e["series"] == json!([])));
    }

    #[test]
    fn a_classic_is_dated_by_its_first_editions() {
        let zeno = |id: &str, year: u32| json!({ "id": id, "text": true, "title": "La coscienza di Zeno", "authors": ["Italo Svevo"], "isbns": [], "year": year.to_string(), "translated": false });
        let (titles, authors) = (strings(&["La coscienza di Zeno"]), strings(&["Italo Svevo"]));
        let mut editions = Editions { titles: &titles, authors: &authors, isbns: &[], same_author, found: Vec::new() };
        editions.add(vec![zeno("A", 1986), zeno("B", 1974)], false);
        let asked = std::cell::RefCell::new(Vec::new());
        older(&mut editions, |year| {
            asked.borrow_mut().push(year);
            Ok(if year > 1950 { (90, vec![zeno("C", 1947)]) } else { (1, vec![zeno("D", 1923)]) })
        });
        assert_eq!((asked.into_inner(), &editions.sorted()[0]["year"]), (vec![1973, 1946], &json!("1923")));
    }

    #[test]
    fn the_works_of_an_author_and_a_book_in_two_parts_are_no_series() {
        let last = "rowling";
        let titles = strings(&["Harry Potter e la camera dei segreti"]);
        let whole = |name: &str, by: &str| json!({ "name": name, "number": "2", "by": [by] });
        assert!(is_series(&whole("Harry Potter", "J. K. Rowling"), &titles, last));
        assert!(!is_series(&whole("Harry Potter e la camera dei segreti", "J. K. Rowling"), &titles, last));
        for works in ["Opere", "Tutte le opere", "I romanzi", "Tutti i racconti", "I grandi romanzi"] {
            assert!(!is_series(&whole(works, "J. K. Rowling"), &titles, last), "{works}");
        }
        // a publisher's own shelf, with other authors in it
        assert!(!is_series(&whole("I classici del fantastico", ""), &titles, last));
        // a single name is a name; and one is not another
        assert!(same_author("Zerocalcare", "Zerocalcare") && !same_author("Zerocalcare", "Leo Ortolani") && !same_author("", ""));
    }

    #[test]
    fn a_translation_says_its_first_title() {
        let larsson = |id: &str, uniform: &str| {
            record("nam0", &[("001", id), ("200", "1 $aUomini che odiano le donne$fStieg Larsson$gtraduzione di Carmen Giorgetti Cima"), ("500", uniform), ("700", " 1$aLarsson$b, Stieg$4070")])
        };
        let shelf = [larsson("A", "11$aUomini che odiano le donne <film ; 2009>"), larsson("B", "10$aMän som hatar kvinnor$9Larsson, Stieg")];
        let found = of(&["Uomini che odiano le donne"], &["Stieg Larsson"], &[], &shelf);
        assert_eq!(found["original_title"], "Män som hatar kvinnor");
        // no translator's record, yet a translation: its date is not a first publication
        assert_eq!((&found["editions"][0]["translators"], &found["editions"][0]["translated"]), (&json!([]), &json!(true)));
    }
}
