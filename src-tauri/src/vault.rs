//! The system's own secure store for the user's keys: Windows Credential Manager, macOS
//! Keychain, the Secret Service on Linux (GNOME Keyring, KWallet). The system encrypts what is
//! put there with the user's session; Librarian reads it back without asking anything.
//!
//! A system without such a store (a Linux session without a keyring) is not an error: the keys
//! then stay in Librarian's settings file, as before, and the interface says so.

/// A place where secrets are kept by name.
pub trait Vault {
    /// The secret, None when there is none; an error when the store cannot be used.
    fn get(&self, name: &str) -> Result<Option<String>, String>;
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
    /// Removes the secret; removing one that is not there is not an error.
    fn remove(&self, name: &str) -> Result<(), String>;
}

/// The system's store, under a service name ("Librarian").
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

/// The store Librarian's keys live in.
#[cfg(not(test))]
pub fn keys() -> Box<dyn Vault> {
    Box::new(System { service: "Librarian" })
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
}
