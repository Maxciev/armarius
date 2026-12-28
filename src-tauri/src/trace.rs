//! Diagnosis, never to merge: when each step of a start happens, by the clock of the system (ms),
//! one line each in the file ARMARIUS_TRACE names.
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn say(what: &str) {
    let Some(file) = std::env::var_os("ARMARIUS_TRACE") else { return };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or_default();
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = file.write_all(format!("{now} {what}\n").as_bytes());
    }
}
