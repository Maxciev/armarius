//! The catalogue of the Biblioteca Nacional de España, asked about books in Spanish.
//!
//! Its SRU service answers without an account, over https. No page of the library was read about it
//! (they refuse programs); the only rule it gives them is that of its `robots.txt`: ten seconds
//! between two questions. Hence **one question a book**, which holds its ISBNs, its titles and its
//! author, and no wait at all for a book organized alone.
//!
//! Everything published in Spain is in it by legal deposit, and much of what Latin America did. The
//! records come in MARC 21, the oldest first: they are fifty at most, and the first one dates the
//! book. What they say of a series is in several places, none of them always filled:
//!
//! - a line of the title page (490: "Canción de hielo y fuego", "1"), where the publisher's
//!   collections are too ("Letras de bolsillo", "131"). It is the author's series when the record
//!   files it under their name (800: "Song of ice and fire", in the first language for a
//!   translation), a collection when it files it under no one's (830);
//! - the work the book is a part of (700, "Contenida en (obra)": "Trilogía del Baztán");
//! - a note, which often has the only number ("Trilogía del Baztán 1", "Primera parte de la…").
//!
//! What only the title page says is believed when another place says it, or when two publishers give
//! the same name and number: a collection is of one house.

use super::catalogue::{AFTER_SERIES, Editions, Field, both_lengths, each_title, isbns, most_said, sub, subs};
use super::collect::{Net, Service, before, encode, norm, person, same_person};
use super::marc21::{Record, answer, name, part, quoted, tidy};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

const SRU: &str = "https://catalogo.bne.es/view/sru/34BNE_INST";
/// The most records the service gives in one answer.
const MOST: usize = 50;

fn sru_url(query: &str) -> String {
    format!("{SRU}?version=1.2&operation=searchRetrieve&recordSchema=marcxml&maximumRecords={MOST}&query={}", encode(query))
}

/// The one question of a book. The service takes groups put together by "or", and nothing else
/// inside a group than "and": each title is asked with each name.
fn question(titles: &[String], authors: &[String], isbns: &[String]) -> Option<String> {
    let mut groups: Vec<String> = isbns.iter().take(2).flat_map(|isbn| both_lengths(isbn)).map(|isbn| format!("(alma.isbn={})", quoted(&isbn))).collect();
    let by = authors.first().map(|author| filed_under(author)).unwrap_or_default();
    for title in titles.iter().take(3).map(|title| quoted(&before(title, &[':', '(']))).filter(|title| !title.is_empty()) {
        let asked = |by: &str| format!("(alma.title==\"{title}\"{by} and alma.language=spa and alma.mms_material_type=BK)");
        if by.is_empty() {
            groups.push(asked(""));
        }
        groups.extend(by.iter().map(|name| asked(&format!(" and alma.creator=\"{name}\""))));
    }
    (!groups.is_empty()).then(|| format!("{} sortBy alma.main_pub_date/sort.ascending", groups.join(" or ")))
}

/// The names a person may be filed under: the last one, and the first of two family names. "Eva
/// García Sáenz de Urturi" is "García Sáenz, Eva" there, and no "Urturi" finds her.
fn filed_under(author: &str) -> Vec<String> {
    let names: Vec<&str> = author.split_whitespace().collect();
    let mut out: Vec<String> = names.last().map(|last| quoted(last)).into_iter().collect();
    if let [_, second, .., _] = names.as_slice()
        && second.chars().count() > 3
        && !second.contains('.')
    {
        out.push(quoted(second));
    }
    out.retain(|name| !name.is_empty());
    out
}

// ---------------------------------------------------------------- A record

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("regex")
}

/// "1", "v. 1", "[1]", "Volumen 1", "vol. II" → the number. "5017/1" and "1-4" are none, nor is a
/// number of four figures.
fn figure(text: &str) -> Option<String> {
    static FIGURE: LazyLock<Regex> = LazyLock::new(|| regex(r"\b\d{1,3}(?:[.,]\d{1,2})?\b"));
    static SEVERAL: LazyLock<Regex> = LazyLock::new(|| regex(r"\d\s*[-–/+&]\s*\d"));
    static ROMAN: LazyLock<Regex> = LazyLock::new(|| regex(r"^\W*(?:(?i:v|vol|volumen|libro|parte|tomo|n|nº|núm)\b\.?\s*)?([IVX]+)\W*$"));
    if SEVERAL.is_match(text) {
        return None;
    }
    let figure = FIGURE.find(text).map(|m| m.as_str().replace(',', "."));
    figure.or_else(|| super::collect::part_number(&format!("vol {}", &ROMAN.captures(text)?[1])).map(|n| n.to_string()))
}

/// "Primera", "Segundo"… → the number.
fn ordinal(word: &str) -> Option<usize> {
    const ORDINALS: [&str; 10] = ["primer", "segund", "tercer", "cuart", "quint", "sext", "séptim", "octav", "noven", "décim"];
    let word = word.to_lowercase();
    ORDINALS.iter().position(|root| word.strip_prefix(root).is_some_and(|end| matches!(end, "" | "o" | "a"))).map(|at| at + 1)
}

/// The series a note names, its number, and whether the note says that it is a series.
fn noted(note: &str) -> Option<(String, String, bool)> {
    const NTH: &str = r"(?:primer|segund|tercer|cuart|quint|sext|séptim|octav|noven|décim)[oa]?";
    // ("Primera entrega de la trilogía del Baztán"--Solapa)
    static PART_OF: LazyLock<Regex> = LazyLock::new(|| regex(&format!(r"(?i)^({NTH})\s+(?:parte|entrega|volumen|libro|novela|título|tomo)\s+de\s+la\s+((?:trilogía|tetralogía|serie|saga)\s+\S.*)$")));
    // ("Trilogía del Baztán, 1", "Trilogía de los tres cuerpos. Volumen I")
    static NUMBERED: LazyLock<Regex> = LazyLock::new(|| regex(r"^([^:]*?\p{L})[.,]?\s+(?:(?i:volumen|vol\.|libro|parte|nº)\s*)?(\d{1,2}|[IVX]+)$"));
    // ("Crónica del asesino de Reyes. Primer día")
    static NTH_OF: LazyLock<Regex> = LazyLock::new(|| regex(&format!(r"^([^:]*?\p{{L}})[.,:]\s+((?i:{NTH}))\s+\p{{L}}+$")));
    static SERIES: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)^(?:trilogía|tetralogía|saga|serie)\s"));
    static NO_NAME: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)^(?:libro|volumen|parte|tomo|año|premio|en el|es |título|edición|reimp)"));
    let said = note.split("--").next()?;
    let said = said.trim().trim_matches(['"', '“', '”', '«', '»', '.']).trim();
    if let Some(found) = PART_OF.captures(said) {
        let mut letters = found[2].chars();
        let name = letters.next()?.to_uppercase().chain(letters).collect();
        return Some((name, ordinal(&found[1])?.to_string(), true));
    }
    let (name, number) = match NUMBERED.captures(said) {
        Some(found) => (found[1].to_string(), figure(&found[2])?),
        None => NTH_OF.captures(said).and_then(|found| Some((found[1].to_string(), ordinal(&found[2])?.to_string())))?,
    };
    let sure = SERIES.is_match(&name);
    (!NO_NAME.is_match(&name)).then_some((name, number, sure))
}

/// A series' or a collection's name, without the publisher that tells two alike apart ("Millennium
/// (Ediciones Destino)"), nor the brackets of what is not printed ("[Harry Potter]").
fn called(field: &Field, code: char) -> Option<String> {
    static HOUSE: LazyLock<Regex> = LazyLock::new(|| regex(r"\s*\([^()]*(?:\([^()]*\))?[^()]*\)\s*\.?$"));
    let written = tidy(sub(field, code)?);
    let plain = HOUSE.replace(&written, "");
    let plain = plain.trim_matches(['[', ']', '.', ' ']);
    (!plain.is_empty()).then(|| plain.to_string())
}

/// A record read into the facts Armarius uses, in the shape of the BnF's; None without a title.
fn read(record: &Record) -> Option<Value> {
    static ADAPTED: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)^(?:novelización|adaptación|basad[oa]|versión)"));
    static ORIGINAL: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)^(?:título original|traducción de)\s*:\s*(\S.*)$"));
    static SPANISH: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)^(?:español|castellano)"));
    // the ebooks' records made from what the publishers send: "La nena (La novia gitana 3)"
    static BESIDE: LazyLock<Regex> = LazyLock::new(|| regex(r"^(.+?)\s*\(([^()]*\p{L})\s+(\d{1,2})\)$"));
    static EDITION: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)\s*\((?:nueva )?edición[^()]*\)$"));
    static GUESSED: LazyLock<Regex> = LazyLock::new(|| regex(r"\?|\bca\.|\bentre\b|\bhacia\b"));

    let head = record.first("245")?;
    let printed = sub(head, 'a')?;
    // several works in one volume ("El guardián invisible ;", "Legado en los huesos ; …")
    let several = printed.trim_end().ends_with(';');
    let mut title = EDITION.replace(&tidy(printed), "").to_string();
    let does = |f: &Field, role: &str| subs(f, '4').any(|r| r == role);
    let writers = record.all("100").filter(|f| sub(f, '4').is_none() || does(f, "aut")).chain(record.all("700").filter(|f| sub(f, 't').is_none() && does(f, "aut")));
    let authors: Vec<String> = writers.filter_map(name).collect();

    let coded = record.control("008").unwrap_or("");
    let uniform = record.first("240");
    let from = record.first("041").and_then(|f| sub(f, 'h'));
    let translated = from.map_or_else(|| uniform.and_then(|f| sub(f, 'l')).is_some_and(|l| SPANISH.is_match(l)), |from| from != "spa");
    let translators: Vec<String> = record.all("700").filter(|f| translated && does(f, "trl")).filter_map(name).collect();
    let notes = || record.all("500").chain(record.all("594")).filter_map(|f| sub(f, 'a'));
    let original = uniform
        .and_then(|f| sub(f, 'a'))
        .map(tidy)
        .or_else(|| notes().find_map(|note| Some(tidy(&ORIGINAL.captures(note)?[1]))))
        .map(|t| t.trim_end_matches('.').to_string())
        .filter(|t| translated && norm(t) != norm(&title));

    // what is filed under no one's name is a collection
    let filed: Vec<String> = record.all("440").chain(record.all("830")).filter_map(|f| called(f, 'a')).collect();
    let is_filed = |name: &str| filed.iter().any(|one| bare(one) == bare(name));
    let own: Vec<(String, Option<String>)> = record.all("800").filter_map(|f| Some((called(f, 't')?, sub(f, 'v').and_then(figure)))).filter(|(name, _)| is_series(name, &authors)).collect();
    let mut series: Vec<Value> = Vec::new();
    let mut say = |name: String, number: Option<String>, sure: bool| {
        if is_series(&name, &authors) && !is_filed(&name) {
            series.push(json!({ "name": name, "number": number, "sure": sure }));
        }
    };
    if let Some((within, number)) = part(head, figure) {
        say(std::mem::replace(&mut title, within), number, true);
    } else if let Some(found) = BESIDE.captures(&title.clone()) {
        title = found[1].to_string();
        say(found[2].to_string(), Some(found[3].to_string()), true);
    }
    for (traced, line) in record.marked("490", '1') {
        let Some(name) = called(line, 'a') else { continue };
        let volume = sub(line, 'v').unwrap_or("");
        // (Penguin Random House's own records number a series so, and no collection)
        let sure = traced && !own.is_empty() || volume.starts_with("Volumen ") && figure(volume).is_some();
        let number = figure(volume).or_else(|| if traced { own.iter().find_map(|(_, number)| number.clone()) } else { None });
        say(name, number, sure);
    }
    if !translated {
        for (name, number) in own {
            say(name, number, true);
        }
        for whole in record.all("700").filter(|f| sub(f, 'i').is_some_and(|how| how.starts_with("Contenida en"))) {
            if name(whole).is_some_and(|by| authors.iter().any(|a| same_author(a, &by)))
                && let Some(called) = called(whole, 't')
            {
                say(called, None, true);
            }
        }
    }
    for (name, number, sure) in notes().filter_map(noted) {
        say(name, Some(number), sure);
    }

    let adapted = record.all("700").any(|f| sub(f, 'i').is_some_and(|how| ADAPTED.is_match(how)));
    let excerpt = uniform.is_some_and(|f| sub(f, 'k').is_some());
    let content: Vec<String> = record.all("336").flat_map(|f| subs(f, 'a')).map(str::to_lowercase).collect();
    let dated = |f: &Field| sub(f, 'c').is_some_and(|date| GUESSED.is_match(date));
    let imprints = || record.all("260").chain(record.all("264"));
    let known = coded.get(6..7).is_some_and(|kind| !matches!(kind, "q" | "n" | "b" | "|")) && !imprints().any(dated);
    Some(json!({
        "id": record.control("001"),
        "title": title,
        "subtitle": sub(head, 'b').map(tidy),
        // printed or electronic text: not a recording, a film, nor a comic drawn from the book
        "text": record.leader.get(6..8) == Some("am") && !several && !adapted && !excerpt && (content.is_empty() || content.iter().any(|c| c.contains("texto"))),
        "isbns": isbns(record.all("020")),
        "authors": authors,
        "translators": translators,
        "translated": translated,
        "year": coded.get(7..11).filter(|y| known && y.chars().all(|c| c.is_ascii_digit())),
        "publisher": imprints().find_map(|f| sub(f, 'b')).map(|house| tidy(house).trim_matches(['[', ']']).to_string()),
        "language": coded.get(35..38),
        // (some records of ebooks write it whole: "Inglés")
        "original_language": from.filter(|from| from.len() == 3),
        "original_titles": original.into_iter().collect::<Vec<_>>(),
        "series": series,
        "collections": record.all("490").filter_map(|f| called(f, 'a')).chain(filed.iter().cloned()).collect::<Vec<_>>(),
        "filed": filed,
        "summary": null,
    }))
}

// ---------------------------------------------------------------- The book

/// The same person, or one whose second family name is left out by one of the two: "Laura Gallego"
/// is "Laura Gallego García".
fn same_author(ours: &str, theirs: &str) -> bool {
    let (o, t) = (person(ours), person(theirs));
    if same_person(ours, theirs) || (o.len() == 1 && o == t) {
        return true;
    }
    let ([first, family @ ..], [their_first, their_family @ ..]) = (o.as_slice(), t.as_slice()) else { return false };
    let shorter = family.len().min(their_family.len());
    first == their_first && shorter > 0 && family[..shorter] == their_family[..shorter] && family[shorter - 1].len() > 1
}

/// A text's words, without capitals nor accents: "Millennium" and "Memorias de Idhun" are written
/// both ways.
fn words(text: &str) -> Vec<String> {
    let plain: String = text.nfkd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase().replace('&', " y ");
    plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// A series' or a collection's name without what editions put around it: "Serie Harry Potter",
/// "Trilogía del Baztán", "Colección austral".
fn bare(name: &str) -> String {
    let all = words(name);
    let mut kept = &all[..];
    let mut drop = |these: &[&str]| {
        if kept.len() > 1 && these.contains(&kept[0].as_str()) {
            kept = &kept[1..];
        }
    };
    drop(&["el", "la", "los", "las"]);
    drop(&["coleccion", "trilogia", "tetralogia", "serie", "saga", "ciclo"]);
    drop(&["de", "del"]);
    drop(&["el", "la", "los", "las"]);
    kept.join(" ")
}

/// Whether a name may be a series': not an author's works put together ("Biblioteca Isabel
/// Allende", "Obras completas"), nor a prize, nor a collection that says it is one.
fn is_series(name: &str, authors: &[String]) -> bool {
    let all = words(name);
    let Some(first) = all.first() else { return false };
    let theirs = |word: &String| authors.iter().filter_map(|a| words(a).pop()).any(|last| last == *word);
    !matches!(first.as_str(), "biblioteca" | "coleccion" | "premio" | "obra" | "obras" | "novelas" | "cuentos" | "narrativa") && !all.iter().any(theirs)
}

/// Whether two publishers are two: "Destino" and "Ediciones Destino" are one.
fn other_house(one: &str, other: &str) -> bool {
    let own = |house: &str| words(house).into_iter().filter(|w| w.len() > 1 && !matches!(w.as_str(), "editorial" | "ediciones" | "editores" | "grupo" | "de")).collect::<Vec<_>>();
    let (one, other) = (own(one), own(other));
    !one.is_empty() && !other.is_empty() && !one.iter().any(|word| other.contains(word))
}

/// The answer: the editions, and the series and the original title they agree on.
fn weighed(mut editions: Vec<Value>) -> Value {
    struct Said {
        name: String,
        number: Option<String>,
        house: String,
        sure: bool,
        mine: bool,
    }
    let text = |value: &Value| value.as_str().unwrap_or("").to_string();
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let filed: Vec<String> = editions.iter().flat_map(|e| list(&e["filed"])).map(|name| bare(&text(&name))).collect();
    let mut all: Vec<Said> = Vec::new();
    for edition in &editions {
        for one in list(&edition["series"]) {
            let said = Said {
                name: text(&one["name"]),
                number: one["number"].as_str().map(str::to_string),
                house: text(&edition["publisher"]),
                sure: one["sure"] == json!(true),
                mine: edition["mine"] == json!(true),
            };
            // a series that has the book's own title is one when the book is numbered in it
            if words(&said.name) != words(&text(&edition["title"])) || (said.sure && said.number.is_some()) {
                all.push(said);
            }
        }
    }
    let sure: Vec<String> = all.iter().filter(|said| said.sure).map(|said| bare(&said.name)).collect();
    let believed = |said: &Said| {
        let key = bare(&said.name);
        // (a number of three figures is a collection's)
        sure.contains(&key)
            || !filed.contains(&key)
                && said.number.as_ref().is_some_and(|n| n.split('.').next().is_some_and(|whole| whole.len() < 3))
                && all.iter().any(|other| bare(&other.name) == key && other.number == said.number && other_house(&said.house, &other.house))
    };
    let kept: Vec<&Said> = all.iter().filter(|said| believed(said)).collect();
    // the series of the user's own edition, else the one most give; then its name as most write it
    let most = most_said(kept.iter().filter(|said| said.mine).map(|said| said.name.as_str()), bare).or_else(|| most_said(kept.iter().map(|said| said.name.as_str()), bare)).map(|(name, _)| bare(name));
    let series = most.and_then(|key| {
        let same: Vec<&&Said> = kept.iter().filter(|said| bare(&said.name) == key).collect();
        let number = most_said(same.iter().filter_map(|said| said.number.as_deref()), str::to_string).map(|(n, _)| n);
        let name = most_said(same.iter().map(|said| said.name.as_str()), |name| words(name).join(" "))?.0;
        Some(json!({ "name": name, "number": number }))
    });
    for edition in &mut editions {
        edition["series"] = series.iter().cloned().collect();
        if let Some(edition) = edition.as_object_mut() {
            edition.remove("filed");
        }
    }
    let originals: Vec<String> = editions.iter().flat_map(|e| list(&e["original_titles"])).map(|t| text(&t)).collect();
    let original = most_said(originals.iter().map(String::as_str), norm).map(|(title, _)| title.to_string());
    json!({ "series": series, "original_title": original, "editions": editions })
}

/// The editions of the book among the records of an answer.
fn chosen(records: Vec<Value>, titles: &[String], authors: &[String], isbns: &[String]) -> Vec<Value> {
    // a file's title often lacks its accents: a record's that differs by them alone is one of ours
    let mut titles = titles.to_vec();
    for record in &records {
        let theirs = record["title"].as_str().unwrap_or("");
        if !titles.iter().any(|t| t == theirs) && titles.iter().any(|t| words(&before(t, &[':', '('])) == words(theirs)) {
            titles.push(theirs.to_string());
        }
    }
    let known: Vec<String> = isbns.iter().flat_map(|isbn| both_lengths(isbn)).collect();
    let mut editions = Editions { titles: &titles, authors, isbns: &known, same_author, found: Vec::new() };
    let has_number = |record: &Value| record["isbns"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|i| known.iter().any(|k| k == i));
    editions.add(records.iter().filter(|record| has_number(record)).cloned().collect(), true);
    editions.add(records, false);
    editions.sorted()
}

/// The editions of the book in the catalogue, by its ISBNs, and by title and author, with the series
/// and the original title they agree on.
pub fn lookup(net: &Net, titles: &[String], authors: &[String], isbns: &[String]) -> Value {
    let titles = each_title(titles, &AFTER_SERIES);
    let Some(question) = question(&titles, authors, isbns) else { return json!({ "error": "nothing to ask" }) };
    let records = match net.get_soon(Service::Bne, &sru_url(&question)).and_then(|bytes| answer(&String::from_utf8_lossy(&bytes), read)) {
        Ok((_, records)) => records,
        Err(e) => return json!({ "error": e }),
    };
    let editions = chosen(records, &titles, authors, isbns);
    if editions.is_empty() {
        return json!({ "error": "no matching record" });
    }
    weighed(editions)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record as the service writes one: its leader's kind ("am"), its field 008 from the seventh
    /// sign on ("s2008"), and its fields ("490+ $a… $v…": a "+" for a first mark of 1, a "$" before
    /// each subfield).
    fn record(kind: &str, coded: &str, fields: &[(&str, &str)]) -> String {
        let fields: String = fields
            .iter()
            .map(|(tag, text)| {
                let subfields: String =
                    text.split('$').filter(|s| !s.is_empty()).map(|s| format!("<subfield code=\"{}\">{}</subfield>", &s[..1], s[1..].replace('&', "&amp;").replace('<', "&lt;"))).collect();
                format!("<datafield ind1=\"{}\" ind2=\" \" tag=\"{}\">{subfields}</datafield>\n", if tag.ends_with('+') { '1' } else { '0' }, tag.trim_end_matches('+'))
            })
            .collect();
        let id = fields.bytes().fold(kind.len(), |sum, b| sum.wrapping_mul(31).wrapping_add(b.into()));
        format!(
            "<record><recordSchema>marcxml</recordSchema><recordData><record xmlns=\"http://www.loc.gov/MARC21/slim\"><leader>01651n{kind} a2200421 c 4500</leader>\
             <controlfield tag=\"001\">{id}</controlfield><controlfield tag=\"008\">130124{coded:<9}sp     | |||| 00. 1 spa^^</controlfield>\n{fields}</record></recordData></record>"
        )
    }

    fn sent(records: &[String]) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?><searchRetrieveResponse xmlns=\"http://www.loc.gov/zing/srw/\"><version>1.2</version><numberOfRecords>{}</numberOfRecords><records>{}</records></searchRetrieveResponse>",
            records.len(),
            records.concat()
        )
    }

    fn all(records: &[String]) -> Vec<Value> {
        answer(&sent(records), read).unwrap().1
    }

    /// What a book's records say of it.
    fn of(title: &str, author: &str, isbns: &[&str], records: &[String]) -> Value {
        let isbns: Vec<String> = isbns.iter().map(|i| i.to_string()).collect();
        weighed(chosen(all(records), &each_title(&[title.to_string()], &AFTER_SERIES), &[author.to_string()], &isbns))
    }

    // The records below are the catalogue's, as it gave them on 2026-12-30, shortened.

    fn thrones(year: &str, house: &str, more: &[(&str, &str)]) -> String {
        let imprint = format!("$b{house}$c{year}");
        let head: [(&str, &str); 5] = [
            ("041+", "$aspa$heng"),
            ("100+", "$aMartin, George R. R.$d1948-"),
            ("240+", "$aA game of thrones$lEspañol"),
            ("245+", "$aJuego de tronos$cGeorge R.R. Martin ; [traducción del inglés, Cristina Macía]"),
            ("260", &imprint),
        ];
        record("am", &format!("s{year}"), &[&head[..], more].concat())
    }

    fn baztan(year: &str, more: &[(&str, &str)]) -> String {
        let head = [("100+", "$aRedondo, Dolores$d1969-$eautor$4aut"), ("240+", "$aEl guardián invisible"), ("245+", "$aEl guardián invisible$cDolores Redondo"), ("264", "$bBooket")];
        record("am", &format!("s{year}"), &[&head[..], more].concat())
    }

    #[test]
    fn reads_a_record() {
        let gigamesh = thrones(
            "2012",
            "Gigamesh",
            &[
                ("020", "$a978-84-96208-92-6"),
                ("336", "$aTexto (visual)$2isbdcontent"),
                ("490+", "$aCanción de hielo y fuego$v1"),
                ("490", "$aGigamesh omniun$v1"),
                ("700+", "$aMacía, Cristina$4trl"),
                ("800+", "$aMartin, George R. R.$tSong of ice and fire$lEspañol (Ediciones Gigamesh)$v1"),
            ],
        );
        let r = &all(std::slice::from_ref(&gigamesh))[0];
        assert_eq!((&r["title"], &r["authors"], &r["isbns"]), (&json!("Juego de tronos"), &json!(["George R. R. Martin"]), &json!(["9788496208926"])));
        assert_eq!((&r["year"], &r["publisher"], &r["text"], &r["translated"]), (&json!("2012"), &json!("Gigamesh"), &json!(true), &json!(true)));
        assert_eq!((&r["original_titles"], &r["translators"], &r["original_language"]), (&json!(["A game of thrones"]), &json!(["Cristina Macía"]), &json!("eng")));
        // the series under its Spanish name, never under the first language's
        let found = of("Juego de tronos", "George R. R. Martin", &[], &[gigamesh]);
        assert_eq!((&found["series"], &found["original_title"]), (&json!({ "name": "Canción de hielo y fuego", "number": "1" }), &json!("A game of thrones")));
        // an answer without any, and what is no answer
        assert_eq!(answer(&sent(&[]), read).unwrap().0, 0);
        let refused = "<searchRetrieveResponse><diagnostics><message>Invalid query</message></diagnostics></searchRetrieveResponse>";
        assert!(answer(refused, read).is_err() && answer("busy", read).is_err() && answer("", read).is_err());
    }

    #[test]
    fn the_series_of_a_book_written_in_spanish_and_the_number_of_its_notes() {
        let within = ("700+", "$iContenida en (obra)$aRedondo, Dolores$d1969-$tTrilogía del Baztán");
        let shelf = [
            baztan("2013", &[("490", "$aColección Áncora y delfín$vvolumen 1250"), ("500", "$aPrimera parte de la trilogía del Baztán"), within]),
            baztan("2016", &[("490", "$aCrimen y misterio$v26"), ("500", "$a\"Trilogía del Baztán 1\"--Cubierta"), ("500", "$aEn la portada: Destino"), within]),
        ];
        let found = of("El guardian invisible", "Dolores Redondo", &[], &shelf);
        // (and a title without its accents is the book's)
        assert_eq!(found["series"], json!({ "name": "Trilogía del Baztán", "number": "1" }));
        assert_eq!((&found["editions"][0]["year"], &found["original_title"]), (&json!("2013"), &Value::Null));
        // the work it was drawn from is no series, and a comic is not the book
        let comic = baztan("2014", &[("700+", "$iNovelización gráfica de (obra)$aRedondo, Dolores$tEl guardián invisible")]);
        assert_eq!(all(&[comic])[0]["text"], false);
    }

    #[test]
    fn a_note_says_a_series_and_a_number() {
        let is = |note: &str, name: &str, number: &str, sure: bool| assert_eq!(noted(note), Some((name.into(), number.into(), sure)), "{note}");
        is("\"Trilogía del Baztán, 1\"", "Trilogía del Baztán", "1", true);
        is("Trilogía del Baztán, 3\"--Solapa", "Trilogía del Baztán", "3", true);
        is("\"Primera entrega de la trilogía del Baztán\"--Solapa de la sobrecubierta", "Trilogía del Baztán", "1", true);
        is("\"Trilogía de los tres cuerpos. Volumen I\"", "Trilogía de los tres cuerpos", "1", true);
        is("\"Primer volumen de la Trilogía de los Tres Cuerpos\"", "Trilogía de los Tres Cuerpos", "1", true);
        is("\"El señor de los anillos I\"--Anteportada", "El señor de los anillos", "1", false);
        is("\"Crónica del asesino de Reyes. Primer día\"", "Crónica del asesino de Reyes", "1", false);
        for other in [
            "\"Premio Nadal 2000\"",
            "En el lomo: 14",
            "En el lomo: Año 1",
            "\"Libro 1\"",
            "Reimp. de la 1ª ed., 1979",
            "Índice",
            "Publicada como volumen 1 de una saga sin título",
            "\"Olmedo clásico, 2011\"",
            "",
        ] {
            assert_eq!(noted(other), None, "{other}");
        }
    }

    #[test]
    fn a_number_is_read_out_of_what_is_around_it() {
        for (said, number) in [("1", "1"), ("v. 1", "1"), ("l. 2.", "2"), ("[1]", "1"), ("Volumen 3", "3"), ("I", "1"), ("vol. IV", "4"), ("2,5", "2.5")] {
            assert_eq!(figure(said).as_deref(), Some(number), "{said}");
        }
        for said in ["5017/1", "1-4", "2196", "volumen 1250", "Volumen", ""] {
            assert_eq!(figure(said), None, "{said}");
        }
    }

    fn solitude(year: &str, house: &str, line: &str) -> String {
        let fields = [("100+", "$aGarcía Márquez, Gabriel$d1927-2014"), ("240+", "$aCien años de soledad"), ("245+", "$aCien años de soledad"), ("260", &*format!("$b{house}$c{year}")), ("490", line)];
        record("am", &format!("s{year}"), &fields)
    }

    #[test]
    fn a_publisher_s_collection_is_no_series() {
        let shelf = [
            solitude("1967", "Editorial Sudamericana", "$aColección Grandes novelas$v1"),
            solitude("1982", "Espasa Calpe", "$aSelecciones Austral$v100"),
            solitude("1983", "Espasa-Calpe", "$aSelecciones Austral$v100"),
            solitude("1987", "Cátedra", "$aLetras hispánicas$v215"),
            solitude("1991", "Ediciones Cátedra", "$aLetras hispánicas$v215"),
            solitude("2003", "Debolsillo", "$aBiblioteca Gabriel García Márquez$v1"),
            solitude("2004", "Plaza & Janés", "$aBiblioteca Gabriel García Márquez$v1"),
        ];
        let found = of("Cien años de soledad", "Gabriel García Márquez", &[], &shelf);
        assert_eq!(found["series"], Value::Null);
        assert!(found["editions"].as_array().unwrap().iter().all(|e| e["series"] == json!([]) && e.get("filed").is_none()));
        assert_eq!((&found["editions"][0]["year"], &found["editions"][0]["translated"]), (&json!("1967"), &json!(false)));
    }

    #[test]
    fn a_collection_of_two_houses_is_known_by_its_file() {
        let nada = |house: &str, more: &[(&str, &str)]| {
            let imprint = format!("$b{house}$c2006");
            let head = [("100+", "$aLaforet, Carmen$d1921-2004"), ("245", "$aNada$cCarmen Laforet"), ("260", imprint.as_str()), ("490+", "$aAustral$v572")];
            record("am", "s2006", &[&head[..], more].concat())
        };
        let filed = ("830", "$aColección austral (1987)$v572");
        let of_them = |more: &[(&str, &str)]| of("Nada", "Carmen Laforet", &[], &[nada("Espasa Calpe", more), nada("Destino", more)])["series"].clone();
        assert_eq!(of_them(&[filed]), Value::Null);
        // nor is a number of three figures a volume's, when nothing else says so
        assert_eq!(of_them(&[]), Value::Null);
    }

    #[test]
    fn a_name_two_publishers_give_with_one_number_is_a_series() {
        let one = thrones("2023", "Plaza & Janés", &[("490", "$aCanción de hielo y fuego$vI"), ("490", "$aÉxitos$v3")]);
        let two = thrones("2025", "Debolsillo", &[("490", "$aCanción de Hielo y Fuego$v1"), ("490", "$aBestseller$v3")]);
        assert_eq!(of("Juego de tronos", "George R. R. Martin", &[], std::slice::from_ref(&one))["series"], Value::Null);
        assert_eq!(of("Juego de tronos", "George R. R. Martin", &[], &[one, two])["series"], json!({ "name": "Canción de hielo y fuego", "number": "1" }));
        assert!(other_house("Plaza & Janés", "Debolsillo") && !other_house("Destino,", "Ediciones Destino") && !other_house("", "Destino"));
        // unless one of them files it under no one's name
        let filed = |year: &str, house: &str| thrones(year, house, &[("490+", "$aFantasy$v23"), ("830", "$aFantasy (Ediciones Martínez Roca)$v23")]);
        assert_eq!(of("Juego de tronos", "George R. R. Martin", &[], &[filed("1989", "Martínez Roca"), filed("1990", "Altaya")])["series"], Value::Null);
    }

    #[test]
    fn the_publishers_own_records_of_ebooks() {
        let ebook = |title: &str, number: &str| {
            let (head, line) = (format!("$a{title}"), format!("$aLa novia gitana$vVolumen {number}"));
            record("am", "s2020", &[("100+", "$aMola, Carmen$d1972-$4aut"), ("245", &head), ("264", "$bALFAGUARA,$c2020"), ("490", &line), ("490", "$aAlfaguara Negra")])
        };
        let third = of("La Nena", "Carmen Mola", &[], &[ebook("La Nena (La novia gitana 3)", "3")]);
        assert_eq!((&third["editions"][0]["title"], &third["series"]), (&json!("La Nena"), &json!({ "name": "La novia gitana", "number": "3" })));
        // the first book gave its name to the series
        let first = of("La novia gitana", "Carmen Mola", &[], &[ebook("La novia gitana (La novia gitana 1)", "1")]);
        assert_eq!(first["series"], json!({ "name": "La novia gitana", "number": "1" }));
        assert_eq!(all(&[ebook("La novia gitana (edición ilustrada)", "1")])[0]["title"], "La novia gitana");
    }

    #[test]
    fn a_person_with_two_family_names() {
        assert!(same_author("Laura Gallego", "Laura Gallego García") && same_author("Eva García Sáenz de Urturi", "Eva García Sáenz") && same_author("J. K. Rowling", "J.K. Rowling"));
        assert!(!same_author("Laura Gallego García", "Laura Restrepo García") && !same_author("George R. R. Martin", "George Martin") && !same_author("Brian Herbert", "Frank Herbert"));
        assert_eq!(filed_under("Eva García Sáenz de Urturi"), ["Urturi", "García"]);
        assert_eq!((filed_under("J. K. Rowling"), filed_under("George R. R. Martin"), filed_under("Homero")), (vec!["Rowling".into()], vec!["Martin".into()], vec!["Homero".to_string()]));
    }

    #[test]
    fn several_books_in_one_volume_are_not_the_book_nor_a_guessed_year_its_date() {
        let two = record("am", "s1983", &[("100+", "$aRulfo, Juan"), ("245", "$aPedro Páramo ;$bEl llano en llamas")]);
        assert_eq!(all(&[two])[0]["text"], false);
        let film = record("gm", "s2017", &[("245", "$aEl guardián invisible")]);
        assert_eq!(all(&[film])[0]["text"], false);
        for (coded, printed, known) in [("s1955", "1955", Some("1955")), ("s1955", "[1955?]", None), ("s1980", "[ca. 1980]", None), ("q1950", "1950", None), ("r20252018", "[2025]", Some("2025"))] {
            let imprint = format!("$bFondo de Cultura Económica$c{printed}");
            assert_eq!(all(&[record("am", coded, &[("245", "$aPedro Páramo"), ("260", &imprint)])])[0]["year"].as_str(), known, "{printed}");
        }
    }

    #[test]
    fn one_question_holds_all() {
        let asked = |title: &str, authors: &[&str], isbns: &[&str]| {
            let own = |list: &[&str]| list.iter().map(|one| one.to_string()).collect::<Vec<_>>();
            question(&[title.to_string()], &own(authors), &own(isbns))
        };
        let end = "and alma.language=spa and alma.mms_material_type=BK)";
        assert_eq!(
            asked("Rayuela: \"novela\"", &["Julio Cortázar"], &["9788423341986"]).unwrap(),
            format!("(alma.isbn=9788423341986) or (alma.isbn=8423341984) or (alma.title==\"Rayuela\" and alma.creator=\"Cortázar\" {end} sortBy alma.main_pub_date/sort.ascending")
        );
        assert_eq!(
            asked("Cien años de soledad", &["Gabriel García Márquez"], &[]).unwrap(),
            format!(
                "(alma.title==\"Cien años de soledad\" and alma.creator=\"Márquez\" {end} or (alma.title==\"Cien años de soledad\" and alma.creator=\"García\" {end} sortBy alma.main_pub_date/sort.ascending"
            )
        );
        assert_eq!(asked("Lazarillo de Tormes", &[], &[]).unwrap(), format!("(alma.title==\"Lazarillo de Tormes\" {end} sortBy alma.main_pub_date/sort.ascending"));
        assert_eq!(asked("", &["Julio Cortázar"], &[]), None);
        assert!(sru_url("a b").starts_with("https://") && sru_url("a b").ends_with("&query=a%20b"));
    }
}
