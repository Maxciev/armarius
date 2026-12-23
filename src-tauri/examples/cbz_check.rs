//! Makes CBZs of real PDFs the way Armarius does, and says how long each took, how large it is, and
//! how many of its pages were drawn rather than copied.
//!
//! `cargo run --release --example cbz_check -- <PDF, or folder of PDFs> <scratch> [cuts]`
//!
//! Each CBZ is left in the scratch folder, to be looked at beside its PDF. With `cuts`, that many
//! damaged copies of each PDF are made after it in the scratch folder, and tried: half of them cut
//! short, the others with bytes changed here and there. Each must give a CBZ or an error, never
//! close the program. The PDFs given are only read.

use armarius_lib::convert::pdf::cbz;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn mb(path: &Path) -> f64 {
    fs::metadata(path).map_or(0.0, |m| m.len() as f64 / 1e6)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, scratch, rest @ ..] = args.as_slice() else {
        eprintln!("cbz_check <PDF, or folder of PDFs> <scratch> [cuts]");
        std::process::exit(2);
    };
    let cuts: usize = rest.first().and_then(|n| n.parse().ok()).unwrap_or(0);
    let (from, scratch) = (Path::new(from), Path::new(scratch));
    fs::create_dir_all(scratch).expect("the scratch folder");
    let mut pdfs: Vec<PathBuf> = if from.is_dir() {
        fs::read_dir(from).expect("the folder").flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))).collect()
    } else {
        vec![from.to_path_buf()]
    };
    pdfs.sort();
    for pdf in pdfs {
        let stem = pdf.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let made = scratch.join(format!("{stem}.cbz"));
        let started = Instant::now();
        let result = cbz::write(&pdf, &made, &AtomicBool::new(false), &|_| {});
        let took = started.elapsed().as_secs_f64();
        match result {
            Ok(drawn) => {
                let pages = zip::ZipArchive::new(fs::File::open(&made).expect("the CBZ")).expect("a zip").len();
                println!("{stem}: {:.1} MB made into {:.1} MB in {took:.1} s, {pages} pages, {drawn} drawn", mb(&pdf), mb(&made));
            }
            Err(e) => println!("{stem}: {:.1} MB, refused in {took:.1} s: {} {}", mb(&pdf), e.code, e.detail),
        }
        if cuts > 0 {
            damaged(&pdf, scratch, cuts);
        }
    }
}

/// Tries `cuts` damaged copies of a PDF.
fn damaged(pdf: &Path, scratch: &Path, cuts: usize) {
    let whole = fs::read(pdf).expect("the PDF");
    let (copy, made) = (scratch.join("damaged.pdf"), scratch.join("damaged.cbz"));
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below.max(1) as u64) as usize
    };
    let mut results: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut slowest = 0.0_f64;
    for n in 0..cuts {
        let mut data = whole.clone();
        if n % 2 == 0 {
            data.truncate(random(whole.len()));
        } else {
            for _ in 0..1 + random(200) {
                let at = random(whole.len());
                data[at] = random(256) as u8;
            }
        }
        fs::write(&copy, &data).expect("the copy");
        let started = Instant::now();
        // (as `convert::convert` calls it: a reader that trips gives an error)
        let result = std::panic::catch_unwind(|| cbz::write(&copy, &made, &AtomicBool::new(false), &|_| {}));
        slowest = slowest.max(started.elapsed().as_secs_f64());
        let said = match result {
            Ok(Ok(_)) => "a CBZ".to_string(),
            Ok(Err(e)) => e.code.to_string(),
            Err(_) => "a panic, caught".to_string(),
        };
        *results.entry(said).or_default() += 1;
    }
    let said: Vec<String> = results.iter().map(|(what, n)| format!("{n} {what}")).collect();
    println!("  {cuts} damaged copies: {}; the slowest {slowest:.1} s", said.join(", "));
    let _ = fs::remove_file(&copy);
    let _ = fs::remove_file(&made);
}
