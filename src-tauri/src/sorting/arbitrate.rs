//! Arbitration: crosses the sources with explicit rules and writes, field by field, the source of
//! each proposed value. Port of `arbitrate.py`; the order of the rules (and of the alerts they
//! raise) is the reference script's.

use super::evidence::{Evidence, IsfdbEntry, Override};
use super::tags::propose_tags;
use super::text::{char_len, clean_html, fmt_g, head, norm, paragraphs, parse_num, slice, text_len};
use super::*;
use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

/// An existing summary of at least this many characters is kept.
const KEEP_COMMENTS_FROM: usize = 200;
const BIG_TYPES: &[&str] = &["NOVEL", "COLLECTION", "OMNIBUS", "ANTHOLOGY"];
/// ISFDB's table of other titles mixes translations: their "title" is then a language name.
const LANGUAGES: &[&str] = &[
    "German", "French", "Italian", "Dutch", "Portuguese", "Polish", "Spanish", "Russian", "Japanese", "Hungarian", "Swedish", "Czech",
    "Finnish", "Danish", "Norwegian", "Romanian", "Bulgarian", "Serbian", "Croatian", "Chinese", "Hebrew", "Turkish", "Greek", "Estonian",
    "Lithuanian", "Slovenian", "Catalan", "Korean", "Slovak", "Ukrainian", "Latvian", "Galician",
];
const MONTHS: &[&str] = &[
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
];

fn m(code: &str) -> Message {
    Message::new(code)
}

fn src(code: &str) -> Source {
    vec![Message::new(code)]
}

/// ISFDB date "1998-10-00" → ("1998-10-01", month known).
fn isfdb_date(d: Option<&str>) -> (Option<String>, bool) {
    static DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{4})-(\d{2})-(\d{2})").unwrap());
    let Some(c) = d.and_then(|d| DATE.captures(d)) else { return (None, false) };
    if &c[1] == "0000" {
        return (None, false);
    }
    let month = if &c[2] != "00" { &c[2] } else { "01" };
    (Some(format!("{}-{}-01", &c[1], month)), &c[2] != "00")
}

/// The ISFDB record that describes the book: a novel, collection, omnibus or anthology first;
/// otherwise the earliest short fiction. Returns (record, all usable records).
fn pick_isfdb(entries: &[IsfdbEntry]) -> (Option<IsfdbEntry>, Vec<IsfdbEntry>) {
    static SERIES_PLAY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)plays?\b|screenplay").unwrap());
    static TITLE_PLAY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)the play|screenplay").unwrap());
    let mut ok: Vec<IsfdbEntry> = entries
        .iter()
        .filter(|e| e.error.is_none() && e.title.as_deref().is_some_and(|t| !t.is_empty()))
        .filter(|e| matches!(e.language.as_deref(), None | Some("English")))
        .cloned()
        .collect();
    // adaptations (plays, screenplays) named like the novel: dropped when another record exists
    let is_adapt =
        |e: &IsfdbEntry| SERIES_PLAY.is_match(e.series.as_deref().unwrap_or("")) || TITLE_PLAY.is_match(e.title.as_deref().unwrap_or(""));
    if ok.iter().filter(|e| is_adapt(e)).count() < ok.len() {
        ok.retain(|e| !is_adapt(e));
    }
    if let Some(big) = ok.iter().find(|e| e.kind.as_deref().is_some_and(|k| BIG_TYPES.contains(&k))) {
        return (Some(big.clone()), ok);
    }
    // short fiction or chapbook: the very first publication
    let mut fiction: Vec<&IsfdbEntry> =
        ok.iter().filter(|e| matches!(e.kind.as_deref(), Some("SHORTFICTION" | "CHAPBOOK" | "NOVELLA"))).collect();
    fiction.sort_by(|a, b| {
        let d = |e: &IsfdbEntry| e.date.clone().filter(|d| !d.is_empty()).unwrap_or_else(|| "9999".into());
        d(a).cmp(&d(b))
    });
    let first = fiction.first().map(|e| (*e).clone()).or_else(|| ok.first().cloned());
    (first, ok)
}

fn no_variant(e: &IsfdbEntry) -> bool {
    e.variant_of.as_deref().is_none_or(str::is_empty)
}

fn last_name(author: &str) -> String {
    author.split_whitespace().last().unwrap_or("").to_lowercase()
}

fn opt_str(s: &Option<String>) -> &str {
    s.as_deref().unwrap_or("")
}

/// Arbitrates one book.
pub fn arbitrate(c: &Evidence, ov: &Override, config: &SortConfig) -> Decision {
    static TITLE_NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*[\[{(|]\d[\d.,; -]*\]\s*$").unwrap());
    static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(19|20)\d\d").unwrap());
    let cur = &c.current;
    let cur_pubdate = opt_str(&cur.pubdate);
    let mut flags: Vec<Message> = Vec::new();
    let mut notes: Vec<Message> = Vec::new();
    let mut sources: BTreeMap<String, Source> = BTreeMap::new();
    let guess = cur.guess.as_ref();
    let kind = guess.map(|g| g.kind.as_str());
    let unpublished = matches!(kind, Some("fanfic" | "script"));
    let wook = c.wook.as_ref().filter(|w| w.error.is_none());
    // The book's language (its text's, else its file's, else its card's): a book in another
    // language than English keeps its own title, series names and summary, never ISFDB's,
    // Hardcover's or an English edition's (the user's choice, 2026-11-29)
    let file = c.file.clone().unwrap_or_default();
    let book_langs: Vec<String> = match file.text_language.clone().filter(|l| !l.is_empty()) {
        Some(l) => vec![l],
        None if !file.declared_languages.is_empty() => file.declared_languages.clone(),
        None => cur.languages.clone(),
    };
    let foreign = !book_langs.is_empty() && !book_langs.iter().any(|l| l == "eng");
    let lang = book_langs.first().cloned().unwrap_or_else(|| "eng".into());
    let bnf: Vec<&evidence::BnfEdition> = if foreign { c.bnf.as_ref().map(|b| b.editions.iter().collect()).unwrap_or_default() } else { Vec::new() };
    let mut prop = Proposed {
        title: super::collect::strip_leading_number(TITLE_NUMBER.replace(&cur.title, "").trim()),
        authors: cur.authors.clone(),
        series: cur.series.clone(),
        series_index: cur.series_index,
        pubdate: cur.pubdate.clone(),
        ..Default::default()
    };
    if prop.title != cur.title {
        sources.insert("title".into(), src("numberRemoved"));
    }
    if let Some(g) = guess {
        prop.title = g.title.clone();
        prop.authors = g.authors.clone();
        prop.series = g.series.clone();
        prop.series_index = g.series_index;
        prop.cycle = g.cycle.clone();
        prop.cycle_index = g.cycle_index;
        prop.has_cycle = true;
        let series_src = if g.kind == "fanfic" {
            src("fanficSeries")
        } else if g.series.as_deref().is_some_and(|s| !s.is_empty()) {
            src("sagaTimeline")
        } else {
            src("noSeriesRule")
        };
        sources.insert("title".into(), src("aiIdentShifted"));
        sources.insert("authors".into(), src("aiIdentShifted"));
        sources.insert("series".into(), series_src.clone());
        sources.insert("seriesIndex".into(), series_src);
        if g.cycle.as_deref().is_some_and(|s| !s.is_empty()) {
            sources.insert("cycle".into(), src("aiIdent"));
        }
        if !g.tags.is_empty() {
            prop.tags = Some(g.tags.clone());
            sources.insert("tags".into(), src("userChoice"));
        }
        if let Some(tl) = &cur.timeline {
            let mut n = m("sagaChronology").with("year", tl.year.clone().filter(|y| !y.is_empty()).unwrap_or_else(|| "?".into()));
            if let Some(era) = tl.era.as_deref().filter(|e| !e.is_empty()) {
                n = n.with("era", era);
            }
            notes.push(n);
            if tl.manual {
                flags.push(m("aiPlacement").with("note", opt_str(&tl.note)));
            } else if g.kind == "short" && tl.note.as_deref().is_some_and(|n| !n.is_empty()) {
                notes.push(Message::text(opt_str(&tl.note)));
            }
        }
        if let Some(note) = g.note.as_deref().filter(|n| !n.is_empty()) {
            notes.push(Message::text(note));
        }
        match g.kind.as_str() {
            "short" => notes.push(m("shortOrNovella")),
            "fanfic" | "script" => notes.push(m("unpublished")),
            _ => {}
        }
        match g.kind.as_str() {
            "junior" => notes.push(m("juvenile")),
            "anthology" => notes.push(m("anthology")),
            _ => {}
        }
    }

    // --- ISFDB: canonical title, authors, series, number, date of first publication
    let mut isf_entries: Vec<IsfdbEntry> = c.isfdb.clone();
    if let Some(g) = guess.filter(|g| !g.authors.is_empty()) {
        // saga: several works share a title (novel / junior novelisation); keep the right author's
        let lasts: Vec<String> = g.authors.iter().map(|a| last_name(a)).collect();
        isf_entries.retain(|e| e.authors.iter().any(|a| lasts.iter().any(|l| a.to_lowercase().contains(l.as_str()))));
    }
    let (isf, isf_all) = pick_isfdb(&isf_entries);
    let ol = c.ol.clone().unwrap_or_default();
    let not_in_isfdb = m("notInIsfdb");
    if let (Some(isf), Some(g)) = (&isf, guess) {
        // saga: the identification stays the base; ISFDB corrects spelling, authors and date
        if let Some(t) = isf.title.as_deref().filter(|t| !t.is_empty() && no_variant(isf)) {
            if norm(t) == norm(&prop.title) {
                if t != prop.title {
                    prop.title = t.to_string();
                    sources.insert("title".into(), src("isfdb"));
                }
            } else {
                notes.push(m("isfdbTitle").with("title", t));
            }
        }
        if !isf.authors.is_empty() {
            // ISFDB spelling, in the order printed on the book (the identification's), missing co-authors last
            let same = |a: &str, b: &str| last_name(a) == last_name(b);
            let mut merged: Vec<String> =
                prop.authors.iter().map(|g| isf.authors.iter().find(|x| same(x, g)).cloned().unwrap_or_else(|| g.clone())).collect();
            let extra: Vec<String> = isf.authors.iter().filter(|x| !merged.iter().any(|m| same(x, m))).cloned().collect();
            merged.extend(extra);
            if merged != prop.authors {
                sources.insert("authors".into(), src("isfdb"));
            }
            prop.authors = merged;
        }
        if let (Some(num), Some(ci), Some(cycle)) = (isf.series_number.as_deref().filter(|n| !n.is_empty()), g.cycle_index, g.cycle.as_deref().filter(|c| !c.is_empty())) {
            let (nc, ns) = (norm(cycle), norm(opt_str(&isf.series)));
            if (ns.contains(&nc) || nc.contains(&ns))
                && let Some(n) = parse_num(num)
                    && n != ci {
                        flags.push(m("isfdbCycleRank").with("isfdb", num).with("series", opt_str(&isf.series)).with("mine", fmt_g(ci)));
                    }
        }
        if let (Some(d), _) = isfdb_date(isf.date.as_deref()) {
            prop.pubdate = Some(d);
            sources.insert("pubdate".into(), src("isfdb"));
        }
        if isf.kind.as_deref() == Some("SHORTFICTION") {
            notes.push(m("isfdbShortFiction"));
        }
        if isf.kind.as_deref() == Some("OMNIBUS") {
            flags.push(m("omnibus"));
        }
    } else if let Some(g) = guess.filter(|g| g.pubdate.as_deref().is_some_and(|p| !p.is_empty())) {
        prop.pubdate = g.pubdate.clone();
        sources.insert("pubdate".into(), src("aiIdent"));
    } else if kind == Some("fanfic") {
        notes.push(m("writingDateUnknown"));
    } else if guess.is_some() {
        let release = wook.and_then(|w| w.release_date.clone()).unwrap_or_default();
        if let Some(y) = YEAR.find(&release) {
            let mo = MONTHS.iter().position(|mo| release.contains(mo)).map(|i| i + 1).unwrap_or(1);
            prop.pubdate = Some(format!("{}-{:02}-01", y.as_str(), mo));
            sources.insert("pubdate".into(), src("wookieepedia"));
            notes.push(m("dateFromWookieepedia"));
        } else if let (Some(y), true) = (ol.first_publish_year.filter(|y| *y != 0), ol.exact_title_match) {
            prop.pubdate = Some(format!("{y}-01-01"));
            sources.insert("pubdate".into(), src("openLibraryYear"));
        } else {
            flags.push(m("notFoundSaga"));
        }
    } else if let Some(isf) = &isf {
        if let Some(t) = isf.title.as_deref().filter(|t| !t.is_empty() && no_variant(isf) && !foreign) {
            if t != prop.title {
                sources.insert("title".into(), src("isfdb"));
            }
            prop.title = t.to_string();
        }
        if !isf.authors.is_empty() {
            // keep the order of the authors already in place, then add missing co-authors
            let mut merged: Vec<String> = prop.authors.iter().filter(|a| isf.authors.contains(a)).cloned().collect();
            merged.extend(isf.authors.iter().filter(|a| !prop.authors.contains(a)).cloned());
            if merged != prop.authors {
                sources.insert("authors".into(), src("isfdb"));
            }
            prop.authors = merged;
        }
        // a book alone in its "series" (a novel and its translations, say) has no series, unless
        // it has just come out, or is about to: it is then the first of a series that is beginning
        let year = |date: &Option<String>| date.as_deref().and_then(|d| d.get(..4)).and_then(|y| y.parse::<i32>().ok());
        let beginning = matches!((year(&isf.date), year(&config.today)), (Some(published), Some(now)) if published >= now - 2);
        let alone = config.own_rules && isf.series_count == Some(1) && !beginning;
        if alone && !foreign && let Some(series) = isf.series.as_deref().filter(|s| !s.is_empty()) {
            notes.push(m("singleBookSeries").with("series", series));
        }
        // (a book in another language: the series under its name in that language, below)
        if let Some(series) = isf.series.as_deref().filter(|s| !s.is_empty() && !alone && !foreign) {
            let name = config.series_aliases.get(series).cloned().unwrap_or_else(|| series.to_string());
            let num = isf.series_number.as_deref().filter(|n| !n.is_empty());
            let differs = num.is_some_and(|n| parse_num(n) != Some(prop.series_index.unwrap_or(0.0)));
            if Some(name.as_str()) != prop.series.as_deref() || differs {
                sources.insert("series".into(), src("isfdb"));
                sources.insert("seriesIndex".into(), src("isfdb"));
            }
            prop.series = Some(name);
            if let Some(n) = num.and_then(parse_num) {
                prop.series_index = Some(n);
            }
        }
        let mut date_src = isf.clone();
        if let Some(variant_of) = isf.variant_of.as_ref().filter(|v| !v.is_empty()) {
            // other title (US edition…): the first publication is the original title's
            if let Some(parent) = isf_all.iter().find(|e| e.title.as_ref() == Some(variant_of)) {
                date_src = parent.clone();
                notes.push(m("originallyTitled").with("title", opt_str(&parent.title)));
            } else if config.own_rules
                && let Some(work) = c.title_variants.as_ref().and_then(|tv| tv.canonical.as_ref())
                && work.title.as_ref() == Some(variant_of)
                && work.date.as_ref().is_some_and(|d| !d.is_empty())
            {
                // the work's own record was not among those collected, but its date is known
                date_src.date = work.date.clone();
                notes.push(m("originallyTitled").with("title", variant_of.as_str()));
            }
        }
        let (d, month_known) = isfdb_date(date_src.date.as_deref());
        if let Some(d) = d
            && !(!month_known && head(cur_pubdate, 4) == head(&d, 4)) {
                if head(&d, 7) != head(cur_pubdate, 7) {
                    sources.insert("pubdate".into(), src("isfdb"));
                }
                prop.pubdate = Some(d);
            }
        if isf.kind.as_deref() == Some("SHORTFICTION") {
            notes.push(m("standaloneShortFiction"));
        }
        if isf.kind.as_deref() == Some("OMNIBUS") {
            flags.push(m("omnibus"));
        }
    } else {
        if let (Some(y), true) = (ol.first_publish_year.filter(|y| *y != 0), ol.exact_title_match) {
            let y = y.to_string();
            // (a book in another language: Open Library mixes the editions; an older year only)
            if head(cur_pubdate, 4) != y && (!foreign || head(cur_pubdate, 4).len() != 4 || y.as_str() < head(cur_pubdate, 4)) {
                prop.pubdate = Some(format!("{y}-01-01"));
                sources.insert("pubdate".into(), src("openLibrary"));
            }
        }
        if !foreign {
            flags.push(not_in_isfdb.clone());
        }
    }

    // --- Wikipedia (infobox): checks the date of first publication; adds the month when only the year is known
    if let Some(wiki) = c.wiki.as_ref().filter(|w| w.error.is_none())
        && let Some(wy) = wiki.year.as_deref().filter(|y| !y.is_empty()) {
            let wm = wiki.month.filter(|m| *m != 0);
            let pd = prop.pubdate.clone().unwrap_or_default();
            if !sources.contains_key("pubdate") {
                // current date kept as it is (no source changed it)
                if head(&pd, 4) != wy {
                    prop.pubdate = Some(format!("{wy}-{:02}-01", wm.unwrap_or(1)));
                    sources.insert("pubdate".into(), src("wikipedia"));
                } else if let Some(wm) = wm.filter(|m| *m != 1 && slice(&pd, 5, 7) == "01") {
                    prop.pubdate = Some(format!("{wy}-{wm:02}-01"));
                    sources.insert("pubdate".into(), src("wikipediaMonth"));
                }
            } else if head(&pd, 4) == wy {
                if let Some(wm) = wm.filter(|m| *m != 1 && slice(&pd, 5, 7) == "01") {
                    // the other source only knew the year
                    prop.pubdate = Some(format!("{wy}-{wm:02}-01"));
                    sources.get_mut("pubdate").unwrap().push(m("wikipediaMonth"));
                }
            } else {
                flags.push(
                    m("wikiDateDiffers")
                        .with("source", serde_json::to_value(&sources["pubdate"]).unwrap())
                        .with("year", head(&pd, 4))
                        .with("wikiYear", wy)
                        .with("raw", wiki.date_raw.clone().filter(|r| !r.is_empty()).unwrap_or_else(|| wy.to_string())),
                );
            }
        }

    // --- The BnF (books in French): the title as the edition prints it, the series under its
    // French name, the original title of a translation, and the date of a book written in French
    if let Some(best) = bnf.first().filter(|_| guess.is_none()) {
        if let Some(t) = title_within(&prop.title, &best.title) {
            prop.title = t;
            sources.insert("title".into(), src("bnf"));
        }
        let named = bnf.iter().flat_map(|e| e.series.iter()).find(|s| !s.name.trim().is_empty());
        if let Some(s) = named {
            // the user's spelling of the same name stays
            let name = match prop.series.as_deref() {
                Some(mine) if norm(mine) == norm(&s.name) => mine.to_string(),
                _ => s.name.clone(),
            };
            let num = s.number.as_deref().and_then(parse_num);
            if Some(name.as_str()) != prop.series.as_deref() || num.is_some_and(|n| Some(n) != prop.series_index) {
                sources.insert("series".into(), src("bnf"));
                sources.insert("seriesIndex".into(), src("bnf"));
            }
            prop.series = Some(name);
            if num.is_some() {
                prop.series_index = num;
            }
        }
        let translated = bnf.iter().any(|e| {
            !e.original_titles.is_empty() || !e.translators.is_empty() || e.original_language.as_deref().is_some_and(|o| Some(o) != e.language.as_deref())
        });
        if let Some(original) = bnf.iter().flat_map(|e| e.original_titles.iter()).next() {
            notes.push(m("bnfOriginalTitle").with("title", original.as_str()));
        }
        // written in French: the oldest edition in the national catalogue is the first publication,
        // when it is older than the date the book has (the catalogue may lack the first editions)
        let from_ol = sources.get("pubdate").and_then(|s| s.first()).is_some_and(|s| s.code.starts_with("openLibrary"));
        let oldest = bnf.iter().filter_map(|e| e.year.as_deref()).filter(|y| y.len() == 4).min();
        let known = head(prop.pubdate.as_deref().unwrap_or(""), 4).to_string();
        if !translated && oldest.is_some_and(|y| y == head(cur_pubdate, 4) && known != y) {
            // (another source moved it; the oldest edition says the book's own year was right)
            prop.pubdate = cur.pubdate.clone();
            sources.remove("pubdate");
        } else if !translated
            && (!sources.contains_key("pubdate") || from_ol)
            && let Some(year) = oldest
            && (known.len() != 4 || year < known.as_str())
        {
            prop.pubdate = Some(format!("{year}-01-01"));
            sources.insert("pubdate".into(), src("bnfOldest"));
        }
    }

    // --- A book in another language whose title names its series ("Skyward 2,5 - Missions
    // stellaires"), when no source gave a series: the series, its number and the title, as written
    static SERIES_TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.+?)\s+(\d{1,2}(?:[.,]\d+)?)\s*[-–—:]\s+(\S.*)$").unwrap());
    if foreign
        && guess.is_none()
        && prop.series.as_deref().is_none_or(|s| s.trim().is_empty())
        && let Some(m) = SERIES_TITLE.captures(&prop.title.clone())
        && let Some(n) = parse_num(&m[2].replace(',', "."))
    {
        prop.title = m[3].trim().to_string();
        prop.series = Some(m[1].trim().to_string());
        prop.series_index = Some(n);
        for key in ["title", "series", "seriesIndex"] {
            sources.insert(key.into(), src("fromTitle"));
        }
    }

    // --- Hardcover: checks the number in the series; gives the series when no other source knows it
    let hc = c.hardcover.clone().filter(|h| h.error.is_none()).unwrap_or_default();
    let has_hc = c.hardcover.as_ref().is_some_and(|h| h.error.is_none());
    let n_flags = flags.len();
    if has_hc && guess.is_none() {
        let hc_series: Vec<_> = hc.series.iter().filter(|s| s.position.is_some()).collect();
        if let Some(series) = prop.series.as_deref().filter(|s| !s.is_empty()) {
            let ps = norm(series);
            let same = hc_series
                .iter()
                .find(|s| norm(&s.name) == ps)
                .or_else(|| hc_series.iter().find(|s| norm(&s.name).contains(&ps) || ps.contains(&norm(&s.name))));
            if let (Some(same), Some(idx)) = (same, prop.series_index) {
                let pos = same.position.unwrap();
                if pos != idx {
                    flags.push(m("hcRank").with("position", fmt_g(pos)).with("series", same.name.as_str()).with("mine", fmt_g(idx)));
                }
            }
        } else if !foreign {
            let feat = hc_series.iter().find(|s| s.featured).or(hc_series.first());
            if let Some(feat) = feat {
                let pos = feat.position.unwrap();
                prop.series = Some(feat.name.clone());
                prop.series_index = Some(pos);
                // (a series kept after all: the note saying none was kept would contradict it)
                notes.retain(|n| n.code != "singleBookSeries");
                sources.insert("series".into(), src("hardcover"));
                sources.insert("seriesIndex".into(), src("hardcover"));
                flags.push(m("hcSeriesOnly").with("series", feat.name.as_str()).with("position", fmt_g(pos)));
            }
        }
        let hy = hc.release_year.filter(|y| *y != 0).map(|y| y.to_string()).unwrap_or_default();
        let pd = prop.pubdate.clone().unwrap_or_default();
        // (a book in another language: Hardcover's year is that of some edition in English)
        if !hy.is_empty() && !foreign && !sources.contains_key("pubdate") && head(&pd, 4) != hy {
            let shown = prop.pubdate.clone().filter(|p| !p.is_empty()).unwrap_or_else(|| "?".into());
            flags.push(m("hcDateDiffers").with("year", head(&shown, 4)).with("hcYear", hy.as_str()));
        }
        // ISFDB contradicted: if two other sources (Hardcover, Open Library, Apple) agree on another year, follow them
        let from_isfdb = sources.get("pubdate").and_then(|s| s.first()).is_some_and(|s| s.code == "isfdb");
        if !hy.is_empty() && from_isfdb && head(&pd, 4) != hy {
            let iy = head(&pd, 4).to_string();
            let mut ap_dates: Vec<String> = c
                .apple
                .iter()
                .filter(|a| a.art_base.as_deref().is_some_and(|b| !b.is_empty()))
                .filter_map(|a| a.release_date.clone().filter(|d| !d.is_empty()))
                .collect();
            ap_dates.sort();
            let ol_vote = if ol.exact_title_match { ol.first_publish_year.filter(|y| *y != 0).map(|y| y.to_string()).unwrap_or_default() } else { String::new() };
            let ap_vote = ap_dates.first().map(|d| head(d, 4).to_string()).unwrap_or_default();
            if ol_vote == hy || ap_vote == hy {
                let am = ap_dates.iter().find(|x| head(x, 4) == hy);
                prop.pubdate = Some(match am {
                    Some(am) => format!("{}-01", head(am, 7)),
                    None => format!("{hy}-01-01"),
                });
                let agree: Vec<&str> =
                    [("Open Library", &ol_vote), ("Apple Books", &ap_vote)].iter().filter(|(_, v)| **v == hy).map(|(n, _)| *n).collect();
                sources.insert("pubdate".into(), vec![m("hardcoverVote").with("agree", agree.join(" + ")).with("isfdbYear", iy.as_str())]);
                notes.push(m("dateVoted").with("isfdbYear", iy.as_str()).with("year", hy.as_str()));
            } else {
                flags.push(m("isfdbHcDate").with("isfdbYear", iy.as_str()).with("hcYear", hy.as_str()));
            }
        }
        // absent from ISFDB, but the year is confirmed elsewhere
        let pd = prop.pubdate.clone().unwrap_or_default();
        if !hy.is_empty() && head(&pd, 4) == hy
            && let Some(i) = flags.iter().position(|f| *f == not_in_isfdb) {
                flags.remove(i);
                let ol_y = ol.first_publish_year.filter(|y| *y != 0).map(|y| y.to_string()).unwrap_or_default();
                notes.push(m(if ol_y == hy { "yearConfirmedHcOl" } else { "yearConfirmedHc" }).with("year", hy.as_str()));
            }
    }
    // (as in the reference script, this slice is taken after the removal above)
    let hc_flags: Vec<Message> = flags[n_flags.min(flags.len())..].to_vec();

    // --- A series named after its world ("Dragonlance: The Anvil of Time"): the world is the
    // cycle, what follows is the series, and the number is the book's place in that series
    if config.own_rules
        && guess.is_none()
        && let Some(named) = prop.series.clone()
        && let Some((world, series)) = named.split_once(": ")
        && !world.trim().is_empty()
        && !series.trim().is_empty()
    {
        prop.series = Some(series.trim().to_string());
        // (where it comes from, when no source was named: the full name itself)
        let whole: Source = vec![Message::new("text").with("text", named.as_str())];
        if !sources.contains_key("series") {
            sources.insert("series".into(), whole.clone());
        }
        // a cycle the book already has is the user's own: it stays
        if cur.cycle.as_deref().is_none_or(|c| c.trim().is_empty()) {
            prop.cycle = Some(world.trim().to_string());
            prop.cycle_index = None;
            prop.has_cycle = true;
            sources.insert("cycle".into(), sources.get("series").cloned().unwrap_or(whole));
        }
    }

    // --- The cycle's number: the book's place among all the saga's books on ISFDB, in the order
    // they came out ("Brothers in Arms" is 94th in "Dragonlance"). The user's choice (2026-11-28):
    // each book has one number for good, with gaps where books are missing, which shows them. A
    // number given otherwise (the place among the books owned, as the older scripts did) gives
    // way to it; the review shows both before anything is written.
    let same_saga = |saga: &str, cycle: &str| {
        let (s, c) = (norm(saga), norm(cycle));
        s == c || s == format!("{c} universe") || c == format!("{s} universe")
    };
    // --- The saga ISFDB says the book's series is part of ("Renunciates", a sub-series of
    // "Darkover"): the cycle of a book that has none, the nearest saga only, named without its
    // "Universe". Not the series itself under another name ("Dune" in "Dune Universe"), nor for a
    // book in another language, whose series keep their names in that language.
    if config.own_rules
        && guess.is_none()
        && !foreign
        && prop.cycle.is_none()
        && cur.cycle.as_deref().is_none_or(|c| c.trim().is_empty())
        && let Some(saga) = isf.as_ref().and_then(|e| e.saga.first())
        && !saga.name.trim().is_empty()
        && !prop.series.as_deref().is_some_and(|series| same_saga(&saga.name, series))
    {
        let name = saga.name.trim();
        let name = if name.is_ascii() && name.to_lowercase().ends_with(" universe") { name[..name.len() - " universe".len()].trim_end() } else { name };
        prop.cycle = Some(name.to_string());
        prop.has_cycle = true;
        sources.insert("cycle".into(), src("isfdb"));
    }
    if config.own_rules
        && prop.cycle_index.is_none()
        && let Some(cycle) = prop.cycle.clone().or_else(|| cur.cycle.clone()).filter(|c| !c.trim().is_empty())
        && let Some(place) = isf.as_ref().and_then(|e| e.saga.iter().find(|s| same_saga(&s.name, &cycle)))
        && cur.cycle_index != Some(f64::from(place.position))
    {
        // (the cycle the book has stays as it is: only its number is added)
        prop.cycle = Some(cycle.clone());
        prop.cycle_index = Some(f64::from(place.position));
        prop.has_cycle = true;
        let mut said = sources.remove("cycle").unwrap_or_else(|| src("isfdb"));
        said.push(m("isfdbSagaPlace").with("position", place.position).with("total", place.total).with("saga", place.name.as_str()));
        sources.insert("cycle".into(), said);
    }

    // --- Summary: keep the current one if substantial, otherwise the publisher's text
    let file_isbns: HashSet<&str> = file.isbns.iter().map(String::as_str).collect();
    let apple: Vec<_> = c.apple.iter().filter(|a| a.art_base.as_deref().is_some_and(|b| !b.is_empty())).collect();
    let is_mine = |a: &&evidence::AppleEntry| a.isbn_in_art.as_deref().is_some_and(|i| !i.is_empty() && file_isbns.contains(i));
    let matched: Vec<_> = apple.iter().copied().filter(|a| is_mine(a)).collect();
    if cur.comments_len < KEEP_COMMENTS_FROM && foreign {
        // a book in another language: a summary in that language, or none (never an English one)
        let stores = super::collect::apple_stores(&lang);
        let mut ranked: Vec<&evidence::AppleEntry> = matched.clone();
        ranked.extend(apple.iter().copied().filter(|a| stores.contains(&a.store.as_str()) && !is_mine(a)));
        let tl = |a: &evidence::AppleEntry| text_len(opt_str(&a.description));
        let long = ranked.iter().copied().find(|a| tl(a) >= 400);
        let national = bnf.iter().find(|e| e.mine && text_len(opt_str(&e.summary)) >= 150).or_else(|| bnf.iter().find(|e| text_len(opt_str(&e.summary)) >= 150));
        let shorter = first_max(ranked.iter().copied().filter(|a| tl(a) >= 150), |a| tl(a));
        let two = super::collect::two_letters(&lang);
        let gb_best = first_max(c.gbooks.iter().filter(|g| text_len(opt_str(&g.description)) >= 150 && g.language.as_deref() == Some(two)), |g| char_len(opt_str(&g.description)));
        if let Some(best) = long {
            prop.comments_html = Some(clean_html(opt_str(&best.description)));
            sources.insert("comments".into(), vec![m("apple").with("store", best.store.to_uppercase())]);
        } else if let Some(e) = national {
            prop.comments_html = Some(paragraphs(opt_str(&e.summary)));
            sources.insert("comments".into(), src("bnf"));
        } else if let Some(best) = shorter {
            prop.comments_html = Some(clean_html(opt_str(&best.description)));
            sources.insert("comments".into(), vec![m("apple").with("store", best.store.to_uppercase())]);
        } else if let Some(g) = gb_best {
            prop.comments_html = Some(clean_html(opt_str(&g.description)));
            sources.insert("comments".into(), src("googleBooks"));
        } else if !unpublished {
            flags.push(m("noSummaryInLanguage"));
        }
    } else if cur.comments_len < KEEP_COMMENTS_FROM {
        let mut ranked: Vec<&evidence::AppleEntry> = matched.clone();
        ranked.extend(apple.iter().copied().filter(|a| a.store == "us" && !is_mine(a)));
        ranked.extend(apple.iter().copied().filter(|a| a.store == "gb" && !is_mine(a)));
        let tl = |a: &evidence::AppleEntry| text_len(opt_str(&a.description));
        // first substantial summary in order of preference; otherwise the longest
        let best = ranked.iter().copied().find(|a| tl(a) >= 400).or_else(|| first_max(ranked.iter().copied().filter(|a| tl(a) >= 150), |a| tl(a)));
        let wsum = html_escape::decode_html_entities(opt_str(&wook.and_then(|w| w.publisher_summary.clone()))).into_owned();
        let gb_best = first_max(
            c.gbooks.iter().filter(|g| text_len(opt_str(&g.description)) >= 150 && matches!(g.language.as_deref(), None | Some("en"))),
            |g| char_len(opt_str(&g.description)),
        );
        let hc_desc = opt_str(&hc.description);
        if let Some(best) = best {
            prop.comments_html = Some(clean_html(opt_str(&best.description)));
            sources.insert("comments".into(), vec![m("apple").with("store", best.store.to_uppercase())]);
        } else if let Some(g) = gb_best {
            prop.comments_html = Some(clean_html(opt_str(&g.description)));
            sources.insert("comments".into(), src("googleBooks"));
        } else if char_len(hc_desc) >= 150 {
            prop.comments_html = Some(paragraphs(hc_desc));
            sources.insert("comments".into(), src("hardcover"));
        } else if char_len(&wsum) >= 150 {
            // publisher's summary copied on Wookieepedia
            prop.comments_html = Some(paragraphs(&wsum));
            sources.insert("comments".into(), src("wookSummary"));
        } else {
            // last resort: calibre's search (Google Books…), only if it returned the right title
            static BEFORE_SUB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[:(]").unwrap());
            let cf = c.calibre_fetch.clone().unwrap_or_default();
            let cf_title = opt_str(&cf.title);
            let first_part = |s: &str| BEFORE_SUB.split(s).next().unwrap_or("").to_string();
            let same = norm(cf_title) == norm(&prop.title)
                || norm(cf_title) == norm(&first_part(&prop.title))
                || norm(&first_part(cf_title)) == norm(&prop.title);
            let last = prop.authors.first().map(|a| last_name(a)).unwrap_or_default();
            if text_len(opt_str(&cf.comments)) >= 150 && same && cf.creators.iter().any(|x| x.to_lowercase().contains(&last)) {
                prop.comments_html = Some(clean_html(opt_str(&cf.comments)));
                sources.insert("comments".into(), src("googleBooksCalibre"));
            } else if !unpublished {
                flags.push(m("noSummary"));
            }
        }
    }

    // --- Candidate covers
    static PAGE_TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"/page/tit").unwrap());
    static COVER_YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(1[89]|20)\d\d").unwrap());
    let ratio_ok = |w: u32, h: u32| h > 0 && w > 0 && (0.56..=0.80).contains(&(w as f64 / h as f64));
    let mut covers: Vec<Cover> = Vec::new();
    for a in &apple {
        let Some((w, h)) = a.dims else { continue };
        let base = opt_str(&a.art_base);
        covers.push(Cover {
            key: format!("apple:{}:{}", a.store, a.track_id),
            w,
            h,
            kind: "apple".into(),
            mine: is_mine(a),
            thumb: format!("{base}/400x600bb.jpg"),
            full: format!("{base}/{w}x{h}bb.jpg"),
            store: Some(a.store.to_uppercase()),
            ..Default::default()
        });
    }
    for o in &ol.covers {
        let (w, h) = (o.w.unwrap_or(0), o.h.unwrap_or(0));
        let url = opt_str(&o.source_url);
        if !ratio_ok(w, h) || PAGE_TITLE.is_match(url) {
            continue;
        }
        covers.push(Cover {
            key: format!("ol:{}", o.id),
            w,
            h,
            kind: "ol".into(),
            scan: url.contains("archive.org"),
            thumb: format!("https://covers.openlibrary.org/b/id/{}-L.jpg", o.id),
            full: format!("https://covers.openlibrary.org/b/id/{}.jpg", o.id),
            source_url: Some(url.to_string()),
            publisher: o.publisher.clone().filter(|p| !p.is_empty()),
            year: COVER_YEAR.find(opt_str(&o.publish_date)).map(|y| y.as_str().to_string()),
            ..Default::default()
        });
    }
    // Wookieepedia's image server refuses automatic downloads (403): its covers are offered as links
    // to the image page, to save in the browser and add by hand. Foreign editions, unfolded jackets
    // and images smaller than the current one are left out.
    static FOREIGN: LazyLock<FancyRegex> = LazyLock::new(|| {
        FancyRegex::new(&format!(
            r"(?i)\b({}|Asian|Bulgarian|Czech)\b|[ _](De|Es|Fr|Pl|Ru|It|Nl|Pt|Cz|Hu|Jp|Ja|Fi|Se|Sv|Dk|No|Tr|Gr|Ro|Hr|Sr|Bg)(?=[ _.]|$)",
            LANGUAGES.join("|")
        ))
        .unwrap()
    });
    let cur_h = cur.cover.as_ref().map(|c| c.h).unwrap_or(0);
    let mut wook_links: Vec<CoverLink> = Vec::new();
    for o in wook.map(|w| w.covers.as_slice()).unwrap_or_default() {
        let foreign = |s: &str| FOREIGN.is_match(s).unwrap_or(false);
        if !ratio_ok(o.w, o.h) || foreign(&o.file) || foreign(opt_str(&o.caption)) {
            continue;
        }
        if (o.h as f64) < (MID_H as f64).max(cur_h as f64 * 1.3) {
            continue;
        }
        let label = match o.caption.as_deref().filter(|c| !c.is_empty()) {
            Some(c) => Some(Message::text(c)),
            None if o.main => Some(m("mainCover")),
            None => None,
        };
        wook_links.push(CoverLink { w: o.w, h: o.h, label, url: format!("https://starwars.fandom.com/wiki/File:{}", o.file.replace(' ', "_")) });
    }
    wook_links.sort_by_key(|l| std::cmp::Reverse(l.h));
    wook_links.truncate(4);
    let two = super::collect::two_letters(&lang);
    for g in c.gbooks.iter().filter(|g| !foreign || g.language.as_deref().is_none_or(|l| l == two)) {
        if let Some(cv) = g.cover.as_ref().filter(|cv| cv.h > 0 && ratio_ok(cv.w, cv.h)) {
            covers.push(Cover {
                key: format!("gbooks:{}", g.id),
                w: cv.w,
                h: cv.h,
                kind: "gbooks".into(),
                thumb: cv.url.clone(),
                full: cv.url.clone(),
                publisher: g.publisher.clone().filter(|p| !p.is_empty()),
                ..Default::default()
            });
        }
    }
    for o in &hc.covers {
        // covers of English editions on Hardcover (sizes given by the API)
        covers.push(Cover {
            key: format!("hardcover:{}", o.edition),
            w: o.w,
            h: o.h,
            kind: "hardcover".into(),
            thumb: o.url.clone(),
            full: o.url.clone(),
            publisher: o.publisher.clone().filter(|p| !p.is_empty()),
            year: Some(head(opt_str(&o.date), 4).to_string()).filter(|y| !y.is_empty()),
            format: o.format.clone().filter(|f| !f.is_empty()),
            same_isbn: o.isbn.as_deref().is_some_and(|i| !i.is_empty() && file_isbns.contains(i)),
            ..Default::default()
        });
    }
    let kind_rank = |k: &str| match k {
        "apple" => 0,
        "hardcover" => 1,
        "gbooks" => 2,
        _ => 3,
    };
    covers.sort_by_key(|x| (!x.mine, kind_rank(&x.kind), x.scan, std::cmp::Reverse(x.h)));
    // two Apple records with the exact same size = the same image sold in two stores
    let mut seen = HashSet::new();
    covers.retain(|x| x.kind != "apple" || seen.insert((x.w, x.h)));
    let hd: Vec<&Cover> = covers.iter().filter(|x| x.h >= MIN_H).collect();
    let mid: Vec<&Cover> = covers.iter().filter(|x| x.h >= MID_H && x.h < MIN_H).collect();
    let mut low: Vec<&Cover> = covers.iter().filter(|x| x.h < MID_H && x.h as f64 >= cur_h as f64 * 1.3).collect();
    low.sort_by_key(|c| std::cmp::Reverse(c.h));
    let mut gallery: Vec<Cover> = hd.iter().chain(mid.iter()).take(8).map(|c| (*c).clone()).collect();
    if gallery.is_empty() {
        gallery = low.iter().take(3).map(|c| (*c).clone()).collect();
    }
    let clean_hd: Vec<&&Cover> = hd.iter().filter(|x| !x.scan).collect();
    let clean_mid: Vec<&&Cover> = mid.iter().filter(|x| !x.scan).collect();
    let mut recommended = None;
    if let Some(x) = clean_hd.first() {
        recommended = Some(x.key.clone());
    } else if !hd.is_empty() {
        flags.push(m("hdScansOnly"));
    } else if let Some(x) = clean_mid.first() {
        recommended = Some(x.key.clone());
        flags.push(m("noHdBest").with("min", MIN_H).with("w", x.w).with("h", x.h));
    } else if !gallery.is_empty() {
        flags.push(m("noHdSmall").with("min", MIN_H));
    } else if !unpublished {
        flags.push(m(if wook_links.is_empty() { "noBetterCover" } else { "wookCoversOnly" }));
    }
    if let Some(first) = wook_links.first().filter(|w| clean_hd.is_empty() && w.h >= MIN_H) {
        flags.push(m("wookHd").with("w", first.w).with("h", first.h));
    }
    if let Some(a) = matched.first() {
        notes.push(m("isbnMatchesApple").with("isbn", opt_str(&a.isbn_in_art)).with("store", a.store.to_uppercase()));
    }

    // --- Book published under several titles: not decided here, asked (with the reason when known)
    static BRACKET_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\d+\]$").unwrap());
    let mut title_question = None;
    if let Some(tv) = c.title_variants.as_ref().filter(|_| !foreign) {
        let canonical = tv.canonical.clone().unwrap_or_default();
        if let Some(canon) = canonical.title.as_deref().filter(|t| !t.is_empty()) {
            let prefix = format!("{} ", norm(canon));
            let real: Vec<_> = tv
                .variants
                .iter()
                .filter(|v| !LANGUAGES.contains(&v.title.as_str()) && !v.title.to_lowercase().contains("abridged"))
                .filter(|v| !BRACKET_END.is_match(&v.title) && !norm(&v.title).starts_with(&prefix))
                .collect();
            if let Some(other) = real.first() {
                let year = head(opt_str(&canonical.date), 4);
                let opt = |title: String, label: Message| TitleOption { title, label };
                title_question = Some(TitleQuestion {
                    reason: m("titleVariants"),
                    options: vec![
                        opt(canon.to_string(), m("originalTitle").with("year", year)),
                        opt(other.title.clone(), m("otherTitle").with("year", opt_str(&other.year))),
                        opt(format!("{canon} ({})", other.title), m("bothOriginalFirst")),
                        opt(format!("{} ({canon})", other.title), m("bothOtherFirst")),
                    ],
                    decided: Some(false),
                });
            }
        }
    }

    // --- Tags: fixed list of genres and forms, following the user's settings
    let mut tags_replace = false;
    if let Some(cfg) = config.tags.as_ref().filter(|_| !unpublished) {
        let formats: Vec<String> = cur.formats.iter().map(|f| f.fmt.clone()).collect();
        let p = propose_tags(c, isf.as_ref().and_then(|i| i.kind.as_deref()), &formats, &cfg.protected, prop.tags.as_deref().unwrap_or(&[]));
        prop.tags = Some(p.tags.clone());
        tags_replace = cfg.replace;
        if !p.explain.is_empty() {
            let explain: Vec<Value> =
                p.explain.iter().map(|(t, s)| serde_json::json!({ "tag": t, "sources": s })).collect();
            sources.insert("tags".into(), vec![m("tagsVote").with("tags", explain)]);
        }
        if p.unsure {
            flags.push(m("tagsUnsure").with("tags", p.tags.clone()));
        } else if !p.has_genre {
            flags.push(m("noGenre"));
        }
    }

    // --- Language: the text's own, otherwise the one the file declares
    let txt_lang = file.text_language.clone().filter(|l| !l.is_empty());
    let decl = &file.declared_languages;
    let want: Vec<String> = book_langs.clone();
    prop.languages = want.clone();
    let as_set = |v: &[String]| v.iter().cloned().collect::<HashSet<_>>();
    if as_set(&want) != as_set(&cur.languages) {
        sources.insert("languages".into(), src(if txt_lang.is_some() { "languageText" } else { "languageDeclared" }));
    }
    if let Some(l) = &txt_lang
        && !decl.is_empty() && !decl.contains(l) {
            notes.push(m("languageMismatch").with("declared", decl.clone()).with("text", l.as_str()));
        }
    if want.is_empty() {
        flags.push(m("languageUnknown"));
    }

    // --- Decisions taken book by book (AI or user)
    if let Some(tq) = &ov.title_question {
        let mut q = title_question.take().unwrap_or_default();
        if let Some(r) = &tq.reason {
            q.reason = Message::text(r);
        }
        if let Some(opts) = &tq.options {
            q.options = opts.iter().map(|(t, l)| TitleOption { title: t.clone(), label: Message::text(l) }).collect();
        }
        if tq.decided.is_some() {
            q.decided = tq.decided;
        }
        title_question = Some(q);
    }
    for (k, v) in &ov.proposed {
        apply_field(&mut prop, k, v);
    }
    let set = |k: &str| ov.proposed.contains_key(k);
    if set("series") || set("series_index") {
        // series decided book by book: Hardcover's opinion no longer applies
        flags.retain(|f| !(hc_flags.contains(f) && matches!(f.code.as_str(), "hcRank" | "hcSeriesOnly")));
    }
    if set("tags") {
        flags.retain(|f| !matches!(f.code.as_str(), "tagsUnsure" | "noGenre"));
    }
    if set("languages") {
        flags.retain(|f| f.code != "languageUnknown");
    }
    if set("pubdate") {
        // date decided book by book, with its reason
        flags.retain(|f| !matches!(f.code.as_str(), "wikiDateDiffers" | "hcDateDiffers" | "isfdbHcDate"));
    }
    for (k, v) in &ov.sources {
        if let Some(text) = v.as_str() {
            sources.insert(camel(k), vec![Message::text(text)]);
        }
    }
    flags.retain(|f| !ov.drop_flags.iter().any(|d| *d == f.code || *d == legacy::render(f)));
    flags.extend(ov.flags.iter().map(|f| Message::text(f)));
    if ov.drop_all_flags {
        flags = ov.flags.iter().map(|f| Message::text(f)).collect();
    }
    notes.extend(ov.notes.iter().map(|n| Message::text(n)));
    if let Some(rec) = &ov.cover_recommended {
        recommended = rec.clone();
    }

    Decision {
        id: c.id,
        path: cur.path.clone(),
        current: CurrentView {
            title: cur.title.clone(),
            authors: cur.authors.clone(),
            series: cur.series.clone(),
            series_index: cur.series_index,
            pubdate: cur.pubdate.clone(),
            comments_len: cur.comments_len,
            cover: cur.cover.clone(),
            formats: cur.formats.iter().map(|f| f.fmt.clone()).collect(),
            cycle: cur.cycle.clone(),
            cycle_index: cur.cycle_index,
            tags: cur.tags.clone(),
            languages: cur.languages.clone(),
        },
        tags_replace,
        kind: guess.map(|g| g.kind.clone()),
        wookieepedia: wook.and_then(|w| w.page.clone()),
        wook_links,
        proposed: prop,
        sources,
        flags,
        notes,
        covers: gallery,
        cover_recommended: recommended,
        title_question,
        cover_brief: ov.cover_brief.clone(),
    }
}

/// The catalogue's title when ours is it with more around it: "Skyward 1 - Vers les étoiles" →
/// "Vers les étoiles", in our own capitals. None when they are the same title (the catalogue's
/// lower case, "La horde du contrevent", is not a change) or when ours does not hold it.
fn title_within(ours: &str, theirs: &str) -> Option<String> {
    let (o, t) = (norm(ours), norm(theirs));
    if t.chars().count() < 3 || o == t || !o.contains(&t) {
        return None;
    }
    // what is taken away must be a series and its number, not a subtitle
    let rest = o.replacen(&t, "", 1);
    if !rest.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let (lo, lt) = (ours.to_lowercase(), theirs.to_lowercase());
    match lo.find(&lt) {
        Some(at) if lo.len() == ours.len() => Some(ours[at..at + lt.len()].to_string()),
        _ => Some(theirs.to_string()),
    }
}

/// First item with the largest key (Python's `max` keeps the first on ties).
fn first_max<T, I: Iterator<Item = T>>(items: I, key: impl Fn(&T) -> usize) -> Option<T> {
    let mut best: Option<(usize, T)> = None;
    for x in items {
        let k = key(&x);
        if best.as_ref().is_none_or(|(b, _)| k > *b) {
            best = Some((k, x));
        }
    }
    best.map(|(_, x)| x)
}

/// "series_index" → "seriesIndex".
fn camel(k: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for ch in k.chars() {
        if ch == '_' {
            up = true;
        } else if up {
            out.extend(ch.to_uppercase());
            up = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// Applies one field decided book by book.
fn apply_field(prop: &mut Proposed, key: &str, v: &Value) {
    let s = || v.as_str().map(String::from);
    let list = || v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>());
    match key {
        "title" => prop.title = s().unwrap_or_default(),
        "authors" => prop.authors = list().unwrap_or_default(),
        "series" => prop.series = s(),
        "series_index" => prop.series_index = v.as_f64(),
        "pubdate" => prop.pubdate = s(),
        "comments_html" => prop.comments_html = s(),
        "cycle" => {
            prop.cycle = s();
            prop.has_cycle = true;
        }
        "cycle_index" => prop.cycle_index = v.as_f64(),
        "tags" => prop.tags = list(),
        "languages" => prop.languages = list().unwrap_or_default(),
        _ => {}
    }
}

/// Arbitrates a whole batch and sorts it by series, number and title.
pub fn arbitrate_batch(evidence: &[Evidence], overrides: &HashMap<i64, Override>, config: &SortConfig) -> Batch {
    let none = Override::default();
    let mut books: Vec<Decision> = evidence.iter().map(|c| arbitrate(c, overrides.get(&c.id).unwrap_or(&none), config)).collect();
    books.sort_by(|a, b| {
        let key = |d: &Decision| (d.proposed.series.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "~".into()), d.proposed.series_index.unwrap_or(0.0));
        let (ka, kb) = (key(a), key(b));
        ka.0.cmp(&kb.0).then(ka.1.partial_cmp(&kb.1).unwrap_or(std::cmp::Ordering::Equal)).then(a.proposed.title.cmp(&b.proposed.title))
    });
    Batch {
        min_cover_height: MIN_H,
        mid_cover_height: MID_H,
        cycle_column: books.iter().any(|b| b.proposed.has_cycle).then(|| "#cycle".to_string()),
        books,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn book(extra: Value) -> Evidence {
        let mut v = json!({
            "id": 1,
            "current": {"id": 1, "title": "Red Star Rising [3]", "authors": ["Anne McCaffrey"], "series": null,
                        "series_index": 1.0, "pubdate": "2005-06-01", "comments_len": 500, "path": "x", "languages": ["eng"]},
        });
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        serde_json::from_value(v).unwrap()
    }

    fn run(c: &Evidence) -> Decision {
        arbitrate(c, &Override::default(), &SortConfig::default())
    }

    #[test]
    fn a_book_alone_in_its_series_has_none() {
        let evidence = |count: u32| -> Evidence {
            serde_json::from_value(json!({
                "id": 1,
                "current": {"id": 1, "title": "1984", "authors": ["George Orwell"]},
                "isfdb": [{"title": "1984", "authors": ["George Orwell"], "date": "1950-07-00", "type": "NOVEL", "series": "Nineteen Eighty-Four", "series_number": "1", "series_count": count, "variant_of": "Nineteen Eighty-Four"}],
                "title_variants": {"canonical": {"title": "Nineteen Eighty-Four", "date": "1949-06-08"}, "variants": [{"title": "1984", "year": "1950"}]},
            }))
            .unwrap()
        };
        let own = SortConfig { own_rules: true, ..Default::default() };
        let alone = arbitrate(&evidence(1), &Override::default(), &own);
        assert_eq!(alone.proposed.series, None);
        assert!(alone.notes.contains(&m("singleBookSeries").with("series", "Nineteen Eighty-Four")));
        // the first publication is the work's, even though only the other title was collected
        assert_eq!(alone.proposed.pubdate.as_deref().map(|d| &d[..7]), Some("1949-06"));
        // a series named after its world: the world is the cycle, the rest is the series
        let world = |series: &str, current_cycle: Option<&str>| -> Evidence {
            serde_json::from_value(json!({
                "id": 1,
                "current": {"id": 1, "title": "The Survivors", "authors": ["Dan Willis"], "cycle": current_cycle},
                "isfdb": [{"title": "The Survivors", "authors": ["Dan Willis"], "date": "2008-11-00", "type": "NOVEL", "series": series, "series_number": "2", "series_count": 4}],
            }))
            .unwrap()
        };
        let split = arbitrate(&world("Dragonlance: The Anvil of Time", None), &Override::default(), &own);
        assert_eq!((split.proposed.series.as_deref(), split.proposed.series_index), (Some("The Anvil of Time"), Some(2.0)));
        assert_eq!((split.proposed.cycle.as_deref(), split.proposed.cycle_index, split.proposed.has_cycle), (Some("Dragonlance"), None, true));
        // a cycle the book already has stays; the scripts' own batches are not touched
        let kept = arbitrate(&world("Dragonlance: The Anvil of Time", Some("Krynn")), &Override::default(), &own);
        assert_eq!((kept.proposed.series.as_deref(), kept.proposed.has_cycle), (Some("The Anvil of Time"), false));
        let scripts = arbitrate(&world("Dragonlance: The Anvil of Time", None), &Override::default(), &SortConfig::default());
        assert_eq!(scripts.proposed.series.as_deref(), Some("Dragonlance: The Anvil of Time"));

        // the cycle's number: the book's place in the whole saga on ISFDB, said where it comes from
        let placed = |current_cycle: Option<&str>, current_index: Option<f64>, saga: &str| -> Evidence {
            serde_json::from_value(json!({
                "id": 1,
                "current": {"id": 1, "title": "Brothers in Arms", "authors": ["Margaret Weis"], "cycle": current_cycle, "cycle_index": current_index},
                "isfdb": [{"title": "Brothers in Arms", "authors": ["Don Perrin", "Margaret Weis"], "date": "1999-08-00", "type": "NOVEL",
                           "series": "Dragonlance: Raistlin Chronicles", "series_number": "2", "series_count": 2,
                           "saga": [{"name": saga, "position": 131, "total": 245}]}],
            }))
            .unwrap()
        };
        let numbered = arbitrate(&placed(None, None, "Dragonlance"), &Override::default(), &own);
        assert_eq!((numbered.proposed.cycle.as_deref(), numbered.proposed.cycle_index), (Some("Dragonlance"), Some(131.0)));
        let said = &numbered.sources["cycle"];
        assert_eq!(said.last().map(|m| (m.code.as_str(), m.params.get("position").cloned())), Some(("isfdbSagaPlace", Some(json!(131)))));
        // the cycle the book already has, by its name or with "Universe"
        let added = arbitrate(&placed(Some("Forgotten Realms"), None, "Forgotten Realms Universe"), &Override::default(), &own);
        assert_eq!((added.proposed.cycle.as_deref(), added.proposed.cycle_index, added.proposed.has_cycle), (Some("Forgotten Realms"), Some(131.0), true));
        // a number given otherwise (the place among the books owned) gives way; the right one stays
        let older = arbitrate(&placed(Some("Dragonlance"), Some(12.0), "Dragonlance"), &Override::default(), &own);
        assert_eq!((older.proposed.cycle.as_deref(), older.proposed.cycle_index, older.proposed.has_cycle), (Some("Dragonlance"), Some(131.0), true));
        let right = arbitrate(&placed(Some("Dragonlance"), Some(131.0), "Dragonlance"), &Override::default(), &own);
        assert_eq!((right.proposed.cycle_index, right.proposed.has_cycle), (None, false));
        // another saga says nothing
        let other = arbitrate(&placed(Some("Krynn"), None, "Dragonlance"), &Override::default(), &own);
        assert_eq!((other.proposed.cycle_index, other.proposed.has_cycle), (None, false));

        // the saga ISFDB says the series is part of is the cycle of a book that has none
        let within = |series: &str, sagas: serde_json::Value, language: &str| -> Evidence {
            serde_json::from_value(json!({
                "id": 1,
                "current": {"id": 1, "title": "The Shattered Chain", "authors": ["Marion Zimmer Bradley"], "languages": [language]},
                "isfdb": [{"title": "The Shattered Chain", "authors": ["Marion Zimmer Bradley"], "date": "1976-04-00", "type": "NOVEL",
                           "series": series, "series_number": "1", "series_count": 3, "saga": sagas}],
            }))
            .unwrap()
        };
        let darkover = json!([{"name": "Darkover", "position": 12, "total": 40}, {"name": "Wider Worlds", "position": 30, "total": 90}]);
        let inside = arbitrate(&within("Renunciates", darkover.clone(), "eng"), &Override::default(), &own);
        assert_eq!((inside.proposed.series.as_deref(), inside.proposed.series_index), (Some("Renunciates"), Some(1.0)));
        // (the nearest saga, with the book's place in it)
        assert_eq!((inside.proposed.cycle.as_deref(), inside.proposed.cycle_index, inside.proposed.has_cycle), (Some("Darkover"), Some(12.0), true));
        assert_eq!(inside.sources["cycle"].iter().map(|m| m.code.as_str()).collect::<Vec<_>>(), vec!["isfdb", "isfdbSagaPlace"]);
        // a saga named "… Universe" gives the cycle of the same name
        let universe = arbitrate(&within("Renunciates", json!([{"name": "Darkover Universe", "position": 12, "total": 40}]), "eng"), &Override::default(), &own);
        assert_eq!((universe.proposed.cycle.as_deref(), universe.proposed.cycle_index), (Some("Darkover"), Some(12.0)));
        // the series itself under another name is no cycle
        let itself = arbitrate(&within("Darkover", json!([{"name": "Darkover Universe", "position": 12, "total": 40}]), "eng"), &Override::default(), &own);
        assert_eq!((itself.proposed.series.as_deref(), itself.proposed.cycle.as_deref(), itself.proposed.has_cycle), (Some("Darkover"), None, false));
        // a book in another language is not given a cycle under its English name; nor are the scripts' batches
        let french = arbitrate(&within("Renunciates", darkover.clone(), "fra"), &Override::default(), &own);
        assert_eq!((french.proposed.cycle.as_deref(), french.proposed.has_cycle), (None, false));
        let scripts = arbitrate(&within("Renunciates", darkover, "eng"), &Override::default(), &SortConfig::default());
        assert_eq!((scripts.proposed.cycle.as_deref(), scripts.proposed.has_cycle), (None, false));
        // the first book of a series that is only beginning keeps its series
        let now = SortConfig { own_rules: true, today: Some("1951-03-01".into()), ..Default::default() };
        let beginning = arbitrate(&evidence(1), &Override::default(), &now);
        assert_eq!((beginning.proposed.series.as_deref(), beginning.proposed.series_index), (Some("Nineteen Eighty-Four"), Some(1.0)));
        assert!(beginning.notes.iter().all(|n| n.code != "singleBookSeries"));
        let later = SortConfig { own_rules: true, today: Some("2026-11-24".into()), ..Default::default() };
        assert_eq!(arbitrate(&evidence(1), &Override::default(), &later).proposed.series, None);
        // a real series keeps its name and number
        let several = arbitrate(&evidence(3), &Override::default(), &own);
        assert_eq!((several.proposed.series.as_deref(), several.proposed.series_index), (Some("Nineteen Eighty-Four"), Some(1.0)));
        // batches prepared by the scripts keep the scripts' decisions
        let scripts = arbitrate(&evidence(1), &Override::default(), &SortConfig::default());
        assert_eq!(scripts.proposed.series.as_deref(), Some("Nineteen Eighty-Four"));
        assert_eq!(scripts.proposed.pubdate.as_deref().map(|d| &d[..7]), Some("1950-07"));
    }

    #[test]
    fn variant_title_takes_the_original_date() {
        let d = run(&book(json!({"isfdb": [
            {"title": "Dragonseye", "authors": ["Anne McCaffrey"], "date": "1997-02-00", "type": "NOVEL", "variant_of": "Red Star Rising"},
            {"title": "Red Star Rising", "authors": ["Anne McCaffrey"], "date": "1996-08-00", "type": "NOVEL"}
        ]})));
        assert_eq!(d.proposed.title, "Red Star Rising");
        assert_eq!(d.sources["title"], src("numberRemoved"));
        assert_eq!(d.proposed.pubdate.as_deref(), Some("1996-08-01"));
        assert_eq!(d.notes[0], m("originallyTitled").with("title", "Red Star Rising"));
    }

    #[test]
    fn a_number_in_front_of_the_title_is_removed() {
        let mut c = book(json!({}));
        c.current.title = "01 Lord of the Silver Bow".into();
        let d = run(&c);
        assert_eq!(d.proposed.title, "Lord of the Silver Bow");
        assert_eq!(d.sources["title"], src("numberRemoved"));
    }

    #[test]
    fn wikipedia_adds_the_month() {
        let d = run(&book(json!({
            "isfdb": [{"title": "Red Star Rising", "authors": ["Anne McCaffrey"], "date": "1996-00-00", "type": "NOVEL"}],
            "wiki": {"year": "1996", "month": 8}
        })));
        assert_eq!(d.proposed.pubdate.as_deref(), Some("1996-08-01"));
        assert_eq!(d.sources["pubdate"], vec![m("isfdb"), m("wikipediaMonth")]);
    }

    #[test]
    fn two_sources_outvote_isfdb() {
        let d = run(&book(json!({
            "isfdb": [{"title": "Red Star Rising", "authors": ["Anne McCaffrey"], "date": "1990-03-00", "type": "NOVEL"}],
            "hardcover": {"release_year": 1991, "series": []},
            "ol": {"first_publish_year": 1991, "exact_title_match": true}
        })));
        assert_eq!(d.proposed.pubdate.as_deref(), Some("1991-01-01"));
        assert_eq!(d.sources["pubdate"][0].code, "hardcoverVote");
        assert_eq!(d.sources["pubdate"][0].str("agree"), "Open Library");
        assert!(d.notes.contains(&m("dateVoted").with("isfdbYear", "1990").with("year", "1991")));
    }

    #[test]
    fn recommends_a_clean_hd_cover_over_scans() {
        let d = run(&book(json!({
            "apple": [{"art_base": "https://a/x", "dims": [1400, 2100], "store": "us", "trackId": 7}],
            "ol": {"covers": [{"id": 3, "w": 1800, "h": 2700, "source_url": "https://archive.org/x"}]}
        })));
        assert_eq!(d.cover_recommended.as_deref(), Some("apple:us:7"));
        let d = run(&book(json!({"ol": {"covers": [{"id": 3, "w": 1800, "h": 2700, "source_url": "https://archive.org/x"}]}})));
        assert_eq!(d.cover_recommended, None);
        assert!(d.flags.contains(&m("hdScansOnly")));
    }

    #[test]
    fn a_decision_overrides_and_drops_alerts() {
        let c = book(json!({}));
        assert!(run(&c).flags.contains(&m("notInIsfdb")));
        let ov: Override = serde_json::from_value(json!({
            "proposed": {"series": "Dragonriders of Pern", "series_index": 4},
            "sources": {"series": "decision: reading order"},
            "drop_flags": ["notInIsfdb"]
        }))
        .unwrap();
        let d = arbitrate(&c, &ov, &SortConfig::default());
        assert_eq!(d.proposed.series.as_deref(), Some("Dragonriders of Pern"));
        assert_eq!(d.proposed.series_index, Some(4.0));
        assert_eq!(d.sources["series"], vec![Message::text("decision: reading order")]);
        assert!(!d.flags.contains(&m("notInIsfdb")));
    }

    #[test]
    fn a_book_in_french_keeps_french_names() {
        let translated: Evidence = serde_json::from_value(json!({
            "id": 1,
            "current": {"id": 1, "title": "Skyward 1 - Vers les étoiles", "authors": ["Brandon Sanderson"], "pubdate": "2019-05-01", "comments_len": 0, "languages": ["fra"]},
            "file": {"text_language": "fra", "isbns": ["9782075107458"]},
            "isfdb": [{"title": "Skyward", "authors": ["Brandon Sanderson"], "date": "2018-11-06", "type": "NOVEL", "series": "Skyward", "series_number": "1", "series_count": 4, "language": "English"}],
            "title_variants": {"canonical": {"title": "Skyward", "date": "2018-11-06"}, "variants": [{"title": "Starsight", "year": "2019"}]},
            "hardcover": {"series": [{"name": "Skyward", "position": 1.0, "featured": true}], "release_year": 2018, "description": "An English summary long enough to be taken as the book's summary if nothing stopped it. ".repeat(3)},
            "apple": [
                {"store": "us", "trackId": 1, "art_base": "https://a/us", "dims": [1600, 2400], "description": "English text. ".repeat(50)},
                {"store": "fr", "trackId": 2, "art_base": "https://a/fr", "dims": [1400, 2100], "description": "Un texte en français. ".repeat(30)}
            ],
            "bnf": {"editions": [{"title": "Vers les étoiles", "authors": ["Brandon Sanderson"], "translators": ["Mélanie Fazi"], "year": "2019", "original_titles": ["Skyward"],
                                  "series": [{"name": "Skyward", "number": "1"}], "mine": true}]}
        }))
        .unwrap();
        let d = arbitrate(&translated, &Override::default(), &SortConfig { own_rules: true, ..Default::default() });
        // the edition's title, in the book's own capitals; never ISFDB's English one
        assert_eq!(d.proposed.title, "Vers les étoiles");
        assert_eq!((d.proposed.series.as_deref(), d.proposed.series_index), (Some("Skyward"), Some(1.0)));
        // the first publication is still the work's
        assert_eq!(d.proposed.pubdate.as_deref().map(|p| &p[..4]), Some("2018"));
        // a summary in French, from the French store
        assert!(d.proposed.comments_html.as_deref().is_some_and(|c| c.contains("français")));
        assert_eq!(d.sources["comments"], vec![m("apple").with("store", "FR")]);
        // no question about English titles, and the original title said
        assert!(d.title_question.is_none());
        assert!(d.notes.contains(&m("bnfOriginalTitle").with("title", "Skyward")));

        // written in French, not in ISFDB: the series under its French name, the oldest edition's
        // year, no ISFDB alert, and no English summary when there is no French one
        let french: Evidence = serde_json::from_value(json!({
            "id": 2,
            "current": {"id": 2, "title": "Le Roi de fer |1]", "authors": ["Maurice Druon"], "series": "Rois Maudits", "series_index": 1.0, "pubdate": "2014-01-01", "comments_len": 0, "languages": ["fra"]},
            "file": {"text_language": "fra"},
            "hardcover": {"series": [{"name": "The Accursed Kings", "position": 1.0, "featured": true}], "description": "An English summary long enough to be taken as the book's summary if nothing stopped it. ".repeat(3)},
            "bnf": {"editions": [
                {"title": "Le roi de fer", "authors": ["Maurice Druon"], "year": "2014", "series": [{"name": "Les Rois maudits", "number": "1"}]},
                {"title": "Le roi de fer", "authors": ["Maurice Druon"], "year": "1955", "series": []}
            ]}
        }))
        .unwrap();
        let d = arbitrate(&french, &Override::default(), &SortConfig { own_rules: true, ..Default::default() });
        assert_eq!(d.proposed.title, "Le Roi de fer");
        assert_eq!(d.proposed.series.as_deref(), Some("Les Rois maudits"));
        assert_eq!(d.proposed.pubdate.as_deref(), Some("1955-01-01"));
        assert_eq!(d.sources["pubdate"], src("bnfOldest"));
        assert!(!d.flags.iter().any(|f| f.code == "notInIsfdb" || f.code == "hcSeriesOnly"));
        assert!(d.proposed.comments_html.is_none() && d.flags.iter().any(|f| f.code == "noSummaryInLanguage"));
        assert_eq!(title_within("Les Lames du Cardinal", "Les lames du cardinal"), None);
        assert_eq!(title_within("Mortimer : une histoire", "Mortimer"), None);
    }
}
