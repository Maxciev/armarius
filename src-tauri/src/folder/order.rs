//! Keys of order: what the index orders books, series and authors by, in the alphabet of a
//! language. A key is a few bytes made from a name by a collation (ICU4X, the Unicode collation
//! algorithm with the rules CLDR gives each language), such that two keys compared byte by byte
//! are in the order of their names: SQLite orders them as they are, and an index on them gives
//! the books in order without anything else to do.
//!
//! As the window compares names (`Intl.Collator` with `sensitivity: "base"` and
//! `numeric: true`): capitals and accents do not count, numbers are in their order ("Tome 2"
//! before "Tome 10"), punctuation counts.
//!
//! Why a key and not each book's place in the order: a key is the book's alone. A book written
//! writes its own keys and nothing else, where a place would move the places of every book after
//! it (half the library, on average, for one title changed). The cost is that the keys are made
//! again when the language changes (`find::order_in`), and when ICU4X changes how it makes them
//! (`VERSION`).

use icu_collator::options::{CollatorOptions, Strength};
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};
use icu_locale_core::Locale;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Changes when the keys made for a language are no longer those an earlier Armarius made (an
/// update of ICU4X, of its data, or of the options below): the index then makes every key again.
/// ICU4X says its keys may change with any of its versions: it is part of this.
pub const VERSION: &str = "icu_collator 2.4.1, primary, numeric";

/// The language the keys are made for until the window says which one it shows.
pub const DEFAULT_LANGUAGE: &str = "en";

/// One collator per language, made once (its data is compiled into Armarius).
fn collator(language: &str) -> Arc<CollatorBorrowed<'static>> {
    static MADE: OnceLock<Mutex<HashMap<String, Arc<CollatorBorrowed<'static>>>>> = OnceLock::new();
    let mut made = MADE.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(collator) = made.get(language) {
        return collator.clone();
    }
    let mut options = CollatorOptions::default();
    // (ECMA-402's "base": letters alone, not their accents nor their case)
    options.strength = Some(Strength::Primary);
    // numbers in their order: the `kn` key of the language's tag, as `numeric: true` asks
    let made_for = |tag: &str| Locale::try_from_str(&format!("{tag}-u-kn")).ok().and_then(|locale| Collator::try_new(CollatorPreferences::from(&locale), options).ok());
    let collator = made_for(language).or_else(|| made_for("und")).expect("the root collation is compiled in");
    let collator = Arc::new(collator);
    made.insert(language.to_string(), collator.clone());
    collator
}

/// The key of a name in a language's order.
pub fn key(language: &str, name: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len() * 2 + 4);
    let _ = collator(language).write_sort_key_to(name, &mut out);
    out
}

/// A maker of keys for one language, for many names.
pub struct Keys(Arc<CollatorBorrowed<'static>>);

impl Keys {
    pub fn new(language: &str) -> Self {
        Keys(collator(language))
    }

    pub fn key(&self, name: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(name.len() * 2 + 4);
        let _ = self.0.write_sort_key_to(name, &mut out);
        out
    }
}

/// "Brandon Sanderson" → "Sanderson, Brandon": how an author is filed when no book of theirs
/// alone says it (as `buildAuthors` in `src/library.ts` does).
pub fn last_name_first(name: &str) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    match parts.split_last() {
        Some((last, first)) if !first.is_empty() => format!("{last}, {}", first.join(" ")),
        _ => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_in_the_order_of_their_names() {
        fn ordered<'a>(language: &str, names: &[&'a str]) -> Vec<&'a str> {
            let mut sorted = names.to_vec();
            sorted.sort_by_key(|name| key(language, name));
            sorted
        }
        // capitals and accents do not count; numbers are in their order
        assert_eq!(key("fr", "Été"), key("fr", "ete"));
        assert_eq!(ordered("fr", &["Tome 10", "tome 2", "Tome 1"]), ["Tome 1", "tome 2", "Tome 10"]);
        // each language's alphabet: Ł after L in Polish, between L and M; Ö at the end in Turkish
        assert_eq!(ordered("pl", &["Mama", "Łódź", "Lalka"]), ["Lalka", "Łódź", "Mama"]);
        assert_eq!(ordered("tr", &["Pamuk", "Öykü", "Oyku"]), ["Oyku", "Öykü", "Pamuk"]);
        assert_eq!(ordered("en", &["Öykü", "Pamuk", "Oyku"]), ["Öykü", "Oyku", "Pamuk"]);
        // a language not known has the root's order
        assert_eq!(key("xx-not-a-tag!", "abc"), key("und", "abc"));
        assert_eq!(Keys::new("de").key("Über"), key("de", "uber"));
        assert_eq!(last_name_first("Brandon Sanderson"), "Sanderson, Brandon");
        assert_eq!(last_name_first("  Ursula K.  Le Guin "), "Guin, Ursula K. Le");
        assert_eq!(last_name_first("Homère"), "Homère");
    }

    /// Where the keys' order of a thousand names differs from the window's (`Intl.Collator`, as
    /// Node 24 gives it: `scripts/order-names.mjs`), in each of the window's 17 languages: for
    /// each language, the names that come elsewhere, as "name: the window's place / the keys'".
    fn differences() -> std::collections::BTreeMap<String, Vec<String>> {
        let fixture: serde_json::Value = serde_json::from_str(include_str!("order_names.json")).unwrap();
        let names: Vec<String> = serde_json::from_value(fixture["names"].clone()).unwrap();
        let mut out = std::collections::BTreeMap::new();
        for (language, window) in fixture["orders"].as_object().unwrap() {
            let order: Vec<usize> = serde_json::from_value(window["order"].clone()).unwrap();
            let ties: Vec<bool> = window["ties"].as_str().unwrap().chars().map(|c| c == '1').collect();
            let keys = Keys::new(language);
            let made: Vec<Vec<u8>> = names.iter().map(|name| keys.key(name)).collect();
            let mut ours: Vec<usize> = (0..names.len()).collect();
            // (a sort that keeps the first of two equal names first, as the window's)
            ours.sort_by(|a, b| made[*a].cmp(&made[*b]));
            let mut differ = Vec::new();
            for (place, (theirs, mine)) in order.iter().zip(&ours).enumerate() {
                if theirs != mine {
                    let at = ours.iter().position(|n| n == theirs).unwrap();
                    differ.push(format!("{:?}: {place} / {at}", names[*theirs]));
                }
            }
            // and two names equal for the one and not for the other
            for (place, tie) in ties.iter().enumerate().skip(1) {
                let equal = made[order[place - 1]] == made[order[place]];
                if *tie != equal {
                    differ.push(format!("{:?} and {:?}: equal for {}", names[order[place - 1]], names[order[place]], if *tie { "the window" } else { "the keys" }));
                }
            }
            out.insert(language.clone(), differ);
        }
        out
    }

    #[test]
    fn a_thousand_names_in_the_windows_order() {
        let found = differences();
        assert_eq!(found.len(), 17);
        for (language, differ) in &found {
            if !differ.is_empty() {
                println!("{language}: {} differences\n  {}", differ.len(), differ.join("\n  "));
            }
        }
        let differing: Vec<&String> = found.iter().filter(|(_, d)| !d.is_empty()).map(|(l, _)| l).collect();
        assert!(differing.is_empty(), "the keys' order differs from the window's in {differing:?}");
    }
}
