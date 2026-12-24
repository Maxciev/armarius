//! Signing in at Google and at Microsoft, and sending with the leave they give. Both are a server
//! started by the test on this computer, with an identifier of the test's; no browser is opened.

use super::super::sign_in::{
    self,
    testing::{SECRET, registered_as, registered_with},
};
use super::*;
use crate::error::AppError;
use crate::net::testing::{Standing, stand_in_for_the_internet};
use crate::oauth::{Page, Session, base64url, challenge, param, parse_query, percent_encode};
use crate::settings::{MailSignIn, public};
use MailSignIn::{Google, Microsoft};
use serde_json::{Value, json};

// ---------------------------------------------------------------- the provider

/// What the user does on the provider's page, and what it answers them with.
#[derive(Clone, Copy, PartialEq, Default)]
enum Consent {
    #[default]
    Yes,
    No,
    /// Yes to being known, no to the leave to send.
    WithoutTheLeave,
    /// The answer does not say which provider it comes from.
    Unnamed,
    /// The provider gives nothing to renew the token with.
    NothingToRenew,
    /// The provider does not say who signed in.
    NoAddress,
}

/// What Gmail does with a message.
#[derive(Clone, Copy, PartialEq, Default)]
enum Takes {
    #[default]
    It,
    /// It refuses, before the message or once it has it.
    Not(u16, &'static str),
    NotOnceGiven(u16, &'static str),
    /// It has the whole message and says nothing, or hangs up.
    Silently,
    HangingUp,
    /// It stops reading.
    NoMoreThanTheStart,
    /// It says to give the message to somebody else.
    Elsewhere,
}

#[derive(Clone)]
struct Says {
    consent: Consent,
    address: &'static str,
    /// How long its tokens last, in seconds.
    lasts: u64,
    /// Whether it renews a leave: its status when it does not.
    renews: Result<(), u16>,
    /// The first token it takes for a message: the tokens it gives are numbered from 1.
    takes_from: usize,
    takes: Takes,
}

impl Default for Says {
    fn default() -> Self {
        Says { consent: Consent::Yes, address: "ada@gmail.com", lasts: 3600, renews: Ok(()), takes_from: 1, takes: Takes::It }
    }
}

struct Asked {
    /// The method and the path, the provider's host first ("POST /oauth2.googleapis.com/token").
    what: String,
    query: Vec<(String, String)>,
    head: String,
    body: Vec<u8>,
}

impl Asked {
    fn form(&self, name: &str) -> String {
        param(&parse_query(std::str::from_utf8(&self.body).unwrap()), name).unwrap_or_default().to_string()
    }

    fn header(&self, name: &str) -> &str {
        self.head.lines().filter_map(|l| l.split_once(": ")).find(|(n, _)| n.eq_ignore_ascii_case(name)).map_or("", |(_, v)| v)
    }
}

/// Google and Microsoft, on this computer, for the thread of the test.
struct Provider {
    asked: Arc<Mutex<Vec<Asked>>>,
    says: Arc<Mutex<Says>>,
    _standing: Standing,
}

fn provider(says: Says) -> Provider {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    let (asked, says) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(says)));
    let (record, manner, given) = (asked.clone(), says.clone(), Arc::new(Mutex::new(0)));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (record, manner, given) = (record.clone(), manner.clone(), given.clone());
            std::thread::spawn(move || {
                let mut stream = BufReader::new(stream);
                while one_request(&mut stream, &record, &manner, &given).is_some() {}
            });
        }
    });
    registered_as(Some("armarius-test"));
    Provider { asked, says, _standing: stand_in_for_the_internet(&at) }
}

fn one_request(stream: &mut BufReader<TcpStream>, record: &Mutex<Vec<Asked>>, says: &Mutex<Says>, given: &Mutex<usize>) -> Option<()> {
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if stream.read_line(&mut head).ok()? == 0 {
            return None;
        }
    }
    let says = says.lock().unwrap().clone();
    let mut words = head.split_whitespace();
    let (method, target) = (words.next()?.to_string(), words.next()?.to_string());
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let mut one = Asked { what: format!("{method} {path}"), query: parse_query(query), head, body: Vec::new() };
    let length = one.header("content-length").parse().unwrap_or(0);
    let start = if method == "PUT" && says.takes == Takes::NoMoreThanTheStart { 1000 } else { length };
    one.body = vec![0; start];
    stream.read_exact(&mut one.body).ok()?;
    let mut say = |status: u16, extra: &str, body: &str| {
        let answer = format!("HTTP/1.1 {status} Said\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra}\r\n{body}", body.len());
        stream.get_mut().write_all(answer.as_bytes()).ok()
    };
    let what = one.what.clone();
    let at_microsoft = what.contains("/login.microsoftonline.com/consumers/oauth2/v2.0/");
    let token = one.header("authorization").strip_prefix("Bearer at-").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    // (what was asked is written down before it is answered)
    let of = |name: &str| param(&one.query, name).unwrap_or_default().to_string();
    let answer = match what.as_str() {
        "GET /accounts.google.com/o/oauth2/v2/auth" | "GET /login.microsoftonline.com/consumers/oauth2/v2.0/authorize" => {
            let itself = if at_microsoft || says.consent == Consent::Unnamed { "" } else { &format!("&iss={}", percent_encode("https://accounts.google.com")) };
            let said = if says.consent == Consent::No { "error=access_denied" } else { "code=the-code" };
            (302, format!("Location: {}?{said}&state={}{itself}\r\n", of("redirect_uri"), of("state")), String::new())
        }
        "POST /oauth2.googleapis.com/token" | "POST /login.microsoftonline.com/consumers/oauth2/v2.0/token" => match says.renews {
            Err(status) if one.form("grant_type") == "refresh_token" => (status, String::new(), r#"{"error":"invalid_grant","error_description":"Token has been expired or revoked."}"#.to_string()),
            _ => {
                let mut given = given.lock().unwrap();
                *given += 1;
                (200, String::new(), tokens(&says, at_microsoft, *given).to_string())
            }
        },
        "POST /oauth2.googleapis.com/revoke" => (200, String::new(), "{}".to_string()),
        "POST /gmail.googleapis.com/upload/gmail/v1/users/me/messages/send" => match says.takes {
            _ if token < says.takes_from => (401, String::new(), refusal(401, "Request had invalid authentication credentials.", "authError")),
            Takes::Not(status, words) => (status, String::new(), refusal(status, words, "insufficientPermissions")),
            Takes::Elsewhere => (200, "Location: https://elsewhere.example/upload\r\n".to_string(), String::new()),
            _ => (200, "Location: https://gmail.googleapis.com/upload/gmail/v1/users/me/messages/send?upload_id=one\r\n".to_string(), String::new()),
        },
        "PUT /gmail.googleapis.com/upload/gmail/v1/users/me/messages/send" => match says.takes {
            Takes::NotOnceGiven(status, words) => (status, String::new(), refusal(status, words, "invalidArgument")),
            Takes::HangingUp => {
                record.lock().unwrap().push(one);
                return None;
            }
            Takes::Silently | Takes::NoMoreThanTheStart => {
                record.lock().unwrap().push(one);
                std::thread::sleep(Duration::from_secs(20));
                return None;
            }
            _ => (200, String::new(), r#"{"id":"1"}"#.to_string()),
        },
        other => panic!("{other} was asked"),
    };
    record.lock().unwrap().push(one);
    say(answer.0, &answer.1, &answer.2)
}

fn tokens(says: &Says, at_microsoft: bool, n: usize) -> Value {
    let claims = if says.consent == Consent::NoAddress { json!({ "sub": "1" }) } else { json!({ "sub": "1", "email": says.address }) };
    let mut answer = json!({
        "access_token": format!("at-{n}"),
        "refresh_token": format!("rt-{n}"),
        "expires_in": says.lasts,
        "id_token": format!("e30.{}.signature", base64url(claims.to_string().as_bytes())),
        "scope": match (says.consent == Consent::WithoutTheLeave, at_microsoft) {
            (true, _) => "openid email",
            (_, false) => "openid https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/gmail.send",
            (_, true) => "openid email https://outlook.office.com/SMTP.Send",
        },
    });
    if says.consent == Consent::NothingToRenew {
        answer.as_object_mut().unwrap().remove("refresh_token");
    }
    answer
}

fn refusal(status: u16, words: &str, reason: &str) -> String {
    json!({ "error": { "code": status, "message": words, "errors": [{ "message": words, "reason": reason }] } }).to_string()
}

impl Provider {
    fn says(&self, change: impl FnOnce(&mut Says)) {
        change(&mut self.says.lock().unwrap());
    }

    /// The requests to an address that ends so, in the order they came.
    fn asked<T>(&self, end: &str, read: impl Fn(&Asked) -> T) -> Vec<T> {
        self.asked.lock().unwrap().iter().filter(|one| one.what.ends_with(end)).map(read).collect()
    }

    /// The messages Gmail was given whole.
    fn letters(&self) -> Vec<Vec<u8>> {
        self.asked.lock().unwrap().iter().filter(|one| one.what.starts_with("PUT ")).map(|one| one.body.clone()).collect()
    }
}

// ---------------------------------------------------------------- the user

const PAGE: Page = Page { done: "Signed in", failed: "Not signed in" };

/// The user's browser: the provider's page, then the address of this computer it sends back to, and
/// the words it ends on.
fn browser(url: String) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || ureq::get(&url).call().ok().and_then(|mut r| r.body_mut().read_to_string().ok()).unwrap_or_default())
}

/// A data folder of one test, removed at its end.
struct Data(PathBuf);

impl Data {
    fn new(name: &str) -> Data {
        let data = std::env::temp_dir().join(format!("armarius-signed-in-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        fs::create_dir_all(&data).unwrap();
        Data(data)
    }

    fn sign_in(&self, with: MailSignIn) -> (AppResult<Option<Settings>>, String) {
        let pending = sign_in::begin(with).unwrap();
        let tab = browser(pending.url.clone());
        let outcome = sign_in::finish(&self.0, with, pending, &AtomicBool::new(false), Duration::from_secs(20), &PAGE);
        (outcome, tab.join().unwrap())
    }

    fn signed_in(&self, with: MailSignIn) -> Settings {
        self.sign_in(with).0.unwrap().unwrap()
    }

    fn kept(&self) -> Settings {
        settings::load(&self.0)
    }

    /// The token kept, and whether the provider still takes the leave.
    fn leave(&self) -> (String, bool) {
        let session = self.kept().mail_session.unwrap();
        (session.access_token, !session.ended)
    }

    /// The carrier of the account signed in to, which waits for nobody long.
    fn carrier(&self, stand_in: Option<&str>) -> AppResult<Carrier> {
        let mut carrier = Carrier::ready(&self.0, stand_in)?;
        (carrier.server.silence, carrier.server.taking) = (Duration::from_millis(700), Duration::from_millis(700));
        Ok(carrier)
    }

    /// The carrier of an account of Microsoft's, whose server is `server`.
    fn over_smtp(&self, server: &Fake) -> Carrier {
        let kept = self.kept();
        let account = kept.mail.as_ref().unwrap();
        let leave = Leave::of(&self.0, &kept, account, Microsoft).unwrap();
        let mut carrier = server.carrier(STARTTLS);
        carrier.server.username = account.username.clone();
        (carrier.from, carrier.leave) = (account.address.parse().unwrap(), Some(leave));
        carrier
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn typed() -> MailAccount {
    account(465).mail.unwrap()
}

fn code<T>(outcome: AppResult<T>) -> &'static str {
    outcome.err().expect("an error").code
}

// ---------------------------------------------------------------- signing in

#[test]
fn signing_in_saves_the_account_under_the_address_the_provider_said() {
    for (with, scope, server, port, security) in [
        (Google, "openid email https://www.googleapis.com/auth/gmail.send", "smtp.gmail.com", 465, MailSecurity::Tls),
        (Microsoft, "openid email offline_access https://outlook.office.com/SMTP.Send", "smtp-mail.outlook.com", 587, MailSecurity::Starttls),
    ] {
        let at = provider(Says::default());
        let data = Data::new("yes");
        settings::set_mail_account(&data.0, Some(typed()), Some("made-up-word".into())).unwrap();
        let (outcome, tab) = data.sign_in(with);
        let saved = outcome.unwrap().unwrap();
        assert!(tab.contains("Signed in"), "{tab}");
        let account = MailAccount { address: "ada@gmail.com".into(), host: server.into(), port, security, username: "ada@gmail.com".into(), sign_in: Some(with) };
        assert_eq!((saved.mail.as_ref(), data.kept().mail.as_ref()), (Some(&account), Some(&account)));
        // the password of the account there was is gone with it
        assert_eq!((data.kept().mail_password, data.leave()), (None, ("at-1".to_string(), true)));

        // the window sees that there is a leave, and nothing of it
        let shown = serde_json::to_value(public(&saved)).unwrap();
        assert_eq!((&shown["hasMailSession"], &shown["hasMailPassword"], &shown["mailSignIns"]), (&json!(true), &json!(false), &json!(["google", "microsoft"])));
        assert_eq!(shown["mail"]["signIn"], if with == Google { "google" } else { "microsoft" });
        assert!(!shown.to_string().contains("at-1") && !shown.to_string().contains("rt-1"), "{shown}");

        // what the provider was asked, on its page and for the tokens
        let page = at.asked(if with == Google { "/v2/auth" } else { "/authorize" }, |one| one.query.clone()).remove(0);
        let of = |name: &str| param(&page, name).unwrap_or_default().to_string();
        assert_eq!((of("client_id"), of("response_type"), of("scope"), of("prompt")), ("armarius-test".into(), "code".into(), scope.into(), "select_account".into()));
        let back = of("redirect_uri");
        let host = if with == Google { "http://127.0.0.1:" } else { "http://localhost:" };
        assert!(back.strip_prefix(host).is_some_and(|port| port.parse::<u16>().is_ok()), "{back}");
        at.asked("/token", |one| {
            assert_eq!(
                (one.form("grant_type"), one.form("code"), one.form("client_id"), one.form("redirect_uri")),
                ("authorization_code".into(), "the-code".into(), "armarius-test".into(), back.clone())
            );
            assert_eq!((of("code_challenge_method"), challenge(&one.form("code_verifier"))), ("S256".into(), of("code_challenge")));
            // Google wants the word that goes with the identifier, Microsoft the scopes again
            let (again, word) = if with == Google { ("", SECRET) } else { (scope, "") };
            assert_eq!((one.form("scope"), one.form("client_secret")), (again.to_string(), word.to_string()));
        });
        assert_eq!(at.asked("/token", |_| ()).len(), 1);
    }
}

#[test]
fn a_sign_in_that_does_not_end_well_changes_nothing() {
    let data = Data::new("no");
    settings::set_mail_account(&data.0, Some(typed()), Some("made-up-word".into())).unwrap();
    for (with, consent, expected) in [
        (Google, Consent::No, "mailSignInRefused"),
        (Microsoft, Consent::No, "mailSignInRefused"),
        (Google, Consent::WithoutTheLeave, "mailSignInRefused"),
        (Microsoft, Consent::WithoutTheLeave, "mailSignInRefused"),
        // Google says that it names itself: an answer that does not is not its own
        (Google, Consent::Unnamed, "mailSignInFailed"),
        (Google, Consent::NothingToRenew, "mailSignInFailed"),
        (Microsoft, Consent::NoAddress, "mailSignInFailed"),
    ] {
        let _at = provider(Says { consent, ..Says::default() });
        let (outcome, tab) = data.sign_in(with);
        assert_eq!(code(outcome), expected);
        assert!(tab.contains("Not signed in"), "{tab}");
    }
    // nobody comes back, or the user gives up in Armarius
    let at = provider(Says::default());
    let waits = |cancelled: bool, patience| sign_in::finish(&data.0, Google, sign_in::begin(Google).unwrap(), &AtomicBool::new(cancelled), patience, &PAGE);
    assert_eq!(code(waits(false, Duration::from_millis(250))), "mailSignInTimeout");
    assert!(waits(true, Duration::from_secs(20)).unwrap().is_none());
    assert!(at.asked("", |_| ()).is_empty());

    let kept = data.kept();
    assert_eq!((kept.mail, kept.mail_password.as_deref(), kept.mail_session), (Some(typed()), Some("made-up-word"), None));
}

#[test]
fn a_build_without_an_identifier_offers_no_sign_in() {
    registered_as(None);
    assert!(sign_in::offered().is_empty());
    for with in [Google, Microsoft] {
        assert_eq!(code(sign_in::begin(with)), "mailSignInUnavailable");
    }
}

/// Google gives no token for its identifier alone ("client_secret is missing").
#[test]
fn an_identifier_without_its_word_offers_no_sign_in_at_google() {
    registered_with(Some("armarius-test"), None);
    assert_eq!(sign_in::offered(), [Microsoft]);
    assert_eq!(code(sign_in::begin(Google)), "mailSignInUnavailable");

    // a leave given to a build that had the word is not asked to be renewed, and so not ended
    let _at = provider(Says { lasts: 30, ..Says::default() });
    let data = Data::new("no-word");
    data.signed_in(Google);
    registered_with(Some("armarius-test"), None);
    let kept = data.kept();
    let mut leave = Leave::of(&data.0, &kept, kept.mail.as_ref().unwrap(), Google).unwrap();
    assert_eq!(code(leave.token()), "mailSignInUnavailable");
    assert_eq!(data.leave(), ("at-1".to_string(), true));
}

#[test]
fn a_password_typed_signs_out_and_tells_the_provider() {
    let at = provider(Says::default());
    let data = Data::new("out");
    data.signed_in(Google);
    // whatever the window says of it, an account saved with a password is one with a password
    let account = MailAccount { sign_in: Some(Google), ..typed() };
    let saved = sign_in::set_account(&data.0, Some(account), Some("made-up-word".into())).unwrap();
    assert_eq!((saved.mail, saved.mail_password.as_deref(), saved.mail_session), (Some(typed()), Some("made-up-word"), None));
    assert_eq!(data.kept().mail_session, None);
    // (one request: Google ends both tokens with it)
    let taken_back = |at: &Provider| at.asked("/revoke", |one| one.form("token"));
    assert_eq!(taken_back(&at), ["rt-1"]);

    // the account removed
    data.signed_in(Google);
    let saved = sign_in::set_account(&data.0, None, None).unwrap();
    assert_eq!((saved.mail, saved.mail_password, saved.mail_session), (None, None, None));
    assert_eq!(taken_back(&at), ["rt-1", "rt-2"]);

    // signed in again: the leave of the same address is not taken back, which would end the new one
    data.signed_in(Google);
    data.signed_in(Google);
    assert_eq!((data.leave().0.as_str(), taken_back(&at).len()), ("at-4", 2));
    at.says(|says| says.address = "ada.other@gmail.com");
    data.signed_in(Google);
    assert_eq!((data.leave().0.as_str(), taken_back(&at)[2..].to_vec()), ("at-5", vec!["rt-4".to_string()]));

    // Microsoft has no address to be told at
    data.signed_in(Microsoft);
    assert_eq!(taken_back(&at)[3..], ["rt-5"]);
    sign_in::set_account(&data.0, None, None).unwrap();
    assert_eq!((data.kept().mail_session, taken_back(&at).len()), (None, 4));
}

// ---------------------------------------------------------------- the leave

#[test]
fn a_leave_is_renewed_before_a_sending_and_kept_again() {
    for with in [Google, Microsoft] {
        let at = provider(Says { lasts: 30, ..Says::default() });
        let data = Data::new("renewed");
        data.signed_in(with);
        at.says(|says| says.lasts = 3600);
        let kept = data.kept();
        let mut leave = Leave::of(&data.0, &kept, kept.mail.as_ref().unwrap(), with).unwrap();
        assert_eq!((leave.token().unwrap().as_str(), data.leave()), ("at-2", ("at-2".to_string(), true)));
        let word = if with == Google { SECRET } else { "" };
        assert_eq!(at.asked("/token", |one| (one.form("grant_type"), one.form("refresh_token"), one.form("client_secret")))[1], ("refresh_token".to_string(), "rt-1".to_string(), word.to_string()));
        // good for an hour: asked for no more, by this sending nor by the next
        assert_eq!(leave.token().unwrap(), "at-2");
        let kept = data.kept();
        assert_eq!(Leave::of(&data.0, &kept, kept.mail.as_ref().unwrap(), with).unwrap().token().unwrap(), "at-2");
        assert_eq!(at.asked("/token", |_| ()).len(), 2);
    }
}

#[test]
fn a_leave_no_longer_taken_sends_nothing() {
    let at = provider(Says { lasts: 30, ..Says::default() });
    let data = Data::new("ended");
    data.signed_in(Google);
    // the provider out of reach: the token still has a moment, and the leave is not lost
    at.says(|says| says.renews = Err(503));
    data.carrier(None).unwrap().post(letter(bytes(100))).unwrap();
    assert_eq!((data.leave(), at.letters().len()), (("at-1".to_string(), true), 1));

    at.says(|says| says.renews = Err(400));
    let e = data.carrier(None).err().unwrap();
    assert_eq!((e.code, e.detail.as_str()), ("mailSignInLost", "Token has been expired or revoked."));
    assert_eq!((data.leave().1, at.letters().len()), (false, 1));
    // the account stays, for the user to sign in again, and the provider is asked no more
    let shown = serde_json::to_value(public(&data.kept())).unwrap();
    assert_eq!((&shown["hasMailSession"], &shown["mail"]["signIn"]), (&json!(false), &json!("google")));
    let asked = at.asked("/token", |_| ()).len();
    assert_eq!(code(data.carrier(None)), "mailSignInLost");
    assert_eq!(at.asked("/token", |_| ()).len(), asked);
    // and an account whose leave is not there at all is said the same
    let without = Settings { mail_session: None, ..data.kept() };
    assert_eq!(code(Carrier::through(&data.0, &without, None)), "mailSignInLost");
}

#[test]
fn a_renewal_does_not_sign_in_again_a_user_who_signed_out() {
    let _at = provider(Says { lasts: 30, ..Says::default() });
    let data = Data::new("meanwhile");
    let saved = data.signed_in(Google);
    let mut leave = Leave::of(&data.0, &saved, saved.mail.as_ref().unwrap(), Google).unwrap();
    sign_in::set_account(&data.0, None, None).unwrap();
    assert_eq!(code(leave.token()), "mailSignInLost");
    let earlier = saved.mail_session.unwrap();
    settings::renew_mail_session(&data.0, &earlier, Session { access_token: "at-9".into(), ..earlier.clone() }).unwrap();
    assert_eq!(data.kept().mail_session, None);
}

// ---------------------------------------------------------------- through Gmail

#[test]
fn a_message_through_gmail_arrives_whole() {
    let at = provider(Says::default());
    let data = Data::new("gmail");
    data.signed_in(Google);
    let mut carrier = data.carrier(None).unwrap();
    let sent = bytes(300_000);
    carrier.post(letter(sent.clone())).unwrap();
    let received = at.letters();
    let opened = open(&received[0]);
    assert_eq!((header(&opened.headers, "from"), header(&opened.headers, "to"), header(&opened.headers, "subject")), ("ada@gmail.com", "ada_1@kindle.com", "Mort"));
    let (name, kind, held) = opened.file.unwrap();
    assert_eq!((name.as_str(), kind.as_str()), ("Mort - Terry Pratchett.epub", "application/epub+zip"));
    assert!(held == sent, "the same bytes");
    // each request with the leave, the first saying what is to come
    let heads = at.asked("/messages/send", |one| {
        (one.header("authorization").to_string(), one.header("x-upload-content-length").to_string(), one.header("x-upload-content-type").to_string(), one.header("content-type").to_string())
    });
    let size = received[0].len().to_string();
    assert_eq!((heads[0].0.as_str(), &heads[0].1, heads[0].2.as_str()), ("Bearer at-1", &size, "message/rfc822"));
    assert_eq!((heads[1].0.as_str(), heads[1].3.as_str()), ("Bearer at-1", "message/rfc822"));
    // and the check of the account goes the same way
    carrier.check().unwrap();
    assert_eq!(header(&open(&at.letters()[1]).headers, "to"), "ada@gmail.com");
}

#[test]
fn a_token_ended_before_its_time_is_renewed_once() {
    let at = provider(Says { takes_from: 2, ..Says::default() });
    let data = Data::new("again");
    data.signed_in(Google);
    data.carrier(None).unwrap().post(letter(bytes(100))).unwrap();
    assert_eq!((at.letters().len(), data.leave()), (1, ("at-2".to_string(), true)));
    // no token is taken: it is asked for once, and the message does not leave
    at.says(|says| says.takes_from = 9);
    let e = data.carrier(None).unwrap().post(letter(bytes(100))).unwrap_err();
    assert_eq!((e.code, e.detail.as_str()), ("mailSignInLost", "401 Request had invalid authentication credentials."));
    // and the leave is over from then on, in every settings the window is given
    assert_eq!((at.letters().len(), data.leave(), public(&data.kept()).has_mail_session), (1, ("at-3".to_string(), false), false));
    assert_eq!(code(data.carrier(None)), "mailSignInLost");
}

#[test]
fn each_refusal_of_gmail_is_told_for_what_it_is() {
    let at = provider(Says::default());
    let data = Data::new("refused");
    for (takes, expected, detail) in [
        (Takes::Not(413, "Request Entity Too Large"), "mailTooLarge", "413 Request Entity Too Large"),
        (Takes::NotOnceGiven(400, "Message too large"), "mailTooLarge", "400 Message too large"),
        (Takes::NotOnceGiven(400, "Invalid To header"), "mailRecipientRefused", "400 Invalid To header"),
        (Takes::NotOnceGiven(400, "Recipient address required"), "mailRecipientRefused", "400 Recipient address required"),
        (Takes::NotOnceGiven(400, "Invalid From header"), "mailSenderRefused", "400 Invalid From header"),
        (Takes::NotOnceGiven(429, "User-rate limit exceeded."), "mailFailed", "429 User-rate limit exceeded."),
        (Takes::NotOnceGiven(500, "Backend Error"), "mailFailed", "500 Backend Error"),
        (Takes::Not(403, "Insufficient Permission"), "mailSignInLost", "403 Insufficient Permission"),
        (Takes::Elsewhere, "mailFailed", "Google gave no address to send the message to"),
        // something between the two gave up: Google may have the message
        (Takes::NotOnceGiven(504, ""), "mailUnsure", "504"),
    ] {
        // (signed in again each time: one of them ends the leave)
        data.signed_in(Google);
        at.says(|says| says.takes = takes);
        let e = data.carrier(None).unwrap().post(letter(bytes(100))).unwrap_err();
        assert_eq!((e.code, e.detail.as_str()), (expected, detail));
        assert_eq!(data.leave().1, expected != "mailSignInLost", "{detail}");
    }
}

#[test]
fn a_file_too_large_for_gmail_is_not_offered() {
    let at = provider(Says::default());
    let data = Data::new("large-gmail");
    data.signed_in(Google);
    let e = data.carrier(None).unwrap().post(letter(vec![0; 28_000_000])).unwrap_err();
    assert_eq!(e.code, "mailTooLarge");
    // what is said is the largest file that goes: 25 MB and a little
    let largest: u64 = e.detail.parse().unwrap();
    assert!((25_000_000..27_000_000).contains(&largest), "{largest}");
    assert!(at.asked("/messages/send", |_| ()).is_empty());
}

#[test]
fn an_answer_of_gmail_that_never_comes() {
    let at = provider(Says { takes: Takes::Silently, ..Says::default() });
    let data = Data::new("silent-gmail");
    data.signed_in(Google);
    // the whole message was given: it may have left
    let e = data.carrier(None).unwrap().post(letter(bytes(100))).unwrap_err();
    assert_eq!((e.code, e.detail.as_str()), ("mailUnsure", "no answer from Google"));
    at.says(|says| says.takes = Takes::HangingUp);
    assert_eq!(code(data.carrier(None).unwrap().post(letter(bytes(100)))), "mailUnsure");
    // Stop is heard while it is waited for
    at.says(|says| says.takes = Takes::Silently);
    let mut carrier = data.carrier(None).unwrap();
    let (began, cancel) = (Instant::now(), Arc::new(AtomicBool::new(false)));
    let stop = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        stop.store(true, Ordering::SeqCst);
    });
    assert_eq!(code(carrier.deliver(letter(bytes(100)), Duration::from_secs(20), &cancel)), "mailUnsure");
    assert!(began.elapsed() < Duration::from_secs(5), "{:?}", began.elapsed());
    // it takes no more of a message half given: that one did not leave
    at.says(|says| says.takes = Takes::NoMoreThanTheStart);
    assert_eq!(code(data.carrier(None).unwrap().post(letter(bytes(12_000_000)))), "mailSilent");
}

// ---------------------------------------------------------------- over SMTP

const XOAUTH2: [&str; 2] = ["SIZE 35882577", "AUTH LOGIN XOAUTH2"];

fn at_microsoft(answers: Vec<(&'static str, &'static str)>) -> Fake {
    starts(Manner { speaks: Speaks::Starttls, offers: XOAUTH2.to_vec(), answers, ..Manner::default() })
}

#[test]
fn a_message_over_smtp_is_sent_with_the_token() {
    let _at = provider(Says { address: "ada@outlook.com", ..Says::default() });
    let data = Data::new("smtp");
    data.signed_in(Microsoft);
    let server = at_microsoft(vec![]);
    let sent = bytes(10_000);
    let mut carrier = data.over_smtp(&server);
    carrier.post(letter(sent.clone())).unwrap();
    carrier.post(letter(sent.clone())).unwrap();
    let heard = server.heard();
    assert_eq!((heard.calls, heard.count("AUTH"), heard.letters.len()), (1, 1, 2));
    let token = heard.lines.iter().find_map(|l| l.strip_prefix("AUTH XOAUTH2 ")).unwrap();
    assert_eq!(String::from_utf8(from_base64(token)).unwrap(), "user=ada@outlook.com\x01auth=Bearer at-1\x01\x01");
    assert!(heard.in_clear.iter().all(|line| !line.starts_with("AUTH")), "{:?}", heard.in_clear);
    let opened = open(&heard.letters[0]);
    assert_eq!((header(&opened.headers, "from"), opened.file.unwrap().2 == sent), ("ada@outlook.com", true));
}

#[test]
fn a_token_the_server_refuses_is_renewed_once() {
    let at = provider(Says::default());
    let data = Data::new("smtp-refused");
    // refused at once, or with the reason first, which an empty line acknowledges
    for answers in [vec![("AUTH", "535 5.7.3 Authentication unsuccessful")], vec![("AUTH", "334 eyJzdGF0dXMiOiI0MDEifQ=="), ("", "535 5.7.3 Authentication unsuccessful")]] {
        data.signed_in(Microsoft);
        let server = at_microsoft(answers);
        let renewed = at.asked("/token", |_| ()).len();
        let e = data.over_smtp(&server).post(letter(bytes(100))).unwrap_err();
        assert_eq!((e.code, e.detail.contains("Authentication unsuccessful")), ("mailSignInLost", true), "{}", e.detail);
        let auths = server.heard().count("AUTH");
        assert_eq!((auths, server.counts().1), (2, 0));
        assert_eq!(at.asked("/token", |_| ()).len(), renewed + 1);
        // and it is over from then on
        assert!(!data.leave().1);
    }
    // a server that knows no such sign-in is given nothing
    data.signed_in(Microsoft);
    let server = starts(Manner { speaks: Speaks::Starttls, ..Manner::default() });
    assert_eq!(code(data.over_smtp(&server).post(letter(bytes(100)))), "mailFailed");
    assert_eq!(server.heard().count("AUTH"), 0);
}

// ---------------------------------------------------------------- a trial, and several books

#[test]
fn a_trial_calls_no_real_server() {
    let at = provider(Says::default());
    let data = Data::new("trial");
    // Microsoft's own server is not called while a server stands for the internet
    data.signed_in(Microsoft);
    let e: AppError = data.carrier(None).err().unwrap();
    assert_eq!(e.code, "mailUnreachable");
    // but the trial's is, without the token
    let server = starts(Manner { speaks: Speaks::Clear, offers: vec!["SIZE 0"], ..Manner::default() });
    let stand_in = format!("127.0.0.1:{}", server.port);
    data.carrier(Some(&stand_in)).unwrap().post(letter(bytes(100))).unwrap();
    assert_eq!((server.counts(), server.heard().count("AUTH")), ((1, 1), 0));
    // Gmail's interface is the one that stands for the internet, beside a mail server too
    data.signed_in(Google);
    data.carrier(Some(&stand_in)).unwrap().post(letter(bytes(100))).unwrap();
    assert_eq!((server.counts(), at.letters().len()), ((1, 1), 1));
    // with a mail server alone, Gmail's messages go to it
    let kept = data.kept();
    drop(at);
    let mut carrier = Carrier::through(&data.0, &kept, Some(&stand_in)).unwrap();
    carrier.post(letter(bytes(100))).unwrap();
    assert_eq!(server.counts(), (2, 2));
}

#[test]
fn a_leave_lost_between_two_books_is_said_of_those_that_did_not_go() {
    let at = provider(Says::default());
    let shelf = Shelf::new("lost");
    let books = [shelf.epub("Mort"), shelf.epub("Sourcery"), shelf.epub("Eric")];
    let data = Data(shelf.data.clone());
    data.signed_in(Google);
    let kindle = shelf.kindle();
    let send_with = |carrier: &mut Carrier, progress: &dyn Fn(usize)| {
        send(&shelf.library, &shelf.data, &kindle, carrier, &books, None, CONVERTED, NOW, &AtomicBool::new(false), |done, _, _| progress(done), &|_, _, _| {})
    };
    let mut carrier = data.carrier(None).unwrap();
    // the leave is taken back once the first has gone
    let report = send_with(&mut carrier, &|_| {
        if at.letters().len() == 1 {
            at.says(|says| (says.takes_from, says.renews) = (9, Err(400)));
        }
    })
    .unwrap();
    assert_eq!((report.sent.as_slice(), at.letters().len()), (&books[..1], 1));
    let failed: Vec<(i64, &str)> = report.failed.iter().map(|problem| (problem.book, problem.code)).collect();
    assert_eq!(failed, [(books[1], "mailSignInLost"), (books[2], "mailSignInLost")]);

    // before any, the sending stops whole, as it does without a password
    at.says(|says| (says.takes_from, says.renews) = (1, Ok(())));
    data.signed_in(Google);
    let mut carrier = data.carrier(None).unwrap();
    at.says(|says| (says.takes_from, says.renews) = (9, Err(400)));
    assert_eq!(code(send_with(&mut carrier, &|_| {})), "mailSignInLost");
    assert_eq!(at.letters().len(), 1);
}
