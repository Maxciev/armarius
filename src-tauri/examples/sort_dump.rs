//! Opens a batch prepared by the reference scripts, as the app does, and writes the result as
//! JSON (for the interface's browser test mode). The batch folder is only read.
//!
//! cargo run --example sort_dump -- "<batch folder>" "<output.json>"

use librarian_lib::sorting::review::open_scripts_batch;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = Path::new(args.first().expect("usage: sort_dump <batch folder> <output.json>"));
    let out = Path::new(args.get(1).expect("output file"));
    let data = std::env::temp_dir().join(format!("librarian-sort-dump-{}", std::process::id()));
    let batch = open_scripts_batch(&data, folder, 0).expect("batch");
    std::fs::write(out, serde_json::to_vec(&batch).unwrap()).expect("write");
    let _ = std::fs::remove_dir_all(&data);
    println!("{} books, {} with alerts → {}", batch.batch.books.len(), batch.batch.books.iter().filter(|b| !b.flags.is_empty()).count(), out.display());
}
