//! User settings, stored in the data folder (never in the library, never synced).

use crate::error::AppResult;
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
    #[serde(default)]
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
    /// True when the key comes from the HARDCOVER_API_TOKEN environment variable.
    pub hardcover_token_from_env: bool,
    pub watch_frequency: WatchFrequency,
    pub preferred_store: Option<String>,
}

fn path(data: &Path) -> PathBuf {
    data.join("settings.json")
}

pub fn load(data: &Path) -> Settings {
    fs::read_to_string(path(data))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(data: &Path, settings: &Settings) -> AppResult<()> {
    fs::create_dir_all(data)?;
    let tmp = path(data).with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(settings).expect("settings serialize"))?;
    fs::rename(&tmp, path(data))?;
    Ok(())
}

fn env_token() -> Option<String> {
    std::env::var("HARDCOVER_API_TOKEN").ok().filter(|t| !t.trim().is_empty())
}

/// The Hardcover key to use: the environment variable first, then the saved setting.
pub fn hardcover_token(settings: &Settings) -> Option<String> {
    env_token().or_else(|| settings.hardcover_token.clone().filter(|t| !t.trim().is_empty()))
}

/// The Google Books key to use: the GOOGLE_BOOKS_API_KEY variable first, then the saved setting.
pub fn google_books_key(settings: &Settings) -> Option<String> {
    std::env::var("GOOGLE_BOOKS_API_KEY").ok().filter(|k| !k.trim().is_empty()).or_else(|| settings.google_books_key.clone().filter(|k| !k.trim().is_empty()))
}

pub fn public(settings: &Settings) -> PublicSettings {
    PublicSettings {
        has_hardcover_token: hardcover_token(settings).is_some(),
        has_google_books_key: google_books_key(settings).is_some(),
        hardcover_token_from_env: env_token().is_some(),
        watch_frequency: settings.watch_frequency,
        preferred_store: settings.preferred_store.clone(),
    }
}
