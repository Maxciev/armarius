//! Makes up a library of any size, in the layout Armarius reads: a folder per book
//! (`Author/Title`), its `book.json` card, a small JPEG cover and a book file of a few bytes.
//!
//!   cargo run --release --example make_library -- "<empty folder>" <books> [--seed N] [--cover-height PX] [--real-covers] [--words N]
//!
//! What it is for: measuring Armarius on 1,000, 10,000 or 100,000 books (see the example
//! `measure`), where only one real library and a test library of 1,704 books have ever been tried.
//! Nothing it writes belongs in the repository: give it a folder outside.
//!
//! The library is spread as a real one is, in proportions read from nothing better than common
//! sense: many authors with one book and a few with hundreds; series of 1 to 40 volumes, the long
//! ones sometimes cut into cycles; a few hundred tags of which a handful are everywhere; twelve
//! languages in four scripts, Chinese and Japanese written without spaces; publishers, years,
//! ratings, books read, identifiers; summaries of 50 to 400 words, with a vocabulary as large
//! as a real one's, so that a search for a word with a wrong letter has as many words to go
//! through. The words are made up from syllables of each language: they look like words, mean
//! nothing, and are the same at each run.
//!
//! `--words N` gives every book an EPUB that holds about N words, in chapters of some 3,000 with
//! their heading and a table of contents, in the book's language: what a search in the text itself
//! is measured on (docs/TEXT.md). One word in a hundred is a name, drawn for the book. Without the
//! flag the files are a few bytes, as before, and hold no text. 10,000 books of 60,000 words weigh
//! some 2 GB.
//!
//! `--real-covers` gives covers of the size and weight of real ones: 2,200 px high and some
//! 750 KB each, the median of the maintainer's library (1,860 covers, read on 2026-12-08: 2,000
//! to 2,200 px high, 440 KB to 1.1 MB for eight in ten). Their blocks and colours are those of
//! the small covers, with a grain over each pixel so that a JPEG of them weighs what a picture
//! does. A library of 100,000 books with them weighs some 75 GB. Without the flag the covers are
//! the small ones, byte for byte as before (what the figures of `measure` before 2026-12-08 used).
//!
//! Seeded: two runs with the same seed and size give the same cards, covers and files (the times
//! of the files on the disk differ). The cards are written by the crate's own `Card`, so they are
//! always of the format the program reads.

use armarius_lib::folder::card::{self, BookFile, CARD_FORMAT, COVER_FILE, CalibreOrigin, Card, Origin, Reading, SeriesRef};
use armarius_lib::folder::{MARKER_FILE, Marker, names};
use armarius_lib::sorting::Message;
use image::codecs::jpeg::JpegEncoder;
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

// ---------------------------------------------------------------- Chance, seeded

/// SplitMix64: small, fast, and good enough to spread made-up books.
#[derive(Clone)]
struct Rng(u64);

impl Rng {
    /// The generator of one thing (a book, a stream of the plan): the same whatever the order
    /// in which things are made, so that books can be made in parallel and stay the same.
    fn of(seed: u64, stream: u64, n: u64) -> Rng {
        let mut rng = Rng(seed ^ stream.wrapping_mul(0xD1B5_4A32_D192_ED03) ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        rng.next();
        rng
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// In [0, 1).
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn below(&mut self, n: usize) -> usize {
        (self.unit() * n as f64) as usize % n.max(1)
    }

    fn between(&mut self, low: usize, high: usize) -> usize {
        low + self.below(high - low + 1)
    }

    fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    /// An index drawn by weight.
    fn weighted(&mut self, weights: &[f64]) -> usize {
        let total: f64 = weights.iter().sum();
        let mut x = self.unit() * total;
        for (i, w) in weights.iter().enumerate() {
            if x < *w {
                return i;
            }
            x -= w;
        }
        weights.len() - 1
    }
}

/// Ranks drawn as words are in a language: the first very often, the thousandth rarely (Zipf).
struct Zipf {
    cumulative: Vec<f64>,
}

impl Zipf {
    fn new(n: usize, s: f64) -> Zipf {
        let mut total = 0.0;
        let cumulative = (1..=n)
            .map(|rank| {
                total += 1.0 / (rank as f64).powf(s);
                total
            })
            .collect();
        Zipf { cumulative }
    }

    fn draw(&self, rng: &mut Rng) -> usize {
        let x = rng.unit() * self.cumulative.last().copied().unwrap_or(0.0);
        self.cumulative.partition_point(|c| *c <= x).min(self.cumulative.len() - 1)
    }
}

// ---------------------------------------------------------------- Languages

#[derive(Clone, Copy, PartialEq)]
enum Script {
    Latin,
    Cyrillic,
    Arabic,
    /// Written without spaces: each character is a word for the search.
    Han,
    Japanese,
}

struct Lang {
    code: &'static str,
    /// Share of the books, in percent.
    weight: f64,
    script: Script,
    onsets: &'static [&'static str],
    vowels: &'static [&'static str],
    codas: &'static [&'static str],
    /// What a title begins with, sometimes: sorting keys move them to the end.
    articles: &'static [&'static str],
    publisher_words: &'static [&'static str],
}

const LANGS: [Lang; 12] = [
    Lang {
        code: "eng",
        weight: 38.0,
        script: Script::Latin,
        onsets: &["", "b", "c", "d", "f", "g", "h", "k", "l", "m", "n", "p", "r", "s", "t", "w", "th", "sh", "ch", "st", "br", "gr", "cl", "wh"],
        vowels: &["a", "e", "i", "o", "u", "ea", "oo", "ai", "ou", "y"],
        codas: &["", "", "", "n", "r", "s", "t", "ng", "ck", "ll", "rd", "st"],
        articles: &["The ", "A "],
        publisher_words: &["Press", "Books", "Publishing", "House"],
    },
    Lang {
        code: "fra",
        weight: 24.0,
        script: Script::Latin,
        onsets: &["", "b", "c", "d", "f", "g", "j", "l", "m", "n", "p", "r", "s", "t", "v", "ch", "qu", "pr", "tr", "gr"],
        vowels: &["a", "e", "i", "o", "u", "é", "è", "ou", "au", "eau", "oi", "ai", "ê", "â"],
        codas: &["", "", "", "n", "r", "s", "l", "nt", "x"],
        articles: &["Le ", "La ", "Les ", "L'", "Un ", "Une "],
        publisher_words: &["Éditions", "Librairie", "Presses"],
    },
    Lang {
        code: "deu",
        weight: 8.0,
        script: Script::Latin,
        onsets: &["", "b", "d", "f", "g", "h", "k", "l", "m", "n", "r", "s", "t", "w", "z", "sch", "st", "kr", "pf"],
        vowels: &["a", "e", "i", "o", "u", "ä", "ö", "ü", "ei", "au", "ie"],
        codas: &["", "n", "r", "s", "t", "ch", "ng", "ß", "nd", "rt"],
        articles: &["Der ", "Die ", "Das "],
        publisher_words: &["Verlag", "Bücher"],
    },
    Lang {
        code: "spa",
        weight: 6.0,
        script: Script::Latin,
        onsets: &["", "b", "c", "d", "g", "l", "m", "n", "p", "r", "s", "t", "v", "ll", "ñ", "ch"],
        vowels: &["a", "e", "i", "o", "u", "á", "é", "í", "ó", "ue", "ia"],
        codas: &["", "", "n", "s", "r", "l"],
        articles: &["El ", "La ", "Los ", "Las "],
        publisher_words: &["Editorial", "Ediciones"],
    },
    Lang {
        code: "ita",
        weight: 4.0,
        script: Script::Latin,
        onsets: &["", "b", "c", "d", "f", "g", "l", "m", "n", "p", "r", "s", "t", "v", "z", "gl", "sc", "tt", "ss"],
        vowels: &["a", "e", "i", "o", "u", "à", "è", "ò"],
        codas: &["", "", "", "n", "r", "l"],
        articles: &["Il ", "La ", "Le ", "Gli "],
        publisher_words: &["Editore", "Edizioni"],
    },
    Lang {
        code: "por",
        weight: 3.0,
        script: Script::Latin,
        onsets: &["", "b", "c", "d", "f", "g", "l", "m", "n", "p", "r", "s", "t", "v", "lh", "nh", "ç"],
        vowels: &["a", "e", "i", "o", "u", "ã", "õ", "ão", "ê", "ó"],
        codas: &["", "", "s", "r", "m", "l"],
        articles: &["O ", "A ", "Os ", "As "],
        publisher_words: &["Editora", "Livros"],
    },
    Lang {
        code: "nld",
        weight: 2.0,
        script: Script::Latin,
        onsets: &["", "b", "d", "g", "h", "k", "l", "m", "n", "r", "s", "t", "v", "w", "z", "sch", "kr"],
        vowels: &["a", "e", "i", "o", "u", "aa", "ee", "oo", "ij", "ui", "ou"],
        codas: &["", "n", "r", "s", "t", "k", "ng", "cht"],
        articles: &["De ", "Het ", "Een "],
        publisher_words: &["Uitgeverij"],
    },
    Lang {
        code: "pol",
        weight: 2.0,
        script: Script::Latin,
        onsets: &["", "b", "d", "g", "k", "l", "ł", "m", "n", "p", "r", "s", "ś", "t", "w", "z", "ż", "cz", "sz", "rz", "prz"],
        vowels: &["a", "e", "i", "o", "u", "y", "ą", "ę", "ó"],
        codas: &["", "", "k", "n", "ć", "ń", "sz", "ł"],
        articles: &[],
        publisher_words: &["Wydawnictwo"],
    },
    Lang {
        code: "rus",
        weight: 4.0,
        script: Script::Cyrillic,
        onsets: &["", "б", "в", "г", "д", "ж", "з", "к", "л", "м", "н", "п", "р", "с", "т", "ф", "х", "ч", "ш", "ст", "пр", "кр"],
        vowels: &["а", "е", "и", "о", "у", "ы", "я", "ю", "ё"],
        codas: &["", "", "н", "й", "р", "ль", "в", "ст", "к"],
        articles: &[],
        publisher_words: &["Издательство"],
    },
    Lang {
        code: "ara",
        weight: 2.0,
        script: Script::Arabic,
        onsets: &["ب", "ت", "ث", "ج", "ح", "خ", "د", "ذ", "ر", "ز", "س", "ش", "ص", "ض", "ط", "ظ", "ع", "غ", "ف", "ق", "ك", "ل", "م", "ن", "ه"],
        vowels: &["", "", "ا", "و", "ي"],
        codas: &["", "", "", "ة", "ن", "ل", "ر"],
        articles: &["ال"],
        publisher_words: &["دار"],
    },
    Lang { code: "jpn", weight: 4.0, script: Script::Japanese, onsets: &[], vowels: &[], codas: &[], articles: &[], publisher_words: &["出版", "書房", "社"] },
    Lang { code: "zho", weight: 3.0, script: Script::Han, onsets: &[], vowels: &[], codas: &[], articles: &[], publisher_words: &["出版社", "书局"] },
];

/// Share of the books whose language was never filled in, in percent.
const NO_LANGUAGE: f64 = 1.5;

/// The words of a language, most common first, and the characters of a script without spaces.
struct Lexicon {
    script: Script,
    words: Vec<String>,
    zipf: Zipf,
    /// Family names, then given names.
    families: Vec<String>,
    givens: Vec<String>,
}

/// How many words a language holds: a real library's summaries use tens of thousands.
const WORDS: usize = 24_000;
const NAMES: usize = 3_000;

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn syllables(lang: &Lang, rng: &mut Rng, count: usize) -> String {
    let mut word = String::new();
    for i in 0..count {
        word.push_str(rng.pick(lang.onsets));
        word.push_str(rng.pick(lang.vowels));
        // (a coda mostly at the end of a word)
        if i + 1 == count || rng.chance(0.25) {
            word.push_str(rng.pick(lang.codas));
        }
    }
    word
}

/// The characters a script without spaces is written with, most common first.
fn characters(script: Script, rng: &mut Rng) -> Vec<char> {
    let mut chosen: Vec<char> = Vec::new();
    let mut seen: HashSet<char> = HashSet::new();
    // a common set of ideographs, drawn from the main block (U+4E00 to U+9FA5)
    let ideographs = if script == Script::Japanese { 2_000 } else { 3_500 };
    while chosen.len() < ideographs {
        let c = char::from_u32(0x4E00 + rng.below(0x51A6) as u32).unwrap_or('一');
        if seen.insert(c) {
            chosen.push(c);
        }
    }
    if script == Script::Japanese {
        // hiragana, which come often: put among the first
        let kana: Vec<char> = (0x3041..=0x3093).filter_map(char::from_u32).collect();
        let mut out = Vec::new();
        for (i, c) in chosen.into_iter().enumerate() {
            if i < kana.len() * 2 && i % 2 == 0 {
                out.push(kana[i / 2]);
            }
            out.push(c);
        }
        return out;
    }
    chosen
}

fn lexicon(lang: &Lang, seed: u64, n: u64) -> Lexicon {
    let mut rng = Rng::of(seed, 1, n);
    let mut words: Vec<String> = Vec::with_capacity(WORDS);
    let mut seen: HashSet<String> = HashSet::new();
    match lang.script {
        Script::Han | Script::Japanese => {
            let chars = characters(lang.script, &mut rng);
            let zipf = Zipf::new(chars.len(), 1.0);
            while words.len() < WORDS {
                let length = rng.weighted(&[30.0, 50.0, 15.0, 5.0]) + 1;
                let word: String = (0..length).map(|_| chars[zipf.draw(&mut rng)]).collect();
                if seen.insert(word.clone()) {
                    words.push(word);
                }
            }
            let mut families = Vec::new();
            let mut givens = Vec::new();
            for _ in 0..NAMES {
                families.push((0..rng.between(1, 2)).map(|_| chars[rng.below(chars.len().min(400))]).collect());
                givens.push((0..rng.between(1, 2)).map(|_| chars[rng.below(chars.len())]).collect());
            }
            Lexicon { script: lang.script, words, zipf: Zipf::new(WORDS, 1.05), families, givens }
        }
        _ => {
            while words.len() < WORDS {
                // the most common words are the shortest
                let rank = words.len();
                let count = if rank < 150 {
                    rng.between(1, 2)
                } else if rank < 3_000 {
                    rng.between(2, 3)
                } else {
                    rng.between(2, 4)
                };
                let word = syllables(lang, &mut rng, count);
                if word.chars().count() >= 2 && seen.insert(word.clone()) {
                    words.push(word);
                }
            }
            let name = |rng: &mut Rng, low: usize, high: usize| {
                let count = rng.between(low, high);
                capitalized(&syllables(lang, rng, count))
            };
            let families = (0..NAMES).map(|_| name(&mut rng, 2, 3)).collect();
            let givens = (0..NAMES).map(|_| name(&mut rng, 1, 3)).collect();
            Lexicon { script: lang.script, words, zipf: Zipf::new(WORDS, 1.05), families, givens }
        }
    }
}

impl Lexicon {
    fn spaced(&self) -> bool {
        !matches!(self.script, Script::Han | Script::Japanese)
    }

    fn word(&self, rng: &mut Rng) -> &str {
        &self.words[self.zipf.draw(rng)]
    }

    /// A word that is not among the most common, for titles and names of series.
    fn rare_word(&self, rng: &mut Rng) -> &str {
        loop {
            let rank = self.zipf.draw(rng);
            if rank >= 40 {
                return &self.words[rank];
            }
        }
    }

    /// Some words, each capitalized where the script has capitals.
    fn phrase(&self, rng: &mut Rng, count: usize) -> String {
        let words: Vec<String> = (0..count).map(|_| capitalized(self.rare_word(rng))).collect();
        words.join(if self.spaced() { " " } else { "" })
    }

    fn person(&self, rng: &mut Rng) -> String {
        let (family, given) = (rng.pick(&self.families).clone(), rng.pick(&self.givens).clone());
        match self.script {
            Script::Han => format!("{family}{given}"),
            Script::Japanese => format!("{family} {given}"),
            _ => format!("{given} {family}"),
        }
    }

    /// A summary of a few hundred words, as HTML.
    fn summary(&self, rng: &mut Rng) -> String {
        // 50 to 400 words, most of them short: about 1,000 characters on average, where the
        // maintainer's library has 800 (books without a summary counted)
        let words = 50 + (350.0 * rng.unit().powi(2)) as usize;
        self.prose(rng, words, &[])
    }

    /// So many words in sentences and paragraphs, as HTML, one in a hundred taken from `names`.
    fn prose(&self, rng: &mut Rng, words: usize, names: &[String]) -> String {
        let mut html = String::from("<p>");
        let mut in_sentence = 0;
        let mut sentence_length = rng.between(6, 22);
        let mut sentences = 0;
        for i in 0..words {
            let word = if !names.is_empty() && rng.chance(0.01) { rng.pick(names).as_str() } else { self.word(rng) };
            if in_sentence == 0 {
                html.push_str(&capitalized(word));
            } else {
                if self.spaced() {
                    html.push(' ');
                }
                html.push_str(word);
            }
            in_sentence += 1;
            if in_sentence == sentence_length || i + 1 == words {
                html.push_str(if self.spaced() { "." } else { "。" });
                in_sentence = 0;
                sentence_length = rng.between(6, 22);
                sentences += 1;
                if i + 1 < words {
                    if sentences % 5 == 0 {
                        html.push_str("</p><p>");
                    } else if self.spaced() {
                        html.push(' ');
                    }
                }
            } else if !self.spaced() && rng.chance(0.15) {
                html.push('、');
            }
        }
        html.push_str("</p>");
        html
    }
}

// ---------------------------------------------------------------- The plan

struct Author {
    name: String,
}

struct Planned {
    author: usize,
    lang: Option<usize>,
    series: Option<SeriesRef>,
    cycle: Option<SeriesRef>,
}

/// How many books an author has: one for most, hundreds for a few (Pareto, capped).
fn books_of_an_author(rng: &mut Rng) -> usize {
    let u = 1.0 - rng.unit();
    (u.powf(-1.0 / 1.6) as usize).clamp(1, 500)
}

/// Series of 1 to 40 volumes, most of them short.
fn series_length(rng: &mut Rng) -> usize {
    1 + (39.0 * rng.unit().powi(4)) as usize
}

fn plan(seed: u64, books: usize, lexicons: &[Lexicon]) -> (Vec<Author>, Vec<Planned>) {
    let weights: Vec<f64> = LANGS.iter().map(|l| l.weight).collect();
    let mut rng = Rng::of(seed, 2, 0);
    let mut authors: Vec<Author> = Vec::new();
    let mut names_taken: HashSet<String> = HashSet::new();
    let mut planned: Vec<Planned> = Vec::with_capacity(books);
    while planned.len() < books {
        let lang = rng.weighted(&weights);
        let name = loop {
            let name = lexicons[lang].person(&mut rng);
            if names_taken.insert(names::key(&names::author_dir(std::slice::from_ref(&name)))) {
                break name;
            }
        };
        let author = authors.len();
        authors.push(Author { name });
        let mut left = books_of_an_author(&mut rng).min(books - planned.len());
        while left > 0 {
            // a book in another language than the author's, now and then (a translation)
            let language = |rng: &mut Rng| {
                if rng.unit() * 100.0 < NO_LANGUAGE {
                    None
                } else if rng.chance(0.1) {
                    Some(rng.weighted(&weights))
                } else {
                    Some(lang)
                }
            };
            if rng.chance(0.45) {
                let length = series_length(&mut rng).min(left);
                let words = rng.between(1, 3);
                let name = lexicons[lang].phrase(&mut rng, words);
                // a long saga is sometimes cut into cycles
                let cycles = length >= 9 && rng.chance(0.4);
                let mut cycle_name = String::new();
                let mut cycle_index = 0;
                let mut cycle_left = 0;
                for volume in 1..=length {
                    let mut cycle = None;
                    if cycles {
                        if cycle_left == 0 {
                            let words = rng.between(1, 2);
                            cycle_name = lexicons[lang].phrase(&mut rng, words);
                            cycle_left = rng.between(3, 7);
                            cycle_index = 0;
                        }
                        cycle_index += 1;
                        cycle_left -= 1;
                        cycle = Some(SeriesRef { name: cycle_name.clone(), index: Some(cycle_index as f64) });
                    }
                    let series = Some(SeriesRef { name: name.clone(), index: Some(volume as f64) });
                    planned.push(Planned { author, lang: language(&mut rng), series, cycle });
                }
                left -= length;
            } else {
                planned.push(Planned { author, lang: language(&mut rng), series: None, cycle: None });
                left -= 1;
            }
        }
    }
    // the order in which books were added is not the order of their authors
    for i in (1..planned.len()).rev() {
        let j = rng.below(i + 1);
        planned.swap(i, j);
    }
    (authors, planned)
}

// ---------------------------------------------------------------- One book

const FORMATS: [(&str, f64); 5] = [("EPUB", 0.92), ("PDF", 0.12), ("MOBI", 0.06), ("AZW3", 0.04), ("CBZ", 0.02)];

fn iso_day(days: i64) -> String {
    card::iso(days * 86_400)[..10].to_string()
}

fn isbn(rng: &mut Rng) -> String {
    let digits: String = (0..9).map(|_| char::from(b'0' + rng.below(10) as u8)).collect();
    format!("978-{}-{}-{}-{}", &digits[..1], &digits[1..4], &digits[4..9], rng.below(10))
}

struct Shared<'a> {
    seed: u64,
    authors: &'a [Author],
    lexicons: &'a [Lexicon],
    tags: &'a [String],
    tag_zipf: &'a Zipf,
    publishers: &'a [String],
    publisher_zipf: &'a Zipf,
    /// How many words each book's EPUB holds (`--words`).
    words: Option<usize>,
}

/// The card of book `n`, without its summary (written later, in parallel).
fn card(shared: &Shared, n: usize, planned: &Planned) -> Card {
    let mut rng = Rng::of(shared.seed, 3, n as u64);
    let lex = &shared.lexicons[planned.lang.unwrap_or(0)];
    let lang = planned.lang.map(|l| &LANGS[l]);
    let words = rng.weighted(&[25.0, 35.0, 22.0, 12.0, 6.0]) + 1;
    let mut title = lex.phrase(&mut rng, words);
    if let Some(lang) = lang
        && !lang.articles.is_empty()
        && rng.chance(0.2)
    {
        let article = rng.pick(lang.articles);
        title = format!("{article}{title}");
    }
    let mut authors = vec![shared.authors[planned.author].name.clone()];
    if rng.chance(0.07) {
        let other = &shared.authors[rng.below(shared.authors.len())].name;
        if *other != authors[0] {
            authors.push(other.clone());
        }
    }
    let mut tags: Vec<String> = Vec::new();
    for _ in 0..rng.weighted(&[8.0, 14.0, 24.0, 26.0, 16.0, 8.0, 4.0]) {
        let tag = &shared.tags[shared.tag_zipf.draw(&mut rng)];
        if !tags.contains(tag) {
            tags.push(tag.clone());
        }
    }
    let mut identifiers = BTreeMap::new();
    if rng.chance(0.75) {
        identifiers.insert("isbn".to_string(), isbn(&mut rng));
    }
    if rng.chance(0.25) {
        identifiers.insert("goodreads".to_string(), (1_000 + rng.below(40_000_000)).to_string());
    }
    if rng.chance(0.2) {
        let asin: String = (0..9).map(|_| *rng.pick(&['B', '0', '1', '7', 'X', 'K', 'Q', '4', '8'])).collect();
        identifiers.insert("amazon".to_string(), format!("B{asin}"));
    }
    let published = if rng.chance(0.85) {
        // recent books first, a long tail of older ones
        let year = if rng.chance(0.75) { 2025 - (75.0 * rng.unit().powi(2)) as i64 } else { 1800 + rng.below(150) as i64 };
        Some(format!("{year:04}-{:02}-{:02}", rng.between(1, 12), rng.between(1, 28)))
    } else {
        None
    };
    // added between 2014 and 2026
    let added_day = 16_071 + rng.below(4_700) as i64;
    let added = Some(card::iso(added_day * 86_400 + rng.below(86_400) as i64));
    let rating = rng.chance(0.35).then(|| rng.between(2, 10) as f64 / 2.0);
    let reading = match rng.weighted(&[82.0, 15.0, 3.0]) {
        1 => Some(Reading { status: "read".into(), percent: Some(100), date: Some(iso_day(added_day + rng.below(300) as i64)), source: None }),
        2 => Some(Reading { status: "reading".into(), percent: Some(rng.between(1, 95) as u8), date: Some(iso_day(added_day + 10)), source: Some("Kobo Libra 2".into()) }),
        _ => None,
    };
    let organized = rng.chance(0.5).then(|| card::iso((added_day + rng.below(60) as i64) * 86_400));
    let mut files = Vec::new();
    for (format, p) in FORMATS {
        if rng.chance(p) {
            files.push(format);
        }
    }
    if files.is_empty() {
        files.push("EPUB");
    }
    if shared.words.is_some() && !files.contains(&"EPUB") {
        files.insert(0, "EPUB");
    }
    let stem = names::file_stem(&authors, &title);
    let files = files
        .into_iter()
        .map(|format| {
            let bytes = file_bytes(shared, n, planned, format);
            BookFile {
                name: format!("{stem}.{}", format.to_lowercase()),
                format: format.to_string(),
                size: bytes.len() as u64,
                sha256: Some(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect()),
                converted: None,
            }
        })
        .collect();
    let mut sources = BTreeMap::new();
    let mut changed = BTreeMap::new();
    if rng.chance(0.3) {
        sources.insert("title".to_string(), vec![Message::new("calibre")]);
        changed.insert("title".to_string(), card::iso(added_day * 86_400 + 3_600));
        if planned.series.is_some() {
            sources.insert("series".to_string(), vec![Message::text("found on the publisher's page")]);
            changed.insert("series".to_string(), card::iso(added_day * 86_400 + 3_700));
        }
    }
    let language = lang.map(|l| l.code).unwrap_or("");
    Card {
        format: CARD_FORMAT,
        id: uuid(&mut rng),
        sort_title: Some(card::title_sort(&title, language)),
        author_sort: Some(card::author_sort(&authors)),
        title,
        authors,
        series: planned.series.clone(),
        cycle: planned.cycle.clone(),
        tags,
        languages: lang.map(|l| vec![l.code.to_string()]).unwrap_or_default(),
        published,
        publisher: rng.chance(0.88).then(|| shared.publishers[shared.publisher_zipf.draw(&mut rng)].clone()),
        identifiers,
        description: None,
        rating,
        added,
        files,
        cover: None,
        sources,
        changed,
        // most libraries came from calibre, whose numbers the books keep
        origin: rng.chance(0.6).then(|| Origin { calibre: Some(CalibreOrigin { id: n as i64 + 1, library: Some("Calibre Library".into()) }) }),
        organized,
        reading,
        renaming: Default::default(),
        fields: Default::default(),
        aside: None,
        finished: Vec::new(),
        extra: Default::default(),
    }
}

fn uuid(rng: &mut Rng) -> String {
    let (a, b) = (rng.next(), rng.next());
    format!("{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}", a >> 32, (a >> 16) & 0xFFFF, a & 0xFFF, 0x8000 | ((b >> 48) & 0x3FFF), b & 0xFFFF_FFFF_FFFF)
}

/// A book file of a few bytes, its own (two books never hold the same file).
fn book_bytes(n: usize, format: &str) -> Vec<u8> {
    format!("made-up book {n}, {format}\n").into_bytes()
}

/// The file of book `n` in this format: an EPUB with its text under `--words`, else a few bytes.
fn file_bytes(shared: &Shared, n: usize, planned: &Planned, format: &str) -> Vec<u8> {
    match shared.words {
        Some(words) if format == "EPUB" => epub_bytes(&shared.lexicons[planned.lang.unwrap_or(0)], &mut Rng::of(shared.seed, 10, n as u64), words),
        _ => book_bytes(n, format),
    }
}

/// An EPUB of about so many words, the same at each run.
fn epub_bytes(lexicon: &Lexicon, rng: &mut Rng, words: usize) -> Vec<u8> {
    use std::io::Write;
    const CHAPTER: usize = 3_000;
    let chapters = words.div_ceil(CHAPTER).max(1);
    let names: Vec<String> = (0..20).map(|_| lexicon.person(rng)).collect();
    let titles: Vec<String> = (0..chapters)
        .map(|_| {
            let count = rng.between(1, 4);
            lexicon.phrase(rng, count)
        })
        .collect();
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let mut file = |name: &str, text: &str| {
        zip.start_file(name, zip::write::SimpleFileOptions::default()).expect("a file of an EPUB");
        zip.write_all(text.as_bytes()).expect("a file of an EPUB");
    };
    file("mimetype", "application/epub+zip");
    file(
        "META-INF/container.xml",
        r#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
    );
    let items: String = (0..chapters).map(|c| format!(r#"<item id="c{c}" href="c{c}.xhtml" media-type="application/xhtml+xml"/>"#)).collect();
    let spine: String = (0..chapters).map(|c| format!(r#"<itemref idref="c{c}"/>"#)).collect();
    file(
        "content.opf",
        &format!(
            r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></metadata><manifest><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>{items}</manifest><spine toc="ncx">{spine}</spine></package>"#,
            titles[0]
        ),
    );
    let points: String =
        titles.iter().enumerate().map(|(c, title)| format!(r#"<navPoint id="n{c}" playOrder="{c}"><navLabel><text>{title}</text></navLabel><content src="c{c}.xhtml"/></navPoint>"#)).collect();
    file("toc.ncx", &format!(r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><navMap>{points}</navMap></ncx>"#));
    for (c, title) in titles.iter().enumerate() {
        let text = lexicon.prose(rng, words / chapters, &names);
        file(&format!("c{c}.xhtml"), &format!(r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>{title}</title></head><body><h1>{title}</h1>{text}</body></html>"#));
    }
    zip.finish().expect("an EPUB").into_inner()
}

/// What chance adds to each pixel of a cover, so that its JPEG weighs what a picture does.
#[derive(Clone, Copy)]
struct Grain {
    /// Up to this much on each pixel: the weight of the cover itself.
    fine: u32,
    /// Up to this much on each square of `CELL` pixels: a detail that a thumbnail (360 px high,
    /// some six times smaller) keeps, so that it weighs what a real one does.
    coarse: u32,
}

const CELL: u32 = 8;
const NO_GRAIN: Grain = Grain { fine: 0, coarse: 0 };

/// The height of real covers, and the grain that gives them, and their thumbnails, the weight of
/// real ones (`--real-covers`): 765 KB a cover, and 26 KB a thumbnail where the maintainer's weigh
/// 22 to 27 KB.
const REAL_COVER_HEIGHT: u32 = 2_200;
const REAL_GRAIN: Grain = Grain { fine: 11, coarse: 26 };

/// A few covers, made once and given in turn: flat colours and blocks, so that a JPEG of them
/// weighs what a simple cover does, and is decoded like any other. With a grain (`--real-covers`),
/// each pixel is moved as chance gives, and the JPEG weighs what a picture does.
fn covers(height: u32, grain: Grain, seed: u64) -> Vec<Vec<u8>> {
    (0..48u64)
        .into_par_iter()
        .map(|n| {
            let mut rng = Rng::of(seed, 4, n);
            let width = height * 2 / 3;
            let (r, g, b) = (rng.below(200) as f32 + 30.0, rng.below(200) as f32 + 30.0, rng.below(200) as f32 + 30.0);
            let blocks: Vec<(u32, u32, u32, u32, [u8; 3])> = (0..8)
                .map(|_| {
                    let (x, y) = (rng.below(width as usize) as u32, rng.below(height as usize) as u32);
                    (x, y, x + width / 4, y + height / 10, [rng.below(256) as u8, rng.below(256) as u8, rng.below(256) as u8])
                })
                .collect();
            let image = image::RgbImage::from_fn(width, height, |x, y| {
                for (x0, y0, x1, y1, colour) in &blocks {
                    if x >= *x0 && x < *x1 && y >= *y0 && y < *y1 {
                        return image::Rgb(*colour);
                    }
                }
                let t = y as f32 / height as f32;
                let ripple = ((x * 7 + y * 13) % 17) as f32;
                let base = [(r * (1.0 - t) + ripple) as u8, (g + ripple * 0.5) as u8, (b * t + 20.0) as u8];
                if grain.fine == 0 && grain.coarse == 0 {
                    return image::Rgb(base);
                }
                let mut fine = Rng::of(seed ^ n, 8, u64::from(y) << 32 | u64::from(x));
                let mut coarse = Rng::of(seed ^ n, 9, u64::from(y / CELL) << 32 | u64::from(x / CELL));
                let moved = |rng: &mut Rng, by: u32| if by == 0 { 0 } else { rng.below(2 * by as usize + 1) as i64 - i64::from(by) };
                image::Rgb(base.map(|v| (i64::from(v) + moved(&mut fine, grain.fine) + moved(&mut coarse, grain.coarse)).clamp(0, 255) as u8))
            });
            let mut bytes = Vec::new();
            JpegEncoder::new_with_quality(&mut bytes, 85).encode_image(&image).expect("a cover");
            bytes
        })
        .collect()
}

// ---------------------------------------------------------------- Writing

fn usage() -> ! {
    eprintln!("usage: make_library <empty folder> <books> [--seed N] [--cover-height PX] [--real-covers] [--words N]");
    std::process::exit(2);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        usage();
    }
    let target = PathBuf::from(&args[0]);
    let books: usize = args[1].replace(['_', ','], "").parse().unwrap_or_else(|_| usage());
    let mut seed: u64 = 20_261_203;
    let mut cover_height: u32 = 600;
    let mut grain = NO_GRAIN;
    let mut words: Option<usize> = None;
    let mut rest = args[2..].iter();
    while let Some(flag) = rest.next() {
        if flag == "--real-covers" {
            (cover_height, grain) = (REAL_COVER_HEIGHT, REAL_GRAIN);
            continue;
        }
        let value = rest.next().unwrap_or_else(|| usage());
        match flag.as_str() {
            "--seed" => seed = value.parse().unwrap_or_else(|_| usage()),
            "--words" => words = Some(value.replace(['_', ','], "").parse().ok().filter(|words| *words > 0).unwrap_or_else(|| usage())),
            "--cover-height" => cover_height = value.parse().unwrap_or_else(|_| usage()),
            _ => usage(),
        }
    }
    if target.exists() && fs::read_dir(&target).map(|mut d| d.next().is_some()).unwrap_or(true) {
        eprintln!("{} is not empty: give an empty folder, or one that does not exist", target.display());
        std::process::exit(2);
    }
    let started = Instant::now();

    let lexicons: Vec<Lexicon> = LANGS.par_iter().enumerate().map(|(n, lang)| lexicon(lang, seed, n as u64)).collect();
    let (authors, planned) = plan(seed, books, &lexicons);

    // tags: a few hundred, a handful of them on most books; publishers: more with the library
    let mut rng = Rng::of(seed, 5, 0);
    let mut tags: Vec<String> = Vec::new();
    while tags.len() < 400 {
        let lex = &lexicons[if rng.chance(0.7) { 0 } else { 1 }];
        let tag = if rng.chance(0.1) { format!("{} {}", lex.word(&mut rng), lex.word(&mut rng)) } else { lex.word(&mut rng).to_string() };
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    let publisher_count = (books / 40).max(30);
    let publishers: Vec<String> = (0..publisher_count)
        .map(|_| {
            let lang = rng.weighted(&LANGS.iter().map(|l| l.weight).collect::<Vec<_>>());
            let word = rng.pick(LANGS[lang].publisher_words);
            let name = lexicons[lang].phrase(&mut rng, 1);
            if lexicons[lang].spaced() { format!("{word} {name}") } else { format!("{name}{word}") }
        })
        .collect();
    let (tag_zipf, publisher_zipf) = (Zipf::new(tags.len(), 1.0), Zipf::new(publishers.len(), 1.2));
    let shared = Shared { seed, authors: &authors, lexicons: &lexicons, tags: &tags, tag_zipf: &tag_zipf, publishers: &publishers, publisher_zipf: &publisher_zipf, words };

    let mut cards: Vec<Card> = planned.par_iter().enumerate().map(|(n, p)| card(&shared, n, p)).collect();
    // folders in the order of the books, as they were added: a second book of the same name gets "(2)"
    let mut taken: HashSet<String> = HashSet::new();
    let folders: Vec<String> = cards
        .iter()
        .map(|c| {
            let folder = names::book_dir(&c.authors, &c.title, &taken);
            taken.insert(names::key(&folder));
            folder
        })
        .collect();
    let covers = covers(cover_height, grain, seed);
    println!(
        "planned {} books by {} authors in {:.1} s ({} tags, {} publishers, covers of {} px, about {} KB each)",
        cards.len(),
        authors.len(),
        started.elapsed().as_secs_f64(),
        tags.len(),
        publishers.len(),
        cover_height,
        covers.iter().map(Vec::len).sum::<usize>() / covers.len() / 1024
    );

    fs::create_dir_all(&target).expect("the library's folder");
    let marker =
        Marker { app: "Armarius".into(), format: CARD_FORMAT, id: uuid(&mut Rng::of(seed, 6, books as u64)), history_kept: None, created_at: card::iso(1_764_720_000), extra: Default::default() };
    card::write_json(&target.join(MARKER_FILE), &marker).expect("armarius.json");

    let done = AtomicUsize::new(0);
    let bytes = AtomicU64::new(0);
    let tenth = (books / 10).max(1);
    cards.par_iter_mut().enumerate().for_each(|(n, card)| {
        let mut rng = Rng::of(seed, 7, n as u64);
        let lexicon = &lexicons[planned[n].lang.unwrap_or(0)];
        if rng.chance(0.92) {
            card.description = Some(lexicon.summary(&mut rng));
        }
        let has_cover = rng.chance(0.97);
        if has_cover {
            card.cover = Some(COVER_FILE.to_string());
        }
        let dir = target.join(&folders[n]);
        bytes.fetch_add(write_book(&shared, &planned[n], &dir, card, n, has_cover.then(|| covers[n % covers.len()].as_slice())), Ordering::Relaxed);
        let count = done.fetch_add(1, Ordering::Relaxed) + 1;
        if count.is_multiple_of(tenth) {
            println!("  {count} books, {:.0} s", started.elapsed().as_secs_f64());
        }
    });
    let mut series: HashSet<&str> = HashSet::new();
    let mut cycles: HashSet<&str> = HashSet::new();
    for c in &cards {
        series.extend(c.series.as_ref().map(|s| s.name.as_str()));
        cycles.extend(c.cycle.as_ref().map(|s| s.name.as_str()));
    }
    let mut per_author = vec![0usize; authors.len()];
    for p in &planned {
        per_author[p.author] += 1;
    }
    per_author.sort_unstable_by(|a, b| b.cmp(a));
    println!(
        "written {} books in {:.1} s: {:.1} MB in {} files; {} authors ({} with one book, the largest {:?}), {} series, {} cycles",
        books,
        started.elapsed().as_secs_f64(),
        bytes.load(Ordering::Relaxed) as f64 / 1e6,
        cards.len() + cards.iter().map(|c| c.files.len()).sum::<usize>() + cards.iter().filter(|c| c.cover.is_some()).count(),
        authors.len(),
        per_author.iter().filter(|c| **c == 1).count(),
        &per_author[..per_author.len().min(5)],
        series.len(),
        cycles.len()
    );
}

/// Writes one book's folder; the bytes written.
fn write_book(shared: &Shared, planned: &Planned, dir: &Path, card: &Card, n: usize, cover: Option<&[u8]>) -> u64 {
    fs::create_dir_all(dir).expect("a book's folder");
    let mut bytes = 0;
    for file in &card.files {
        let content = file_bytes(shared, n, planned, &file.format);
        fs::write(dir.join(&file.name), &content).expect("a book's file");
        bytes += content.len() as u64;
    }
    if let Some(cover) = cover {
        fs::write(dir.join(COVER_FILE), cover).expect("a cover");
        bytes += cover.len() as u64;
    }
    // through the crate's own writer: the card is of the format the program reads
    card.write(dir).expect("a card");
    bytes + fs::metadata(dir.join(card::CARD_FILE)).map(|m| m.len()).unwrap_or(0)
}
