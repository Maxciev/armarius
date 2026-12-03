//! The cover engine shipped with Armarius (folder/ncnn.rs) on one image: on the graphics card and
//! on the processor, timed, piece by piece.
//!
//!   cargo run --release --example ncnn_check -- <image> [auto|cpu|both] [out.png]

use armarius_lib::folder::ncnn::{Device, Upscaler, bundled};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let image = image::open(args.next().expect("an image")).expect("image").to_rgb8();
    let which = args.next().unwrap_or_else(|| "both".into());
    let out = args.next();
    let devices: Vec<Device> = match which.as_str() {
        "auto" => vec![Device::Auto],
        "cpu" => vec![Device::Processor],
        _ => vec![Device::Auto, Device::Processor],
    };
    let library = bundled().expect("the ncnn library (node scripts/fetch-engine.mjs)");
    for device in devices {
        let started = Instant::now();
        let upscaler = Upscaler::new(&library, device).expect("ncnn");
        let loaded = started.elapsed().as_secs_f32();
        let t = Instant::now();
        let last = std::cell::Cell::new(Instant::now());
        let big = upscaler
            .upscale(&image, &AtomicBool::new(false), &|p| {
                println!("  {p:6.2}% +{:.2}s", last.get().elapsed().as_secs_f32());
                last.set(Instant::now());
            })
            .expect("upscale");
        println!(
            "{device:?}: gpu {}, {} threads, ncnn {}; loaded in {loaded:.2}s, {}x{} -> {}x{} in {:.2}s",
            upscaler.on_gpu(),
            upscaler.threads(),
            upscaler.version(),
            image.width(),
            image.height(),
            big.width(),
            big.height(),
            t.elapsed().as_secs_f32()
        );
        if let (Some(out), Device::Auto) = (&out, device) {
            big.save(out).expect("save");
        }
    }
}
