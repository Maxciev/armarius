//! Trial only: a page of tags, keyed and sorted on several threads or on one, in turn.
use armarius_lib::folder::find::{self, GroupQuestion};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Instant;

fn stats(what: &str, times: &[f64]) {
    // the medians of eleven, as `measure` makes them
    let mut medians: Vec<f64> = times.chunks_exact(11).map(|c| { let mut c = c.to_vec(); c.sort_by(f64::total_cmp); c[5] }).collect();
    medians.sort_by(f64::total_cmp);
    let mut all = times.to_vec();
    all.sort_by(f64::total_cmp);
    let at = |q: f64| all[((all.len() - 1) as f64 * q) as usize];
    println!(
        "TRIAL {what} | p50 {:.3} | p90 {:.3} | p99 {:.3} | max {:.2} | medians of 11: least {:.3} usual {:.3} most {:.3}, above 1.2: {} of {}",
        at(0.5), at(0.9), at(0.99), at(1.0), medians[0], medians[medians.len() / 2], medians[medians.len() - 1],
        medians.iter().filter(|m| **m > 1.2).count(), medians.len()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (library, data, when) = (PathBuf::from(&args[0]), PathBuf::from(&args[1]), &args[2]);
    let rounds: usize = args[3].parse().unwrap();
    let page = |query: &str, order: &str| GroupQuestion { query: query.into(), order: order.into(), language: Some("en".into()), from: 0, count: Some(120) };
    let (_, first) = (0, find::tag_list(&data, Some(&library), &page("", "size"), 0).unwrap().rows.remove(0).name);
    let word: String = first.to_lowercase().chars().take(4).collect();
    for (name, query) in [("word", word), ("none", String::new()), ("tag", format!("tag:{}", first.to_lowercase()))] {
        let found = find::tag_list(&data, Some(&library), &page(&query, "size"), 0).unwrap().total;
        let (mut several, mut one, mut empty) = (vec![], vec![], vec![]);
        for round in 0..rounds * 11 {
            let question = page(&query, if round % 2 == 0 { "name" } else { "size" });
            // (which goes first changes at each round)
            for turn in 0..2 {
                let single = (turn + round / 2) % 2 == 0;
                find::TRIAL_ONE.store(single, Ordering::Relaxed);
                let started = Instant::now();
                std::hint::black_box(find::tag_list(&data, Some(&library), &question, 0).unwrap());
                let ms = started.elapsed().as_secs_f64() * 1000.0;
                if single { one.push(ms) } else { several.push(ms) }
            }
            let started = Instant::now();
            rayon::scope(|_| {});
            empty.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        stats(&format!("{when} {name} ({found} tags) several"), &several);
        stats(&format!("{when} {name} ({found} tags) one"), &one);
        stats(&format!("{when} {name} nothing given to the threads"), &empty);
    }
    for n in [10usize, 100, 400, 1000, 2000, 5000, 20000] {
        let names: Vec<(String, i64)> = (0..n).map(|i| { let k = i * 7919 % n; (format!("Étiquette {:x} of {k}", k * 2654435761 % 1000003), (k % 97) as i64) }).collect();
        let times = if n > 5000 { 33 } else { 110 };
        let (mut several, mut one) = (vec![], vec![]);
        for round in 0..times {
            for turn in 0..2 {
                let single = (turn + round / 2) % 2 == 0;
                let ms = find::trial_size(&data, names.clone(), round % 2 == 0, single);
                if single { one.push(ms) } else { several.push(ms) }
            }
        }
        stats(&format!("{when} size {n} several"), &several);
        stats(&format!("{when} size {n} one"), &one);
    }
}
