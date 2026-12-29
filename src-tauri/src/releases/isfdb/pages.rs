//! Reads ISFDB's own pages, for the tests alone: the rules of the list were made on pages ISFDB
//! answered, kept in `isfdb_pages`, and are still tried on them. Armarius asks for none (`file`).

use super::backup::{told, within};
use super::{Entry, Node, When};
use regex::Regex;
use std::sync::LazyLock;

macro_rules! re {
    ($pattern:expr) => {{
        static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).expect("regex"));
        &*RE
    }};
}

/// ISFDB says its pages are ISO-8859-1 but writes them in Windows-1252: 0x97 is a dash, 0x9C
/// an "œ" ("Trois sœurcières").
pub fn decode(bytes: &[u8]) -> String {
    const HIGH: [char; 32] =
        ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ'];
    bytes.iter().map(|&b| if (0x80..0xA0).contains(&b) { HIGH[(b - 0x80) as usize] } else { b as char }).collect()
}

/// The part of a page that lists series: an author page's "Fiction Series", or a series page
/// from its first heading.
fn series_part(html: &str) -> &str {
    if let Some(start) = html.find("<b>Fiction Series</b>") {
        let rest = &html[start..];
        // the next section ("Novels", "Collections"…) ends it
        let end = re!(r"\n<b>[A-Za-z ]+</b>\s*\n").find_at(rest, 1).map(|m| m.start()).unwrap_or(rest.len());
        return &rest[..end];
    }
    let Some(start) = re!(r#"<li>\s*(?:[\d.]+\s*)?(?:<div[^>]*>)?<a href="[^"]*pe\.cgi\?\d+""#).find(html).map(|m| m.start()) else {
        return "";
    };
    let end = html[start..].find(r#"<div id="bottom">"#).map(|e| start + e).unwrap_or(html.len());
    &html[start..end]
}

fn number(text: Option<regex::Match>) -> Option<f64> {
    text.and_then(|m| m.as_str().trim().parse::<f64>().ok()).filter(|n| n.is_finite() && *n >= 0.0)
}

fn when(text: &str) -> When {
    match text.trim() {
        "forthcoming" => When::Forthcoming,
        "unpublished" => When::Unpublished,
        year => year.parse::<i32>().ok().filter(|y| *y > 0 && *y < 8888).map(When::Year).unwrap_or(When::Unknown),
    }
}

/// The series of a page, as a tree: each with its titles in the page's order and its
/// sub-series. The page is read through its lists: a title at the level of a series belongs
/// to it, a title one level below to the title before (its other titles).
pub fn parse(html: &str) -> Vec<Node> {
    let text = series_part(html);
    // a name in another script comes with its reading in a tooltip ("三体系列 / Santi / …")
    let heading = re!(r#"(?s)^\s*([\d.]+)?\s*(?:<div[^>]*>)?<a href="[^"]*pe\.cgi\?(\d+)"[^>]*>(.*?)</a>"#);
    let title = re!(r#"(?s)^\s*([\d.]+)?\s*(?:<div[^>]*>)?<a class\s*=\s*"italic" href="[^"]*title\.cgi\?(\d+)"[^>]*>(.*?)</a>(.*)$"#);
    let other = re!(r#"(?s)^\s*<b>(Variant|Translation):</b>\s*(?:<div[^>]*>)?<a class\s*=\s*"italic" href="[^"]*title\.cgi\?\d+"[^>]*>(.*?)</a>(.*)$"#);
    let year = re!(r"\(<b>([^<]*)</b>\)");
    let kind = re!(r"\(<b>[^<]*</b>\)\s*<b>\[([^\]]+)\]</b>");
    let own_language = re!(r"(?s)^(?:\s*<sup.*?</div>)?\s*\[([A-Za-z ]+)\]\s*\(<b>");
    let person = re!(r#"ea\.cgi\?[^"]*"[^>]*>([^<]+)</a>"#);
    let language = re!(r"\[([A-Za-z ]+)\]\s*\(<b>");

    // series as they are read, with the series they belong to
    let mut nodes: Vec<(Option<Node>, Option<usize>)> = Vec::new();
    // the series still open, with the list depth of their titles
    let mut open: Vec<(usize, i32)> = Vec::new();
    let mut last: Option<(usize, usize, i32)> = None;
    let mut serializations: Option<i32> = None;
    let mut depth = 0i32;
    let tokens: Vec<regex::Match> = re!(r"(?i)<ul[^>]*>|</ul>|<li[^>]*>").find_iter(text).collect();
    for (i, token) in tokens.iter().enumerate() {
        let tag = token.as_str().to_ascii_lowercase();
        // a series' list may close and open again (its titles, then its sub-series): a series
        // ends only at the next item above its titles
        if tag.starts_with("</ul") {
            depth -= 1;
            if serializations.is_some_and(|d| depth < d) {
                serializations = None;
            }
            continue;
        }
        if tag.starts_with("<ul") {
            depth += 1;
            continue;
        }
        let end = tokens.get(i + 1).map(|t| t.start()).unwrap_or(text.len());
        let chunk = &text[token.end()..end];
        // a work published in parts ("Part 1 of 3") is not another title of it
        if chunk.contains("<b>Serializations:</b>") {
            serializations = Some(depth);
            continue;
        }
        if serializations.is_some_and(|d| depth >= d) {
            continue;
        }
        while open.last().is_some_and(|(_, d)| *d > depth) {
            open.pop();
        }
        let here = open.last().filter(|(_, d)| *d == depth).map(|(n, _)| *n);
        if let Some(m) = heading.captures(chunk) {
            let node = Node { id: m[2].to_string(), name: cell_text(&m[3]), number: number(m.get(1)), ..Default::default() };
            nodes.push((Some(node), here));
            open.push((nodes.len() - 1, depth + 1));
            last = None;
        } else if let Some(m) = title.captures(chunk) {
            let Some(n) = here else { continue };
            let rest = &m[4];
            let before_by = rest.split("<b>by</b>").next().unwrap_or("");
            let entry = Entry {
                id: m[2].to_string(),
                number: number(m.get(1)),
                title: cell_text(&m[3]),
                day: (0, 0),
                when: year.captures(before_by).map(|y| when(&y[1])).unwrap_or(When::Unknown),
                kind: kind.captures(before_by).map(|k| k[1].trim().to_string()),
                holds: Vec::new(),
                authors: rest.split_once("<b>by</b>").map(|(_, by)| person.captures_iter(by).map(|p| cell_text(&p[1])).collect()).unwrap_or_default(),
                others: Vec::new(),
                language: own_language.captures(rest).map(|l| code_of(&l[1])),
            };
            let entries = &mut nodes[n].0.as_mut().expect("open series").entries;
            entries.push(entry);
            last = Some((n, entries.len() - 1, depth));
        } else if let Some(m) = other.captures(chunk)
            && let Some((n, e, _)) = last.filter(|(_, _, d)| d + 1 == depth)
        {
            let lang = if &m[1] == "Translation" { language.captures(&m[3]).map(|l| code_of(&l[1])) } else { None };
            let entry = &mut nodes[n].0.as_mut().expect("series").entries[e];
            entry.others.push((lang, cell_text(&m[2])));
            // an omnibus that does not say what it holds, when one of its other titles does ("The
            // Legend of Drizzt Collector's Edition, Book III" [O], "… Book III" [O/1-4])
            if entry.kind.as_deref() == Some("O")
                && let Some(said) = kind.captures(&m[3]).map(|k| k[1].trim().to_string()).filter(|k| k.strip_prefix("O/").and_then(told).is_some())
            {
                entry.kind = Some(said);
            }
        }
    }
    // what an omnibus holds is written by numbers, those of the very series it stands in
    for node in nodes.iter_mut().filter_map(|(node, _)| node.as_mut()) {
        let numbered: Vec<(f64, String)> = node.entries.iter().filter_map(|e| Some((e.number?, e.id.clone()))).collect();
        for entry in node.entries.iter_mut().filter(|e| e.kind.as_deref().is_some_and(|k| k.starts_with('O'))) {
            let ranges = entry.kind.replace("O".into()).as_deref().and_then(|k| k.strip_prefix("O/")).and_then(told).unwrap_or_default();
            entry.holds = numbered.iter().filter(|(n, _)| within(&ranges, *n)).map(|(_, id)| id.clone()).collect();
        }
    }
    // put each series under the one it belongs to (the last read first, so the order holds)
    let mut roots = Vec::new();
    for i in (0..nodes.len()).rev() {
        let node = nodes[i].0.take().expect("series");
        match nodes[i].1 {
            Some(parent) => nodes[parent].0.as_mut().expect("parent").children.insert(0, node),
            None => roots.insert(0, node),
        }
    }
    roots
}

/// The two letters of a language ISFDB writes in full; its name for one no test reads.
fn code_of(name: &str) -> String {
    match name.trim() {
        "English" => "en",
        "French" => "fr",
        "German" => "de",
        "Italian" => "it",
        "Spanish" => "es",
        other => other,
    }
    .to_string()
}

/// The text of a piece of a page: no tags, entities read ("&amp;" is "&"), spaces tidied.
fn cell_text(html: &str) -> String {
    let plain = re!(r"<[^>]+>").replace_all(html, "");
    re!(r"\s+").replace_all(&html_escape::decode_html_entities(&plain), " ").trim().to_string()
}
