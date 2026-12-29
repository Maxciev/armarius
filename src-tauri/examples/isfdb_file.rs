//! Makes the file Armarius reads ISFDB from, out of the backup ISFDB publishes of its database
//! (https://isfdb.blogspot.com/p/backups.html, "backup-MySQL-55-2026-12-26.zip"), and lays it out
//! for the website. Run by the maintainer about once a month; nothing is published by it.
//!
//!   cargo run --release --example isfdb_file -- <backup.zip> <website's folder>
//!
//! It writes `releases/isfdb/` in the website's folder: the file, named after the backup's day, and
//! `v1.json`, which announces it. The backup is only read.

use armarius_lib::releases::isfdb::{backup, file};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Write};
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [from, site] = args.as_slice() else { panic!("usage: isfdb_file <backup.zip> <website's folder>") };
    let began = Instant::now();
    let stem = from.file_stem().and_then(|name| name.to_str()).unwrap_or_default().to_string();
    let mut archive = zip::ZipArchive::new(BufReader::new(File::open(from).expect("the backup"))).expect("a zip");
    assert_eq!(archive.len(), 1, "a backup of ISFDB holds one file");
    let dump = archive.by_index(0).expect("the dump");
    // the day is in the name of the dump, whatever its archive was renamed
    let day = [dump.name().expect("its name").to_string(), stem]
        .iter()
        .find_map(|name| name.get(name.len().checked_sub(10)?..).filter(|day| file::is_a_day(day)).map(str::to_string))
        .expect("a name that ends with the day of the backup");
    println!("the backup of {day}, {:.1} GB unpacked", dump.size() as f64 / 1e9);

    let folder = site.join("releases").join("isfdb");
    std::fs::create_dir_all(&folder).expect("the folder");
    let made = folder.join("series.db.part");
    let _ = std::fs::remove_file(&made);
    let mut db = rusqlite::Connection::open(&made).expect("a new database");
    backup::make(BufReader::with_capacity(1 << 20, dump), &mut db, &day).expect("the backup, read");
    db.execute_batch("vacuum").expect("packed");
    db.close().expect("closed");
    for (table, count) in file::counts(&made).expect("a file Armarius reads") {
        println!("  {count:>9} {table}");
    }

    let packed = folder.join(file::packed_name(&day));
    let mut zip = zip::ZipWriter::new(File::create(&packed).expect("the file"));
    zip.start_file(file::INSIDE, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(9))).expect("started");
    std::io::copy(&mut File::open(&made).expect("made"), &mut zip).expect("packed");
    zip.finish().expect("finished").flush().expect("written");
    let unpacked = std::fs::metadata(&made).expect("made").len();
    std::fs::remove_file(&made).expect("the database is in the packed file");

    let bytes = std::fs::read(&packed).expect("packed");
    let sha256 = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
    let said = file::Announced { date: day, bytes: bytes.len() as u64, sha256 };
    std::fs::write(folder.join(file::announcement()), serde_json::to_string_pretty(&said).expect("json")).expect("announced");
    println!("{}: {:.1} MB ({:.1} unpacked), in {:.0} s", packed.display(), bytes.len() as f64 / 1e6, unpacked as f64 / 1e6, began.elapsed().as_secs_f64());
    println!("Nothing is published: send the website for Armarius to find it.");
}
