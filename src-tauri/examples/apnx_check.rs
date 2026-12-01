//! Writes the page map (APNX) Armarius makes for a Kindle book, to compare it with calibre's.
//!
//!   cargo run --release --example apnx_check -- <book.azw3|.mobi> <out.apnx>

use armarius_lib::device::kindle;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [book, out] = args.as_slice() else {
        eprintln!("usage: apnx_check <book.azw3|.mobi> <out.apnx>");
        std::process::exit(2);
    };
    let bytes = std::fs::read(book).expect("the book");
    match kindle::page_map(&bytes) {
        Some(apnx) => {
            std::fs::write(out, &apnx).expect("the page map");
            println!("{} bytes written", apnx.len());
        }
        None => {
            eprintln!("not a Kindle book");
            std::process::exit(1);
        }
    }
}
