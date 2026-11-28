//! A saga's books in the order they came out, as Armarius reads them from a series page of ISFDB
//! saved to a file (sorting/collect.rs), and the place of one of them: what the cycle's number
//! is proposed from.
//!
//!   cargo run --example saga_order -- <page.html> [title]

use armarius_lib::sorting::collect::{isfdb_series_titles, saga_place};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage: saga_order <page.html> [title]");
        std::process::exit(2);
    };
    let html = std::fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
    let mut titles = isfdb_series_titles(&html);
    titles.sort_by_key(|t| t.year);
    for (n, t) in titles.iter().enumerate() {
        println!("{:>4}  {}  {}", n + 1, t.year, t.title);
    }
    if let Some(title) = args.get(1) {
        let place = saga_place(&titles, &serde_json::json!({ "title": title }));
        println!("{title}: {place:?}");
    }
}
