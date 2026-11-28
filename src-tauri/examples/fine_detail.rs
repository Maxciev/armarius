//! How much fine detail covers hold, as the cover engine measures it (folder/enhance.rs): below
//! `BLURRY_BELOW`, a large cover is taken for an enlarged one.
//!
//!   cargo run --release --example fine_detail -- <image>…

use armarius_lib::folder::enhance::{fine_detail, BLURRY_BELOW};
use std::time::Instant;

fn main() {
    for path in std::env::args().skip(1) {
        let image = match image::open(&path) {
            Ok(image) => image.to_rgb8(),
            Err(e) => {
                println!("{path}: {e}");
                continue;
            }
        };
        let started = Instant::now();
        let detail = fine_detail(&image);
        let said = if detail < BLURRY_BELOW { "blurry" } else { "sharp" };
        println!("{path}: {} × {}, {detail:.2} ({said}, {:.0} ms)", image.width(), image.height(), started.elapsed().as_secs_f64() * 1000.0);
    }
}
