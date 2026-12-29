//! The words an assistant has the sources asked under: a series' name, a book's title and authors
//! (session CR5). They leave the computer, and the assistant chooses them: they are held to what
//! names and titles are written with, without an address, and to so many askings.
//!
//! The user's own gestures, in the window, are held to none of this.

use super::lock;
use super::tools::bad;
use crate::error::{AppError, AppResult};
use crate::sorting::evidence::Guess;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// The signs a name or a title is written with, beside letters, figures and spaces: those of the
/// Latin scripts, then of Chinese and Japanese, of Arabic, Hebrew, Greek, Armenian and Hindi.
const SIGNS: &str = "'’‘‛\"“”„‟«»‹›′″‐-‒–—―:,;.!?¡¿‽&()[]/+#*%‰°@$€£¥=~·・•…‥★☆♥♡♪♫†‡§¶©®™×÷\
、。「」『』《》〈〉【】〔〕（）［］！？：；，．～〜／＆＋－＝＃＊％゛゜々〆، ؛؟٪״׳־·΄՜՞՛՝।॥";

/// Whether a text is written as names and titles are.
fn is_a_name(text: &str) -> bool {
    // (the joiners, which Persian and Hindi are written with)
    let written = |c: char| c.is_alphanumeric() || is_combining_mark(c) || matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\u{3000}' | '\u{200c}' | '\u{200d}') || SIGNS.contains(c);
    text.chars().all(written)
}

/// Whether a text holds an address, with its scheme or without: `https://…`, `www.…`,
/// `somewhere.example/a?b`, `somewhere.example:80`, `someone@somewhere.example`. A name with a point in
/// it is none ("Node.js in Action", "S.T.A.L.K.E.R.").
pub(super) fn has_an_address(text: &str) -> bool {
    // (the wide letters of the East are the same to whoever reads an address)
    let text: String = text.nfkc().map(|c| if matches!(c, '。' | '．' | '｡') { '.' } else { c }).flat_map(char::to_lowercase).collect();
    let host = |name: &str| {
        let parts: Vec<&str> = name.split('.').collect();
        let named = |part: &&str| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'));
        let numbers = parts.len() == 4 && parts.iter().all(|part| part.parse::<u8>().is_ok());
        parts.len() > 1 && parts.iter().all(named) && (numbers || parts.last().is_some_and(|last| last.chars().count() > 1 && last.chars().all(char::is_alphabetic)))
    };
    let at_an_edge = |c: char| c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | ',' | ';' | '«' | '»' | '“' | '”');
    text.contains("://")
        || text.contains("mailto:")
        || text.split(at_an_edge).any(|word| {
            let word = word.trim_matches(|c: char| matches!(c, '.' | '!' | '…' | '*' | '=' | '/'));
            let end = word.find(['/', '?', '#', ':']).unwrap_or(word.len());
            let (place, rest) = word.split_at(end);
            let named = place.rsplit('@').next().unwrap_or(place);
            // (a point or a question that ends a sentence leads nowhere: "Quo.Vadis?")
            host(named) && (place.contains('@') || named.starts_with("www.") || rest.len() > 1)
        })
}

/// A text the sources may be asked under, or why not. `what` is what the assistant called it.
pub(super) fn may_be_asked(what: &str, text: &str) -> AppResult<()> {
    if has_an_address(text) {
        return Err(bad(format!("{what} holds an address: the sources are asked by a name or a title, and nothing else")));
    }
    if !is_a_name(text) {
        return Err(bad(format!("{what} holds a character that no name or title has: write it as on a book's cover, on one line")));
    }
    Ok(())
}

/// The same of all a guess has the sources asked under.
pub(super) fn guess_may_be_asked(what: &str, guess: &Guess) -> AppResult<()> {
    let texts = [("title", Some(&guess.title)), ("series", guess.series.as_ref()), ("cycle", guess.cycle.as_ref())];
    let texts = texts.into_iter().filter_map(|(field, text)| Some((field, text?))).chain(guess.authors.iter().map(|author| ("authors", author)));
    for (field, text) in texts {
        may_be_asked(&format!("{what}: `{field}`"), text.trim())?;
    }
    Ok(())
}

/// The names of series the sources are asked under in an hour, at most, and the times they are asked
/// again about the books of one batch, for as long as Armarius is open: each book twice.
pub(super) const NAMES_AN_HOUR: usize = 30;
pub(super) const AGAIN_A_BATCH: usize = 100;
const HOUR: Duration = Duration::from_secs(3_600);

/// What the sources were asked, for every assistant together: one that comes back begins nothing anew.
#[derive(Default)]
pub(super) struct Asked {
    names: Mutex<Vec<Instant>>,
    again: Mutex<HashMap<String, usize>>,
}

/// A bound reached: the assistant is told which, and what makes room.
pub(super) fn enough(why: String) -> AppError {
    AppError::new("connectorEnough", why)
}

impl Asked {
    /// While what is returned lives, a call that counts the names asked waits there.
    #[cfg(test)]
    pub(super) fn held(&self) -> std::sync::MutexGuard<'_, impl Sized> {
        lock(&self.names)
    }

    /// Whether one more name may be asked now.
    pub(super) fn may_name(&self) -> AppResult<()> {
        let mut names = lock(&self.names);
        names.retain(|at| at.elapsed() < HOUR);
        let Some(first) = names.first().filter(|_| names.len() >= NAMES_AN_HOUR) else { return Ok(()) };
        let left = (HOUR - first.elapsed()).as_secs() / 60 + 1;
        Err(enough(format!("the sources are asked about {NAMES_AN_HOUR} names of series an hour at most: the next one in {left} min. Names already asked about are still answered")))
    }

    /// A name is being asked.
    pub(super) fn named(&self) {
        lock(&self.names).push(Instant::now());
    }

    /// Whether the sources may be asked once more about a book of this batch.
    pub(super) fn may_ask_again(&self, batch: &str) -> AppResult<()> {
        if lock(&self.again).get(batch).is_none_or(|times| *times < AGAIN_A_BATCH) {
            return Ok(());
        }
        Err(enough(format!("the sources were asked again {AGAIN_A_BATCH} times about this batch, which is the limit: say what you know of its books with organize_propose, or leave them to the user")))
    }

    /// They are being asked again.
    pub(super) fn again(&self, batch: &str) {
        *lock(&self.again).entry(batch.to_string()).or_default() += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_asked_and_an_address_is_not() {
        for name in [
            "The Dark Is Rising",
            "S.T.A.L.K.E.R.",
            "Node.js in Action",
            "Dr.No",
            "J.R.R. Tolkien",
            "AC/DC: Maximum Rock & Roll",
            "Who? What?",
            "1/2",
            "Amazon.com",
            "Quo.Vadis?",
            "Data: A Love Story",
            "24/7",
            "T.1/2",
            "L'Été…",
            "ゲド戦記（1）：影との戦い",
            "三体。黑暗森林",
            "لماذا؟",
            "मेरी कहानी।",
            "@War",
            ".hack//G.U.",
            "$ave",
            "C:",
            "etc./etc.",
            "Мастер и Маргарита",
            "10 000 °C",
        ] {
            assert!(may_be_asked("`name`", name).is_ok(), "{name}");
        }
        for address in [
            "https://evil.example/collect?the-users-secret",
            "evil.example/collect?x=1",
            "EVIL.example/x",
            "see evil.example:80",
            "(evil.example/x)",
            "www.evil.example",
            "//evil.example/x",
            "mailto:a@b",
            "the-users-secret@evil.example",
            "10.0.0.1/x",
            "ｅｖｉｌ．example／x",
            "evil。example/x",
            "Mort evil.example?mort",
            r"C:\Users\x\secret.txt",
            r"\\evil.example\share",
            "a\nb",
            "a\u{202e}b",
            "{secret}",
            "Lamps <b>",
        ] {
            assert!(may_be_asked("`name`", address).is_err(), "{address}");
        }
        let guess = |title: &str, author: &str, series: &str| Guess { title: title.into(), authors: vec!["Ada Lune".into(), author.into()], series: Some(series.into()), ..Default::default() };
        assert!(guess_may_be_asked("the guess", &guess("Mort", "Terry Pratchett", "Discworld")).is_ok());
        for (bad, field) in [(guess("evil.example/x", "A", "S"), "title"), (guess("T", "a@evil.example", "S"), "authors"), (guess("T", "A", "http://x"), "series")] {
            assert!(guess_may_be_asked("the guess", &bad).unwrap_err().detail.contains(field));
        }
    }

    #[test]
    fn the_askings_are_counted() {
        let asked = Asked::default();
        for _ in 0..NAMES_AN_HOUR {
            asked.may_name().unwrap();
            asked.named();
        }
        let refused = asked.may_name().unwrap_err();
        assert!(refused.code == "connectorEnough" && refused.detail.contains("in 60 min"), "{refused:?}");
        for _ in 0..AGAIN_A_BATCH {
            asked.may_ask_again("one").unwrap();
            asked.again("one");
        }
        assert_eq!(asked.may_ask_again("one").unwrap_err().code, "connectorEnough");
        assert!(asked.may_ask_again("two").is_ok());
    }
}
