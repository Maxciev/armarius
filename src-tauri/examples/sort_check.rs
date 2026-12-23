//! Check tool for the sorting engine: runs it on batches prepared by the reference Python scripts
//! and compares every decision with the scripts' own `decisions.json`.
//!
//! cargo run --release --example sort_check -- "<folder of batches>" "<librarian_config.json>" [batch…]
//!
//! Each batch folder holds `cand/<id>.json`, optionally `overrides.json`, and the reference
//! `decisions.json` written by `arbitrate.py` on the same files.

use armarius_lib::sorting::evidence::{Evidence, read_overrides};
use armarius_lib::sorting::legacy::{cover_label, render, render_source};
use armarius_lib::sorting::{Decision, SortConfig, TagsConfig, arbitrate_batch};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::Path;

fn read(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn snake(k: &str) -> String {
    let mut out = String::new();
    for ch in k.chars() {
        if ch.is_uppercase() {
            out.push('_');
            out.extend(ch.to_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// The decision in the reference scripts' format, with their French sentences.
fn python_shape(d: &Decision) -> Value {
    let p = &d.proposed;
    let mut proposed = json!({
        "title": p.title, "authors": p.authors, "series": p.series, "series_index": p.series_index,
        "pubdate": p.pubdate, "comments_html": p.comments_html, "languages": p.languages,
    });
    let pm = proposed.as_object_mut().unwrap();
    if p.has_cycle || p.cycle.is_some() {
        pm.insert("cycle".into(), json!(p.cycle));
    }
    if p.cycle_index.is_some() {
        pm.insert("cycle_index".into(), json!(p.cycle_index));
    }
    if let Some(t) = &p.tags {
        pm.insert("tags".into(), json!(t));
    }
    let sources: Map<String, Value> = d.sources.iter().map(|(k, v)| (snake(k), json!(render_source(v)))).collect();
    let covers: Vec<Value> = d
        .covers
        .iter()
        .map(|c| {
            let mut v = json!({"key": c.key, "w": c.w, "h": c.h, "kind": c.kind, "scan": c.scan, "mine": c.mine,
                               "thumb": c.thumb, "full": c.full, "label": cover_label(c)});
            if let Some(u) = &c.source_url {
                v["source_url"] = json!(u);
            }
            v
        })
        .collect();
    let title_question = d.title_question.as_ref().map(|q| {
        let mut v = json!({"reason": render(&q.reason),
                           "options": q.options.iter().map(|o| json!([o.title, render(&o.label)])).collect::<Vec<_>>()});
        if let Some(dd) = q.decided {
            v["decided"] = json!(dd);
        }
        v
    });
    json!({
        "id": d.id, "path": d.path,
        "current": {
            "title": d.current.title, "authors": d.current.authors, "series": d.current.series,
            "series_index": d.current.series_index, "pubdate": d.current.pubdate, "comments_len": d.current.comments_len,
            "cover": d.current.cover, "formats": d.current.formats, "cycle": null, "cycle_index": null,
            "tags": d.current.tags, "languages": d.current.languages,
        },
        "tags_replace": d.tags_replace, "kind": d.kind, "wookieepedia": d.wookieepedia,
        "wook_links": d.wook_links.iter().map(|l| json!({"w": l.w, "h": l.h, "url": l.url,
            "label": l.label.as_ref().map(render).unwrap_or_default()})).collect::<Vec<_>>(),
        "proposed": proposed, "sources": sources,
        "flags": d.flags.iter().map(render).collect::<Vec<_>>(),
        "notes": d.notes.iter().map(render).collect::<Vec<_>>(),
        "covers": covers, "cover_recommended": d.cover_recommended,
        "title_question": title_question, "cover_brief": d.cover_brief,
    })
}

/// Differences between two values; a missing key equals null, numbers compare as numbers.
fn diff(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            if (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() > 1e-9 {
                out.push(format!("{path}: engine {a} / script {b}"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                diff(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &format!("{path}.{k}"), out);
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                diff(p, q, &format!("{path}[{i}]"), out);
            }
        }
        _ if a == b => {}
        _ => {
            let short = |v: &Value| {
                let s = v.to_string();
                if s.chars().count() > 160 { format!("{}…", s.chars().take(160).collect::<String>()) } else { s }
            };
            out.push(format!("{path}: engine {} / script {}", short(a), short(b)));
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = Path::new(args.first().expect("usage: sort_check <batches folder> <librarian_config.json> [batch…]"));
    let cfg = read(Path::new(args.get(1).expect("librarian_config.json"))).expect("readable config");
    // only the tag settings are read from the scripts' configuration (it also holds personal keys)
    let tags = cfg.get("tags").filter(|t| t.as_object().is_some_and(|o| !o.is_empty())).map(|t| TagsConfig {
        replace: t.get("mode").and_then(Value::as_str) == Some("replace"),
        protected: t.get("protected").and_then(|p| serde_json::from_value(p.clone()).ok()).unwrap_or_default(),
    });
    // series names chosen for Anne McCaffrey in the scripts (arbitrate.py, SERIES_NAMES)
    let aliases: HashMap<String, String> = [
        ("The Ship Who ...", "Brainship"),
        ("Talents (Anne McCaffrey)", "The Talent"),
        ("Tower and the Hive", "The Tower and the Hive"),
        ("Catteni Sequence", "Catteni"),
        ("Harper Hall", "Dragonriders of Pern"),
        ("Dragonriders of Pern short fiction", "Dragonriders of Pern"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect();
    let config = SortConfig { tags, series_aliases: aliases, own_rules: false, today: None, sagas: Vec::new() };
    let only: Vec<&String> = args.iter().skip(2).collect();
    let mut batches: Vec<_> = std::fs::read_dir(root).expect("batches folder").filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.join("cand").is_dir()).collect();
    batches.sort();
    let (mut total, mut same_books) = (0, 0);
    for dir in batches {
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        if !only.is_empty() && !only.iter().any(|o| **o == name) {
            continue;
        }
        let mut evidence: Vec<Evidence> = Vec::new();
        for e in std::fs::read_dir(dir.join("cand")).unwrap().filter_map(|e| e.ok()) {
            let v = read(&e.path()).expect("candidate file");
            evidence.push(serde_json::from_value(v).expect("evidence"));
        }
        evidence.sort_by_key(|e| e.id);
        let overrides = read(&dir.join("overrides.json")).map(read_overrides).unwrap_or_default();
        let started = std::time::Instant::now();
        let batch = arbitrate_batch(&evidence, &overrides, &config);
        let ms = started.elapsed().as_millis();
        let reference = read(&dir.join("decisions.json")).expect("decisions.json");
        let ref_books = reference["books"].as_array().unwrap();
        let ref_by_id: HashMap<i64, &Value> = ref_books.iter().map(|b| (b["id"].as_i64().unwrap(), b)).collect();
        let mut diffs_total = 0;
        let mut book_diffs = 0;
        for d in &batch.books {
            let mut out = Vec::new();
            match ref_by_id.get(&d.id) {
                Some(r) => diff(&python_shape(d), r, "", &mut out),
                None => out.push("missing from the script's decisions".into()),
            }
            if out.is_empty() {
                same_books += 1;
            } else {
                book_diffs += 1;
                diffs_total += out.len();
                println!("  [{name}] #{} {}", d.id, d.proposed.title);
                for o in out.iter().take(8) {
                    println!("      {o}");
                }
            }
        }
        total += batch.books.len();
        let order_same = batch.books.iter().map(|b| b.id).eq(ref_books.iter().map(|b| b["id"].as_i64().unwrap()));
        let column_same = batch.cycle_column.as_deref() == reference["cycle_column"].as_str();
        println!(
            "{name}: {} books in {ms} ms, {} identical, {book_diffs} with differences ({diffs_total} fields); order {}; cycle column {}",
            batch.books.len(),
            batch.books.len() - book_diffs,
            if order_same { "same" } else { "DIFFERENT" },
            if column_same { "same" } else { "DIFFERENT" },
        );
    }
    println!("\nTotal: {same_books}/{total} books identical to the reference scripts.");
}
