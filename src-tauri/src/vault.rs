//! The system's own secure store for the user's keys: Windows Credential Manager, macOS
//! Keychain, the Secret Service on Linux (GNOME Keyring, KWallet). The system encrypts what is
//! put there with the user's session; Armarius reads it back without asking anything.
//!
//! A system without such a store (a Linux session without a keyring) is not an error: the keys
//! then stay in Armarius's settings file, as before, and the interface says so.
//!
//! On Linux the store may be there and locked (a session opened without a password): each
//! question put to it then asks the user for its password. Who does not give it is asked once, not
//! at each question (`OnceRefused`): until Armarius is started again, it is as if there were none.

use std::sync::atomic::{AtomicBool, Ordering};

/// A place where secrets are kept by name.
pub trait Vault {
    /// The secret, None when there is none; an error when the store cannot be used.
    fn get(&self, name: &str) -> Result<Option<String>, String>;
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
    /// Removes the secret; removing one that is not there is not an error.
    fn remove(&self, name: &str) -> Result<(), String>;
}

/// The system's store, under a service name ("Armarius").
pub struct System {
    pub service: &'static str,
}

impl System {
    fn entry(&self, name: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(self.service, name).map_err(|e| e.to_string())
    }
}

impl Vault for System {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        match self.entry(name)?.get_password() {
            Ok(value) => Ok(Some(value).filter(|v| !v.trim().is_empty())),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        self.entry(name)?.set_password(value).map_err(|e| e.to_string())
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        match self.entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// No store: what a system without one looks like, and what the tests use so that they never
/// touch the real one.
pub struct Unavailable;

impl Vault for Unavailable {
    fn get(&self, _: &str) -> Result<Option<String>, String> {
        Err("no secure store".into())
    }

    fn set(&self, _: &str, _: &str) -> Result<(), String> {
        Err("no secure store".into())
    }

    fn remove(&self, _: &str) -> Result<(), String> {
        Err("no secure store".into())
    }
}

/// A store that is not asked again once it has refused to be opened: `refused` is the mark, kept
/// for as long as Armarius runs.
pub struct OnceRefused<'a, V: Vault> {
    pub vault: V,
    pub refused: &'a AtomicBool,
}

/// What a store that stayed locked answers (keyring's `NoStorageAccess`).
const LOCKED: &str = "Couldn't access platform storage";

impl<V: Vault> OnceRefused<'_, V> {
    fn ask<T>(&self, question: impl FnOnce(&V) -> Result<T, String>) -> Result<T, String> {
        if self.refused.load(Ordering::SeqCst) {
            return Err(LOCKED.into());
        }
        question(&self.vault).inspect_err(|e| {
            if e.starts_with(LOCKED) {
                self.refused.store(true, Ordering::SeqCst);
            }
        })
    }
}

impl<V: Vault> Vault for OnceRefused<'_, V> {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        self.ask(|vault| vault.get(name))
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        self.ask(|vault| vault.set(name, value))
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        self.ask(|vault| vault.remove(name))
    }
}

/// A store whose keys were kept under another name before: a key not found where it is now is
/// looked for there, put where it is now, and removed from the old place. Writing or removing a key
/// leaves nothing under the old name either.
pub struct Renamed<N: Vault, B: Vault> {
    pub now: N,
    pub before: B,
}

impl<N: Vault, B: Vault> Vault for Renamed<N, B> {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        if let Some(value) = self.now.get(name)? {
            return Ok(Some(value));
        }
        match self.before.get(name) {
            Ok(Some(value)) => {
                self.now.set(name, &value)?;
                let _ = self.before.remove(name);
                Ok(Some(value))
            }
            _ => Ok(None),
        }
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        self.now.set(name, value)?;
        let _ = self.before.remove(name);
        Ok(())
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        let _ = self.before.remove(name);
        self.now.remove(name)
    }
}

/// The store Armarius's keys live in (the builds named Librarian kept them under that name).
#[cfg(not(test))]
pub fn keys() -> Box<dyn Vault> {
    let keys = Renamed { now: System { service: "Armarius" }, before: System { service: "Librarian" } };
    #[cfg(target_os = "linux")]
    let keys = {
        static REFUSED: AtomicBool = AtomicBool::new(false);
        OnceRefused { vault: keys, refused: &REFUSED }
    };
    Box::new(keys)
}

/// Tests never read or write the user's real keys.
#[cfg(test)]
pub fn keys() -> Box<dyn Vault> {
    Box::new(Unavailable)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// A store in memory, for tests.
    #[derive(Default)]
    pub struct Memory(pub Mutex<HashMap<String, String>>);

    impl Vault for Memory {
        fn get(&self, name: &str) -> Result<Option<String>, String> {
            Ok(self.0.lock().unwrap().get(name).cloned())
        }

        fn set(&self, name: &str, value: &str) -> Result<(), String> {
            self.0.lock().unwrap().insert(name.to_string(), value.to_string());
            Ok(())
        }

        fn remove(&self, name: &str) -> Result<(), String> {
            self.0.lock().unwrap().remove(name);
            Ok(())
        }
    }

    fn memory(pairs: &[(&str, &str)]) -> Memory {
        Memory(Mutex::new(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()))
    }

    /// The desktop's own store, in the state the workflow put it in (`ci.yml`, "Rust, on a real
    /// Linux"): open, it keeps a key and gives it back; locked and its password not given, or
    /// absent, it refuses, and the keys then stay in the settings file.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs a keyring, its state in ARMARIUS_KEYRING (open, locked, absent)"]
    fn the_desktops_keyring() {
        let state = std::env::var("ARMARIUS_KEYRING").expect("ARMARIUS_KEYRING");
        let refused = AtomicBool::new(false);
        let vault = OnceRefused { vault: System { service: "Armarius (a test)" }, refused: &refused };
        if state == "open" {
            vault.set("a key", "not a real one").unwrap();
            assert_eq!(vault.get("a key").unwrap().as_deref(), Some("not a real one"));
            vault.remove("a key").unwrap();
            assert_eq!(vault.get("a key"), Ok(None));
            return;
        }
        assert!(vault.get("a key").is_err() && vault.set("a key", "x").is_err());
        assert_eq!(refused.load(Ordering::SeqCst), state == "locked", "one that is locked is not asked again");
        let data = std::env::temp_dir().join(format!("armarius-keyring-{state}-{}", std::process::id()));
        let kept = crate::settings::set_secret_with(&data, crate::settings::Secret::GoogleBooks, Some("g-key".into()), &vault).unwrap();
        assert_eq!(kept.google_books_key.as_deref(), Some("g-key"));
        assert_eq!(crate::settings::load_file(&data).google_books_key.as_deref(), Some("g-key"), "in the file");
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A store that stays locked, and counts how often it asks the user for its password.
    #[derive(Default)]
    struct Locked(std::sync::atomic::AtomicUsize);

    impl Locked {
        fn asked<T>(&self) -> Result<T, String> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(format!("{LOCKED}: SS error: prompt dismissed"))
        }
    }

    impl Vault for Locked {
        fn get(&self, _: &str) -> Result<Option<String>, String> {
            self.asked()
        }

        fn set(&self, _: &str, _: &str) -> Result<(), String> {
            self.asked()
        }

        fn remove(&self, _: &str) -> Result<(), String> {
            self.asked()
        }
    }

    #[test]
    fn a_store_that_stays_locked_asks_for_its_password_once() {
        let refused = AtomicBool::new(false);
        let vault = OnceRefused { vault: Locked::default(), refused: &refused };
        assert!(vault.get("hardcover").is_err() && vault.get("google-books").is_err() && vault.set("hardcover", "x").is_err() && vault.remove("hardcover").is_err());
        assert_eq!(vault.vault.0.load(Ordering::SeqCst), 1);
        // the mark outlives the store asked: each reading of the settings makes one anew
        let again = OnceRefused { vault: Locked::default(), refused: &refused };
        assert!(again.get("hardcover").is_err());
        assert_eq!(again.vault.0.load(Ordering::SeqCst), 0);
        // one that answers is asked each time, and so is one that fails otherwise
        let refused = AtomicBool::new(false);
        let open = OnceRefused { vault: memory(&[("hardcover", "hc_1")]), refused: &refused };
        assert_eq!(open.get("hardcover").unwrap().as_deref(), Some("hc_1"));
        let none = OnceRefused { vault: Unavailable, refused: &refused };
        assert!(none.get("hardcover").is_err() && !refused.load(Ordering::SeqCst));
    }

    #[test]
    fn takes_a_key_kept_under_the_old_name() {
        let vault = Renamed { now: memory(&[]), before: memory(&[("hardcover", "hc_1"), ("other", "x")]) };
        assert_eq!(vault.get("hardcover").unwrap().as_deref(), Some("hc_1"));
        // moved: now under the new name only
        assert_eq!(vault.now.get("hardcover").unwrap().as_deref(), Some("hc_1"));
        assert_eq!(vault.before.get("hardcover").unwrap(), None);
        assert_eq!(vault.get("missing").unwrap(), None);
        // a key under the new name wins, and writing or removing clears the old name too
        let vault = Renamed { now: memory(&[("hardcover", "new")]), before: memory(&[("hardcover", "old"), ("other", "x")]) };
        assert_eq!(vault.get("hardcover").unwrap().as_deref(), Some("new"));
        vault.set("other", "y").unwrap();
        assert_eq!((vault.now.get("other").unwrap().as_deref(), vault.before.get("other").unwrap()), (Some("y"), None));
        vault.remove("hardcover").unwrap();
        assert_eq!((vault.now.get("hardcover").unwrap(), vault.before.get("hardcover").unwrap()), (None, None));
        // no old store at all (a system without one) is not an error
        let vault = Renamed { now: memory(&[]), before: Unavailable };
        assert_eq!(vault.get("hardcover").unwrap(), None);
    }
}
