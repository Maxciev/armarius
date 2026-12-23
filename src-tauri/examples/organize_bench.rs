//! "To organize" measured (session C7): each book decided by the engine alone, and with an
//! assistant's words, both put beside the card known to be right. It reads, and writes nothing.
//!
//! cargo run --release --example organize_bench -- "<data folder>"
//!
//!   The batches of an Armarius (a COPY of its data folder), beside what the user kept: for each
//!   book accepted or written, what they accepted, chose or typed is the right card. The engine alone
//!   is worked out again from the sources' answers kept with the batch. Books whose sources were
//!   asked under an assistant's guess are counted apart. No title is printed.
//!
//! cargo run --release --example organize_bench -- "<data folder>" --bench "<bench.json>"
//!
//!   A run of `connector-run.mjs bench`, whose right cards are known, and what its assistant cost.
//!
//! What it does not see: summaries, covers and tags. A date is right when its year is.

use armarius_lib::folder::rules::Rules;
use armarius_lib::sorting::Decision;
use armarius_lib::sorting::review::{self, BookChoice, ReviewBatch};
use armarius_lib::titles::norm;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const FIELDS: [&str; 7] = ["title", "authors", "series", "number in the series", "cycle", "number in the cycle", "year"];
/// Flags that only say what the sources did not have (`SAID_ONLY`, `src/sorting.ts`).
const SAID_ONLY: [&str; 7] = ["noSummary", "noSummaryInLanguage", "noBetterCover", "noHdBest", "noHdSmall", "wookCoversOnly", "wookHd"];

/// A book's fields, in the order of `FIELDS`, as they are compared. One that is not known to be
/// right is `None`: it is not counted.
type Fields = [Option<String>; 7];

fn number(value: Option<f64>) -> String {
    value.map(|n| n.to_string()).unwrap_or_default()
}

fn year(date: &str) -> String {
    date.get(..4).unwrap_or("").to_string()
}

fn people(authors: &[String]) -> String {
    let names: BTreeSet<String> = authors.iter().map(|name| norm(name)).collect();
    names.into_iter().collect::<Vec<_>>().join(", ")
}

/// The card a decision writes when it is accepted whole (`folder::apply`): a cycle or a date it says
/// nothing of stays as it is.
fn accepted(d: &Decision) -> Fields {
    let (p, now) = (&d.proposed, &d.current);
    let series = p.series.clone().filter(|name| !name.trim().is_empty());
    let index = p.series_index.or((!p.unnumbered).then_some(1.0)).filter(|_| series.is_some());
    let (cycle, place) = if p.cycle.is_some() { (&p.cycle, p.cycle_index) } else { (&now.cycle, now.cycle_index) };
    let date = p.pubdate.as_deref().filter(|date| date.len() >= 7).or(now.pubdate.as_deref()).unwrap_or("");
    let all = [p.title.clone(), people(&p.authors), series.unwrap_or_default(), number(index), cycle.clone().unwrap_or_default(), number(place), year(date)];
    all.map(Some)
}

/// The card as the user left it: the decision accepted, but for what they refused, chose or typed.
fn kept(d: &Decision, choice: &BookChoice) -> Fields {
    let (mut out, now, own) = (accepted(d), &d.current, &choice.own);
    let refused = |field: &str| choice.refused.iter().any(|one| one == field);
    if let Some(title) = &choice.title {
        out[0] = Some(title.clone());
    }
    let before: [(&str, Vec<(usize, String)>); 5] = [
        ("title", vec![(0, now.title.clone())]),
        ("authors", vec![(1, people(&now.authors))]),
        ("series", vec![(2, now.series.clone().unwrap_or_default()), (3, number(now.series_index.filter(|_| now.series.is_some())))]),
        ("cycle", vec![(4, now.cycle.clone().unwrap_or_default()), (5, number(now.cycle_index))]),
        ("pubdate", vec![(6, year(now.pubdate.as_deref().unwrap_or("")))]),
    ];
    for (_, values) in before.into_iter().filter(|(field, _)| refused(field)) {
        values.into_iter().for_each(|(at, value)| out[at] = Some(value));
    }
    if let Some(title) = &own.title {
        out[0] = Some(title.clone());
    }
    if let Some(authors) = &own.authors {
        out[1] = Some(people(authors));
    }
    for (at, typed) in [(2, &own.series), (4, &own.cycle)] {
        if let Some(typed) = typed {
            (out[at], out[at + 1]) = (Some(typed.name.clone()), Some(number(typed.index.filter(|_| !typed.name.is_empty()))));
        }
    }
    if let Some(date) = &own.pubdate {
        out[6] = Some(year(date));
    }
    out
}

/// The right card of the bench's set: a field it does not name is not judged.
fn right_of(truth: &Value) -> Fields {
    let text = |key: &str| truth.get(key).map(|value| value.as_str().unwrap_or("").to_string());
    let figure = |key: &str| truth.get(key).map(|value| number(value.as_f64()));
    let authors = truth["authors"].as_array().map(|all| people(&all.iter().filter_map(Value::as_str).map(String::from).collect::<Vec<_>>()));
    [text("title"), authors, text("series"), figure("seriesIndex"), text("cycle"), figure("cycleIndex"), text("published").map(|date| year(&date))]
}

/// One series of figures: the books decided one way, beside the right cards.
#[derive(Default)]
struct Figures {
    books: usize,
    right: [usize; 7],
    judged: [usize; 7],
    whole: usize,
    certain: usize,
    certain_and_wrong: usize,
    flags: usize,
}

impl Figures {
    fn add(&mut self, d: &Decision, right: &Fields) {
        self.books += 1;
        let mut whole = true;
        for (at, (is, should)) in accepted(d).iter().zip(right).enumerate() {
            let Some(should) = should else { continue };
            let same = is.as_ref().is_some_and(|is| norm(is) == norm(should));
            self.judged[at] += 1;
            self.right[at] += usize::from(same);
            whole &= same;
        }
        let doubts = d.flags.iter().filter(|flag| !SAID_ONLY.contains(&flag.code.as_str())).count();
        self.whole += usize::from(whole);
        self.certain += usize::from(doubts == 0);
        self.certain_and_wrong += usize::from(doubts == 0 && !whole);
        self.flags += doubts;
    }
}

fn table(alone: &Figures, with: &Figures) {
    println!("| {} books | The engine alone | With the assistant |\n|---|---|---|", alone.books);
    for (at, field) in FIELDS.iter().enumerate().filter(|(at, _)| alone.judged[*at] > 0) {
        println!("| {field} right | {} of {} | {} of {} |", alone.right[at], alone.judged[at], with.right[at], with.judged[at]);
    }
    println!("| **right whole** | **{}** | **{}** |", alone.whole, with.whole);
    println!("| certain (no flag in doubt) | {} | {} |", alone.certain, with.certain);
    println!("| certain, and wrong | {} | {} |", alone.certain_and_wrong, with.certain_and_wrong);
    println!("| flags left | {} | {} |\n", alone.flags, with.flags);
}

/// Every decision of these batches, by the id of its book's card: the last batch has the word.
fn by_card(data: &Path, ids: &Value) -> BTreeMap<String, Decision> {
    let mut out = BTreeMap::new();
    for id in ids.as_array().into_iter().flatten().filter_map(Value::as_str) {
        let batch = review::load(data, id).expect("a batch of the bench");
        for d in batch.batch.books {
            out.insert(batch.cards[&d.id].clone(), d);
        }
    }
    out
}

/// How many books of a saga are at their place, and how many follow one another in the right order
/// (the longest run of them that does): one book too many at the start moves every number.
fn placed(places: &BTreeMap<String, f64>, right: &BTreeMap<String, f64>) -> (usize, usize) {
    let at_place = places.iter().filter(|(card, place)| right.get(*card) == Some(place)).count();
    let mut read: Vec<(f64, f64)> = places.iter().filter_map(|(card, place)| Some((*right.get(card)?, *place))).collect();
    read.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut longest = vec![0usize; read.len()];
    for at in 0..read.len() {
        longest[at] = 1 + (0..at).filter(|before| read[*before].1 < read[at].1).map(|before| longest[before]).max().unwrap_or(0);
    }
    (at_place, longest.into_iter().max().unwrap_or(0))
}

fn numbers(value: &Value) -> BTreeMap<String, f64> {
    value.as_object().into_iter().flatten().filter_map(|(card, place)| Some((card.clone(), place.as_f64()?))).collect()
}

fn bench(data: &Path, file: &str) {
    let run: Value = serde_json::from_slice(&std::fs::read(file).expect("bench.json")).expect("bench.json as the bench writes it");
    let (alone, with) = (by_card(data, &run["alone"]), by_card(data, &run["measured"]["books"]["batches"]));
    let mut kinds: BTreeMap<&str, (Figures, Figures)> = BTreeMap::new();
    let mut whole = (Figures::default(), Figures::default());
    for (card, truth) in run["truth"]["books"].as_object().expect("the right cards") {
        let right = right_of(truth);
        let kind = kinds.entry(truth["kind"].as_str().unwrap_or("")).or_default();
        // a book the assistant left out is as the engine alone has it
        let decided = [&alone[card], with.get(card).unwrap_or(&alone[card])];
        for (figures, d) in [&mut kind.0, &mut kind.1].into_iter().zip(decided) {
            figures.add(d, &right);
        }
        whole.0.add(decided[0], &right);
        whole.1.add(decided[1], &right);
    }
    println!("# The assistant: {}\n", run["by"].as_str().unwrap_or(""));
    table(&whole.0, &whole.1);
    println!("| Kind of book | Books | Right whole, alone | Right whole, with | Certain and wrong, alone | with |\n|---|---|---|---|---|---|");
    for (kind, (alone, with)) in &kinds {
        println!("| {kind} | {} | {} | {} | {} | {} |", alone.books, alone.whole, with.whole, alone.certain_and_wrong, with.certain_and_wrong);
    }
    let right = numbers(&run["truth"]["saga"]["places"]);
    let cycle = |batches: &Value| by_card(data, batches).into_iter().filter_map(|(card, d)| Some((card, d.proposed.cycle_index?))).collect::<BTreeMap<_, _>>();
    println!("\n| The saga, {} books | Given a place | At their place | In the right order |\n|---|---|---|---|", right.len());
    let ways = [
        ("the engine alone", cycle(&Value::from(vec![run["sagaAlone"].clone()]))),
        ("where the lists agree", numbers(&run["truth"]["saga"]["agreed"])),
        ("with the assistant", cycle(&run["measured"]["saga"]["batches"])),
    ];
    for (way, places) in &ways {
        let (at, ordered) = placed(places, &right);
        println!("| {way} | {} | {at} | {ordered} |", places.len());
    }
    println!("\n| What it cost | Books | Seconds a book | Calls a book | Characters read a book | written a book |\n|---|---|---|---|---|---|");
    for (name, books) in [("books", whole.0.books), ("saga", right.len())] {
        let cost = &run["measured"][name];
        let each = |key: &str| cost[key].as_f64().unwrap_or(0.0) / books as f64;
        println!("| {name} | {books} | {:.1} | {:.2} | {:.0} | {:.0} |", each("seconds"), each("calls"), each("read"), each("written"));
    }
    for name in ["books", "saga"] {
        let cost = &run["measured"][name];
        println!("\n{name}: read once, {} characters of tools and {} of instructions; refused: {}", cost["list"], cost["instructions"], cost["refused"]);
        println!("\n| Tool | Calls | Characters read | The longest answer | written |\n|---|---|---|---|---|");
        for (tool, used) in cost["byTool"].as_object().into_iter().flatten() {
            println!("| {tool} | {} | {} | {} | {} |", used["calls"], used["read"], used["longest"], used["written"]);
        }
    }
}

/// The user's own batches, beside what they kept of them.
fn own(data: &Path) {
    let rules = std::fs::read(data.join("config.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|config| armarius_lib::folder::rules::read(Path::new(config["libraryFolder"].as_str()?)).ok())
        .unwrap_or_else(Rules::default);
    let settled = |batch: &ReviewBatch, id: i64| batch.choices.get(&id).filter(|choice| ["validated", "applied"].contains(&choice.status.as_str())).cloned();
    let (mut alone, mut with, mut spoken) = (Figures::default(), Figures::default(), (Figures::default(), Figures::default()));
    let (mut under_a_guess, mut unread) = (Figures::default(), 0);
    for batch in review::list(data).iter().filter(|batch| batch.source.is_empty() && batch.kind.is_none()) {
        let Ok(kept_batch) = review::load(data, &batch.id) else { continue };
        let Ok(decided) = review::decided_alone(data, &batch.id, &rules) else {
            unread += 1;
            continue;
        };
        for d in &kept_batch.batch.books {
            let Some(choice) = settled(&kept_batch, d.id) else { continue };
            let right = kept(d, &choice);
            let Some(before) = decided.iter().find(|one| one.id == d.id) else {
                under_a_guess.add(d, &right);
                continue;
            };
            alone.add(before, &right);
            with.add(d, &right);
            if d.flags.iter().any(|flag| flag.code == "aiPlacement") {
                spoken.0.add(before, &right);
                spoken.1.add(d, &right);
            }
        }
    }
    println!("The books accepted or written, beside what the user kept. (What they kept was chosen before what is measured here: a fault they did not see counts as right.)\n");
    table(&alone, &with);
    println!("Of these, the books an assistant spoke of:\n");
    table(&spoken.0, &spoken.1);
    println!("Books asked about under an assistant's guess (the engine alone is not known): {}, {} right whole.", under_a_guess.books, under_a_guess.whole);
    if unread > 0 {
        println!("Batches whose answers could not be read: {unread}.");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [data] => own(Path::new(data)),
        [data, flag, file] if flag == "--bench" => bench(Path::new(data), file),
        _ => {
            eprintln!("usage: organize_bench \"<data folder>\" [--bench \"<bench.json>\"]");
            std::process::exit(2);
        }
    }
}
