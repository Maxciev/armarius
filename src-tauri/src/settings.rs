//! User settings, stored in the data folder (never in the library, never synced).
//!
//! The user's keys (Hardcover, Google Books) are not in that file: they live in the system's
//! secure store (`vault`), which encrypts them with the user's session. A key an earlier version
//! saved in the file moves there the first time the settings are read. Only a system without a
//! secure store keeps them in the file.

use crate::error::AppResult;
use crate::vault::{self, Vault};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum WatchFrequency {
    Daily,
    #[default]
    Weekly,
    Monthly,
    /// Only when the user asks.
    Off,
}

impl WatchFrequency {
    /// Seconds between two automatic checks of a series, or None when automatic checks are off.
    pub fn interval(self) -> Option<u64> {
        const DAY: u64 = 24 * 3600;
        match self {
            WatchFrequency::Daily => Some(DAY),
            WatchFrequency::Weekly => Some(7 * DAY),
            WatchFrequency::Monthly => Some(30 * DAY),
            WatchFrequency::Off => None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardcover_token: Option<String>,
    /// The user's own Google Books key (free, from Google Cloud): without one Google Books
    /// mostly refuses to answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub google_books_key: Option<String>,
    #[serde(default)]
    pub watch_frequency: WatchFrequency,
    /// Store listed first in "Where to buy" (kobo, apple, amazon, google, fnac, bookshop).
    #[serde(default)]
    pub preferred_store: Option<String>,
    /// Disk → the family of e-reader the user said it is, for readers Librarian cannot recognise.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub reader_profiles: std::collections::BTreeMap<String, String>,
}

/// What the interface may see: never the key itself.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PublicSettings {
    pub has_hardcover_token: bool,
    pub has_google_books_key: bool,
    /// True when the keys are kept in the system's secure store; false when the system has none
    /// and they stay in the settings file.
    pub keys_in_vault: bool,
    /// True when the key comes from the HARDCOVER_API_TOKEN environment variable.
    pub hardcover_token_from_env: bool,
    pub watch_frequency: WatchFrequency,
    pub preferred_store: Option<String>,
}

fn path(data: &Path) -> PathBuf {
    data.join("settings.json")
}

/// Names of the keys in the secure store.
const HARDCOVER: &str = "hardcover";
const GOOGLE_BOOKS: &str = "google-books";

/// One of the user's keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Secret {
    Hardcover,
    GoogleBooks,
}

/// The settings as the file holds them: everything but the keys (unless the system has no
/// secure store). Enough for what does not need a key, and never touches the secure store.
pub fn load_file(data: &Path) -> Settings {
    fs::read_to_string(path(data)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn write_file(data: &Path, settings: &Settings) -> AppResult<()> {
    fs::create_dir_all(data)?;
    let tmp = path(data).with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(settings).expect("settings serialize"))?;
    fs::rename(&tmp, path(data))?;
    Ok(())
}

/// The settings, with the user's keys read from the secure store.
pub fn load(data: &Path) -> Settings {
    load_with(data, vault::keys().as_ref())
}

pub fn load_with(data: &Path, vault: &dyn Vault) -> Settings {
    let mut settings = load_file(data);
    let mut moved = false;
    for (name, field) in [(HARDCOVER, &mut settings.hardcover_token), (GOOGLE_BOOKS, &mut settings.google_books_key)] {
        // a key still in the file (saved by an earlier version) moves to the secure store
        if let Some(value) = field.clone().filter(|v| !v.trim().is_empty()) {
            if vault.set(name, value.trim()).is_err() {
                continue; // no secure store on this system: the key stays where it is
            }
            moved = true;
        }
        if let Ok(found) = vault.get(name) {
            *field = found;
        }
    }
    if moved {
        // the file no longer holds what the store now keeps
        let _ = save_with(data, &settings, vault);
    }
    settings
}

/// Saves the settings. The keys are not written to the file when the system has a secure store.
pub fn save(data: &Path, settings: &Settings) -> AppResult<()> {
    save_with(data, settings, vault::keys().as_ref())
}

pub fn save_with(data: &Path, settings: &Settings, vault: &dyn Vault) -> AppResult<()> {
    let mut out = settings.clone();
    if vault.get(HARDCOVER).is_ok() {
        out.hardcover_token = None;
        out.google_books_key = None;
    }
    write_file(data, &out)
}

/// Saves one of the user's keys (or removes it, with nothing): in the secure store, or in the
/// settings file on a system without one. Returns the settings as they now are.
pub fn set_secret(data: &Path, secret: Secret, value: Option<String>) -> AppResult<Settings> {
    set_secret_with(data, secret, value, vault::keys().as_ref())
}

pub fn set_secret_with(data: &Path, secret: Secret, value: Option<String>, vault: &dyn Vault) -> AppResult<Settings> {
    let value = value.map(|v| if secret == Secret::Hardcover { bare_token(&v) } else { v.trim().to_string() }).filter(|v| !v.is_empty());
    let name = if secret == Secret::Hardcover { HARDCOVER } else { GOOGLE_BOOKS };
    let stored = match &value {
        Some(value) => vault.set(name, value),
        None => vault.remove(name),
    };
    let mut settings = load_with(data, vault);
    match secret {
        Secret::Hardcover => settings.hardcover_token = value,
        Secret::GoogleBooks => settings.google_books_key = value,
    }
    if stored.is_err() {
        write_file(data, &settings)?;
    }
    Ok(settings)
}

/// Whether the keys are kept in the system's secure store.
pub fn keys_in_vault() -> bool {
    vault::keys().get(HARDCOVER).is_ok()
}

fn env_token() -> Option<String> {
    std::env::var("HARDCOVER_API_TOKEN").ok().filter(|t| !t.trim().is_empty())
}

/// Hardcover's site shows a key with "Bearer " in front, and that is what gets copied: only what
/// follows is the key.
pub fn bare_token(value: &str) -> String {
    let value = value.trim();
    match value.get(..7) {
        Some(start) if start.eq_ignore_ascii_case("bearer ") => value[7..].trim().to_string(),
        _ => value.to_string(),
    }
}

/// The Hardcover key to use: the environment variable first, then the saved setting.
pub fn hardcover_token(settings: &Settings) -> Option<String> {
    env_token().or_else(|| settings.hardcover_token.clone()).map(|t| bare_token(&t)).filter(|t| !t.is_empty())
}

/// The Google Books key to use: the GOOGLE_BOOKS_API_KEY variable first, then the saved setting.
pub fn google_books_key(settings: &Settings) -> Option<String> {
    std::env::var("GOOGLE_BOOKS_API_KEY").ok().filter(|k| !k.trim().is_empty()).or_else(|| settings.google_books_key.clone().filter(|k| !k.trim().is_empty()))
}

pub fn public(settings: &Settings) -> PublicSettings {
    PublicSettings {
        has_hardcover_token: hardcover_token(settings).is_some(),
        has_google_books_key: google_books_key(settings).is_some(),
        keys_in_vault: keys_in_vault(),
        hardcover_token_from_env: env_token().is_some(),
        watch_frequency: settings.watch_frequency,
        preferred_store: settings.preferred_store.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::tests::Memory;
    use crate::vault::Unavailable;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("librarian-settings-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn keys_live_in_the_secure_store() {
        let data = folder("vault");
        let vault = Memory::default();
        // a file written by an earlier version, with a key in it
        fs::write(path(&data), r#"{"hardcoverToken": "old-key", "watchFrequency": "daily", "preferredStore": "kobo"}"#).unwrap();
        let settings = load_with(&data, &vault);
        assert_eq!(settings.hardcover_token.as_deref(), Some("old-key"));
        // a key copied with the word the site shows in front of it
        assert_eq!((bare_token("  Bearer abc.def  "), bare_token("bearer abc"), bare_token("abc"), bare_token("Bearer")), ("abc.def".to_string(), "abc".to_string(), "abc".to_string(), "Bearer".to_string()));
        assert_eq!(vault.get(HARDCOVER).unwrap().as_deref(), Some("old-key"));
        // the key left the file; the rest stayed
        let file = fs::read_to_string(path(&data)).unwrap();
        assert!(!file.contains("old-key") && !file.contains("hardcoverToken"));
        assert!(file.contains("daily") && file.contains("kobo"));

        // a new key goes to the store, never to the file
        let settings = set_secret_with(&data, Secret::GoogleBooks, Some("  g-key  ".into()), &vault).unwrap();
        assert_eq!((settings.google_books_key.as_deref(), settings.hardcover_token.as_deref()), (Some("g-key"), Some("old-key")));
        assert_eq!(vault.get(GOOGLE_BOOKS).unwrap().as_deref(), Some("g-key"));
        // saving anything else does not bring the keys back into the file
        let mut changed = load_with(&data, &vault);
        changed.watch_frequency = WatchFrequency::Monthly;
        save_with(&data, &changed, &vault).unwrap();
        let file = fs::read_to_string(path(&data)).unwrap();
        assert!(!file.contains("g-key") && !file.contains("old-key") && file.contains("monthly"));
        // the settings file alone gives no key
        assert_eq!(load_file(&data).hardcover_token, None);
        // they are still there the next time
        let again = load_with(&data, &vault);
        assert_eq!((again.hardcover_token.as_deref(), again.google_books_key.as_deref(), again.watch_frequency), (Some("old-key"), Some("g-key"), WatchFrequency::Monthly));

        // removing a key removes it from the store
        let settings = set_secret_with(&data, Secret::Hardcover, None, &vault).unwrap();
        assert_eq!(settings.hardcover_token, None);
        assert_eq!(vault.get(HARDCOVER).unwrap(), None);
        assert_eq!(load_with(&data, &vault).google_books_key.as_deref(), Some("g-key"));
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn a_system_without_a_store_keeps_the_keys_in_the_file() {
        let data = folder("file");
        let settings = set_secret_with(&data, Secret::Hardcover, Some("key".into()), &Unavailable).unwrap();
        assert_eq!(settings.hardcover_token.as_deref(), Some("key"));
        assert!(fs::read_to_string(path(&data)).unwrap().contains("key"));
        // other settings saved later keep it
        let mut changed = load_with(&data, &Unavailable);
        changed.preferred_store = Some("fnac".into());
        save_with(&data, &changed, &Unavailable).unwrap();
        assert_eq!(load_with(&data, &Unavailable).hardcover_token.as_deref(), Some("key"));
        let settings = set_secret_with(&data, Secret::Hardcover, Some(" ".into()), &Unavailable).unwrap();
        assert_eq!(settings.hardcover_token, None);
        assert_eq!(load_with(&data, &Unavailable).hardcover_token, None);
        let _ = fs::remove_dir_all(&data);
    }
}
