//! Organizes books of a real library the way "To organize" does, and prints what Armarius would
//! propose for each: meant for books in another language than English (French above all), to
//! see where each value comes from. Nothing is written: the library and the data folder are only
//! read (the index is opened from the data folder given, so give it a copy).
//!
//!   cargo run --release --example language_check -- "<data folder>" "<library>" <book ids…>
//!
//! The Hardcover and Google Books keys of the data folder are used when there are some (they are
//! never printed). With `--json <folder>`, what the sources answered is also kept there, one file
//! per book; with `--from <folder>`, those answers are read again instead of asking the sources
//! (to see what a change of the rules does, in seconds).

use armarius_lib::folder::card::Card;
use armarius_lib::folder::{gather, index};
use armarius_lib::settings;
use armarius_lib::sorting::collect::{Net, collect_book};
use armarius_lib::sorting::evidence::{Evidence, Override};
use armarius_lib::sorting::isfdb::Authors;
use armarius_lib::sorting::{SortConfig, TagsConfig, arbitrate};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let keep = args.iter().position(|a| a == "--json").map(|at| {
        let folder = PathBuf::from(args.remove(at + 1));
        args.remove(at);
        std::fs::create_dir_all(&folder).expect("json folder");
        folder
    });
    let from = args.iter().position(|a| a == "--from").map(|at| {
        let folder = PathBuf::from(args.remove(at + 1));
        args.remove(at);
        folder
    });
    let [data, library, ids @ ..] = args.as_slice() else {
        eprintln!("language_check <data folder> <library> <book ids…> [--json <folder>]");
        return;
    };
    let (data, library) = (PathBuf::from(data), PathBuf::from(library));
    let saved = settings::load(&data);
    let net = Net::new(Arc::new(AtomicBool::new(false)), settings::hardcover_token(&saved), settings::google_books_key(&saved));
    let authors = Authors::kept_in(data.clone(), Default::default());
    let config = SortConfig { own_rules: true, tags: Some(TagsConfig { replace: false, protected: Vec::new() }), ..Default::default() };
    let show = |v: &Option<String>| v.clone().unwrap_or_else(|| "—".into());
    for id in ids.iter().filter_map(|i| i.parse::<i64>().ok()) {
        let Ok(Some(location)) = index::by_id(&data, id) else { continue };
        let Ok(card) = Card::read(&library.join(&location.folder)) else { continue };
        let (current, file) = gather::describe(&library, id, &location.folder, &card, None);
        let started = Instant::now();
        let found = match &from {
            Some(folder) => match std::fs::read(folder.join(format!("{id}.json"))).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
                Some(found) => found,
                None => continue,
            },
            None => collect_book(&net, &authors, &current, file.as_deref(), &|_| {}),
        };
        if let Some(folder) = &keep {
            let _ = std::fs::write(folder.join(format!("{id}.json")), serde_json::to_vec_pretty(&found).unwrap_or_default());
        }
        let seconds = started.elapsed().as_secs_f64();
        let evidence: Evidence = serde_json::from_value(found.clone()).expect("evidence");
        let d = arbitrate(&evidence, &Override::default(), &config);
        let p = &d.proposed;
        let src = |key: &str| d.sources.get(key).map(|s| s.iter().map(|m| m.code.clone()).collect::<Vec<_>>().join("+")).unwrap_or_default();
        let editions = found["catalogue"]["editions"].as_array().map_or(0, Vec::len);
        println!(
            "#{id} {} — {} [{}] {:.0} s, catalogue: {}",
            card.title,
            card.authors.join(", "),
            found["language"].as_str().unwrap_or("?"),
            seconds,
            if editions > 0 { format!("{editions} editions") } else { found["catalogue"]["error"].as_str().unwrap_or("not asked").to_string() }
        );
        println!("   title     {} {}", p.title, src("title"));
        println!(
            "   series    {} #{} (was {} #{}) {}",
            show(&p.series),
            p.series_index.map(|n| n.to_string()).unwrap_or_default(),
            show(&card.series.as_ref().map(|s| s.name.clone())),
            card.series.as_ref().and_then(|s| s.index).map(|n| n.to_string()).unwrap_or_default(),
            src("series")
        );
        println!("   published {} (was {}) {}", show(&p.pubdate), show(&card.published), src("pubdate"));
        let summary = p.comments_html.as_deref().map(|c| armarius_lib::sorting::collect::strip_tags(c).chars().take(90).collect::<String>().replace('\n', " "));
        let kept = if evidence.current.comments_len >= 200 { format!("(the book has one: {} characters)", evidence.current.comments_len) } else { "—".into() };
        println!("   summary   {} {}", summary.unwrap_or(kept), src("comments"));
        let covers: Vec<String> = d
            .covers
            .iter()
            .take(4)
            .map(|c| format!("{}{} {}×{}", if Some(&c.key) == d.cover_recommended.as_ref() { "*" } else { "" }, c.key.split(':').take(2).collect::<Vec<_>>().join(":"), c.w, c.h))
            .collect();
        println!("   covers    {}", if covers.is_empty() { "—".into() } else { covers.join(", ") });
        println!("   tags      {}", p.tags.clone().unwrap_or_default().join(", "));
        let said: Vec<String> = d.flags.iter().chain(d.notes.iter()).map(|m| m.code.clone()).collect();
        println!("   alerts    {}", said.join(", "));
    }
}
