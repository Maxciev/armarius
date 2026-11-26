//! Enhances every small cover of a TEST library with the real engine, and says how long it took.
//!
//!   cargo run --release --example enhance_check -- "<test library>" "<its data folder>" [workers]
//!
//! This writes covers: never give it a library that matters. The engine must already be in the
//! data folder (`engines/`). `workers` is how many covers are worked on at once (the application
//! uses `enhance_queue::WORKERS`).

use librarian_lib::folder::apply::download_cover;
use librarian_lib::folder::enhance;
use librarian_lib::folder::enhance_queue::{Job, Queue, WORKERS};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let library = PathBuf::from(args.next().expect("the test library"));
    let data = PathBuf::from(args.next().expect("its data folder"));
    let workers: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(WORKERS).clamp(1, WORKERS);
    let small = enhance::small_covers(&library, &data, None).expect("covers");
    let queue = Arc::new(Queue::default());
    queue.add(small.iter().map(|book| Job::own(*book, false)).collect());
    let started = Instant::now();
    let threads: Vec<_> = (0..workers)
        .map(|_| {
            let (queue, library, data) = (queue.clone(), library.clone(), data.clone());
            std::thread::spawn(move || queue.work(&|job, cancel, progress| enhance::run_job(&library, &data, job, 0, cancel, progress, &download_cover), &|_| {}))
        })
        .collect();
    for thread in threads {
        thread.join().expect("worker");
    }
    let view = queue.view();
    let seconds = started.elapsed().as_secs_f64();
    println!("{} cover(s) enhanced, {} failed, {workers} at a time: {seconds:.1} s ({:.1} s each)", view.done.len(), view.failed.len(), seconds / view.done.len().max(1) as f64);
    for failed in &view.failed {
        println!("  book {}: {}", failed.book, failed.error);
    }
}
