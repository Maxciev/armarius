//! Collects the sources for a few books of a batch prepared by the reference scripts, and
//! compares what Armarius finds with what the scripts found (the sources change over time, so
//! small differences are expected; the comparison says where they are).
//!
//!   cargo run --release --example collect_check -- "<batch folder>" "<data folder>" "<calibre library>" <book ids…>
//!
//!   cargo run --release --example collect_check -- --file "<an EPUB file>"
//!
//! The batch folder and the calibre library are only read. The data folder gives the Hardcover
//! and Google Books keys, when some are saved there (they are never printed). With `--file`, only
//! what Armarius reads in that book's own text is shown.

use armarius_lib::settings;
use armarius_lib::sorting::collect::{Net, collect_book, collect_covers};
use armarius_lib::sorting::evidence::{Evidence, Override};
use armarius_lib::sorting::isfdb::Authors;
use armarius_lib::sorting::{SortConfig, arbitrate};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn ids(list: &Value, key: &str) -> BTreeSet<String> {
    list.as_array().into_iter().flatten().filter_map(|x| x.get(key)).map(|v| v.to_string().trim_matches('"').to_string()).collect()
}

fn overlap(name: &str, theirs: &BTreeSet<String>, ours: &BTreeSet<String>) -> String {
    format!("{name}: {} in common, {} only in the scripts, {} only here", theirs.intersection(ours).count(), theirs.difference(ours).count(), ours.difference(theirs).count())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() == 2 && args[0] == "--file" {
        let path = Path::new(&args[1]);
        let Some(text) = armarius_lib::bookfile::text(path) else {
            println!("no text could be read from {}", path.display());
            return;
        };
        let excerpt = armarius_lib::sorting::collect::file_excerpt("EPUB", &text, &armarius_lib::bookfile::read(path).languages);
        println!("characters {}, language of the text {}, declared {}, ISBNs {}", excerpt["chars"], excerpt["text_language"], excerpt["declared_languages"], excerpt["isbns"]);
        println!("first lines: {}", excerpt["head"].as_str().unwrap_or("").chars().take(300).collect::<String>().replace('\n', " / "));
        println!("copyright lines: {}", excerpt["copyright_snippets"].as_array().map_or(0, Vec::len));
        return;
    }
    if args.len() == 4 && args[0] == "--covers" {
        // the covers the book page's "Change the cover" would offer for a title and an author
        let data = PathBuf::from(&args[1]);
        let saved = settings::load(&data);
        let net = Net::new(Arc::new(AtomicBool::new(false)), settings::hardcover_token(&saved), settings::google_books_key(&saved));
        let current = serde_json::json!({ "id": 1, "title": args[2], "authors": [args[3]] });
        let started = Instant::now();
        let found = collect_covers(&net, &current, &|source| println!("  asking {source} at {:.0} s", started.elapsed().as_secs_f64()));
        println!("collected in {:.0} s", started.elapsed().as_secs_f64());
        let evidence: Evidence = serde_json::from_value(found).expect("evidence");
        let d = arbitrate(&evidence, &Override::default(), &SortConfig { own_rules: true, ..Default::default() });
        for c in &d.covers {
            println!("  {}{} {}x{} {}", if Some(&c.key) == d.cover_recommended.as_ref() { "* " } else { "  " }, c.key, c.w, c.h, c.full.chars().take(70).collect::<String>());
        }
        return;
    }
    if args.len() == 4 && args[0] == "--book" {
        // one book by title and author: what the sources answer and what would be proposed
        let data = PathBuf::from(&args[1]);
        let saved = settings::load(&data);
        let net = Net::new(Arc::new(AtomicBool::new(false)), settings::hardcover_token(&saved), settings::google_books_key(&saved));
        let current = serde_json::json!({ "id": 1, "title": args[2], "authors": [args[3]] });
        let started = Instant::now();
        let found = collect_book(&net, &Authors::kept_in(data.clone(), Default::default()), &current, None, &|source| println!("  asking {source} at {:.0} s", started.elapsed().as_secs_f64()));
        println!("collected in {:.0} s", started.elapsed().as_secs_f64());
        for entry in found["isfdb"].as_array().into_iter().flatten() {
            println!(
                "  ISFDB {} {} | {} | series {} #{} (books in it: {}) | {}",
                entry["id"], entry["title"], entry["language"], entry["series"], entry["series_number"], entry["series_count"], entry["date"]
            );
        }
        println!(
            "  Apple: {} editions: {:?}",
            found["apple"].as_array().map_or(0, Vec::len),
            found["apple"].as_array().into_iter().flatten().map(|a| format!("{} / {}", a["title"].as_str().unwrap_or(""), a["artist"].as_str().unwrap_or(""))).collect::<Vec<_>>()
        );
        println!(
            "  Wikipedia: {} {} {} | Google Books: {} | Hardcover: {}",
            found["wiki"]["page"],
            found["wiki"]["year"],
            found["wiki"]["month"],
            found["gbooks"].get("error").map(|e| e.to_string()).unwrap_or_else(|| format!("{} editions", found["gbooks"].as_array().map_or(0, Vec::len))),
            found["hardcover"].get("error").unwrap_or(&found["hardcover"]["id"])
        );
        let evidence: Evidence = serde_json::from_value(found).expect("evidence");
        let config = SortConfig { own_rules: true, ..Default::default() };
        let d = arbitrate(&evidence, &Override::default(), &config);
        println!(
            "  proposal: {} | series {:?} #{:?} | first published {:?} | {} covers, recommended {:?}",
            d.proposed.title,
            d.proposed.series,
            d.proposed.series_index,
            d.proposed.pubdate,
            d.covers.len(),
            d.cover_recommended
        );
        println!("  notes: {:?}", d.notes.iter().map(|n| n.code.as_str()).collect::<Vec<_>>());
        return;
    }
    if args.len() < 4 {
        eprintln!("usage: collect_check <batch folder> <data folder> <calibre library> <book ids…>");
        std::process::exit(2);
    }
    let (batch, data, library) = (PathBuf::from(&args[0]), PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let saved = settings::load(&data);
    let (token, google) = (settings::hardcover_token(&saved), settings::google_books_key(&saved));
    println!("Hardcover key: {}, Google Books key: {}", if token.is_some() { "yes" } else { "no" }, if google.is_some() { "yes" } else { "no" });
    let net = Net::new(Arc::new(AtomicBool::new(false)), token, google);
    let authors = Authors::kept_in(data.clone(), Default::default());
    let config = SortConfig::default();
    let mut same = 0;
    for id in &args[3..] {
        let golden: Value = serde_json::from_slice(&std::fs::read(batch.join("cand").join(format!("{id}.json"))).expect("candidate file")).expect("json");
        let mut current = golden["current"].clone();
        // the scripts searched under the title an earlier step had worked out
        if let Some(guess) = current.get("guess").filter(|g| g.is_object()).cloned() {
            current["title"] = guess["title"].clone();
            current["authors"] = guess["authors"].clone();
        }
        let file = current["formats"]
            .as_array()
            .and_then(|formats| formats.iter().find(|f| f["fmt"] == "EPUB"))
            .map(|f| library.join(current["path"].as_str().unwrap_or("")).join(format!("{}.epub", f["name"].as_str().unwrap_or(""))));
        let started = Instant::now();
        let found = collect_book(&net, &authors, &current, file.as_deref().filter(|p: &&Path| p.is_file()), &|_| {});
        println!("\n[{id}] {} — {:.0} s", current["title"].as_str().unwrap_or(""), started.elapsed().as_secs_f64());
        println!("  {}", overlap("ISFDB records", &ids(&golden["isfdb"], "id"), &ids(&found["isfdb"], "id")));
        println!("  {}", overlap("Apple editions", &ids(&golden["apple"], "trackId"), &ids(&found["apple"], "trackId")));
        println!(
            "  Open Library: work {} / {}, first year {} / {}, covers {} / {}{}",
            golden["ol"]["work"],
            found["ol"]["work"],
            golden["ol"]["first_publish_year"],
            found["ol"]["first_publish_year"],
            golden["ol"]["covers"].as_array().map_or(0, Vec::len),
            found["ol"]["covers"].as_array().map_or(0, Vec::len),
            found["ol"].get("error").map(|e| format!(" (error: {e})")).unwrap_or_default()
        );
        println!("  {}{}", overlap("Google Books", &ids(&golden["gbooks"], "id"), &ids(&found["gbooks"], "id")), found["gbooks"].get("error").map(|e| format!(" (error: {e})")).unwrap_or_default());
        println!(
            "  other titles: {} / {} (work {} / {})",
            golden["title_variants"]["variants"].as_array().map_or(0, Vec::len),
            found["title_variants"]["variants"].as_array().map_or(0, Vec::len),
            golden["title_variants"]["canonical"]["title"],
            found["title_variants"]["canonical"]["title"]
        );
        println!("  Wikipedia: {} {} {} / {} {} {}", golden["wiki"]["page"], golden["wiki"]["year"], golden["wiki"]["month"], found["wiki"]["page"], found["wiki"]["year"], found["wiki"]["month"]);
        println!(
            "  Hardcover: {} {} / {} {} {}",
            golden["hardcover"]["id"],
            golden["hardcover"]["release_year"],
            found["hardcover"]["id"],
            found["hardcover"]["release_year"],
            found["hardcover"].get("error").unwrap_or(&Value::Null)
        );
        println!(
            "  file: ISBNs {} / {}, language {} / {}, characters {} / {}",
            golden["file"]["isbns"], found["file"]["isbns"], golden["file"]["text_language"], found["file"]["text_language"], golden["file"]["chars"], found["file"]["chars"]
        );
        // what matters in the end: does the engine propose the same thing from both?
        let decide = |evidence: &Value| {
            let evidence: Evidence = serde_json::from_value(evidence.clone()).expect("evidence");
            arbitrate(&evidence, &Override::default(), &config)
        };
        let (theirs, ours) = (decide(&golden), decide(&found));
        let p = |d: &armarius_lib::sorting::Decision| {
            (d.proposed.title.clone(), d.proposed.authors.clone(), d.proposed.series.clone(), d.proposed.series_index, d.proposed.pubdate.clone(), d.proposed.languages.clone())
        };
        if p(&theirs) == p(&ours) {
            same += 1;
            println!(
                "  proposal: the same (title, authors, series, number, date, language); covers {} / {}, new summary {} / {}",
                theirs.covers.len(),
                ours.covers.len(),
                theirs.proposed.comments_html.is_some(),
                ours.proposed.comments_html.is_some()
            );
        } else {
            println!("  proposal DIFFERS:\n    scripts   {:?}\n    armarius {:?}", p(&theirs), p(&ours));
        }
    }
    println!("\n{same} of {} books get the same proposal", args.len() - 3);
}
