//! User settings, stored in the data folder (never in the library, never synced).
//!
//! The user's keys (Hardcover, Google Books, the mail account's password or leave) are not in that
//! file: they live in the system's secure store (`vault`), which encrypts them with the user's
//! session. A key an earlier version saved in the file moves there the first time the settings are
//! read. Only a system without a secure store keeps them in the file.

use crate::error::{AppError, AppResult};
use crate::hardcover_auth::{self, Session};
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

/// How the mail account's server is spoken to: always over TLS (docs/MAIL.md, decision 2).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MailSecurity {
    /// TLS from the first byte (port 465).
    Tls,
    /// TLS asked for once the server has answered, and before anything else (port 587).
    Starttls,
}

/// Where a mail account is signed in to without a password (`mail::sign_in`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MailSignIn {
    Google,
    Microsoft,
}

/// The user's own mail account, which books are sent from. Its password is a key like the others,
/// kept apart (`Settings::mail_password`), and so is the leave of an account signed in to without
/// one (`Settings::mail_session`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MailAccount {
    /// The address the messages leave from.
    pub address: String,
    /// The account's server for sending ("smtp.example.org") and its port.
    pub host: String,
    pub port: u16,
    pub security: MailSecurity,
    /// The name to sign in with; the address, when it is left empty.
    pub username: String,
    /// The provider the user signed in at; None: with a password.
    #[serde(default)]
    pub sign_in: Option<MailSignIn>,
}

/// The connector for an assistant (docs/CONNECTOR.md): off until the user turns it on.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ConnectorSettings {
    pub on: bool,
    pub areas: ConnectorAreas,
}

/// What an assistant may do while the connector is on, each its own switch.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ConnectorAreas {
    /// Read the books' cards.
    pub library: bool,
    /// Read a book's first lines (title page, copyright page).
    pub first_lines: bool,
    /// Read what the user's own fields hold (docs/OWN-FIELDS.md), with a book's card.
    pub fields: bool,
    /// Propose in "To organize".
    pub organize: bool,
    /// Try a theme.
    pub themes: bool,
    /// Try a layout of the window.
    pub layout: bool,
    /// Propose books the library does not have ("You might like").
    pub discover: bool,
}

/// Turned on, the connector reads the library and a book's first lines, and nothing more until
/// the user says so.
impl Default for ConnectorAreas {
    fn default() -> Self {
        ConnectorAreas { library: true, first_lines: true, fields: false, organize: false, themes: false, layout: false, discover: false }
    }
}

/// Who the library is given to (docs/NETWORK.md, decision 3).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Reach {
    /// The programs of this computer only.
    #[default]
    Computer,
    /// The house's network.
    Network,
}

/// The library given to reading applications, browsers and e-readers: off until the user turns it
/// on, and never without a password (kept where the keys are).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Served {
    pub on: bool,
    pub port: u16,
    pub reach: Reach,
    /// The catalogue of reading applications (OPDS).
    pub catalogue: bool,
    /// The library in a browser.
    pub pages: bool,
    /// The place reached, kept between KOReader's devices.
    pub koreader: bool,
    /// The books taken by another Armarius: a phone's. Off until there is an Armarius for a phone.
    pub armarius: bool,
}

/// The port until the user names another.
const SERVED_PORT: u16 = 8380;

impl Served {
    /// Whether it is given to a network, and not to this computer alone.
    pub fn on_a_network(&self) -> bool {
        self.on && self.reach == Reach::Network
    }
}

impl Default for Served {
    fn default() -> Self {
        Served { on: false, port: SERVED_PORT, reach: Reach::Computer, catalogue: true, pages: true, koreader: true, armarius: false }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardcover_token: Option<String>,
    /// The reader signed in to Hardcover (`hardcover_auth`): kept where the keys are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardcover_session: Option<Session>,
    /// The user's own Google Books key (free, from Google Cloud): without one Google Books
    /// mostly refuses to answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub google_books_key: Option<String>,
    /// The mail account books are sent from, and its password, kept where the keys are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail: Option<MailAccount>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail_password: Option<String>,
    /// The leave to send that Google or Microsoft gave, for an account signed in to there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail_session: Option<Session>,
    #[serde(default)]
    pub watch_frequency: WatchFrequency,
    /// Store listed first in "Where to buy" (kobo, apple, amazon, google, fnac, bookshop).
    #[serde(default)]
    pub preferred_store: Option<String>,
    /// Disk → the family of e-reader the user said it is, for readers Armarius cannot recognise.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub reader_profiles: std::collections::BTreeMap<String, String>,
    /// MTP devices Armarius does not know as e-readers (phones, tablets…) that the user asked to
    /// use as one.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub mtp_readers: std::collections::BTreeSet<String>,
    /// The names of the keys the user removed while the secure store refused to let them go:
    /// never taken from the store again, and removed from it as soon as it answers.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub removed_keys: std::collections::BTreeSet<String>,
    #[serde(default)]
    pub connector: ConnectorSettings,
    #[serde(default)]
    pub text_index: TextIndexSettings,
    /// The reader's dictionary (docs/READER.md, decision 9): nothing is asked until the user turns it on.
    #[serde(default)]
    pub dictionary: bool,
    #[serde(default)]
    pub served: Served,
    /// The networks it is given on (their prints: `served/house.rs`), the last said last: the one
    /// it was turned on on, and those the user added since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub served_networks: Vec<String>,
    /// The password the library is given with, kept where the keys are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub served_password: Option<String>,
    /// The password of the computer this Armarius takes its books from (`taking`), kept where the
    /// keys are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taking_password: Option<String>,
    /// Who is at the window of this computer (`folder/people.rs`); None is the library's first person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
}

/// The index of the library's text (docs/TEXT.md): off until the user turns it on; `paused`, its
/// making is stopped until they take it up again.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct TextIndexSettings {
    pub on: bool,
    pub paused: bool,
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
    /// True when a personal Hardcover key is saved (the earlier way, still honoured).
    pub hardcover_key_saved: bool,
    /// True when signing in to Hardcover is offered (Armarius is registered there).
    pub hardcover_sign_in: bool,
    /// True when the reader is signed in to Hardcover.
    pub hardcover_signed_in: bool,
    /// True when the reader's own shelves at Hardcover can be asked for: a personal key, or a
    /// sign-in that allows it.
    pub hardcover_shelves: bool,
    /// Their name there, when Hardcover gave it.
    pub hardcover_account: Option<String>,
    /// True when Hardcover no longer renews the connection: the reader has to sign in again.
    pub hardcover_sign_in_ended: bool,
    /// The mail account books are sent from, and whether its password is saved: never the password.
    pub mail: Option<MailAccount>,
    pub has_mail_password: bool,
    /// Whether the user is signed in to that account without a password, and the provider still
    /// takes it: never the leave itself.
    pub has_mail_session: bool,
    /// The providers this build can sign in at.
    pub mail_sign_ins: Vec<MailSignIn>,
    pub watch_frequency: WatchFrequency,
    pub preferred_store: Option<String>,
    pub dictionary: bool,
    pub connector: ConnectorSettings,
    pub served: Served,
    /// Whether the password it is given with is saved: never the password.
    pub has_served_password: bool,
    /// Who is at the window; None, or someone the library does not have, is its first person.
    pub person: Option<String>,
}

fn path(data: &Path) -> PathBuf {
    data.join("settings.json")
}

/// Names of the keys in the secure store.
const HARDCOVER: &str = "hardcover";
const GOOGLE_BOOKS: &str = "google-books";
const HARDCOVER_SESSION: &str = "hardcover-session";
const MAIL_PASSWORD: &str = "mail-password";
const MAIL_SESSION: &str = "mail-session";
const SERVED_PASSWORD: &str = "served-password";
const TAKING_PASSWORD: &str = "taking-password";

/// One of the user's keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Secret {
    Hardcover,
    GoogleBooks,
    MailPassword,
    ServedPassword,
    TakingPassword,
}

impl Secret {
    /// The name it is kept under in the secure store.
    fn name(self) -> &'static str {
        match self {
            Secret::Hardcover => HARDCOVER,
            Secret::GoogleBooks => GOOGLE_BOOKS,
            Secret::MailPassword => MAIL_PASSWORD,
            Secret::ServedPassword => SERVED_PASSWORD,
            Secret::TakingPassword => TAKING_PASSWORD,
        }
    }
}

/// The settings as the file holds them: everything but the keys (unless the system has no
/// secure store). Enough for what does not need a key, and never touches the secure store.
pub fn load_file(data: &Path) -> Settings {
    fs::read_to_string(path(data)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Who is at the window of this computer. A file that is there and does not read is an error, where
/// `load_file` begins again: one person's marks are not to be written as another's.
pub fn person(data: &Path) -> AppResult<Option<String>> {
    match fs::read(path(data)) {
        Ok(bytes) => serde_json::from_slice::<Settings>(&bytes).map(|settings| settings.person).map_err(|e| AppError::io(format!("settings.json: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(AppError::io(format!("settings.json: {e}"))),
    }
}

fn write_file(data: &Path, settings: &Settings) -> AppResult<()> {
    fs::create_dir_all(data)?;
    crate::durable::write(&path(data), serde_json::to_string_pretty(settings).expect("settings serialize").as_bytes())?;
    Ok(())
}

/// The settings, with the user's keys read from the secure store.
pub fn load(data: &Path) -> Settings {
    load_with(data, vault::keys().as_ref())
}

pub fn load_with(data: &Path, vault: &dyn Vault) -> Settings {
    let mut settings = load_file(data);
    // a key the user removed while the store refused: let go of now, if the store answers
    let before = settings.removed_keys.len();
    settings.removed_keys.retain(|name| vault.remove(name).is_err());
    let mut moved = settings.removed_keys.len() != before;
    for (name, field) in [
        (HARDCOVER, &mut settings.hardcover_token),
        (GOOGLE_BOOKS, &mut settings.google_books_key),
        (MAIL_PASSWORD, &mut settings.mail_password),
        (SERVED_PASSWORD, &mut settings.served_password),
        (TAKING_PASSWORD, &mut settings.taking_password),
    ] {
        if settings.removed_keys.contains(name) {
            continue; // and never taken back from it
        }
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
    // the connections (to Hardcover, to the mail account) follow the same rule
    for (name, field) in [(HARDCOVER_SESSION, &mut settings.hardcover_session), (MAIL_SESSION, &mut settings.mail_session)] {
        if settings.removed_keys.contains(name) {
            continue;
        }
        if let Some(session) = &*field {
            if vault.set(name, &serde_json::to_string(session).expect("session serialize")).is_err() {
                continue;
            }
            moved = true;
        }
        if let Ok(found) = vault.get(name) {
            *field = found.and_then(|text| serde_json::from_str(&text).ok());
        }
    }
    if moved {
        // the file no longer holds what the store now keeps, nor the names it has let go of
        let _ = save_with(data, &settings, vault);
    }
    settings
}

/// After a key was saved or removed in the store (`stored`): a removal the store refused is
/// remembered, so that the key does not come back from it; a key given anew is the user's again.
fn note_removal(settings: &mut Settings, name: &str, removing: bool, stored: &Result<(), String>) {
    if removing && stored.is_err() {
        settings.removed_keys.insert(name.to_string());
    } else {
        settings.removed_keys.remove(name);
    }
}

/// Saves the settings. The keys are not written to the file when the system has a secure store.
pub fn save(data: &Path, settings: &Settings) -> AppResult<()> {
    save_with(data, settings, vault::keys().as_ref())
}

/// Each key leaves the file only when the store holds it, as it is: one the store refused (or a
/// system without a store) stays in the file, whatever the store does with the others.
pub fn save_with(data: &Path, settings: &Settings, vault: &dyn Vault) -> AppResult<()> {
    let mut out = settings.clone();
    let kept = |name: &str| vault.get(name).ok().flatten();
    for (name, field) in [
        (HARDCOVER, &mut out.hardcover_token),
        (GOOGLE_BOOKS, &mut out.google_books_key),
        (MAIL_PASSWORD, &mut out.mail_password),
        (SERVED_PASSWORD, &mut out.served_password),
        (TAKING_PASSWORD, &mut out.taking_password),
    ] {
        if field.as_deref().is_some_and(|value| kept(name).as_deref() == Some(value.trim())) {
            *field = None;
        }
    }
    for (name, field) in [(HARDCOVER_SESSION, &mut out.hardcover_session), (MAIL_SESSION, &mut out.mail_session)] {
        if field.as_ref().is_some_and(|session| kept(name).and_then(|text| serde_json::from_str::<Session>(&text).ok()).as_ref() == Some(session)) {
            *field = None;
        }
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
    let name = secret.name();
    let stored = match &value {
        Some(value) => vault.set(name, value),
        None => vault.remove(name),
    };
    let mut settings = load_with(data, vault);
    note_removal(&mut settings, name, value.is_none(), &stored);
    match secret {
        Secret::Hardcover => settings.hardcover_token = value,
        Secret::GoogleBooks => settings.google_books_key = value,
        Secret::MailPassword => settings.mail_password = value,
        Secret::ServedPassword => settings.served_password = value,
        Secret::TakingPassword => settings.taking_password = value,
    }
    save_with(data, &settings, vault)?;
    Ok(settings)
}

/// Saves the mail account books are sent from, or removes it with its password (no account).
/// `password`: None keeps the one saved. Either way the account is no longer one signed in to at a
/// provider: that leave is removed too. Returns the settings as they now are.
pub fn set_mail_account(data: &Path, account: Option<MailAccount>, password: Option<String>) -> AppResult<Settings> {
    set_mail_account_with(data, account, password, vault::keys().as_ref())
}

pub fn set_mail_account_with(data: &Path, account: Option<MailAccount>, password: Option<String>, vault: &dyn Vault) -> AppResult<Settings> {
    // (looked at before anything is written)
    let account = account.map(tidy_account).transpose()?;
    if account.is_none() || password.is_some() {
        set_secret_with(data, Secret::MailPassword, password.filter(|_| account.is_some()), vault)?;
    }
    let mut settings = keep_session(data, MAIL_SESSION, None, vault)?;
    settings.mail = account;
    save_with(data, &settings, vault)?;
    Ok(settings)
}

/// Saves the mail account the user signed in to at a provider, and its leave, in place of the
/// account there was and of its password. Returns the settings as they now are.
pub fn set_mail_signed_in(data: &Path, account: MailAccount, session: Session) -> AppResult<Settings> {
    set_mail_signed_in_with(data, account, session, vault::keys().as_ref())
}

pub fn set_mail_signed_in_with(data: &Path, account: MailAccount, session: Session, vault: &dyn Vault) -> AppResult<Settings> {
    set_secret_with(data, Secret::MailPassword, None, vault)?;
    let mut settings = keep_session(data, MAIL_SESSION, Some(session), vault)?;
    settings.mail = Some(account);
    save_with(data, &settings, vault)?;
    Ok(settings)
}

/// Saves the mail account's leave as it was just renewed, or ended, unless it is no longer the one
/// kept: signed out meanwhile, the user stays signed out.
pub fn renew_mail_session(data: &Path, earlier: &Session, renewed: Session) -> AppResult<()> {
    let vault = vault::keys();
    if load_with(data, vault.as_ref()).mail_session.as_ref() == Some(earlier) {
        keep_session(data, MAIL_SESSION, Some(renewed), vault.as_ref())?;
    }
    Ok(())
}

/// The account without the spaces typed around its parts; refused when its address is not one, or
/// when its server has no name.
fn tidy_account(account: MailAccount) -> AppResult<MailAccount> {
    let address = crate::mail::address(&account.address)?;
    let host = account.host.trim().to_string();
    if host.is_empty() || host.contains(|c: char| c.is_whitespace() || c.is_control() || c == '/') || account.port == 0 {
        return Err(AppError::new("mailBadAddress", format!("{host}:{}", account.port)));
    }
    let username = Some(account.username.trim()).filter(|name| !name.is_empty()).unwrap_or(&address).to_string();
    // (signing in at a provider is `set_mail_signed_in`'s to say)
    Ok(MailAccount { address, host, username, sign_in: None, ..account })
}

/// The fewest characters of the password the library is given with. Ten wrong ones a minute are
/// answered to one address (`served/guard.rs`): a device of the house would try the 457,000 words of
/// four letters in a month, and those of eight in no lifetime.
const LEAST_PASSWORD: usize = 8;

/// Passwords of eight characters or more that every list of the commonest has, and those this program
/// suggests by itself: ten tries a minute find them in a day.
const COMMON: &str = "password passw0rd p@ssw0rd p@ssword password1 password12 password123 password1234 password! passwort passwort1 motdepasse motdepasse1 motdepasse123 contrasena contraseña senha123 \
    wachtwoord wachtwoord1 qwertyuiop qwerty12 qwerty123 qwertyui qwerty1234 qwertzuiop qwertz123 azertyuiop azerty12 azerty123 asdfghjk asdfghjkl zxcvbnm1 1q2w3e4r 1q2w3e4r5t 1qaz2wsx \
    q1w2e3r4 123qweasd qweasdzxc iloveyou iloveyou1 jetaime1 ichliebedich teamo123 sunshine princess princess1 football football1 baseball baseball1 superman batman123 starwars pokemon1 \
    trustno1 welcome1 welcome123 bienvenue letmein1 whatever computer internet samsung1 michelle jennifer jonathan alexander charlie1 chocolat chocolate liverpool liverpool1 dragon123 \
    monkey123 shadow123 master123 changeme changeme1 administrator adminadmin admin123 admin1234 root1234 test1234 testtest abcdefgh abcd1234 1234abcd abc12345 a1b2c3d4 a1b2c3d4e5 \
    12345678 123456789 1234567890 12345678910 0123456789 87654321 987654321 9876543210 11223344 1122334455 12344321 12341234 00001234 armarius armarius1 bibliotheque bibliothek library1 \
    librarian mylibrary";

/// Whether this password is among the first anybody would try, or repeats three characters or fewer.
fn is_common(password: &str) -> bool {
    let password = password.trim().to_lowercase();
    let letters: std::collections::HashSet<char> = password.chars().collect();
    letters.len() <= 3 || COMMON.split_whitespace().any(|common| common == password)
}

/// Saves how the library is given, and its password: None keeps the one saved, an empty one removes
/// it. `servedNoPassword` when it would be on without one, `servedPasswordShort` when the one chosen
/// has fewer than `LEAST_PASSWORD` characters, `servedPasswordCommon` when it is one of the first
/// tried, nothing being changed then. Returns the settings as
/// they now are.
pub fn set_served(data: &Path, served: Served, password: Option<String>) -> AppResult<Settings> {
    set_served_with(data, served, password, vault::keys().as_ref())
}

pub fn set_served_with(data: &Path, served: Served, password: Option<String>, vault: &dyn Vault) -> AppResult<Settings> {
    let there = |password: Option<&str>| password.is_some_and(|password| !password.trim().is_empty());
    let mut settings = load_with(data, vault);
    if served.on && !there(password.as_deref().or(settings.served_password.as_deref())) {
        return Err(AppError::new("servedNoPassword", ""));
    }
    // (one saved before there was a least length goes on being asked)
    if password.as_deref().is_some_and(|password| there(Some(password)) && password.trim().chars().count() < LEAST_PASSWORD) {
        return Err(AppError::new("servedPasswordShort", LEAST_PASSWORD));
    }
    if password.as_deref().is_some_and(|password| there(Some(password)) && is_common(password)) {
        return Err(AppError::new("servedPasswordCommon", ""));
    }
    if password.is_some() {
        settings = set_secret_with(data, Secret::ServedPassword, password, vault)?;
    }
    // (no port is a port of the system's choosing, which no reading application could keep)
    let was = settings.served.on_a_network();
    settings.served = Served { port: if served.port == 0 { SERVED_PORT } else { served.port }, ..served };
    // (turned off, or on again: the networks said before are forgotten in the same save, so that a stop
    // before the new one is kept leaves the sharing paused, not open where it was)
    if !(was && settings.served.on_a_network()) {
        settings.served_networks.clear();
    }
    save_with(data, &settings, vault)?;
    Ok(settings)
}

/// The networks kept at most.
const NETWORKS: usize = 20;

/// Saves the networks the library is given on: this one alone, or, `added`, this one with those
/// known. None: no network was recognised.
pub fn set_served_network(data: &Path, network: Option<String>, added: bool) -> AppResult<Settings> {
    set_served_network_with(data, network, added, vault::keys().as_ref())
}

fn set_served_network_with(data: &Path, network: Option<String>, added: bool, vault: &dyn Vault) -> AppResult<Settings> {
    let mut settings = load_with(data, vault);
    let mut known = if added { std::mem::take(&mut settings.served_networks) } else { Vec::new() };
    known.retain(|one| Some(one) != network.as_ref());
    known.extend(network);
    known.drain(..known.len().saturating_sub(NETWORKS));
    settings.served_networks = known;
    save_with(data, &settings, vault)?;
    Ok(settings)
}

/// Saves the reader's connection to Hardcover (or forgets it, with nothing): in the secure
/// store, or in the settings file on a system without one. Returns the settings as they now are.
pub fn set_session(data: &Path, session: Option<Session>) -> AppResult<Settings> {
    set_session_with(data, session, vault::keys().as_ref())
}

pub fn set_session_with(data: &Path, session: Option<Session>, vault: &dyn Vault) -> AppResult<Settings> {
    keep_session(data, HARDCOVER_SESSION, session, vault)
}

/// Saves the connection kept under `name`, or removes it (None).
fn keep_session(data: &Path, name: &str, session: Option<Session>, vault: &dyn Vault) -> AppResult<Settings> {
    let stored = match &session {
        Some(session) => vault.set(name, &serde_json::to_string(session).expect("session serialize")),
        None => vault.remove(name),
    };
    let mut settings = load_with(data, vault);
    note_removal(&mut settings, name, session.is_none(), &stored);
    if name == MAIL_SESSION {
        settings.mail_session = session;
    } else {
        settings.hardcover_session = session;
    }
    save_with(data, &settings, vault)?;
    Ok(settings)
}

/// The settings for a job that asks the sources: the connection to Hardcover is renewed first
/// when it is about to run out, which can take the time of one request.
pub fn load_for_sources(data: &Path) -> Settings {
    hardcover_auth::keep_fresh(data, now());
    load(data)
}

pub(crate) fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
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

/// What to send Hardcover: the environment variable first, then the reader's connection when
/// they signed in, then the personal key saved earlier.
pub fn hardcover_token(settings: &Settings) -> Option<String> {
    env_token().or_else(|| saved_hardcover_token(settings, now()))
}

/// The same without the environment variable.
fn saved_hardcover_token(settings: &Settings, now: u64) -> Option<String> {
    let signed_in = settings.hardcover_session.as_ref().filter(|s| s.usable(now)).map(|s| s.access_token.clone());
    signed_in.or_else(|| settings.hardcover_token.clone()).map(|t| bare_token(&t)).filter(|t| !t.is_empty())
}

/// The personal key when there is one, whatever else is in use; else what Hardcover is sent.
pub fn hardcover_key(settings: &Settings) -> Option<String> {
    settings.hardcover_token.as_deref().map(bare_token).filter(|key| !key.is_empty()).or_else(|| hardcover_token(settings))
}

/// What to send Hardcover for the member's own shelves: the environment variable, the connection
/// when it was given that leave, then the personal key, which most often has every leave.
/// `hardcoverNoLeave` for someone who is signed in without it, `hardcoverNotSignedIn` for no one.
pub fn hardcover_shelves_token(settings: &Settings) -> AppResult<String> {
    env_token().map_or_else(|| saved_shelves_token(settings, now()), Ok)
}

fn saved_shelves_token(settings: &Settings, now: u64) -> AppResult<String> {
    let session = settings.hardcover_session.as_ref().filter(|s| s.usable(now));
    let allowed = session.filter(|s| s.allows(hardcover_auth::READ_SHELVES)).map(|s| s.access_token.clone());
    let key = || settings.hardcover_token.as_deref().map(bare_token).filter(|key| !key.is_empty());
    allowed.or_else(key).ok_or_else(|| AppError::new(if session.is_some() { "hardcoverNoLeave" } else { "hardcoverNotSignedIn" }, ""))
}

/// The Google Books key to use: the GOOGLE_BOOKS_API_KEY variable first, then the saved setting.
pub fn google_books_key(settings: &Settings) -> Option<String> {
    std::env::var("GOOGLE_BOOKS_API_KEY").ok().filter(|k| !k.trim().is_empty()).or_else(|| settings.google_books_key.clone().filter(|k| !k.trim().is_empty()))
}

pub fn public(settings: &Settings) -> PublicSettings {
    let session = settings.hardcover_session.as_ref();
    // a connection that only needs renewing still counts: it is renewed before it is used
    let holds = |s: &Session| !s.ended && (s.usable(now()) || s.refresh_token.is_some());
    let signed_in = session.is_some_and(holds);
    PublicSettings {
        has_hardcover_token: signed_in || hardcover_token(settings).is_some(),
        has_google_books_key: google_books_key(settings).is_some(),
        keys_in_vault: keys_in_vault(),
        hardcover_token_from_env: env_token().is_some(),
        hardcover_key_saved: settings.hardcover_token.as_deref().is_some_and(|key| !key.trim().is_empty()),
        hardcover_sign_in: hardcover_auth::client_id().is_some(),
        hardcover_signed_in: signed_in,
        hardcover_shelves: env_token().is_some()
            || settings.hardcover_token.as_deref().is_some_and(|key| !bare_token(key).is_empty())
            || session.is_some_and(|s| holds(s) && s.allows(hardcover_auth::READ_SHELVES)),
        hardcover_account: session.filter(|_| signed_in).and_then(|s| s.username.clone()),
        hardcover_sign_in_ended: session.is_some_and(|_| !signed_in),
        mail: settings.mail.clone(),
        has_mail_password: settings.mail_password.as_deref().is_some_and(|password| !password.trim().is_empty()),
        has_mail_session: settings.mail_session.as_ref().is_some_and(holds),
        mail_sign_ins: crate::mail::sign_in::offered(),
        watch_frequency: settings.watch_frequency,
        preferred_store: settings.preferred_store.clone(),
        dictionary: settings.dictionary,
        connector: settings.connector.clone(),
        served: settings.served.clone(),
        has_served_password: settings.served_password.as_deref().is_some_and(|password| !password.trim().is_empty()),
        person: settings.person.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::Unavailable;
    use crate::vault::tests::Memory;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("armarius-settings-{name}-{}", std::process::id()));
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
        assert_eq!(
            (bare_token("  Bearer abc.def  "), bare_token("bearer abc"), bare_token("abc"), bare_token("Bearer")),
            ("abc.def".to_string(), "abc".to_string(), "abc".to_string(), "Bearer".to_string())
        );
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
    fn the_connection_to_hardcover_is_kept_like_a_key() {
        let data = folder("session");
        let vault = Memory::default();
        let session = Session { access_token: "hc_at_1".into(), refresh_token: Some("hc_rt_1".into()), expires_at: 5_000, username: Some("reader".into()), ended: false, scope: None };
        let settings = set_session_with(&data, Some(session.clone()), &vault).unwrap();
        assert_eq!(settings.hardcover_session.as_ref(), Some(&session));
        // in the store, not in the file
        assert!(vault.get(HARDCOVER_SESSION).unwrap().unwrap().contains("hc_rt_1"));
        save_with(&data, &settings, &vault).unwrap();
        assert!(!fs::read_to_string(path(&data)).unwrap().contains("hc_"));
        assert_eq!(load_with(&data, &vault).hardcover_session, Some(session.clone()));

        // it is what Hardcover is sent while it lasts, before a personal key saved earlier
        let with_key = set_secret_with(&data, Secret::Hardcover, Some("old-key".into()), &vault).unwrap();
        assert_eq!(saved_hardcover_token(&with_key, 4_999).as_deref(), Some("hc_at_1"));
        assert_eq!(saved_hardcover_token(&with_key, 5_000).as_deref(), Some("old-key"));
        let ended = Settings { hardcover_session: Some(Session { ended: true, ..session.clone() }), hardcover_token: None, ..with_key };
        assert_eq!(saved_hardcover_token(&ended, 0), None);

        // signing out forgets it
        assert_eq!(set_session_with(&data, None, &vault).unwrap().hardcover_session, None);
        assert_eq!((vault.get(HARDCOVER_SESSION).unwrap(), load_with(&data, &vault).hardcover_session), (None, None));
        let _ = fs::remove_dir_all(&data);

        // a system without a store keeps it in the file, like the keys
        let data = folder("session-file");
        set_session_with(&data, Some(session.clone()), &Unavailable).unwrap();
        assert_eq!(load_with(&data, &Unavailable).hardcover_session, Some(session));
        assert_eq!(set_session_with(&data, None, &Unavailable).unwrap().hardcover_session, None);
        assert_eq!(load_with(&data, &Unavailable).hardcover_session, None);
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn the_shelves_at_hardcover_ask_for_a_leave() {
        let session =
            |scope: Option<&str>| Session { access_token: "hc_at_1".into(), refresh_token: Some("hc_rt_1".into()), expires_at: 5_000, username: None, ended: false, scope: scope.map(str::to_string) };
        let with = |session: Option<Session>, key: Option<&str>| {
            let settings = Settings { hardcover_session: session, hardcover_token: key.map(str::to_string), ..Default::default() };
            saved_shelves_token(&settings, 4_000).map_err(|error| error.code)
        };
        // what was asked until 2026-12-31: those who signed in then still have it
        let before = "read:catalog read:me:content offline_access";
        // a sign-in without the leave gives way to a personal key, and is told apart from no key at all
        assert_eq!(with(Some(session(Some(hardcover_auth::SCOPE))), Some("Bearer key")).as_deref(), Ok("hc_at_1"));
        assert_eq!(with(Some(session(Some(hardcover_auth::SCOPE))), None).as_deref(), Ok("hc_at_1"));
        for without in [None, Some(before)] {
            assert_eq!(with(Some(session(without)), Some("Bearer key")).as_deref(), Ok("key"));
            assert_eq!(with(Some(session(without)), None), Err("hardcoverNoLeave"));
        }
        assert_eq!(with(None, None), Err("hardcoverNotSignedIn"));
        // Settings offers the shelves to the one, and to sign in once more to the other
        let shown = |scope: &str| {
            let shown = public(&Settings { hardcover_session: Some(session(Some(scope))), ..Default::default() });
            (shown.hardcover_signed_in, shown.hardcover_shelves)
        };
        if env_token().is_none() {
            assert_eq!((shown(hardcover_auth::SCOPE), shown(before)), ((true, true), (true, false)));
        }
        // the key just pasted is the one checked, though the catalogue is asked with the connection
        let both = Settings { hardcover_session: Some(session(None)), hardcover_token: Some("Bearer key".into()), ..Default::default() };
        assert_eq!((hardcover_key(&both).as_deref(), saved_hardcover_token(&both, 4_000).as_deref()), (Some("key"), Some("hc_at_1")));
    }

    #[test]
    fn the_library_is_given_with_a_password_or_not_at_all() {
        let data = folder("served");
        let store = Memory::default();
        // (settings of a version before it: off, for this computer only)
        fs::write(path(&data), r#"{"watchFrequency": "daily"}"#).unwrap();
        let first = load_with(&data, &store).served;
        assert_eq!((first.on, first.port, first.reach), (false, 8380, Reach::Computer));
        // what a phone would take is off until there is an Armarius for one; who chose keeps the choice
        assert!(!first.armarius && first.catalogue && first.pages && first.koreader);
        fs::write(path(&data), r#"{"watchFrequency": "daily", "served": {"on": true, "armarius": true}}"#).unwrap();
        assert!(load_with(&data, &store).served.armarius);
        fs::write(path(&data), r#"{"watchFrequency": "daily"}"#).unwrap();

        // turned on without a password, or with one of spaces: refused, and nothing written
        let on = Served { on: true, reach: Reach::Network, ..first.clone() };
        let before = fs::read(path(&data)).unwrap();
        for none in [None, Some(String::new()), Some("  ".into())] {
            assert_eq!(set_served_with(&data, on.clone(), none, &store).unwrap_err().code, "servedNoPassword");
        }
        assert_eq!(fs::read(path(&data)).unwrap(), before);

        // one too short to hold against guesses, however it is made longer with spaces: the same
        for short in ["seven77", "  seven77  ", "\u{e9}t\u{e9}s"] {
            let refused = set_served_with(&data, first.clone(), Some(short.into()), &store).unwrap_err();
            assert_eq!((refused.code, refused.detail.as_str()), ("servedPasswordShort", "8"), "{short}");
        }
        // nor one of the first anybody tries, however its letters are written
        for common in ["password", " PassWord ", "12345678", "aaaaaaaa", "11112222", "motdepasse", "Passwort1"] {
            assert_eq!(set_served_with(&data, first.clone(), Some(common.into()), &store).unwrap_err().code, "servedPasswordCommon", "{common}");
        }
        assert_eq!((fs::read(path(&data)).unwrap(), store.get(SERVED_PASSWORD).unwrap()), (before, None));

        // the password alone, then turned on with the one saved: in the store, never in the file
        set_served_with(&data, first.clone(), Some("pass word".into()), &store).unwrap();
        let settings = set_served_with(&data, Served { port: 0, ..on.clone() }, None, &store).unwrap();
        assert_eq!((settings.served, settings.served_password.as_deref()), (on.clone(), Some("pass word")));
        assert_eq!(store.get(SERVED_PASSWORD).unwrap().as_deref(), Some("pass word"));
        assert!(!fs::read_to_string(path(&data)).unwrap().contains("pass word"));
        assert!(!serde_json::to_string(&public(&load_with(&data, &store))).unwrap().contains("pass word"));

        // it cannot be removed while the library is given; it can once it is not
        assert_eq!(set_served_with(&data, on.clone(), Some(String::new()), &store).unwrap_err().code, "servedNoPassword");
        // the networks it is given on: the one it is turned on on, those added, and never too many
        // the networks said last as long as the sharing on the network does
        let away = on.clone();
        let said = |served: &Served| set_served_with(&data, served.clone(), None, &store).unwrap().served_networks;
        for ends in [Served { on: false, ..away.clone() }, Served { reach: Reach::Computer, ..on.clone() }] {
            said(&away);
            set_served_network_with(&data, Some("home".into()), false, &store).unwrap();
            assert_eq!(said(&Served { pages: false, ..away.clone() }), ["home"]);
            assert!(said(&ends).is_empty() && said(&away).is_empty());
        }
        let networks = |network: Option<&str>, added: bool| set_served_network_with(&data, network.map(String::from), added, &store).unwrap().served_networks;
        assert_eq!(networks(Some("home"), false), ["home"]);
        assert_eq!(networks(Some("work"), true), ["home", "work"]);
        assert_eq!(networks(Some("home"), true), ["work", "home"]);
        assert_eq!(load_with(&data, &store).served_networks, ["work", "home"]);
        assert_eq!(networks(None, false), [""; 0]);
        for n in 0..NETWORKS + 5 {
            networks(Some(&format!("n{n}")), true);
        }
        assert_eq!((load_with(&data, &store).served_networks.len(), load_with(&data, &store).served_networks[0].as_str()), (NETWORKS, "n5"));
        assert_eq!(set_served_with(&data, first, Some(String::new()), &store).unwrap().served_password, None);
        assert_eq!(store.get(SERVED_PASSWORD).unwrap(), None);
        let _ = fs::remove_dir_all(&data);
    }

    /// A store that keeps its keys in `inner` but refuses some questions: to remove anything
    /// (`removing`), or to keep the keys named in `setting`.
    struct Refusing<'a> {
        inner: &'a Memory,
        removing: bool,
        setting: &'a [&'a str],
    }

    impl Vault for Refusing<'_> {
        fn get(&self, name: &str) -> Result<Option<String>, String> {
            self.inner.get(name)
        }

        fn set(&self, name: &str, value: &str) -> Result<(), String> {
            if self.setting.contains(&name) {
                return Err("refused".into());
            }
            self.inner.set(name, value)
        }

        fn remove(&self, name: &str) -> Result<(), String> {
            if self.removing {
                return Err("refused".into());
            }
            self.inner.remove(name)
        }
    }

    /// The review of 2026-12-21: a key removed while the store refused was written out of the file,
    /// "done" was answered, and the store, still holding it, gave it back at the next start.
    #[test]
    fn a_key_removed_while_the_store_refuses_stays_removed() {
        let data = folder("removed");
        let store = Memory::default();
        let session = Session { access_token: "hc_at_1".into(), refresh_token: Some("hc_rt_1".into()), expires_at: 5_000, username: Some("reader".into()), ended: false, scope: None };
        set_secret_with(&data, Secret::Hardcover, Some("hc-key".into()), &store).unwrap();
        set_secret_with(&data, Secret::GoogleBooks, Some("g-key".into()), &store).unwrap();
        set_session_with(&data, Some(session.clone()), &store).unwrap();

        // removed, and signed out, while the store refuses to remove anything
        let refusing = Refusing { inner: &store, removing: true, setting: &[] };
        let settings = set_secret_with(&data, Secret::Hardcover, None, &refusing).unwrap();
        assert_eq!(settings.hardcover_token, None);
        assert_eq!(set_session_with(&data, None, &refusing).unwrap().hardcover_session, None);
        assert!(store.get(HARDCOVER).unwrap().is_some(), "the store still holds it");
        // nothing comes back, while it refuses nor once it answers again (the next start)
        let again = load_with(&data, &refusing);
        assert_eq!((again.hardcover_token, again.hardcover_session, again.google_books_key.as_deref()), (None, None, Some("g-key")));
        let next_start = load_with(&data, &store);
        assert_eq!((next_start.hardcover_token, next_start.hardcover_session, next_start.google_books_key.as_deref()), (None, None, Some("g-key")));
        // and the store has let it go once it could
        assert_eq!((store.get(HARDCOVER).unwrap(), store.get(HARDCOVER_SESSION).unwrap()), (None, None));
        assert!(!fs::read_to_string(path(&data)).unwrap().contains("hc_"));

        // a store that refuses every question (locked) forgets it too
        set_secret_with(&data, Secret::GoogleBooks, Some("g-key-2".into()), &store).unwrap();
        set_secret_with(&data, Secret::GoogleBooks, None, &Unavailable).unwrap();
        assert_eq!(load_with(&data, &store).google_books_key, None);
        // a key given afterwards is taken, and kept where the store is
        let settings = set_secret_with(&data, Secret::Hardcover, Some("hc-key-2".into()), &store).unwrap();
        assert_eq!(settings.hardcover_token.as_deref(), Some("hc-key-2"));
        assert_eq!(load_with(&data, &store).hardcover_token.as_deref(), Some("hc-key-2"));
        assert!(!fs::read_to_string(path(&data)).unwrap().contains("hc-key"));
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn the_leave_of_a_mail_account_is_kept_like_a_key_and_a_password_takes_its_place() {
        let data = folder("mail-session");
        let vault = Memory::default();
        let account =
            MailAccount { address: "ada@gmail.com".into(), host: "smtp.gmail.com".into(), port: 465, security: MailSecurity::Tls, username: "ada@gmail.com".into(), sign_in: Some(MailSignIn::Google) };
        let leave = Session { access_token: "at-1".into(), refresh_token: Some("rt-1".into()), expires_at: 5_000, username: Some("ada@gmail.com".into()), ended: false, scope: None };
        let file = || fs::read_to_string(path(&data)).unwrap();

        // signed in: the password there was is removed, the leave is in the store and nowhere else
        set_mail_account_with(&data, Some(account.clone()), Some("made-up-word".into()), &vault).unwrap();
        let settings = set_mail_signed_in_with(&data, account.clone(), leave.clone(), &vault).unwrap();
        assert_eq!((settings.mail.as_ref(), settings.mail_session.as_ref(), settings.mail_password.as_ref()), (Some(&account), Some(&leave), None));
        assert_eq!((vault.get(MAIL_PASSWORD).unwrap(), vault.get(MAIL_SESSION).unwrap().unwrap().contains("rt-1")), (None, true));
        save_with(&data, &load_with(&data, &vault), &vault).unwrap();
        assert!(file().contains("google") && !file().contains("at-1") && !file().contains("rt-1"), "{}", file());
        assert_eq!(load_with(&data, &vault).mail_session.as_ref(), Some(&leave));
        // the window sees only that there is one: renewed before it is used, or not once it has ended
        let shown = |settings: &Settings| serde_json::to_value(public(settings)).unwrap();
        assert_eq!((&shown(&settings)["hasMailSession"], &shown(&settings)["hasMailPassword"]), (&serde_json::json!(true), &serde_json::json!(false)));
        assert!(!shown(&settings).to_string().contains("t-1"), "{}", shown(&settings));
        let ended = Settings { mail_session: Some(Session { ended: true, ..leave.clone() }), ..settings };
        assert_eq!(shown(&ended)["hasMailSession"], false);

        // a password typed: the leave is removed from the store
        let settings = set_mail_account_with(&data, Some(account.clone()), Some("made-up-word".into()), &vault).unwrap();
        assert_eq!((settings.mail.unwrap().sign_in, settings.mail_password.as_deref(), settings.mail_session), (None, Some("made-up-word"), None));
        assert_eq!((vault.get(MAIL_SESSION).unwrap(), load_with(&data, &vault).mail_session), (None, None));

        // a system without a store keeps it in the file, like the keys
        set_mail_signed_in_with(&data, account, leave.clone(), &Unavailable).unwrap();
        assert!(file().contains("rt-1"));
        assert_eq!(load_with(&data, &Unavailable).mail_session, Some(leave));
        assert_eq!(set_mail_account_with(&data, None, None, &Unavailable).unwrap().mail_session, None);
        assert!(!file().contains("rt-1"));
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn a_mail_password_is_never_in_the_file_while_the_store_holds_it_nor_shown() {
        let data = folder("mail");
        let vault = Memory::default();
        let account = MailAccount { address: " ada@example.org ".into(), host: " smtp.example.org ".into(), port: 465, security: MailSecurity::Tls, username: "  ".into(), sign_in: None };
        let settings = set_mail_account_with(&data, Some(account), Some("made-up-word".into()), &vault).unwrap();
        // the spaces typed around are gone, and no name to sign in with is the address
        let kept = MailAccount { address: "ada@example.org".into(), host: "smtp.example.org".into(), port: 465, security: MailSecurity::Tls, username: "ada@example.org".into(), sign_in: None };
        assert_eq!((settings.mail.as_ref(), settings.mail_password.as_deref()), (Some(&kept), Some("made-up-word")));
        assert_eq!(vault.get(MAIL_PASSWORD).unwrap().as_deref(), Some("made-up-word"));
        let file = || fs::read_to_string(path(&data)).unwrap();
        assert!(file().contains("smtp.example.org") && !file().contains("made-up-word"), "{}", file());
        // the window sees the account, and only that there is a password
        let shown = serde_json::to_value(public(&settings)).unwrap();
        assert_eq!(shown["mail"], serde_json::json!({ "address": "ada@example.org", "host": "smtp.example.org", "port": 465, "security": "tls", "username": "ada@example.org", "signIn": null }));
        assert_eq!(shown["hasMailPassword"], true);
        assert!(!shown.to_string().contains("made-up-word"));

        // saved again without a password: the one kept stays, through any other saving too
        let moved = MailAccount { port: 587, security: MailSecurity::Starttls, ..kept.clone() };
        let settings = set_mail_account_with(&data, Some(moved.clone()), None, &vault).unwrap();
        assert_eq!((settings.mail.as_ref(), settings.mail_password.as_deref()), (Some(&moved), Some("made-up-word")));
        save_with(&data, &load_with(&data, &vault), &vault).unwrap();
        assert!(file().contains("starttls") && !file().contains("made-up-word"));

        // what is not an address, or not a server, is refused and changes nothing
        for wrong in [MailAccount { address: "ada".into(), ..kept.clone() }, MailAccount { host: " ".into(), ..kept.clone() }, MailAccount { port: 0, ..kept.clone() }] {
            assert_eq!(set_mail_account_with(&data, Some(wrong), Some("other".into()), &vault).unwrap_err().code, "mailBadAddress");
        }
        assert_eq!(load_with(&data, &vault).mail_password.as_deref(), Some("made-up-word"));

        // the account removed takes its password with it
        let settings = set_mail_account_with(&data, None, None, &vault).unwrap();
        assert_eq!((settings.mail.clone(), settings.mail_password.clone(), vault.get(MAIL_PASSWORD).unwrap()), (None, None, None));
        assert_eq!(serde_json::to_value(public(&settings)).unwrap()["hasMailPassword"], false);

        // a system without a store keeps it in the file, like the keys
        set_mail_account_with(&data, Some(kept), Some("made-up-word".into()), &Unavailable).unwrap();
        assert!(file().contains("made-up-word"));
        assert_eq!(load_with(&data, &Unavailable).mail_password.as_deref(), Some("made-up-word"));
        let _ = fs::remove_dir_all(&data);
    }

    /// The review of 2026-12-21: `save_with` took a store that kept the Hardcover key for one that
    /// kept all three, and wrote out of the file a key the store had refused.
    #[test]
    fn save_with_judges_each_key_by_itself() {
        let data = folder("each");
        let store = Memory::default();
        set_secret_with(&data, Secret::Hardcover, Some("hc-key".into()), &store).unwrap();
        // the store keeps Hardcover's key, and refuses Google's: that one stays in the file
        let refusing = Refusing { inner: &store, removing: false, setting: &[GOOGLE_BOOKS] };
        let settings = set_secret_with(&data, Secret::GoogleBooks, Some("g-key".into()), &refusing).unwrap();
        assert_eq!((settings.hardcover_token.as_deref(), settings.google_books_key.as_deref()), (Some("hc-key"), Some("g-key")));
        let file = fs::read_to_string(path(&data)).unwrap();
        assert!(file.contains("g-key") && !file.contains("hc-key"), "only the key the store refused is in the file");
        // saving anything else keeps it there, and still keeps the other out
        let mut changed = load_with(&data, &refusing);
        changed.preferred_store = Some("kobo".into());
        save_with(&data, &changed, &refusing).unwrap();
        let file = fs::read_to_string(path(&data)).unwrap();
        assert!(file.contains("g-key") && !file.contains("hc-key") && file.contains("kobo"));
        assert_eq!(load_with(&data, &refusing).google_books_key.as_deref(), Some("g-key"));
        // once the store takes it, it leaves the file
        assert_eq!(load_with(&data, &store).google_books_key.as_deref(), Some("g-key"));
        assert_eq!(store.get(GOOGLE_BOOKS).unwrap().as_deref(), Some("g-key"));
        assert!(!fs::read_to_string(path(&data)).unwrap().contains("g-key"));
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn the_connector_is_off_until_it_is_turned_on_and_reads_only_then() {
        let data = folder("connector");
        let off = serde_json::json!({ "on": false, "areas": { "library": true, "firstLines": true, "fields": false, "organize": false, "themes": false, "layout": false, "discover": false } });
        let shown = || serde_json::to_value(public(&load_file(&data))).unwrap()["connector"].clone();
        // no settings, those of an earlier version, and a file that says half of it
        assert_eq!(shown(), off);
        fs::write(path(&data), r#"{"watchFrequency": "daily"}"#).unwrap();
        assert_eq!(shown(), off);
        fs::write(path(&data), r#"{"connector": {"on": true, "areas": {"firstLines": false}}}"#).unwrap();
        assert_eq!(
            shown(),
            serde_json::json!({ "on": true, "areas": { "library": true, "firstLines": false, "fields": false, "organize": false, "themes": false, "layout": false, "discover": false } })
        );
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
