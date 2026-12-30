//! The catalogue of the Biblioteka Narodowa, Poland's national library, asked about books in Polish.
//!
//! Its door for programs, `data.bn.org.pl`, asks for no account and gives its records under CC0
//! (<https://data.bn.org.pl/docs/bibs>, read on 2026-12-30: "Warunki wykorzystywania danych
//! (licencja): CC0 1.0"). No limit of speed is written there: one question a second at most, one a
//! book when that is enough, and a book does not wait long for an answer (`collect::Net::get_soon`).
//!
//! Everything published in Poland is in it by legal deposit. Records come in MARC 21:
//!
//! - a series is told from a publisher's collection by the name after the stroke (490: "Pieśń lodu i
//!   ognia / George R. R. Martin", "t. 1"; but "Mroczna Seria"). That is its name in Polish: field
//!   800, under the author's name, has the original one of a translation ("Song of ice and fire");
//! - the author's name is also after the stroke of their works put together ("Dzieła / Stanisław
//!   Lem"), told by their name, and of the collections a newspaper sells ("Mistrz polskiego
//!   kryminału / Remigiusz Mróz", "t. 3"): hence what most editions say, the user's own or not;
//! - the first title is in 246, after "Tyt. oryg.:", or the uniform one (240). Both leave its article
//!   out ("Way of kings"); a note (500) sometimes has it.
//!
//! There is no summary.

use super::catalogue::{Editions, both_lengths, each_title, isbns, most_said, sub, subs};
use super::collect::{Net, Service, before, norm, part_number, person, query};
use super::dnb::same_author;
use super::marc21::{Record, name, tidy};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

const DOOR: &str = "https://data.bn.org.pl/api/institutions/bibs.marcxml";
/// How many records are read for one question: the most the service gives.
const MOST: usize = 100;
/// How many of the old editions are read, of a book with more: the first one dates it.
const OLDEST: usize = 20;

/// The words of a title or a name, without the signs a question can have.
fn plain(text: &str) -> String {
    let words: String = text.nfc().map(|c| if c.is_alphanumeric() || matches!(c, '\'' | '’') { c } else { ' ' }).collect();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn address(asked: &[(&str, &str)], most: usize) -> String {
    format!("{DOOR}?{}&limit={most}", query(asked))
}

// ---------------------------------------------------------------- Words

/// The words of a text without their Polish signs: "Cykl z komisarzem Forstem" → cykl, z, komisarzem, forstem.
fn words(text: &str) -> Vec<String> {
    let bare: String = text.nfd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).map(|c| if c == 'ł' { 'l' } else { c }).collect();
    bare.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// A word without its case ending: "wiedźmin" and "wiedźminie", "Forst" and "Forstem" are one.
fn stem(word: &str) -> &str {
    const ENDINGS: [&str; 18] = ["owego", "owej", "ami", "ach", "ego", "owi", "em", "ie", "om", "ow", "ej", "ym", "im", "a", "e", "i", "u", "y"];
    ENDINGS.iter().filter_map(|ending| word.strip_suffix(ending)).find(|rest| rest.len() >= 4).unwrap_or(word)
}

/// What a series calls itself.
const KINDS: [&str; 5] = ["seria", "cykl", "saga", "trylogia", "tetralogia"];

/// A series' name as it is written, without what says of which kind it is: "Cztery żywioły Saszy
/// Załuskiej : tetralogia kryminalna".
fn series_name(written: &str) -> String {
    let whole = tidy(written);
    match whole.split_once(" : ") {
        Some((name, kind)) if words(kind).iter().any(|word| KINDS.contains(&word.as_str())) => tidy(name),
        _ => whole,
    }
}

/// A series' name without what editions put around it: "Seria z Joanną Chyłką", "Joanna Chyłka".
fn bare(name: &str) -> String {
    let all = words(name);
    let mut kept = &all[..];
    if kept.len() > 1 && KINDS.contains(&kept[0].as_str()) {
        kept = &kept[1..];
        if kept.len() > 1 && ["z", "ze", "o"].contains(&kept[0].as_str()) {
            kept = &kept[1..];
        }
    }
    if kept.len() > 1 && KINDS.contains(&kept[kept.len() - 1].as_str()) {
        kept = &kept[..kept.len() - 1];
    }
    kept.iter().map(|word| stem(word)).collect::<Vec<_>>().join(" ")
}

/// "t. 1", "[Tom] 1", "ks. II" → the number. "T. 1-2" is two volumes: none.
fn figure(text: &str) -> Option<String> {
    static FIGURE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d{1,3}(?:[.,]\d{1,2})?\b").expect("regex"));
    static SEVERAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d\s*[-–/+&]\s*\d").expect("regex"));
    static ROMAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:(?i:tom|t\.|część|cz\.|księga|ks\.)\s*)?([IVX]+)\.?$").expect("regex"));
    if SEVERAL.is_match(text) {
        return None;
    }
    FIGURE.find(text).map(|m| m.as_str().replace(',', ".")).or_else(|| part_number(&format!("vol {}", &ROMAN.captures(text.trim())?[1])).map(|n| n.to_string()))
}

/// A title that ends with its volume: "Pan Lodowego Ogrodu. Tom 2" → "Pan Lodowego Ogrodu", "2".
fn volume_of(title: &str) -> Option<(String, String)> {
    static VOLUME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(.+?)[\s.,:;(\[–-]+((?:tom|t\.|część|cz\.|księga|ks\.)\s*(?:\d{1,2}|[ivx]+))[)\].]*$").expect("regex"));
    let said = VOLUME.captures(title)?;
    Some((said[1].trim().to_string(), figure(&said[2]).or_else(|| figure(&said[2].to_uppercase().replace("TOM", "tom")))?))
}

// ---------------------------------------------------------------- A record

/// The original title a field 246 gives: "Lord of the Rings. $p The fellowship of the Ring", "$f 1966".
fn original(field: &[(char, String)]) -> Option<String> {
    static SAYS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^tyt\S*\s+oryg").expect("regex"));
    static DATED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r",\s*\d{4}$").expect("regex"));
    let of = |code: char| field.iter().filter(move |(c, _)| *c == code).map(|(_, text)| tidy(text)).next_back().filter(|text| !text.is_empty());
    of('i').filter(|says| SAYS.is_match(says))?;
    let title = match (of('p'), of('a')?, of('b')) {
        (Some(part), _, _) => part,
        (None, title, Some(rest)) => format!("{title}: {rest}"),
        (None, title, None) => title,
    };
    let title = DATED.replace(&title, "");
    // ("Nineteen eighty-four.", but "S.N.U.F.F.")
    Some(title.strip_suffix('.').filter(|rest| !rest.contains('.')).unwrap_or(&title).to_string())
}

/// The same title with its article, when a note has it: "Tytuł oryginału: The way of kings. Tytuł
/// oryginału cyklu: The stormlight archive."
fn with_article(title: &str, note: &str) -> Option<String> {
    static SAYS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)tyt\S*\s+oryg\S*\s*:\s*").expect("regex"));
    let rest = &note[SAYS.find(note)?.end()..];
    let at = rest.to_lowercase().find(&title.to_lowercase())?;
    let article = rest.get(..at)?;
    let is_one = article.chars().count() <= 4 && (article.ends_with(' ') || article.ends_with(['\'', '’'])) && article.trim_end().chars().all(|c| c.is_alphabetic() || matches!(c, '\'' | '’'));
    is_one.then(|| rest.get(..at + title.len()).map(str::to_string))?
}

/// The year of a record (its field 008), unless the date printed says it is a guess ("[ca 1905]").
fn year(coded: Option<&str>, printed: Option<&str>) -> Option<String> {
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\?|\bca\b|\bok\.|\bokoło\b|\bpo\b|\bprzed\b").expect("regex"));
    let coded = coded?;
    let known = coded.get(6..7).is_some_and(|kind| !matches!(kind, "q" | "n" | "b" | "|")) && !printed.is_some_and(|date| ABOUT.is_match(date));
    coded.get(7..11).filter(|y| known && y.chars().all(|c| c.is_ascii_digit())).map(str::to_string)
}

/// The series a record names, each once, with its number: those its author's name follows.
fn series(record: &Record, authors: &[String], translated: bool) -> Vec<(String, Option<String>)> {
    let number = |field| sub(field, 'v').and_then(figure).map(|n| n.trim_start_matches('0').to_string()).filter(|n| !n.is_empty());
    let last: Vec<String> = authors.iter().filter_map(|author| person(author).pop()).collect();
    let mut found: Vec<(String, Option<String>)> = Vec::new();
    // (a name without its author, "Harry Potter", is believed when field 800 says whose it is)
    let mut nameless: Vec<String> = Vec::new();
    for field in record.all("490") {
        let Some(written) = sub(field, 'a') else { continue };
        match written.split_once(" / ") {
            Some((whole, by)) if person(by).iter().any(|word| last.contains(word)) => found.push((series_name(whole), number(field))),
            Some(_) => {}
            None => nameless.push(series_name(written)),
        }
    }
    let theirs: Vec<_> = record.all("800").filter(|f| name(f).is_some_and(|by| authors.iter().any(|author| same_author(author, &by)))).collect();
    for field in &theirs {
        let Some(whole) = sub(field, 't').map(|t| series_name(t).trim_end_matches('.').to_string()) else { continue };
        let key = bare(&whole);
        if let Some((_, known)) = found.iter_mut().find(|(name, _)| bare(name) == key) {
            *known = known.take().or_else(|| number(field));
        } else if !translated || nameless.iter().any(|name| bare(name) == key) {
            found.push((whole, number(field)));
        } else if let ([(_, known)], 1) = (&mut found[..], theirs.len()) {
            // the same series, under its original name
            *known = known.take().or_else(|| number(field));
        }
    }
    found
}

/// A record read into the facts Armarius uses, in the shape of the BnF's; None without a title.
fn read(record: &Record) -> Option<Value> {
    static TRANSLATED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bprzeł\.|\bprzełoż|\bprzekł|\bprzetłum|\btłum\.|\btłumacz|\btł\.|\bspolszcz").expect("regex"));
    let head = record.first("245")?;
    let written = sub(head, 'a')?;
    // (the "." before a volume, "Pan Lodowego Ogrodu. $n T. 2", is the cataloguer's)
    let whole = if sub(head, 'n').is_some() { tidy(written).trim_end_matches('.').to_string() } else { tidy(written) };
    let does = |f: &Vec<(char, String)>, role: &str| subs(f, 'e').any(|r| r.trim().starts_with(role));

    let writers = record.all("100").filter(|f| sub(f, 'e').is_none() || does(f, "Autor")).chain(record.all("700").filter(|f| sub(f, 't').is_none() && does(f, "Autor")));
    let mut authors: Vec<String> = Vec::new();
    for author in writers.filter_map(name) {
        if !authors.contains(&author) {
            authors.push(author);
        }
    }
    let language = record.first("041").and_then(|f| sub(f, 'a')).or_else(|| record.control("008")?.get(35..38)).unwrap_or("pol");
    // (through another language, "$k eng $h chi": the last is the first)
    let original_language = record.first("041").and_then(|f| subs(f, 'h').last());
    let mut originals: Vec<String> = Vec::new();
    for title in record.all("246").filter_map(|f| original(f)) {
        if !originals.iter().any(|known| norm(known) == norm(&title)) {
            originals.push(title);
        }
    }
    let translated = match original_language {
        // ("Pan Tadeusz" with its text in English beside it is no translation)
        Some(from) => from != language && from != "pol",
        None => !originals.is_empty() || sub(head, 'c').is_some_and(|said| TRANSLATED.is_match(said)),
    };
    let uniform = || record.first("240").filter(|f| sub(f, 'k').is_none()).and_then(|f| sub(f, 'a')).map(|t| tidy(t).trim_end_matches('.').to_string());
    if translated && originals.is_empty() {
        originals.extend(uniform());
    }
    // several works in one book: none is its title
    originals.retain(|_| translated);
    if originals.len() > 1 {
        originals.clear();
    }

    // "Pisma. $n T. 37, $p W pustyni i w puszczy" is a part of a whole; "Lalka. $n T. 1" a volume
    let parts = subs(head, 'p').count();
    let said_volume = subs(head, 'n').next().and_then(figure).map(|n| n.trim_start_matches('0').to_string());
    let title = if parts == 1 { sub(head, 'p').map(|t| tidy(t).trim_end_matches('.').to_string()).filter(|t| !t.is_empty())? } else { whole.clone() };
    originals.retain(|t| norm(t) != norm(&title));
    let originals: Vec<String> = originals.into_iter().map(|t| record.all("500").filter_map(|f| sub(f, 'a')).find_map(|note| with_article(&t, note)).unwrap_or(t)).collect();

    let mut series = series(record, &authors, translated);
    if parts == 1 {
        series.push((whole, said_volume.clone()));
    }
    let content: Vec<&str> = record.all("336").flat_map(|f| subs(f, 'b')).collect();
    let comic = record.all("655").filter_map(|f| sub(f, 'a')).any(|genre| genre.to_lowercase().contains("komiks"));
    let printed = record.all("260").chain(record.all("264")).find_map(|f| sub(f, 'c'));
    let translators: Vec<String> = record.all("700").filter(|f| translated && does(f, "Tłum")).filter_map(name).collect();
    Some(json!({
        "id": record.control("001"),
        "title": title,
        "subtitle": sub(head, 'b').map(tidy),
        // the text of this book: not a recording, a comic drawn from it, nor two works together
        // ("Diuna ; Mesjasz Diuny")
        "text": record.leader.get(6..8) == Some("am") && (content.is_empty() || content.contains(&"txt")) && !comic && !written.trim_end().ends_with(';') && parts <= 1,
        "volume": said_volume.filter(|_| parts == 0),
        "isbns": isbns(record.all("020")),
        "authors": authors,
        "translators": translators,
        "translated": translated,
        "year": year(record.control("008"), printed),
        "publisher": record.all("260").chain(record.all("264")).find_map(|f| sub(f, 'b')).map(tidy),
        "language": language,
        "original_language": original_language,
        "original_titles": originals,
        "series": series.into_iter().map(|(name, number)| json!({ "name": name, "number": number })).collect::<Vec<_>>(),
        "collections": record.all("830").filter_map(|f| sub(f, 'a')).map(tidy).collect::<Vec<_>>(),
        "summary": null,
    }))
}

/// How many records an answer gives, and those that are read.
fn parse(xml: &str) -> Result<(usize, Vec<Value>), String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    if doc.root_element().tag_name().name() != "resp" {
        return Err("no answer to the question".into());
    }
    let records: Vec<Record> = doc.descendants().filter(|n| n.tag_name().name() == "record").map(Record::of).collect();
    Ok((records.len(), records.iter().filter_map(read).collect()))
}

// ---------------------------------------------------------------- The book

/// Whether what a record names is a series: not an author's works put together ("Dzieła zebrane",
/// "Kanon Lema"), nor what a publisher sells of them ("Wielka kolekcja"), nor the book itself.
fn is_series(whole: &str, title: &str, authors: &[String]) -> bool {
    static WORKS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:^|\s)(?:dzieła|dzieł|pisma|pism|utwory|powieści|opowiadania|proza|poezje|dramaty|kolekcja|kanon|biblioteka|bestsellery|mistrz(?:yni|owie)?)(?:\s|$)").expect("regex")
    });
    let said = words(whole);
    let named_after = authors.iter().filter_map(|a| words(a).pop()).any(|last| said.iter().any(|w| w.strip_prefix(last.as_str()).is_some_and(|ending| ending.len() <= 3)));
    !said.is_empty() && !WORKS.is_match(whole) && said != words(title) && !named_after
}

/// The answer: the editions, and the series and the original title they agree on.
fn weighed(mut editions: Vec<Value>, authors: &[String]) -> Value {
    for edition in &mut editions {
        let title = edition["title"].as_str().unwrap_or("").to_string();
        if let Some(series) = edition["series"].as_array_mut() {
            series.retain(|whole| is_series(whole["name"].as_str().unwrap_or(""), &title, authors));
        }
    }
    // (the user's own edition is the first: it decides between two that are said as often)
    let all: Vec<(&str, Option<&str>)> = editions.iter().flat_map(|e| e["series"].as_array().into_iter().flatten()).map(|s| (s["name"].as_str().unwrap_or(""), s["number"].as_str())).collect();
    // "Chyłka", "Joanna Chyłka" and "Seria z Joanną Chyłką" are one: the shortest that ends the others
    let known: Vec<String> = all.iter().map(|(name, _)| bare(name)).collect();
    let key = |name: &str| {
        let whole = bare(name);
        known.iter().filter(|k| whole.strip_suffix(k.as_str()).is_some_and(|rest| rest.is_empty() || rest.ends_with(' '))).min_by_key(|k| k.len()).cloned().unwrap_or(whole)
    };
    let series = most_said(all.iter().map(|(name, _)| *name), key).and_then(|(most, times)| {
        let most = key(most);
        let same: Vec<&(&str, Option<&str>)> = all.iter().filter(|(name, _)| key(name) == most).collect();
        let numbers: Vec<&str> = same.iter().filter_map(|(_, n)| *n).collect();
        // two numbers said as often are no number: "Kolor magii" is the first of a series, and the
        // tenth of a collection that has its name. Nor is one that a single edition gives, when
        // several name the series without any ("Straż! Straż!", "1" in the same collection)
        let number = most_said(numbers.iter().copied(), str::to_string).filter(|(first, times)| {
            let as_often = |n: &&str| n != first && numbers.iter().filter(|m| *m == n).count() == *times;
            !numbers.iter().any(as_often) && (*times > 1 || same.len() - numbers.len() < 3)
        });
        let name = most_said(same.iter().map(|(name, _)| *name), |name| words(name).join(" "))?.0;
        // one edition among many is believed when it gives a number; without any, it takes more
        // than two of the 94 of "Ogniem i mieczem" ("Ilustrowana trylogia")
        (number.is_some() || editions.len() <= 3 || (times >= 2 && times * 4 >= editions.len())).then(|| json!({ "name": name, "number": number.map(|(n, _)| n) }))
    });
    let originals: Vec<&str> = editions.iter().flat_map(|e| e["original_titles"].as_array().into_iter().flatten()).filter_map(Value::as_str).collect();
    // (as most write it with its article, of the few that have it)
    let original = most_said(originals.iter().copied(), norm).and_then(|(most, _)| {
        let same = || originals.iter().copied().filter(|t| norm(t) == norm(most));
        let whole = same().map(|t| words(t).len()).max()?;
        let (said, _) = most_said(same().filter(|t| words(t).len() == whole), str::to_lowercase)?;
        // ("Guards! Guards!", and "Guards! guards!")
        most_said(same().filter(|t| t.to_lowercase() == said.to_lowercase()), str::to_string).map(|(title, _)| title.to_string())
    });
    if series.is_none() {
        for edition in &mut editions {
            edition["series"] = json!([]);
        }
    }
    json!({ "series": series, "original_title": original, "editions": editions })
}

/// The records of the volume the user has, under the user's title: "Pan Lodowego Ogrodu. $n T. 2"
/// for "Pan Lodowego Ogrodu. Tom 2". The whole's name and that number are its series.
fn of_volume(records: Vec<Value>, volumes: &[(String, String, String)]) -> Vec<Value> {
    if volumes.is_empty() {
        return records;
    }
    let mut kept = Vec::new();
    for mut record in records {
        let title = record["title"].as_str().unwrap_or("").to_string();
        let Some((ours, _, number)) = volumes.iter().find(|(_, whole, number)| norm(whole) == norm(&title) && record["volume"].as_str() == Some(number)) else { continue };
        record["title"] = json!(ours);
        if let Some(series) = record["series"].as_array_mut() {
            series.insert(0, json!({ "name": title, "number": number }));
        }
        kept.push(record);
    }
    kept
}

/// The editions of the book in the catalogue, by title and author, then by its ISBN, with the series
/// and the original title they agree on.
pub fn lookup(net: &Net, titles: &[String], authors: &[String], isbns: &[String]) -> Value {
    let titles: Vec<String> = titles.iter().map(|title| title.nfc().collect()).collect();
    // our titles that end with a volume: as they are, without it, and its number
    let volumes: Vec<(String, String, String)> = titles.iter().filter_map(|title| volume_of(title).map(|(whole, number)| (title.clone(), whole, number))).collect();
    // ("Kwiat paproci. Tom 1. Szeptucha" is filed as "Szeptucha")
    let alone: Vec<String> = titles.iter().filter(|title| volume_of(title).is_none()).cloned().collect();
    let titles: Vec<String> = volumes.iter().map(|(title, _, _)| title.clone()).chain(each_title(&alone, &[" - ", " \u{2013} ", ": ", ". "])).collect();
    let known: Vec<String> = isbns.iter().flat_map(|isbn| both_lengths(isbn)).collect();
    let mut editions = Editions { titles: &titles, authors, isbns: &known, same_author, found: Vec::new() };
    let mut asked = 0;
    let ask = |asked: &[(&str, &str)], most: usize| {
        net.get_soon(Service::BnPl, &address(asked, most)).and_then(|bytes| parse(&String::from_utf8_lossy(&bytes))).map(|(count, records)| (count, of_volume(records, &volumes)))
    };
    let last = authors.first().and_then(|a| a.split_whitespace().last()).map(plain).unwrap_or_default();
    let mut searched: Vec<String> = Vec::new();
    for title in volumes.iter().map(|(_, whole, _)| whole).chain(titles.iter().filter(|title| volume_of(title).is_none())) {
        let title = plain(&before(title, &[':', '(']));
        if !title.is_empty() && !searched.contains(&title) {
            searched.push(title);
        }
    }
    let mut full = false;
    for title in searched.iter().take(3) {
        let mut question = vec![("title", title.as_str()), ("language", "polski"), ("kind", "książka")];
        if !last.is_empty() {
            question.push(("author", &last));
        }
        asked += 1;
        let (count, records) = match ask(&question, MOST) {
            Ok(found) => found,
            Err(e) => return json!({ "error": e }),
        };
        if editions.add(records, false) == 0 {
            continue;
        }
        full = count >= MOST;
        // the first editions of a book written in Polish may be further than those read
        if full && !editions.found.iter().any(|e| e["translated"] == json!(true)) {
            let years = (1800..1940).map(|year| year.to_string()).collect::<Vec<_>>().join("|");
            question.extend([("publicationYear", years.as_str()), ("boolean", "true")]);
            asked += 1;
            if let Ok((_, oldest)) = ask(&question, OLDEST) {
                editions.add(oldest, false);
            }
        }
        break;
    }
    // the user's own edition, when its title did not lead to the book, or to too many
    if (full || editions.found.is_empty()) && !known.is_empty() && !editions.found.iter().any(|e| e["mine"] == json!(true)) {
        let numbers = known.iter().take(8).map(|isbn| plain(isbn)).collect::<Vec<_>>().join("|");
        asked += 1;
        match ask(&[("isbnIssn", &numbers), ("boolean", "true")], OLDEST) {
            Ok((_, own)) => {
                editions.add(own, true);
            }
            Err(e) if editions.found.is_empty() => return json!({ "error": e }),
            Err(_) => {}
        }
    }
    if editions.found.is_empty() {
        return json!({ "error": "no matching record", "asked": asked });
    }
    weighed(editions.sorted(), authors)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record as the service writes one: its field 008 from the seventh sign on ("s2014"), and its
    /// fields ("245 $a… $b…", a "$" before each subfield).
    fn record(coded: &str, fields: &[(&str, &str)]) -> String {
        let id: usize = fields.iter().map(|(tag, text)| tag.len() + text.len()).sum();
        let fields: String = fields
            .iter()
            .map(|(tag, text)| {
                let subfields: String =
                    text.split('$').filter(|s| !s.is_empty()).map(|s| format!("<subfield code='{}'>{}</subfield>", &s[..1], s[1..].replace('&', "&amp;").replace('<', "&lt;"))).collect();
                format!("<datafield ind1=' ' ind2=' ' tag='{tag}'>{subfields}</datafield>")
            })
            .collect();
        format!(
            "<record xmlns='http://www.loc.gov/MARC21/slim'><leader>03192nam a2200913 i 4500</leader><controlfield tag='001'>b{id}{coded}</controlfield>\
             <controlfield tag='008'>140922{coded}    pl a         |000 f pol  </controlfield>{fields}</record>"
        )
    }

    fn answer(records: &[String]) -> String {
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<resp>\n  <nextPage></nextPage>\n  <collection>\n    {}\n  </collection>\n</resp>\n", records.concat())
    }

    fn one(coded: &str, fields: &[(&str, &str)]) -> Value {
        parse(&answer(&[record(coded, fields)])).unwrap().1.remove(0)
    }

    /// What a book's records say of it.
    fn of(title: &str, author: &str, isbns: &[&str], records: &[String]) -> Value {
        let (titles, authors) = ([title.to_string()], [author.to_string()]);
        let isbns: Vec<String> = isbns.iter().map(|i| i.to_string()).collect();
        let mut editions = Editions { titles: &titles, authors: &authors, isbns: &isbns, same_author, found: Vec::new() };
        editions.add(parse(&answer(records)).unwrap().1, false);
        weighed(editions.sorted(), &authors)
    }

    fn said(name: &str, number: Option<&str>) -> Value {
        json!({ "name": name, "number": number })
    }

    // The records below are the catalogue's, as it gave them on 2026-12-30, shortened.

    #[test]
    fn reads_a_record() {
        let kings = one(
            "s2014",
            &[
                ("020", "$a9788374804219"),
                ("041", "$apol$heng"),
                ("100", "$aSanderson, Brandon$d(1975- )$eAutor"),
                ("245", "$aDroga królów /$cBrandon Sanderson ; przeł. Anna Studniarek."),
                ("246", "$iTytuł oryginału:$aWay of kings,$f2010"),
                ("260", "$aWarszawa :$bWydawnictwo Mag,$c2014."),
                ("336", "$aTekst$btxt$2rdacontent"),
                ("490", "$aArchiwum burzowego światła / Brandon Sanderson ;$vks. 1"),
                ("500", "$aTytuł oryginału: The way of kings. Tytuł oryginału cyklu: The stormlight archive."),
                ("700", "$aStudniarek-Więch, Anna$eTłumaczenie"),
                ("800", "$aSanderson, Brandon$d(1975- ).$tArchiwum burzowego światła ;$vks. 1"),
            ],
        );
        assert_eq!((&kings["title"], &kings["authors"], &kings["isbns"]), (&json!("Droga królów"), &json!(["Brandon Sanderson"]), &json!(["9788374804219"])));
        assert_eq!((&kings["year"], &kings["publisher"], &kings["text"], &kings["translated"]), (&json!("2014"), &json!("Wydawnictwo Mag"), &json!(true), &json!(true)));
        assert_eq!((&kings["original_titles"], &kings["translators"]), (&json!(["The way of kings"]), &json!(["Anna Studniarek-Więch"])));
        assert_eq!(kings["series"], json!([said("Archiwum burzowego światła", Some("1"))]));
        // an answer without any, and what is no answer
        assert_eq!(parse(&answer(&[])).unwrap().0, 0);
        assert!(parse("<html><body>Przerwa techniczna</body></html>").is_err() && parse("busy").is_err() && parse("").is_err());
    }

    fn throne(year: &str, more: &[(&str, &str)]) -> String {
        let first = [("041", "$apol$heng"), ("100", "$aMartin, George R. R.$d(1948- )"), ("245", "$aGra o tron /$cGeorge R. R. Martin"), ("246", "$iTytuł oryginału:$aGame of thrones,$f1996")];
        record(&format!("s{year}"), &[&first[..], more].concat())
    }

    #[test]
    fn a_translation_has_its_series_under_its_polish_name() {
        let ice = ("490", "$aPieśń lodu i ognia / George R. R. Martin ;$vt. 1");
        let song = ("800", "$aMartin, George R. R.$d(1948- ).$tSong of ice and fire$vt. 1");
        let shelf = [
            throne("2003", &[("490", "$aPieśń lodu i ognia / George R. R. Martin"), ("800", "$aMartin, George R. R.$tSong of ice and fire")]),
            throne("2011", &[ice, song]),
            // the number is where the original name is
            throne("2024", &[("490", "$aPieśń lodu i ognia / George R. R. Martin"), song]),
            throne("2016", &[]),
        ];
        let found = of("Gra o tron", "George R.R. Martin", &[], &shelf);
        assert_eq!((&found["series"], &found["original_title"]), (&said("Pieśń lodu i ognia", Some("1")), &json!("Game of thrones")));
        assert_eq!(found["editions"][3]["series"], json!([said("Pieśń lodu i ognia", Some("1"))]));
        // the original name alone is not the one of a book in Polish
        assert_eq!(of("Gra o tron", "George R.R. Martin", &[], &[throne("2011", &[song])])["series"], Value::Null);
    }

    #[test]
    fn a_publisher_s_collection_is_no_series() {
        let plot = |year: &str, more: (&str, &str)| record(&format!("s{year}"), &[("100", "$aMiłoszewski, Zygmunt$d(1976- )"), ("245", "$aUwikłanie /$cZygmunt Miłoszewski."), more]);
        let shelf = [
            plot("2007", ("490", "$aMroczna Seria")),
            plot("2009", ("490", "$aLato z Kryminałem ;$v2009, 3")),
            plot("2015", ("490", "$aNowa Fala Polskiego Kryminału ;$v3")),
            plot("2012", ("490", "$aMroczna Seria / \"W.A.B.\" ;$v2")),
        ];
        assert_eq!(of("Uwikłanie", "Zygmunt Miłoszewski", &[], &shelf)["series"], Value::Null);
        // one edition is believed when it gives a number
        let named = plot("2021", ("490", "$aProkurator Teodor Szacki / Zygmunt Miłoszewski ;$vt. 1"));
        let found = of("Uwikłanie", "Zygmunt Miłoszewski", &[], &[&shelf[..], &[named]].concat());
        assert_eq!(found["series"], said("Prokurator Teodor Szacki", Some("1")));
        // and by its name, without what says it is one
        let kind = [("100", "$aBonda, Katarzyna$d(1977- )"), ("245", "$aPochłaniacz /"), ("490", "$aCztery żywioły Saszy Załuskiej : tetralogia kryminalna / Katarzyna Bonda ;$v1")];
        assert_eq!(of("Pochłaniacz", "Katarzyna Bonda", &[], &[record("s2014", &kind)])["series"], said("Cztery żywioły Saszy Załuskiej", Some("1")));
        // written in Polish: the oldest edition is there to date it
        assert_eq!((&found["editions"][0]["year"], &found["editions"][0]["translated"], &found["original_title"]), (&json!("2007"), &json!(false), &Value::Null));
    }

    #[test]
    fn a_newspaper_s_collection_under_the_author_s_name_is_outvoted() {
        let brief = |year: &str, isbn: &str, more: &[(&str, &str)]| {
            record(&format!("s{year}"), &[&[("020", isbn), ("100", "$aMróz, Remigiusz$d(1987- )"), ("245", "$aKasacja /$cRemigiusz Mróz.")], more].concat())
        };
        let shelf = [
            brief("2015", "$a9788379762477", &[("490", "$aJoanna Chyłka / Remigiusz Mróz ;$v[1]"), ("800", "$aMróz, Remigiusz$tSeria z Joanną Chyłką$v1")]),
            brief("2017", "$a9788379458523", &[("490", "$aŚladami zbrodni / Remigiusz Mróz ;$vt. 1"), ("800", "$aMróz, Remigiusz$tŚladami zbrodni ;$vt. 1")]),
            brief("2020", "$a9788381773744", &[("490", "$aMistrz polskiego kryminału / Remigiusz Mróz ;$v3"), ("490", "$aSeria z Joanną Chyłką / Remigiusz Mróz")]),
        ];
        // the user's own edition is that one: it does not decide against the others
        assert_eq!(of("Kasacja", "Remigiusz Mróz", &["9788379458523"], &shelf)["series"], said("Joanna Chyłka", Some("1")));
    }

    #[test]
    fn what_few_editions_say_is_not_believed() {
        // the number of a newspaper's collection, which has the name of the series
        let guards = |year: &str, number: &str| {
            record(&format!("s{year}"), &[("041", "$apol$heng"), ("100", "$aPratchett, Terry"), ("245", "$aStraż! Straż! /"), ("490", &format!("$aŚwiat Dysku / Terry Pratchett{number}"))])
        };
        let shelf = [guards("1999", ""), guards("2007", ""), guards("2015", " ;$v1"), guards("2020", "")];
        assert_eq!(of("Straż! Straż!", "Terry Pratchett", &[], &shelf)["series"], said("Świat Dysku", None));
        assert_eq!(of("Straż! Straż!", "Terry Pratchett", &[], &shelf[1..])["series"], said("Świat Dysku", Some("1")));
        // what two editions among many call a series, without a number
        let sword = |year: usize, more: &[(&str, &str)]| record(&format!("s{year}"), &[&[("100", "$aSienkiewicz, Henryk$d(1846-1916)"), ("245", "$aOgniem i mieczem /")], more].concat());
        let drawn = [("490", "$aIlustrowana trylogia / Henryk Sienkiewicz")];
        let shelf: Vec<String> = (0..10).map(|n| sword(1950 + n, if n < 2 { &drawn } else { &[] })).collect();
        assert_eq!(of("Ogniem i mieczem", "Henryk Sienkiewicz", &[], &shelf)["series"], Value::Null);
    }

    #[test]
    fn one_series_under_a_longer_and_a_shorter_name() {
        let case = |year: &str, series: &str| record(&format!("s{year}"), &[("100", "$aMróz, Remigiusz$d(1987- )"), ("245", "$aKasacja /"), ("490", series)]);
        let shelf = [
            case("2015", "$aJoanna Chyłka / Remigiusz Mróz ;$v1"),
            case("2018", "$aChyłka / Remigiusz Mróz ;$v1"),
            case("2019", "$aChyłka / Remigiusz Mróz"),
            case("2020", "$aSeria z Joanną Chyłką / Remigiusz Mróz ;$v1"),
        ];
        assert_eq!(of("Kasacja", "Remigiusz Mróz", &[], &shelf)["series"], said("Chyłka", Some("1")));
    }

    #[test]
    fn the_original_title_is_the_one_most_write() {
        let kings = |year: &str, title: &str| {
            record(&format!("s{year}"), &[("041", "$apol$heng"), ("100", "$aMartin, George R. R."), ("245", "$aStarcie królów /"), ("246", &format!("$iTytuł oryginału:$a{title}"))])
        };
        let shelf = [
            kings("2000", "Clash of kings"),
            kings("2004", "Clash of kings"),
            kings("2010", "A Clash of kings"),
            kings("2011", "A clash of kings"),
            kings("2012", "A clash of kings."),
            kings("2019", "The clash of Kings"),
        ];
        assert_eq!(of("Starcie królów", "George R. R. Martin", &[], &shelf)["original_title"], json!("A clash of kings"));
        // a book written in Polish, with its text in English beside it
        let both = record("s1992", &[("041", "$aeng$apol$hpol"), ("100", "$aMickiewicz, Adam$d(1798-1855)"), ("240", "$aPan Tadeusz czyli Ostatni zajazd na Litwie"), ("245", "$aPan Tadeusz /")]);
        let found = of("Pan Tadeusz", "Adam Mickiewicz", &[], &[both]);
        assert_eq!((&found["original_title"], &found["editions"][0]["translated"]), (&Value::Null, &json!(false)));
    }

    #[test]
    fn two_numbers_said_as_often_are_none() {
        let magic = |year: &str, number: &str| {
            record(&format!("s{year}"), &[("041", "$apol$heng"), ("100", "$aPratchett, Terry"), ("245", "$aKolor magii /"), ("490", &format!("$aŚwiat Dysku / Terry Pratchett{number}"))])
        };
        let shelf = [magic("1994", ""), magic("2015", " ;$vt. 10"), magic("2021", " ;$v1")];
        assert_eq!(of("Kolor magii", "Terry Pratchett", &[], &shelf)["series"], said("Świat Dysku", None));
        assert_eq!(of("Kolor magii", "Terry Pratchett", &[], &[&shelf[..], &[magic("2023", " ;$vt. 01")]].concat())["series"], said("Świat Dysku", Some("1")));
    }

    #[test]
    fn the_names_of_one_series_are_put_together() {
        for (one, other) in [
            ("Seria z Joanną Chyłką", "Joanna Chyłka"),
            ("Saga o wiedźminie", "Wiedźmin"),
            ("Cykl z Komisarzem Forstem", "Komisarz Forst"),
            ("Zastępy anielskie", "Zastępy Anielskie"),
            ("Trylogia husycka", "Husycka trylogia"),
        ] {
            assert_eq!(bare(one), bare(other));
        }
        assert_ne!(bare("Kroniki Diuny"), bare("Legendy Diuny"));
        assert_eq!((bare("Saga"), bare("Cykl")), ("saga".into(), "cykl".into()));
    }

    #[test]
    fn an_author_s_works_put_together_are_no_series() {
        for (works, title, author) in [
            ("Dzieła", "Solaris", "Stanisław Lem"),
            ("Dzieła zebrane Stanisława Lema", "Solaris", "Stanisław Lem"),
            ("Kanon Lema", "Solaris", "Stanisław Lem"),
            ("Pisma wybrane", "Lalka", "Bolesław Prus"),
            ("Dzieła J. R. R. Tolkiena", "Drużyna Pierścienia", "J. R. R. Tolkien"),
            ("Wielka kolekcja", "Kolor magii", "Terry Pratchett"),
            ("Igrzyska Śmierci", "Igrzyska śmierci", "Suzanne Collins"),
        ] {
            assert!(!is_series(works, title, &[author.to_string()]), "{works}");
        }
        for (name, title, author) in [
            ("Władca Pierścieni", "Drużyna Pierścienia", "J. R. R. Tolkien"),
            ("Kwiat paproci", "Szeptucha", "Katarzyna Berenika Miszczuk"),
            ("Harry Potter", "Harry Potter i Komnata Tajemnic", "J. K. Rowling"),
        ] {
            assert!(is_series(name, title, &[author.to_string()]), "{name}");
        }
    }

    #[test]
    fn a_name_without_its_author_is_believed_when_the_record_says_whose_it_is() {
        let potter = one(
            "s2020",
            &[
                ("041", "$apol$heng"),
                ("100", "$aRowling, J. K."),
                ("245", "$aHarry Potter i Kamień Filozoficzny :$bGryffindor /"),
                ("490", "$aHarry Potter ;$v1"),
                ("800", "$aRowling, J.K.$tHarry Potter ;$v1"),
            ],
        );
        assert_eq!(potter["series"], json!([said("Harry Potter", Some("1"))]));
    }

    #[test]
    fn a_translation_says_its_first_title() {
        let first = |fields: &[(&str, &str)]| one("s2004", &[&[("041", "$apol$heng"), ("245", "$aDrużyna Pierścienia /")], fields].concat())["original_titles"].clone();
        assert_eq!(first(&[("246", "$iTyt. oryg.:$aLord of the Rings.$pThe fellowship of the Ring,$f1966")]), json!(["The fellowship of the Ring"]));
        assert_eq!(first(&[("246", "$iTyt. oryg.:$aWinnie the Pooh, 1926")]), json!(["Winnie the Pooh"]));
        assert_eq!(first(&[("246", "$iTyt. oryg.:$aDune :$bHouse Atreides,$f1999")]), json!(["Dune: House Atreides"]));
        // the uniform title, when nothing else says it, and not an adaptation's
        assert_eq!((first(&[("240", "$aFellowship of the ring$l(pol.)")]), first(&[("240", "$aGame of thrones$l(pol.;$kadaptacja)")])), (json!(["Fellowship of the ring"]), json!([])));
        // another name of the book is not its first title, nor are three titles one
        assert_eq!(first(&[("246", "$iZnane także jako:$aBractwo Pierścienia")]), json!([]));
        assert_eq!(first(&[("246", "$iTyt. oryg.:$aCathing fire,$f2009"), ("246", "$iTyt. oryg.:$aHunger games,$f2008")]), json!([]));
        // a book in Polish has a uniform title too, and a "translator" by a slip
        let polish = one(
            "s1993",
            &[
                ("100", "$aGombrowicz, Witold"),
                ("240", "$aTransatlantyk$l(pol.)"),
                ("245", "$aTrans-Atlantyk /$cWitold Gombrowicz ; [tekst oprac. Jadwiga Grodzicka]."),
                ("700", "$aGrodzicka, Jadwiga$eTłumaczenie"),
            ],
        );
        assert_eq!((&polish["translated"], &polish["original_titles"], &polish["translators"]), (&json!(false), &json!([]), &json!([])));
        // old records do not say the language it is from
        assert_eq!(one("s1988", &[("245", "$aRok 1984 /$cGeorge Orwell [pseud. ] ; przeł. [z ang. ] Tomasz Mirkowicz.")])["translated"], true);
    }

    #[test]
    fn only_the_text_of_the_book_is_the_book() {
        let text = |fields: &[(&str, &str)]| one("s2021", fields)["text"].clone();
        assert_eq!(text(&[("245", "$aDiuna /")]), true);
        assert_eq!(text(&[("245", "$aDiuna ;$bMesjasz Diuny /")]), false);
        assert_eq!(text(&[("245", "$aDiuna :$bpowieść graficzna. $nKs.1 /"), ("336", "$aTekst$btxt"), ("336", "$aObraz$bsti"), ("655", "$aAdaptacja komiksowa$2DBN")]), false);
        assert_eq!(text(&[("245", "$aMały Książę /"), ("336", "$aObraz$bsti"), ("336", "$aTekst$btxt")]), true);
        assert_eq!(text(&[("245", "$aPisma wybrane.$nT. 3,$pAnielka.$nT. 4,$pLalka.$nT. 6,$pFaraon /")]), false);
        // one part of the works put together has its own title
        let part = one("s1901", &[("245", "$aPisma Henryka Sienkiewicza.$nT. 30,$pQuo vadis.")]);
        assert_eq!((&part["title"], &part["text"]), (&json!("Quo vadis"), &json!(true)));
        // the author of the story a comic is drawn from is not the comic's
        assert_eq!(one("s2026", &[("100", "$aZwierzchowski, Marcin$eAutor"), ("245", "$aOstatnie życzenie /"), ("700", "$aSapkowski, Andrzej$eOryginał")])["authors"], json!(["Marcin Zwierzchowski"]));
    }

    #[test]
    fn a_year_that_was_guessed_is_no_year() {
        for (coded, printed, known) in [("s1905", "[ca 1905]", None), ("s1912", "[1912?]", None), ("q1950", "1950", None), ("s1994", "cop. 1994", Some("1994")), ("s1890", "1890", Some("1890"))] {
            assert_eq!(one(coded, &[("245", "$aLalka"), ("260", &format!("$bGebethner i Wolff,$c{printed}"))])["year"].as_str(), known, "{printed}");
        }
    }

    #[test]
    fn a_volume_is_told_from_the_others() {
        assert_eq!(volume_of("Pan Lodowego Ogrodu. Tom 2"), Some(("Pan Lodowego Ogrodu".into(), "2".into())));
        assert_eq!(volume_of("Potop, t. II"), Some(("Potop".into(), "2".into())));
        assert_eq!(volume_of("Lalka (cz. 1)"), Some(("Lalka".into(), "1".into())));
        for title in ["Tom 2", "Kwiat paproci. Tom 1. Szeptucha", "Rok 1984", "Paragraf 22", "Atom 7"] {
            assert_eq!(volume_of(title), None, "{title}");
        }
        let garden = |year: &str, number: &str| record(&format!("s{year}"), &[("100", "$aGrzędowicz, Jarosław"), ("245", &format!("$aPan Lodowego Ogrodu.$n{number} /"))]);
        let shelf = parse(&answer(&[garden("2005", "T. 1"), garden("2007", "T. 2"), garden("2021", "Ks. 2")])).unwrap().1;
        let ours = "Pan Lodowego Ogrodu. Tom 2".to_string();
        let kept = of_volume(shelf.clone(), &[(ours.clone(), "Pan Lodowego Ogrodu".into(), "2".into())]);
        assert_eq!(kept.iter().map(|r| (r["title"].as_str(), r["year"].as_str())).collect::<Vec<_>>(), [(Some(ours.as_str()), Some("2007")), (Some(ours.as_str()), Some("2021"))]);
        assert_eq!(weighed(kept, &["Jarosław Grzędowicz".into()])["series"], said("Pan Lodowego Ogrodu", Some("2")));
        // without a volume in our title, every one stays
        assert_eq!(of_volume(shelf, &[]).len(), 3);
    }

    #[test]
    fn a_question_has_none_of_the_signs_of_the_service() {
        assert_eq!(plain("Straż!  -Straż | (\"Nocna\")"), "Straż Straż Nocna");
        assert_eq!(address(&[("title", "Mały Książę")], 5), "https://data.bn.org.pl/api/institutions/bibs.marcxml?title=Ma%C5%82y%20Ksi%C4%85%C5%BC%C4%99&limit=5");
    }
}
