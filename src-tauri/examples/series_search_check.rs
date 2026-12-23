//! Tries "Look for the series online" on a real library, without changing anything:
//!
//!   cargo run --release --example series_search_check -- "<copy of the data folder>" "Dragonlance" [language]
//!
//! The data folder is a COPY (its `index.db` is opened, its `config.json` names the library).
//! Hardcover is asked with the key or connection saved in Armarius (or HARDCOVER_API_TOKEN), as
//! the app does; Wikidata always. No key is printed.

use armarius_lib::library;
use armarius_lib::releases::http::Http;
use armarius_lib::series_search;
use std::collections::HashMap;
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let data = PathBuf::from(args.next().expect("the copy of the data folder"));
    let name = args.next().expect("a series name");
    let language = args.next().unwrap_or_else(|| "en".into());
    let all = library::every_book(&data).expect("library").expect("a library");
    let real_data = std::env::var("APPDATA").map(|d| PathBuf::from(d).join("app.armarius")).unwrap_or_default();
    let token = armarius_lib::settings::hardcover_token(&armarius_lib::settings::load_for_sources(&real_data));
    println!("Hardcover: {}", if token.is_some() { "asked" } else { "no key" });
    let started = std::time::Instant::now();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("a clock").as_secs() as i64;
    let found = series_search::find(&Http::new(), &data, &name, &language, token.as_deref(), &all, now).expect("search");
    for source in &found.sources {
        println!("{:<10} {:>4} works  {}  {}", source.source, source.listed, source.name, source.url);
    }
    let books: HashMap<i64, _> = all.iter().map(|b| (b.id, b)).collect();
    for m in &found.matches {
        let b = books[&m.book];
        println!("  [{}] {} — {} ({})", m.source, b.title, b.authors.join(", "), b.series.as_deref().unwrap_or("no series"));
    }
    println!("{} books found in {:.1} s; failed: {:?}", found.matches.len(), started.elapsed().as_secs_f64(), found.failed);
    let about = library::about_texts(&data).expect("summaries");
    println!("{} summaries read", about.len());
}
