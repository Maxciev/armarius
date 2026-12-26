//! How much fine detail covers hold, as the cover engine measures it (folder/enhance.rs): below
//! `BLURRY_BELOW`, a large cover is taken for an enlarged one. A cover on a white page is measured
//! without it (folder/margins.rs), and where it is in its picture is said.
//!
//!   cargo run --release --example fine_detail -- <image>…

use armarius_lib::folder::enhance::{BLURRY_BELOW, fine_detail};
use armarius_lib::folder::margins;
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
        let kept = margins::found(&image);
        let cover = margins::without(&image).unwrap_or_else(|| image.clone());
        let detail = fine_detail(&cover);
        let said = if detail < BLURRY_BELOW { "blurry" } else { "sharp" };
        let page = kept.map_or(String::new(), |k| format!(", on a white page: the cover is {} × {} at {}, {}", k.w, k.h, k.x, k.y));
        println!("{path}: {} × {}{page}, {detail:.2} ({said}, {:.0} ms)", image.width(), image.height(), started.elapsed().as_secs_f64() * 1000.0);
    }
}
