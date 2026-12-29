//! `mtp`, on a phone: there is no e-reader at the end of its cable, and the library that speaks MTP
//! is not made for it. No device is ever plugged in, and no `Conn` can be made: what is written for
//! one (`store`, `device`) compiles there and never runs. It has what `mtp` shows the rest, and
//! nothing else; `phone.yml` says when the two no longer agree.

use serde::Serialize;
use std::convert::Infallible;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub const PREFIX: &str = "mtp:";
pub const STALLED: &str = "the reader stopped answering";

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<i64>,
}

pub struct Conn {
    pub vendor_id: u16,
    pub product_id: u16,
    pub maker: String,
    pub model: String,
    pub serial: String,
    pub version: String,
    pub total_bytes: u64,
    /// What no one has: a device is never made.
    never: Infallible,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Refused {
    pub name: String,
    pub why: &'static str,
}

pub fn plugged() -> Vec<Arc<Conn>> {
    Vec::new()
}

pub fn stuck() -> Vec<String> {
    Vec::new()
}

pub fn refused() -> Vec<Refused> {
    Vec::new()
}

pub fn by_root(_root: &str) -> Option<Arc<Conn>> {
    None
}

/// As `mtp` names it: `device` looks for such a file on a disk too.
pub(super) fn beside(name: &str) -> String {
    format!(".{name}.part")
}

impl Conn {
    pub fn root(&self) -> String {
        match self.never {}
    }

    pub fn free_bytes(&self) -> u64 {
        match self.never {}
    }

    pub fn forget_listings(&self) {
        match self.never {}
    }

    pub fn stat(&self, _path: &str) -> Option<Entry> {
        match self.never {}
    }

    pub fn list(&self, _folder: &str) -> Vec<Entry> {
        match self.never {}
    }

    pub fn entries(&self, _folder: &str) -> Result<Vec<Entry>, String> {
        match self.never {}
    }

    pub fn read(&self, _path: &str) -> Result<Vec<u8>, String> {
        match self.never {}
    }

    pub fn create_dir_all(&self, _path: &str) -> Result<Option<Infallible>, String> {
        match self.never {}
    }

    pub fn write(&self, _path: &str, _bytes: &[u8]) -> Result<(), String> {
        match self.never {}
    }

    pub fn put_file(&self, _path: &str, _local: &Path, _cancel: &AtomicBool) -> Result<u64, String> {
        match self.never {}
    }

    pub fn remove_file(&self, _path: &str) -> Result<(), String> {
        match self.never {}
    }

    pub fn remove_dir_if_empty(&self, _path: &str) {
        match self.never {}
    }
}
