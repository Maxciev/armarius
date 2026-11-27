//! The system's own secure store for the user's keys: Windows Credential Manager, macOS
//! Keychain, the Secret Service on Linux (GNOME Keyring, KWallet). The system encrypts what is
//! put there with the user's session; Armarius reads it back without asking anything.
//!
//! A system without such a store (a Linux session without a keyring) is not an error: the keys
//! then stay in Armarius's settings file, as before, and the interface says so.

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
    Box::new(Renamed { now: System { service: "Armarius" }, before: System { service: "Librarian" } })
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
