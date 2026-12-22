//! Checks that the system's secure store works on this computer: writes a throwaway entry,
//! reads it back, removes it. The user's own keys are neither read nor touched.
//!
//!   cargo run --example vault_check

use armarius_lib::vault::{System, Vault};

fn main() {
    let store = System { service: "Armarius (store check)".into() };
    let name = "throwaway";
    println!("before: {:?}", store.get(name));
    println!("write:  {:?}", store.set(name, "not a real key"));
    println!("read:   {:?}", store.get(name).map(|v| v.as_deref() == Some("not a real key")));
    println!("remove: {:?}", store.remove(name));
    println!("after:  {:?}", store.get(name));
    println!("remove again (nothing there): {:?}", store.remove(name));
}
