//! Gives a made-up library to this computer alone, as Armarius gives one to the house
//! (docs/NETWORK.md): to look at the catalogue and at the pages of the library in a browser, or to
//! point a reading application at them, without the window.
//!
//!   cargo run --example serve_library -- "<library>" "<data folder>" [port]
//!
//! The library is one of `make_library`'s, or a copy; the data folder is its own, made if need be
//! (the index and the thumbnails are written there). The password is that of
//! `ARMARIUS_SERVE_PASSWORD`, else "made-up library". It listens on 127.0.0.1 and nowhere else,
//! until it is stopped.

use armarius_lib::folder::{self, index};
use armarius_lib::served::Server;
use armarius_lib::settings::Served;
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(library), Some(data)) = (args.next().map(PathBuf::from), args.next().map(PathBuf::from)) else {
        eprintln!("usage: serve_library \"<library>\" \"<data folder>\" [port]");
        std::process::exit(2);
    };
    let port = args.next().unwrap_or_else(|| "0".into());
    assert!(library.join(folder::MARKER_FILE).is_file(), "{} is no library of Armarius's", library.display());
    std::fs::create_dir_all(&data).expect("the data folder");
    // (what goes wrong is written there, as the application does)
    armarius_lib::faults::start(&data);
    let config = serde_json::json!({ "calibreLibrary": "", "importedAt": 0, "libraryFolder": library });
    std::fs::write(data.join("config.json"), config.to_string()).expect("the configuration");
    index::scan(&library, &data, |_, _| {}).expect("the index");
    index::wait_for_thumbs(&data);

    let password = std::env::var("ARMARIUS_SERVE_PASSWORD").unwrap_or_else(|_| "made-up library".into());
    let server = Server::new(&data, Some(format!("127.0.0.1:{port}")), |_| {});
    server.follow(&Served { on: true, ..Default::default() }, Some(&password));
    let state = server.state();
    match state.addresses.first() {
        Some(address) => println!("{address}"),
        None => panic!("nothing listens: {:?}", state.failed),
    }
    loop {
        std::thread::park();
    }
}
