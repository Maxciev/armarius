//! Tags: from the sources' loose genre labels to a fixed list of genres and forms (in English,
//! translated by the interface). Port of `genres.py`.
//!
//! Voting rule: each source counts once per tag (the user's current tags count half). A tag is
//! kept from 2 points, so when two independent sources agree.

use super::evidence::Evidence;
use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

/// Tag → patterns recognised in the sources' labels (lower case).
const GENRES: &[(&str, &[&str])] = &[
    ("Fantasy", &[r"\bfantasy\b", r"\bfantastique\b", r"\bfantástico\b"]),
    ("Epic Fantasy", &[r"\bepic\b", r"high fantasy"]),
    ("Urban Fantasy", &[r"urban fantasy", r"fantasy\s*[-/:]\s*urban"]),
    ("Dark Fantasy", &[r"dark fantasy"]),
    ("Humorous Fantasy", &[r"humou?rous fantasy", r"comic fantasy", r"fantasy\s*[-/:]\s*humou?r"]),
    ("Sword & Sorcery", &[r"sword (&|and) sorcery"]),
    ("Science Fiction", &[r"science[- ]fiction", r"\bsci-?fi\b(?! & fantasy)", r"^sf$", r"ciencia ficci"]),
    ("Space Opera", &[r"space opera"]),
    ("Military Science Fiction", &[r"military (science fiction|sf|sci-?fi)", r"science fiction\s*[-/:]\s*military"]),
    ("Hard Science Fiction", &[r"hard (science fiction|sf|sci-?fi)"]),
    ("Cyberpunk", &[r"cyberpunk"]),
    ("Dystopian", &[r"dystopi"]),
    ("Post-Apocalyptic", &[r"apocalyptic", r"apocalyptique"]),
    ("Time Travel", &[r"time travel"]),
    ("Alternate History", &[r"alternat(e|ive) history", r"uchroni"]),
    ("Steampunk", &[r"steampunk"]),
    ("Superheroes", &[r"superhero"]),
    ("Horror", &[r"\bhorror\b", r"\bterror\b", r"\bhorreur\b", r"épouvante"]),
    ("Mystery", &[r"\bmyster", r"\bdetective", r"crime", r"polici", r"\bpolars?\b"]),
    ("Thriller", &[r"thriller", r"suspense"]),
    ("Historical Fiction", &[r"historical fiction", r"fiction\s*[-/:]\s*historical", r"^historical$", r"romans? historiques?", r"fiction historique"]),
    ("Romance", &[r"\bromance\b", r"sentimenta"]),
    ("Humor", &[r"^humou?r$", r"humou?rous fiction", r"fiction\s*[-/:]\s*humou?rous", r"^humour$"]),
    ("Classics", &[r"^classics?$", r"fiction\s*[-/:]\s*classics", r"^classiques?$"]),
    ("Literary Fiction", &[r"literary fiction", r"^literary$"]),
    ("Poetry", &[r"\bpoetry\b", r"^poems?$", r"\bpoésie\b"]),
    ("Magic", &[r"^magic$", r"fantasy & magic", r"magic\s*[-/:]"]),
    ("Dragons", &[r"dragons"]),
    ("Young Adult", &[r"young adult", r"\bteen\b", r"^ya$", r"jeunes? adultes?", r"\badolescents?\b"]),
    ("Middle Grade", &[r"middle grade", r"children'?s", r"juvenile fiction", r"\bkids\b", r"^jeunesse$"]),
    ("Media Tie-In", &[r"media tie-in", r"tie-in"]),
    ("Graphic Novel", &[r"graphic novel", r"\bcomics?\b", r"bandes? dessin"]),
    ("Short Stories", &[r"short stories", r"^ss$", r"^nouvelles$"]),
    ("Anthology", &[r"antholog"]),
    ("Non-Fiction", &[r"non-?fiction", r"^essays?$", r"^essais?$"]),
];

/// Forms: decided by the ISFDB record, the file format or the AI, not by vote.
pub const FORMS: &[&str] = &["Short Story", "Novella", "Short Stories", "Anthology", "Omnibus", "Graphic Novel", "Early Draft", "Non-Fiction"];

/// Every tag the engine may propose.
pub fn vocabulary() -> Vec<&'static str> {
    let mut v: Vec<&str> = GENRES.iter().map(|(t, _)| *t).collect();
    v.extend(FORMS.iter().filter(|f| !v.contains(f)).copied().collect::<Vec<_>>());
    v
}

/// Genre tags (not forms).
pub fn is_genre(tag: &str) -> bool {
    GENRES.iter().any(|(t, _)| *t == tag) && !FORMS.contains(&tag)
}

fn isfdb_form(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "NOVELLA" => "Novella",
        "COLLECTION" => "Short Stories",
        "ANTHOLOGY" => "Anthology",
        "OMNIBUS" => "Omnibus",
        "NONFICTION" => "Non-Fiction",
        _ => return None,
    })
}

/// A sub-genre implies its genre ("Space Opera" → "Science Fiction").
fn implies(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "Epic Fantasy" | "Urban Fantasy" | "Dark Fantasy" | "Humorous Fantasy" | "Sword & Sorcery" => "Fantasy",
        "Space Opera" | "Military Science Fiction" | "Hard Science Fiction" | "Cyberpunk" | "Time Travel" => "Science Fiction",
        _ => return None,
    })
}

/// Sources in voting order, with their weight.
pub const SOURCES: &[(&str, f64)] = &[("apple", 1.0), ("hardcover", 1.0), ("gbooks", 1.0), ("ol", 1.0), ("calibre", 0.5)];

static PATTERNS: LazyLock<Vec<(&'static str, Vec<FancyRegex>)>> =
    LazyLock::new(|| GENRES.iter().map(|(t, ps)| (*t, ps.iter().map(|p| FancyRegex::new(p).unwrap()).collect())).collect());

/// Raw genre labels grouped by record (one record = one edition) for each source.
fn records_by_source(c: &Evidence) -> Vec<(&'static str, Vec<Vec<String>>)> {
    let apple = c
        .apple
        .iter()
        .filter(|a| !a.genres.is_empty())
        .map(|a| a.genres.iter().filter(|g| *g != "Books").take(1).cloned().collect())
        .collect();
    let hardcover = match &c.hardcover {
        Some(h) if !h.genres.is_empty() => vec![h.genres.iter().take(5).cloned().collect()],
        _ => vec![],
    };
    let gbooks = c.gbooks.iter().filter(|g| !g.categories.is_empty()).map(|g| g.categories.clone()).collect();
    let ol = match &c.ol {
        Some(o) if !o.subjects.is_empty() => vec![o.subjects.clone()],
        _ => vec![],
    };
    let calibre = if c.current.tags.is_empty() { vec![] } else { vec![c.current.tags.clone()] };
    vec![("apple", apple), ("hardcover", hardcover), ("gbooks", gbooks), ("ol", ol), ("calibre", calibre)]
}

/// Tags recognised in a list of labels.
fn tags_of(labels: &[String]) -> BTreeSet<&'static str> {
    static AMBIGUOUS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(science[- ]fiction|sci-?fi|\bsf\b).*(fantasy)|(fantasy).*(science[- ]fiction|sci-?fi|\bsf\b)").unwrap()
    });
    static SPLIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*[/;,]\s*|\s+-\s+").unwrap());
    let mut hit = BTreeSet::new();
    for label in labels {
        let low = label.trim().to_lowercase();
        // "Sci-Fi & Fantasy" ("Science-fiction et fantasy") decides nothing
        if AMBIGUOUS.is_match(&low) {
            continue;
        }
        // a compound label ("Fiction / Fantasy / Epic") counts for each of its parts
        let mut parts = vec![low.clone()];
        parts.extend(SPLIT.split(&low).map(str::trim).filter(|p| !p.is_empty()).map(String::from));
        for (tag, pats) in PATTERNS.iter() {
            if pats.iter().any(|p| parts.iter().any(|part| p.is_match(part).unwrap_or(false))) {
                hit.insert(*tag);
            }
        }
    }
    hit
}

/// Score of each tag, and which sources voted for it.
pub fn vote(c: &Evidence) -> (HashMap<&'static str, f64>, HashMap<&'static str, Vec<&'static str>>) {
    let mut score: HashMap<&str, f64> = HashMap::new();
    let mut why: HashMap<&str, Vec<&str>> = HashMap::new();
    for (src, recs) in records_by_source(c) {
        let weight = SOURCES.iter().find(|(s, _)| *s == src).map(|(_, w)| *w).unwrap_or(1.0);
        let per: Vec<BTreeSet<&str>> = recs.iter().map(|r| tags_of(r)).collect();
        let all: BTreeSet<&str> = per.iter().flatten().copied().collect();
        for tag in all {
            // a source with several records (one per edition) must show the tag on at least half of them
            if per.iter().filter(|p| p.contains(tag)).count() * 2 >= per.len() {
                *score.entry(tag).or_default() += weight;
                why.entry(tag).or_default().push(src);
            }
        }
    }
    (score, why)
}

/// Proposed tags: voted genres + form + protected tags already there + imposed tags (AI, saga).
pub struct TagProposal {
    pub tags: Vec<String>,
    /// Kept genre → sources that agree.
    pub explain: BTreeMap<String, Vec<String>>,
    /// No two sources agree: the best placed main genre was taken.
    pub unsure: bool,
}

pub fn propose_tags(c: &Evidence, isfdb_type: Option<&str>, formats: &[String], protected: &[String], extra: &[String]) -> TagProposal {
    let (score, why) = vote(c);
    let s = |t: &str| score.get(t).copied().unwrap_or(0.0);
    let mut kept: BTreeSet<&str> = score.iter().filter(|(t, v)| **v >= 2.0 && !FORMS.contains(t)).map(|(t, _)| *t).collect();
    for t in kept.clone() {
        if let Some(i) = implies(t) {
            kept.insert(i);
        }
    }
    // one audience only
    if kept.contains("Middle Grade") && kept.contains("Young Adult") && s("Middle Grade") != s("Young Adult") {
        kept.remove(if s("Middle Grade") <= s("Young Adult") { "Middle Grade" } else { "Young Adult" });
    }
    let mut unsure = false;
    if kept.is_empty() {
        let base: Vec<&str> = ["Fantasy", "Science Fiction", "Horror", "Mystery", "Thriller"].into_iter().filter(|t| s(t) > 0.0).collect();
        // first of the best (Python's max keeps the first)
        if let Some(best) = base.iter().copied().fold(None::<&str>, |acc, t| match acc {
            Some(a) if s(a) >= s(t) => Some(a),
            _ => Some(t),
        }) {
            kept.insert(best);
            unsure = true;
        }
    }
    let mut forms: BTreeSet<&str> = BTreeSet::new();
    if let Some(f) = isfdb_type.and_then(isfdb_form) {
        forms.insert(f);
    }
    if formats.iter().any(|f| matches!(f.as_str(), "CBZ" | "CBR" | "CB7")) || s("Graphic Novel") >= 2.0 {
        forms.insert("Graphic Novel");
    }
    if s("Short Stories") >= 2.0 && matches!(isfdb_type, None | Some("COLLECTION")) {
        forms.insert("Short Stories");
    }
    // length of the text (≈ 5.8 characters per word): short story < 17,500 words, novella < 40,000
    // (Hugo/Nebula thresholds). Not for children's books: they are short without being novellas.
    let words = c.file.as_ref().and_then(|f| f.chars).unwrap_or(0) as f64 / 5.8;
    if words > 0.0
        && !forms.iter().any(|f| matches!(*f, "Graphic Novel" | "Short Stories" | "Anthology" | "Omnibus"))
        && !kept.contains("Middle Grade")
        && !matches!(isfdb_type, Some("COLLECTION" | "ANTHOLOGY" | "OMNIBUS" | "NONFICTION"))
    {
        if words < 17500.0 {
            forms.insert("Short Story");
        } else if words < 40000.0 {
            forms.insert("Novella");
        }
    }
    if forms.contains("Short Story") {
        forms.remove("Novella");
    }
    let chosen: BTreeSet<&str> = kept.union(&forms).copied().collect();
    let mine = c.current.tags.iter().filter(|t| protected.contains(t));
    let mut tags: Vec<String> = chosen.iter().map(|t| t.to_string()).collect();
    for t in extra.iter().chain(mine) {
        if !chosen.contains(t.as_str()) && !tags.contains(t) {
            tags.push(t.clone());
        }
    }
    let explain = kept
        .iter()
        .filter_map(|t| why.get(t).filter(|w| !w.is_empty()).map(|w| (t.to_string(), w.iter().map(|s| s.to_string()).collect())))
        .collect();
    TagProposal { tags, explain, unsure }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compound_labels_count_for_each_part() {
        let t = tags_of(&["Fiction / Fantasy / Epic".into()]);
        assert!(t.contains("Fantasy") && t.contains("Epic Fantasy"));
        assert!(tags_of(&["Sci-Fi & Fantasy".into()]).is_empty());
        assert!(tags_of(&["sci-fi".into()]).contains("Science Fiction"));
    }
}
