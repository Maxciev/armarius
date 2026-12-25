//! Signing in to the mail account at Google and at Microsoft, without a password: the browser opens
//! on the provider's own page, the user says yes there, and Armarius is given a leave to send and
//! nothing else. What was read of the two, and what was decided, is in `docs/MAIL.md`, "Signing in
//! without a password"; the sign-in itself is the one `oauth` does for Hardcover as well.
//!
//! The leave is kept where the user's keys are (`settings`), renewed before it is used when it has
//! little time left, and kept again each time.

use crate::error::{AppError, AppResult};
use crate::net;
use crate::oauth::{self, Codes, Endpoints, Page, Pending, Provider, Session, TokenError};
use crate::settings::{self, MailAccount, MailSecurity, MailSignIn, Settings};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Armarius's public identifiers at Google and at Microsoft. They are no secrets (anyone can read
/// them in the installed application). An empty one would mean Armarius is not registered there
/// (`docs/MAIL.md`, "The registrations"): signing in at that provider is then not offered. Both are
/// the registrations of 2026-12-24, tried by the maintainer before they were put here. Google's is
/// here on the maintainer's word of 2026-12-25, before Google's review has passed: until it has,
/// only the addresses listed as testers can sign in, and a leave ends after 7 days (`docs/MAIL.md`,
/// "To be said by the maintainer", 2).
const GOOGLE_CLIENT_ID: &str = "864541121990-rvl6hvi1m53l8d8mie5gruuk132vhl06.apps.googleusercontent.com";
const MICROSOFT_CLIENT_ID: &str = "f48f9337-f395-4c26-9c68-50cb9038f23d";

/// What each is asked for: who signs in, and to send. At Google, `gmail.send` neither reads, lists
/// nor deletes a message.
const GOOGLE_SCOPE: &str = "openid email https://www.googleapis.com/auth/gmail.send";
const MICROSOFT_SCOPE: &str = "openid email offline_access https://outlook.office.com/SMTP.Send";

const CODES: Codes = Codes { refused: "mailSignInRefused", timeout: "mailSignInTimeout", network: "mailSignInFailed", failed: "mailSignInFailed" };

/// Google gives a "Desktop app" a "client secret" beside its identifier, and refuses to give a
/// token without it ("client_secret is missing": tried by the maintainer on 2026-12-24). It is no
/// secret, whatever its name: Google has it embedded in the source of such an application ("In this
/// context, the client secret is obviously not treated as a secret",
/// https://developers.google.com/identity/protocols/oauth2), and anyone can read it in the installed
/// application, as the identifier. It gives nothing by itself: a leave is given by the user alone,
/// on Google's page, and comes back to their own computer. Written here on the maintainer's word of
/// 2026-12-24 (`docs/MAIL.md`, "To be said by the maintainer", 3); it is the one of the client whose
/// identifier is written above.
const GOOGLE_CLIENT_SECRET: &str = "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";

/// The variable that gives another one, with another identifier, for a trial.
const GOOGLE_CLIENT_SECRET_VARIABLE: &str = "ARMARIUS_GOOGLE_CLIENT_SECRET";

/// Armarius as a provider knows it.
struct Registered {
    client_id: String,
    /// At Google alone.
    client_secret: Option<String>,
}

/// What Armarius is registered as at a provider: the variable first (trying a registration before
/// it is built in), then what is built in. None when Armarius is not registered there, and at
/// Google when the word that goes with its identifier is missing: nobody could sign in.
fn registered(with: MailSignIn) -> Option<Registered> {
    let (client_id, client_secret) = given(with);
    let client_id = client_id?;
    match with {
        MailSignIn::Google => Some(Registered { client_id, client_secret: Some(client_secret?) }),
        MailSignIn::Microsoft => Some(Registered { client_id, client_secret: None }),
    }
}

/// The identifier given for a provider, and the word that goes with it.
fn given(with: MailSignIn) -> (Option<String>, Option<String>) {
    #[cfg(test)]
    if let Some(given) = testing::given() {
        return given;
    }
    let said = |variable: &str, built_in: &str| [std::env::var(variable).unwrap_or_default(), built_in.to_string()].iter().map(|word| word.trim().to_string()).find(|word| !word.is_empty());
    match with {
        MailSignIn::Google => (said("ARMARIUS_GOOGLE_CLIENT_ID", GOOGLE_CLIENT_ID), said(GOOGLE_CLIENT_SECRET_VARIABLE, GOOGLE_CLIENT_SECRET)),
        MailSignIn::Microsoft => (said("ARMARIUS_MICROSOFT_CLIENT_ID", MICROSOFT_CLIENT_ID), None),
    }
}

/// The providers this build can sign in at.
pub fn offered() -> Vec<MailSignIn> {
    [MailSignIn::Google, MailSignIn::Microsoft].into_iter().filter(|with| registered(*with).is_some()).collect()
}

/// A provider, as it wants to be asked (the pages read are in `docs/MAIL.md`).
fn provider(with: MailSignIn) -> AppResult<Provider> {
    let Registered { client_id, client_secret } = registered(with).ok_or_else(|| AppError::new("mailSignInUnavailable", ""))?;
    // the user chooses the account, even where the browser is signed in to one already
    let also = &[("prompt", "select_account")];
    Ok(match with {
        MailSignIn::Google => Provider {
            name: "Google",
            endpoints: Endpoints {
                authorize: "https://accounts.google.com/o/oauth2/v2/auth".into(),
                token: "https://oauth2.googleapis.com/token".into(),
                revoke: "https://oauth2.googleapis.com/revoke".into(),
                issuer: "https://accounts.google.com".into(),
            },
            client_id,
            client_secret,
            scope: GOOGLE_SCOPE,
            host: "127.0.0.1",
            path: "",
            also,
            names_itself: true,
            scope_again: false,
            codes: CODES,
        },
        MailSignIn::Microsoft => Provider {
            name: "Microsoft",
            // "consumers": personal accounts alone (Outlook.com, Hotmail, Live, MSN)
            endpoints: Endpoints {
                authorize: "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize".into(),
                token: "https://login.microsoftonline.com/consumers/oauth2/v2.0/token".into(),
                // it has none: the user takes the leave back on their account's own page
                revoke: String::new(),
                issuer: "https://login.microsoftonline.com/9188040d-6c67-4c5b-b112-36a304b66dad/v2.0".into(),
            },
            client_id,
            client_secret,
            scope: MICROSOFT_SCOPE,
            // the one address whose port its page says is not compared
            host: "localhost",
            path: "",
            also,
            names_itself: false,
            scope_again: true,
            codes: CODES,
        },
    })
}

/// The account the user signed in to: the provider's own server for sending, under the address the
/// provider said.
fn account(with: MailSignIn, address: String) -> MailAccount {
    let (host, port, security) = match with {
        MailSignIn::Google => ("smtp.gmail.com", 465, MailSecurity::Tls),
        MailSignIn::Microsoft => ("smtp-mail.outlook.com", 587, MailSecurity::Starttls),
    };
    MailAccount { username: address.clone(), address, host: host.into(), port, security, sign_in: Some(with) }
}

// ---------------------------------------------------------------- signing in and out

/// Starts a sign-in. Its `url` is where the user has to go: the stand-in's page in a trial.
pub fn begin(with: MailSignIn) -> AppResult<Pending> {
    let mut pending = oauth::begin(&provider(with)?)?;
    pending.url = net::opened_at(&pending.url);
    Ok(pending)
}

/// Waits for the user to come back, then saves the account and its leave, in place of the account
/// there was. Nothing, and nothing changed, when they gave up in Armarius.
pub fn finish(data: &Path, with: MailSignIn, pending: Pending, cancel: &AtomicBool, patience: Duration, page: &Page) -> AppResult<Option<Settings>> {
    let provider = provider(with)?;
    let signed_in = oauth::finish(&provider, pending, cancel, patience, page, settings::now(), |session, answer| taken(&provider, session, answer))?;
    let Some((address, session)) = signed_in.filter(|_| !cancel.load(Ordering::SeqCst)) else { return Ok(None) };
    let (saved, earlier) = {
        let _turn = crate::SMALL_FILES.lock().unwrap_or_else(PoisonError::into_inner);
        let earlier = held(&settings::load(data));
        (settings::set_mail_signed_in(data, account(with, address.clone()), session)?, earlier)
    };
    // (taken back for the same address, Google would end the new leave with the old one)
    if let Some((before, session)) = earlier.filter(|(before, session)| *before != with || session.username.as_ref() != Some(&address)) {
        take_back(before, session);
    }
    Ok(Some(saved))
}

/// The address that signed in and its connection, when what the provider answered is a leave to
/// send.
fn taken(provider: &Provider, session: Session, answer: &Value) -> AppResult<(String, Session)> {
    let failed = |detail: &str| AppError::new(CODES.failed, detail);
    // the user may untick the leave to send on the provider's page (an answer that names no scope
    // grants those asked: RFC 6749, 5.1)
    let sends = provider.scope.split(' ').next_back().unwrap_or_default();
    if answer.get("scope").and_then(Value::as_str).is_some_and(|given| !given.split_whitespace().any(|scope| scope.eq_ignore_ascii_case(sends))) {
        return Err(AppError::new(CODES.refused, "the leave to send was not given"));
    }
    if session.refresh_token.is_none() {
        return Err(failed("no refresh token in the answer"));
    }
    let address = address_of(answer).ok_or_else(|| failed("the answer names no address"))?;
    Ok((address.clone(), Session { username: Some(address), ..session }))
}

/// The address of who signed in, from the `id_token`. It came from the provider itself, over TLS:
/// its signature is for those who are handed one by somebody else.
fn address_of(answer: &Value) -> Option<String> {
    let claims = answer.get("id_token")?.as_str()?.split('.').nth(1)?;
    let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims.trim_end_matches('=')).ok()?).ok()?;
    ["email", "preferred_username"].iter().find_map(|name| super::address(claims.get(name)?.as_str()?).ok())
}

/// Saves an account with a password, or removes the account (None), and signs out of the one there
/// was: its leave is removed, then taken back at the provider.
pub fn set_account(data: &Path, account: Option<MailAccount>, password: Option<String>) -> AppResult<Settings> {
    let (saved, earlier) = {
        let _turn = crate::SMALL_FILES.lock().unwrap_or_else(PoisonError::into_inner);
        let earlier = held(&settings::load(data));
        (settings::set_mail_account(data, account, password)?, earlier)
    };
    if let Some((with, session)) = earlier {
        take_back(with, session);
    }
    Ok(saved)
}

fn held(settings: &Settings) -> Option<(MailSignIn, Session)> {
    Some((settings.mail.as_ref()?.sign_in?, settings.mail_session.clone()?))
}

/// Tells the provider the leave is over, where it can be told. One that does not answer does not
/// keep the user signed in here.
fn take_back(with: MailSignIn, session: Session) {
    if let Ok(provider) = provider(with) {
        // (Google ends the access token with the refresh token: one request)
        let access_token = if session.refresh_token.is_some() { String::new() } else { session.access_token };
        oauth::revoke(&provider, &Session { access_token, ..session });
    }
}

// ---------------------------------------------------------------- the leave

/// The leave to send of the account signed in to, for as long as one sending lasts.
pub struct Leave {
    with: MailSignIn,
    session: Session,
    /// The data folder it is kept in, and kept again once renewed.
    data: PathBuf,
}

fn lost(detail: impl std::fmt::Display) -> AppError {
    AppError::new("mailSignInLost", detail)
}

impl Leave {
    /// The leave kept for this account; `mailSignInLost` when there is none, when the provider no
    /// longer takes it, or when it is another account's.
    pub fn of(data: &Path, settings: &Settings, account: &MailAccount, with: MailSignIn) -> AppResult<Leave> {
        let session = settings.mail_session.clone().filter(|s| !s.ended && s.username.as_ref() == Some(&account.address)).ok_or_else(|| lost(&account.address))?;
        Ok(Leave { with, session, data: data.to_path_buf() })
    }

    /// The token to send with now, renewed first when it has little time left.
    pub fn token(&mut self) -> AppResult<String> {
        let now = settings::now();
        if self.session.due(now) {
            match self.renew(now) {
                // out of reach: the token may still be good for a moment
                Err(e) if e.code == "mailUnreachable" && self.session.usable(now) => {}
                renewed => renewed?,
            }
        }
        Ok(self.session.access_token.clone())
    }

    /// Another token, the one just given having been refused.
    pub fn another(&mut self) -> AppResult<String> {
        self.renew(settings::now())?;
        Ok(self.session.access_token.clone())
    }

    /// The leave is over: the token just renewed was refused too, in the words `said`. It is written
    /// down as ended, so that the user is told to sign in again from now on, and not only this once.
    pub fn refused(&mut self, said: impl std::fmt::Display) -> AppError {
        self.keep(&self.session, Session { ended: true, ..self.session.clone() });
        lost(said)
    }

    /// Keeps the leave as it is now, unless the user signed out or in again since `earlier`. (Not
    /// kept, the sending goes on all the same.)
    fn keep(&self, earlier: &Session, now: Session) {
        let _turn = crate::SMALL_FILES.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = settings::renew_mail_session(&self.data, earlier, now);
    }

    fn renew(&mut self, now: u64) -> AppResult<()> {
        // one renewal at a time: a check of the account may run beside a sending
        static RENEWING: Mutex<()> = Mutex::new(());
        let _one = RENEWING.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = settings::load(&self.data).mail_session.filter(|s| !s.ended && s.username == self.session.username).ok_or_else(|| lost("signed out"))?;
        if kept.access_token != self.session.access_token && !kept.due(now) {
            // the other one renewed it meanwhile
            self.session = kept;
            return Ok(());
        }
        let provider = provider(self.with)?;
        match oauth::renew(&provider, &kept, now) {
            Ok(renewed) => {
                self.keep(&kept, renewed.clone());
                self.session = renewed;
                Ok(())
            }
            Err(TokenError::Refused(said)) => {
                self.keep(&kept, Session { ended: true, ..kept.clone() });
                Err(lost(said))
            }
            Err(TokenError::Unreachable(said)) => Err(AppError::new("mailUnreachable", format!("{}: {said}", provider.name))),
        }
    }
}

/// The identifiers of a test: its own, for the thread it runs on.
#[cfg(test)]
pub(crate) mod testing {
    use std::cell::RefCell;

    /// The identifier, and the word that goes with it at Google.
    type Given = (Option<String>, Option<String>);

    thread_local! {
        static GIVEN: RefCell<Option<Given>> = const { RefCell::new(None) };
    }

    /// The word that goes with a test's identifier at Google.
    pub const SECRET: &str = "armarius-test-word";

    /// From now on this thread's sign-ins have this identifier, or none, whatever is built in.
    pub fn registered_as(id: Option<&str>) {
        registered_with(id, id.map(|_| SECRET));
    }

    /// The same, with the word that goes with the identifier at Google, or without it.
    pub fn registered_with(id: Option<&str>, secret: Option<&str>) {
        GIVEN.with(|given| given.replace(Some((id.map(str::to_string), secret.map(str::to_string)))));
    }

    pub(super) fn given() -> Option<Given> {
        GIVEN.with(|given| given.borrow().clone())
    }
}
