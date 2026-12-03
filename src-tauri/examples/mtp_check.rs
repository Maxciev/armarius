//! Look at the MTP devices plugged in (recent Kindles, Boox and other Android readers, the latest
//! Nook, an Android phone…), without writing anything to them.
//!
//! `cargo run --release --example mtp_check`
//! `cargo run --release --example mtp_check -- --write`
//!
//! For each device: its maker, model and serial number, its USB identifiers, each storage with its
//! free space, the folders at its root, and what the usual books folders hold; then the reader
//! Armarius sees in it.
//!
//! With `--write`, Armarius's own way of writing is tried on each device, in a folder of its own
//! (`Documents/Armarius-test`, or `Armarius-test` at the root) that is removed afterwards: a small
//! file written, replaced, read back, a 5 MB file sent (with its speed), both removed, the folder
//! removed. Nothing else on the device is touched.

use armarius_lib::device::{self, store::Store};
use futures::executor::block_on;
use mtp_rs::mtp::MtpDevice;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// Folders where readers keep books (calibre's MTP driver and its device defaults).
const BOOK_FOLDERS: [&str; 10] = ["documents", "Documents", "Document", "Books", "books", "eBooks", "NOOK", "kindle", "Download", "Calibre_Companion"];

fn main() {
    look();
    let data = std::env::temp_dir().join(format!("armarius-mtp-check-{}", std::process::id()));
    std::fs::create_dir_all(&data).expect("a data folder");
    for reader in device::detect(&data).into_iter().filter(|d| d.transport == "mtp") {
        println!(
            "Armarius sees: « {} » — family {} ({}) — books go to « {} » — {} formats, best {}",
            reader.name,
            reader.profile,
            reader.recognised,
            reader.books_folder,
            reader.formats.len(),
            reader.formats[0]
        );
    }
    if std::env::args().any(|a| a == "--write") {
        for conn in device::mtp::plugged() {
            write_test(conn);
        }
    }
    let _ = std::fs::remove_dir_all(&data);
}

fn write_test(conn: std::sync::Arc<device::mtp::Conn>) {
    println!("== writing on {} {}", conn.maker, conn.model);
    let store = Store::Mtp(conn.clone());
    let folder = if store.is_dir("Documents") { "Documents/Armarius-test" } else { "Armarius-test" };
    if store.stat(folder).is_some() {
        println!("   {folder} is already there: left alone, nothing written");
        return;
    }
    let small = format!("{folder}/hello.txt");
    let step = |what: &str, outcome: Result<(), String>| match outcome {
        Ok(()) => println!("   ok   {what}"),
        Err(e) => println!("   FAIL {what}: {e}"),
    };
    let started = Instant::now();
    step("write a small file", store.write_json(&small, &"first"));
    step("replace it", store.write_json(&small, &"second, a little longer"));
    conn.forget_listings();
    step(
        "read it back",
        match store.read(&small) {
            Some(bytes) if bytes == b"\"second, a little longer\"\n" => Ok(()),
            other => Err(format!("{:?}", other.map(|b| String::from_utf8_lossy(&b).into_owned()))),
        },
    );
    let names: Vec<String> = store.list(folder).into_iter().map(|e| e.name).collect();
    step("one file in the folder, no leftover", if names == ["hello.txt"] { Ok(()) } else { Err(format!("{names:?}")) });

    let local = std::env::temp_dir().join(format!("armarius-mtp-check-{}.bin", std::process::id()));
    std::fs::write(&local, vec![42u8; 5 << 20]).expect("a local file");
    let big = format!("{folder}/five-megabytes.bin");
    let sending = Instant::now();
    step(
        "send 5 MB",
        store.put_file(&big, &local, &AtomicBool::new(false)).map(|size| {
            println!("        {:.1} MB/s", size as f64 / 1e6 / sending.elapsed().as_secs_f64());
        }),
    );
    let _ = std::fs::remove_file(&local);
    step(
        "its size on the device",
        match store.stat(&big) {
            Some(e) if e.size == 5 << 20 => Ok(()),
            other => Err(format!("{other:?}")),
        },
    );

    step("remove both", store.remove_file(&small).and_then(|_| store.remove_file(&big)));
    store.remove_dir_if_empty(folder);
    conn.forget_listings();
    step("the test folder is gone", if store.stat(folder).is_none() { Ok(()) } else { Err("still there".into()) });
    println!("   {:.1} s in all", started.elapsed().as_secs_f64());
}

fn look() {
    let listed = match MtpDevice::list_devices() {
        Ok(listed) => listed,
        Err(e) => {
            eprintln!("Could not list the USB devices: {e}");
            std::process::exit(1);
        }
    };
    if listed.is_empty() {
        println!("No MTP device plugged in (or none unlocked: an Android device must be unlocked and set to « File transfer »).");
        return;
    }
    for info in &listed {
        println!("== USB {:04x}:{:04x}  maker {:?}  product {:?}  serial {:?}", info.vendor_id, info.product_id, info.manufacturer, info.product, info.serial_number);
        // by its place on the USB bus: on Windows the USB serial number is not always the one
        // Windows' MTP stack knows the device by (a Pixel's differs)
        let opened = block_on(MtpDevice::open_by_location(info.location_id));
        let device = match opened {
            Ok(device) => device,
            Err(e) => {
                println!("   could not open it: {e}{}", if e.is_exclusive_access() { " (another program holds it)" } else { "" });
                continue;
            }
        };
        let d = device.device_info();
        println!("   {} {} — version {} — serial {}", d.manufacturer, d.model, d.device_version, d.serial_number);
        println!("   sends files: {}", device.supports_upload());
        let storages = match block_on(device.storages()) {
            Ok(storages) => storages,
            Err(e) => {
                println!("   could not list its storages: {e}");
                continue;
            }
        };
        for storage in &storages {
            let s = storage.info();
            println!("   storage {:?} « {} » — {:.2} GB free of {:.2} GB, writable {}", s.id, s.description, s.free_space as f64 / 1e9, s.total_capacity as f64 / 1e9, s.is_writable);
            let root = match block_on(storage.list_objects(None)) {
                Ok(root) => root,
                Err(e) => {
                    println!("     could not list its root: {e}");
                    continue;
                }
            };
            let names: Vec<String> = root.iter().map(|o| if o.is_folder() { format!("{}/", o.filename) } else { o.filename.clone() }).collect();
            println!("     root: {}", names.join("  "));
            for folder in root.iter().filter(|o| o.is_folder() && BOOK_FOLDERS.contains(&o.filename.as_str())) {
                match block_on(storage.list_objects(Some(folder.handle))) {
                    Ok(inside) => {
                        let files = inside.iter().filter(|o| o.is_file()).count();
                        let folders = inside.iter().filter(|o| o.is_folder()).count();
                        let sample: Vec<&str> = inside.iter().take(8).map(|o| o.filename.as_str()).collect();
                        println!("     {}/ — {files} files, {folders} folders: {}", folder.filename, sample.join("  "));
                    }
                    Err(e) => println!("     {}/ — could not list it: {e}", folder.filename),
                }
            }
        }
        if let Err(e) = block_on(device.close()) {
            println!("   closing: {e}");
        }
    }
}
