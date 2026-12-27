//! The catalogue of the Bibliothèque nationale de France, asked about books in French.
//!
//! Its SRU service is free, open and needs no key (<https://api.bnf.fr>). Every book published in
//! France is in it by legal deposit, translations included, each edition with its own record:
//! the title as printed, the authors and the translator, the publisher and the year, the series
//! the way the French edition names it ("Les annales du Disque-monde ; 4"), the original title of
//! a translation ("Mort"), and often the publisher's summary. Records come in UNIMARC, read here.

use super::collect::{Net, Service, before, norm, same_person};
use serde_json::{Value, json};

const SRU: &str = "https://catalogue.bnf.fr/api/SRU";

/// A CQL string: quotes and backslashes taken out.
fn cql(text: &str) -> String {
    text.replace(['\\', '"'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sru_url(query: &str) -> String {
    let encode = |s: &str| -> String {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
                other => format!("%{other:02X}"),
            })
            .collect()
    };
    format!("{SRU}?version=1.2&operation=searchRetrieve&recordSchema=unimarcxchange&maximumRecords=20&query={}", encode(query))
}

/// A UNIMARC field: its subfields in order.
type Field = Vec<(char, String)>;

fn sub(field: &Field, code: char) -> Option<&str> {
    field.iter().find(|(c, _)| *c == code).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty())
}

fn subs(field: &Field, code: char) -> impl Iterator<Item = &str> {
    field.iter().filter(move |(c, _)| *c == code).map(|(_, v)| v.as_str())
}

/// "Pratchett" + "Terry" → "Terry Pratchett".
fn name(field: &Field) -> Option<String> {
    let last = sub(field, 'a')?;
    Some(match sub(field, 'b') {
        Some(first) => format!("{first} {last}"),
        None => last.to_string(),
    })
}

/// A series name as the catalogue writes it, cleaned: no final full stop, and the capital that
/// French typography gives the noun after a leading article ("Les Annales du Disque-monde").
pub fn series_name(raw: &str) -> String {
    let name = raw.trim().trim_end_matches(['.', ',', ';', ':']).trim().to_string();
    let mut words: Vec<String> = name.split(' ').map(str::to_string).collect();
    let capital = |w: &str| -> String {
        let mut chars = w.chars();
        chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
    };
    if let Some(first) = words.first().cloned() {
        words[0] = capital(&first);
        let low = first.to_lowercase();
        if ["le", "la", "les"].contains(&low.as_str()) && words.len() > 1 {
            words[1] = capital(&words[1]);
        } else if let Some(rest) = low.strip_prefix("l'").or_else(|| low.strip_prefix("l\u{2019}")).filter(|r| !r.is_empty()) {
            let apostrophe = &first[1..first.len() - rest.len()];
            words[0] = format!("L{apostrophe}{}", capital(&first[first.len() - rest.len()..]));
        }
    }
    words.join(" ")
}

/// The records of one answer, each read into the facts Armarius uses.
pub fn parse(xml: &str) -> Vec<Value> {
    let Ok(doc) = roxmltree::Document::parse(xml) else { return Vec::new() };
    let mut out = Vec::new();
    for record in doc.descendants().filter(|n| n.tag_name().name() == "record" && n.attribute("type") == Some("Bibliographic")) {
        let mut fields: Vec<(String, Field)> = Vec::new();
        for node in record.children().filter(|n| n.is_element()) {
            if node.tag_name().name() != "datafield" {
                continue;
            }
            let tag = node.attribute("tag").unwrap_or("").to_string();
            let field: Field =
                node.children().filter(|n| n.tag_name().name() == "subfield").filter_map(|n| Some((n.attribute("code")?.chars().next()?, n.text().unwrap_or("").trim().to_string()))).collect();
            fields.push((tag, field));
        }
        let all = |tag: &'static str| fields.iter().filter(move |(t, _)| t == tag).map(|(_, f)| f);
        let first = |tag: &'static str| all(tag).next();
        let Some(title) = first("200").and_then(|f| sub(f, 'a')) else { continue };
        let kind = first("200").and_then(|f| sub(f, 'b')).unwrap_or("");
        // printed or electronic text; not a recording, a game or a box of things
        let text = kind.is_empty() || kind.starts_with("Texte") || kind.contains("lectronique") || kind.contains("Internet");
        let mut isbns: Vec<String> = all("010")
            .filter_map(|f| sub(f, 'a'))
            .chain(all("073").filter_map(|f| sub(f, 'a')))
            .map(|i| i.chars().filter(|c| c.is_ascii_digit() || *c == 'X').collect::<String>())
            .filter(|i| i.len() == 10 || i.len() == 13)
            .collect();
        isbns.dedup();
        // role codes: 070 author, 730 translator, 440 illustrator (UNIMARC relator codes)
        let people = |roles: &[&str], tags: &[&'static str]| -> Vec<String> {
            tags.iter()
                .flat_map(|t| all(t))
                .filter(|f| {
                    let r: Vec<&str> = subs(f, '4').collect();
                    roles.iter().any(|x| r.contains(x)) || (roles.contains(&"070") && r.is_empty())
                })
                .filter_map(name)
                .collect()
        };
        let authors = people(&["070"], &["700", "701"]);
        let translators = people(&["730"], &["700", "701", "702"]);
        let year = first("100").and_then(|f| sub(f, 'a')).and_then(|a| a.get(9..13)).filter(|y| y.chars().all(|c| c.is_ascii_digit())).map(str::to_string);
        let publisher = all("214").chain(all("210")).find_map(|f| sub(f, 'c')).map(str::to_string);
        let series: Vec<Value> = all("461").filter_map(|f| sub(f, 't').map(|t| json!({ "name": series_name(t), "number": sub(f, 'v') }))).collect();
        // publishers' collections ("Folio SF", "Pocket"): not series, but they say the genre
        let collections: Vec<String> =
            all("410").filter_map(|f| sub(f, 't')).chain(all("225").filter(|f| sub(f, 'v').is_none()).filter_map(|f| sub(f, 'a'))).map(|c| c.trim_end_matches('.').to_string()).collect();
        out.push(json!({
            "ark": record.attribute("id"),
            "title": title,
            "subtitle": first("200").and_then(|f| sub(f, 'e')),
            "text": text,
            "isbns": isbns,
            "authors": authors,
            "translators": translators,
            "year": year,
            "publisher": publisher,
            "language": first("101").and_then(|f| sub(f, 'a')),
            "original_language": first("101").and_then(|f| sub(f, 'c')),
            "original_titles": all("454").filter_map(|f| sub(f, 't')).collect::<Vec<_>>(),
            "series": series,
            "collections": collections,
            "summary": first("330").and_then(|f| sub(f, 'a')),
        }));
    }
    out
}

/// The original titles of the translations that have these ISBNs, each with the ISBN it is of (as
/// the catalogue writes it, ten characters or thirteen). One question for all: a few at once, the
/// catalogue answering twenty records at most.
pub fn by_isbns(net: &Net, isbns: &[String]) -> Result<Vec<(String, String)>, String> {
    let query: Vec<String> = isbns.iter().map(|i| format!("bib.isbn all \"{}\"", cql(i))).collect();
    let bytes = net.get(Service::Bnf, &sru_url(&query.join(" or ")))?;
    let xml = String::from_utf8_lossy(&bytes);
    // (a page of excuses is no answer: those ISBNs are not known to have no original title)
    roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
    Ok(titles_by_isbn(&xml))
}

fn titles_by_isbn(xml: &str) -> Vec<(String, String)> {
    let texts = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect() };
    let mut out = Vec::new();
    for record in parse(xml) {
        for isbn in texts(&record["isbns"]) {
            out.extend(texts(&record["original_titles"]).into_iter().map(|title| (isbn.clone(), title)));
        }
    }
    out
}

/// The editions of the book in the catalogue: by its ISBNs, and by title and author (the other
/// editions give the first publication and the series when the book's own edition does not).
/// Only text, by one of the book's authors, under one of its titles: an ISBN that leads to
/// another title (an omnibus the file was taken from) is not the book. The edition with the very
/// ISBN of the book comes first ("mine"); the others follow from the oldest.
pub fn lookup(net: &Net, variants: &[String], authors: &[String], isbns: &[String]) -> Value {
    let by_author = |e: &Value| authors.is_empty() || e["authors"].as_array().is_some_and(|a| a.iter().filter_map(Value::as_str).any(|x| authors.iter().any(|ours| same_person(ours, x))));
    let same_title = |e: &Value| {
        let t = norm(e["title"].as_str().unwrap_or(""));
        variants.iter().any(|v| norm(v) == t || norm(&before(v, &[':', '('])) == t)
    };
    // the same title, or one held in ours ("Skyward 1 - Vers les étoiles" holds "Vers les étoiles")
    let related = |e: &Value| {
        let t = norm(e["title"].as_str().unwrap_or(""));
        t.chars().count() >= 3 && variants.iter().any(|v| norm(v).contains(&t))
    };
    let mut found: Vec<Value> = Vec::new();
    let mut asked = 0;
    // (how many records of the answer are the book's, counting those already known)
    let add = |records: Vec<Value>, by_isbn: bool, found: &mut Vec<Value>| -> usize {
        let mut ours = 0;
        for mut e in records.into_iter().filter(|e| e["text"] == json!(true) && by_author(e) && if by_isbn { related(e) } else { same_title(e) }) {
            ours += 1;
            if found.iter().any(|f| f["ark"] == e["ark"]) {
                continue;
            }
            let mine = e["isbns"].as_array().is_some_and(|ids| ids.iter().filter_map(Value::as_str).any(|i| isbns.iter().any(|known| known == i)));
            e["mine"] = json!(mine);
            found.push(e);
        }
        ours
    };
    let ask = |query: &str| -> Result<Vec<Value>, String> { net.get(Service::Bnf, &sru_url(query)).map(|bytes| parse(&String::from_utf8_lossy(&bytes))) };
    let isbn_query: Vec<String> = isbns.iter().take(4).map(|i| format!("bib.isbn all \"{}\"", cql(i))).collect();
    if !isbn_query.is_empty() {
        asked += 1;
        match ask(&isbn_query.join(" or ")) {
            Ok(records) => {
                add(records, true, &mut found);
            }
            Err(e) => return json!({ "error": e }),
        }
    }
    let last = authors.first().and_then(|a| a.split_whitespace().last()).unwrap_or("");
    for v in variants.iter().take(3) {
        let title = cql(&before(v, &[':', '(']));
        if title.is_empty() {
            continue;
        }
        let mut q = format!("bib.title all \"{title}\"");
        if !last.is_empty() {
            q.push_str(&format!(" and bib.author all \"{}\"", cql(last)));
        }
        asked += 1;
        match ask(&q) {
            Ok(records) => {
                if add(records, false, &mut found) > 0 {
                    break;
                }
            }
            Err(e) if found.is_empty() => return json!({ "error": e }),
            Err(_) => break,
        }
    }
    if found.is_empty() {
        return json!({ "error": "no matching record", "asked": asked });
    }
    found.sort_by_key(|e| (e["mine"] != json!(true), e["year"].as_str().unwrap_or("9999").to_string()));
    json!({ "editions": found })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"<?xml version="1.0" encoding="UTF-8"?><srw:searchRetrieveResponse xmlns:srw="http://www.loc.gov/zing/srw/"><srw:records>
<srw:record><srw:recordData><mxc:record xmlns:mxc="info:lc/xmlns/marcxchange-v2" format="UNIMARC" id="ark:/12148/cb36133018" type="Bibliographic">
<mxc:controlfield tag="001">FRBNF36133018</mxc:controlfield>
<mxc:datafield tag="010" ind1=" " ind2=" "><mxc:subfield code="a">2-266-08068-7</mxc:subfield><mxc:subfield code="b">br.</mxc:subfield></mxc:datafield>
<mxc:datafield tag="100" ind1=" " ind2=" "><mxc:subfield code="a">19990112d1998    m  y0frey50      ba</mxc:subfield></mxc:datafield>
<mxc:datafield tag="101" ind1="1" ind2=" "><mxc:subfield code="a">fre</mxc:subfield><mxc:subfield code="c">eng</mxc:subfield></mxc:datafield>
<mxc:datafield tag="200" ind1="1" ind2=" "><mxc:subfield code="a">Mortimer</mxc:subfield><mxc:subfield code="b">Texte imprimé</mxc:subfield><mxc:subfield code="f">Terry Pratchett</mxc:subfield></mxc:datafield>
<mxc:datafield tag="214" ind1=" " ind2="0"><mxc:subfield code="a">Paris</mxc:subfield><mxc:subfield code="c">Pocket</mxc:subfield><mxc:subfield code="d">DL 1998</mxc:subfield></mxc:datafield>
<mxc:datafield tag="225" ind1="2" ind2=" "><mxc:subfield code="a">Les annales du disque-monde.</mxc:subfield><mxc:subfield code="v">4</mxc:subfield></mxc:datafield>
<mxc:datafield tag="225" ind1="2" ind2=" "><mxc:subfield code="a">Pocket</mxc:subfield><mxc:subfield code="i">Science-fiction</mxc:subfield></mxc:datafield>
<mxc:datafield tag="330" ind1=" " ind2=" "><mxc:subfield code="a">La Mort prend un apprenti.</mxc:subfield></mxc:datafield>
<mxc:datafield tag="454" ind1=" " ind2="1"><mxc:subfield code="t">Mort</mxc:subfield></mxc:datafield>
<mxc:datafield tag="461" ind1=" " ind2="0"><mxc:subfield code="0">36133018</mxc:subfield><mxc:subfield code="t">Les annales du disque-monde.</mxc:subfield><mxc:subfield code="v">4</mxc:subfield></mxc:datafield>
<mxc:datafield tag="700" ind1=" " ind2="|"><mxc:subfield code="a">Pratchett</mxc:subfield><mxc:subfield code="b">Terry</mxc:subfield><mxc:subfield code="4">070</mxc:subfield></mxc:datafield>
<mxc:datafield tag="702" ind1=" " ind2="|"><mxc:subfield code="a">Couton</mxc:subfield><mxc:subfield code="b">Patrick</mxc:subfield><mxc:subfield code="4">730</mxc:subfield></mxc:datafield>
</mxc:record></srw:recordData></srw:record>
<srw:record><srw:recordData><mxc:record xmlns:mxc="info:lc/xmlns/marcxchange-v2" format="UNIMARC" id="ark:/12148/x" type="Bibliographic">
<mxc:datafield tag="200" ind1="1" ind2=" "><mxc:subfield code="a">La horde du contrevent</mxc:subfield><mxc:subfield code="b">Multimédia multisupport</mxc:subfield></mxc:datafield>
</mxc:record></srw:recordData></srw:record></srw:records></srw:searchRetrieveResponse>"#;

    #[test]
    fn reads_a_record() {
        let records = parse(ANSWER);
        assert_eq!(records.len(), 2);
        let r = &records[0];
        assert_eq!(r["title"], "Mortimer");
        assert_eq!(r["isbns"], json!(["2266080687"]));
        assert_eq!(r["year"], "1998");
        assert_eq!(r["publisher"], "Pocket");
        assert_eq!(r["authors"], json!(["Terry Pratchett"]));
        assert_eq!(r["translators"], json!(["Patrick Couton"]));
        assert_eq!(r["original_titles"], json!(["Mort"]));
        assert_eq!(r["original_language"], "eng");
        assert_eq!(r["series"], json!([{ "name": "Les Annales du disque-monde", "number": "4" }]));
        assert_eq!(r["collections"], json!(["Pocket"]));
        assert_eq!(r["summary"], "La Mort prend un apprenti.");
        assert_eq!(r["text"], true);
        assert_eq!(titles_by_isbn(ANSWER), [("2266080687".to_string(), "Mort".to_string())]);
        // a box with a recording is not the book
        assert_eq!(records[1]["text"], false);
    }

    #[test]
    fn writes_series_names_the_french_way() {
        assert_eq!(series_name("Les annales du Disque-monde."), "Les Annales du Disque-monde");
        assert_eq!(series_name("La quête d'Ewilan"), "La Quête d'Ewilan");
        assert_eq!(series_name("l'assassin royal"), "L'Assassin royal");
        assert_eq!(series_name("Skyward"), "Skyward");
        assert_eq!(series_name("Les Rois maudits"), "Les Rois maudits");
    }
}
