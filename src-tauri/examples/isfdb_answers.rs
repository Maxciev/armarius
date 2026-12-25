//! What ISFDB answers today to the very requests the organizing sends it: an author's page, a
//! title's, a series'. Three requests, spaced as the application spaces them; nothing is written.
//!
//!   cargo run --example isfdb_answers

use armarius_lib::sorting::collect::{Net, Service};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() {
    let net = Net::new(Arc::new(AtomicBool::new(false)), None, None);
    for page in ["ea.cgi?Terry%20Pratchett", "title.cgi?1234", "pe.cgi?186"] {
        let started = Instant::now();
        let answer = net.get(Service::Isfdb, &format!("https://www.isfdb.org/cgi-bin/{page}"));
        let said = answer.map_or_else(|error| error, |bytes| format!("{} bytes", bytes.len()));
        println!("{page}: {said}, {:.1} s", started.elapsed().as_secs_f64());
    }
}
