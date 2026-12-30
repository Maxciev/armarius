//! Who is answered: a caller of the house, that calls this computer by a name of its own, and gives
//! the password (docs/NETWORK.md, decisions 4 to 6).

use super::http::{Request, Response};
use super::kosync;
use base64::Engine;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};
use unicode_normalization::UnicodeNormalization;

/// So many wrong passwords from one address, and it waits.
const WRONG: u32 = 10;
const WAITS: Duration = Duration::from_secs(60);
/// The addresses remembered at most, and for how long one that gave a wrong password is.
const REMEMBERED: usize = 1000;
const FORGOTTEN: Duration = Duration::from_secs(3600);
/// Of those made to wait, how many the window is told of, and for how long (in seconds).
const SAID: usize = 10;
const SAID_FOR: i64 = 24 * 3600;

/// Whether this address is this computer's own, or of the kind a house's network gives (RFC 1918),
/// two computers without a box (169.254), or a private network laid over the Web's (100.64, what
/// Tailscale gives). One of the Web itself is never answered, even through a box told to let it in.
pub fn of_the_house(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local() || (v4.octets()[0] == 100 && v4.octets()[1] & 0xC0 == 64),
        IpAddr::V6(v6) => v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| of_the_house(IpAddr::V4(v4))),
    }
}

/// What a box of the house may add to the name of a computer. None of them is anybody's on the Web.
const ENDS: [&str; 5] = ["", ".local", ".lan", ".home", ".home.arpa"];

/// Whether a call names this computer: the address it reached, "localhost", or the computer's name.
/// A page of the Web can make a name of its own lead here (and then read what it is answered, as its
/// own): that name is none of these.
pub fn named(host: &str, reached: IpAddr, computer: Option<&str>) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.parse::<u16>().is_ok() => name,
        Some(_) => return false,
        None => host,
    };
    if let Ok(address) = name.parse::<Ipv4Addr>() {
        return IpAddr::V4(address) == reached || (address.is_loopback() && reached.is_loopback());
    }
    let is = |own: &str| name.eq_ignore_ascii_case(own);
    // ("localhost" leads to the computer that asks: a call that came from another names it wrongly)
    (is("localhost") && reached.is_loopback()) || computer.is_some_and(|own| ENDS.iter().any(|end| is(&format!("{own}{end}"))))
}

/// The name this computer has on the network, without what a box adds to it.
pub fn computer_name() -> Option<String> {
    let name = system_name()?;
    let name = name.split('.').next()?.to_string();
    (!name.is_empty() && !name.eq_ignore_ascii_case("localhost") && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then_some(name)
}

#[cfg(windows)]
fn system_name() -> Option<String> {
    use windows_sys::Win32::System::SystemInformation::{ComputerNamePhysicalDnsHostname, GetComputerNameExW};
    let mut name = [0u16; 256];
    let mut length = name.len() as u32;
    // SAFETY: the buffer is as long as said, and the length comes back within it
    let given = unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, name.as_mut_ptr(), &mut length) };
    (given != 0).then(|| String::from_utf16_lossy(&name[..(length as usize).min(name.len())]))
}

#[cfg(unix)]
fn system_name() -> Option<String> {
    let mut name = [0u8; 256];
    // SAFETY: the buffer is one byte longer than said, so what is written always ends in it
    let given = unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len() - 1) };
    let end = name.iter().position(|byte| *byte == 0)?;
    (given == 0).then(|| String::from_utf8_lossy(&name[..end]).into_owned())
}

// ---------------------------------------------------------------- The password

/// The password as it is compared: however its accents were typed, without the spaces around it
/// (it is kept without them).
fn print_of(password: &str) -> [u8; 32] {
    Sha256::digest(password.trim().nfc().collect::<String>().as_bytes()).into()
}

/// What a caller gave with its question.
#[derive(Debug, PartialEq)]
enum Given {
    /// Nothing, or nothing this server knows how to read: it is asked for the password. That is no
    /// wrong one: most reading applications ask without it first.
    Nothing,
    /// A password, in the ways its bytes can be read: in UTF-8, as they are asked for, or in Latin-1,
    /// as older programs write them.
    Password(String, Option<String>),
    /// What a KOReader gives in its place: its MD5 (`kosync`). Taken for its own calls alone.
    Key(String),
}

fn given(request: &Request) -> Given {
    if kosync::asked(request) {
        return kosync::key_of(request).map_or(Given::Nothing, Given::Key);
    }
    let Some(bytes) = basic(request) else { return Given::Nothing };
    // (any user name is taken: there is one library, and one password; `user` says whose name it is)
    let password = bytes.iter().position(|byte| *byte == b':').map_or(&[][..], |at| &bytes[at + 1..]);
    let latin = (!password.is_ascii()).then(|| password.iter().map(|byte| *byte as char).collect());
    Given::Password(String::from_utf8_lossy(password).into_owned(), latin)
}

/// The name and the password a caller gives, as they come: "name:password".
fn basic(request: &Request) -> Option<Vec<u8>> {
    let (scheme, said) = request.header("authorization")?.split_once(' ')?;
    scheme.eq_ignore_ascii_case("basic").then(|| base64::engine::general_purpose::STANDARD.decode(said.trim()).unwrap_or_default())
}

/// The user name a caller gives with the password; empty when there is none.
pub fn user(request: &Request) -> String {
    let bytes = basic(request).unwrap_or_default();
    let name = bytes.split(|byte| *byte == b':').next().unwrap_or_default();
    // (in Latin-1, as older programs write it, when it is no UTF-8)
    std::str::from_utf8(name).map_or_else(|_| name.iter().map(|byte| *byte as char).collect(), str::to_string)
}

/// The wrong passwords each address gave. (The wrong addresses of a Kobo are counted in another of
/// these: what opens the one says nothing of who asks for the other.)
#[derive(Default)]
pub struct Waits {
    wrong: HashMap<IpAddr, (u32, Instant)>,
    /// The addresses made to wait, the last first, and when that was.
    waited: Vec<(IpAddr, i64)>,
    /// One was since `is_news` was last asked.
    news: bool,
}

impl Waits {
    /// None when the caller gave the password; else what it is answered. An address that waits is
    /// not told whether the one it gives meanwhile is right.
    pub fn refuse(&mut self, from: IpAddr, request: &Request, password: Option<&str>, now: Instant) -> Option<Response> {
        if let Some(waits) = self.waits(from, now) {
            return Some(waits);
        }
        let given = given(request);
        let asks = || Some(Response::says(401, "This library has a password.").with("WWW-Authenticate", "Basic realm=\"Armarius\", charset=\"UTF-8\""));
        if given == Given::Nothing {
            return asks();
        }
        let is_right = |password: &str| match &given {
            Given::Nothing => false,
            Given::Password(said, latin) => [Some(said), latin.as_ref()].into_iter().flatten().any(|said| print_of(said) == print_of(password)),
            // (compared by their prints too: how long it takes says nothing of the key)
            Given::Key(said) => kosync::keys(password).iter().any(|key| print_of(key) == print_of(said)),
        };
        if self.counts(from, password.is_some_and(is_right), now) { None } else { asks() }
    }

    /// The answer to an address that has to wait.
    pub fn waits(&mut self, from: IpAddr, now: Instant) -> Option<Response> {
        self.wrong.retain(|_, (_, last)| now.duration_since(*last) < FORGOTTEN);
        let (wrong, last) = self.wrong.get(&from).copied().filter(|(wrong, _)| *wrong >= WRONG)?;
        let left = WAITS.saturating_sub(now.duration_since(last));
        if left.is_zero() {
            self.wrong.insert(from, (wrong - WRONG, last));
            return None;
        }
        Some(Response::says(429, "Too many wrong passwords: wait a minute.").with("Retry-After", (left.as_secs() + 1).to_string()))
    }

    /// Counts what an address gave: a right one forgets the wrong ones before it. Gives `right` back.
    pub fn counts(&mut self, from: IpAddr, right: bool, now: Instant) -> bool {
        if right {
            self.wrong.remove(&from);
            return true;
        }
        // (past so many addresses at once, the oldest is let go of)
        if self.wrong.len() >= REMEMBERED && !self.wrong.contains_key(&from) {
            let oldest = self.wrong.iter().min_by_key(|(_, (_, last))| *last).map(|(address, _)| *address);
            oldest.map(|address| self.wrong.remove(&address));
        }
        let wrong = self.wrong.entry(from).or_insert((0, now));
        *wrong = (wrong.0 + 1, now);
        if wrong.0 == WRONG {
            self.waited.retain(|(address, _)| *address != from);
            self.waited.insert(0, (from, crate::now_secs()));
            self.waited.truncate(SAID);
            self.news = true;
        }
        false
    }

    /// The addresses made to wait in the last day, the last first.
    pub fn waited(&mut self, now: i64) -> Vec<String> {
        self.waited.retain(|(_, at)| *at >= now - SAID_FOR);
        self.waited.iter().map(|(address, _)| address.to_string()).collect()
    }

    /// Whether an address was made to wait since this was last asked.
    pub fn is_news(&mut self) -> bool {
        std::mem::take(&mut self.news)
    }

    pub fn forget(&mut self) {
        *self = Waits::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(authorization: Option<&str>) -> Request {
        Request::with_headers(authorization.map(|value| ("authorization", value)).into_iter().collect::<Vec<_>>().as_slice())
    }

    fn basic(user: &str, password: &[u8]) -> String {
        format!("Basic {}", base64::engine::general_purpose::STANDARD.encode([user.as_bytes(), b":", password].concat()))
    }

    #[test]
    fn only_the_house_is_answered() {
        for (address, answered) in [
            ("127.0.0.1", true),
            ("192.168.1.20", true),
            ("10.1.2.3", true),
            ("172.16.0.1", true),
            ("172.32.0.1", false),
            ("169.254.7.7", true),
            ("100.64.0.1", true),
            ("100.128.0.1", false),
            ("8.8.8.8", false),
            ("0.0.0.0", false),
            ("::1", true),
            ("::ffff:192.168.1.20", true),
            ("::ffff:8.8.8.8", false),
            ("2001:db8::1", false),
        ] {
            assert_eq!(of_the_house(address.parse().unwrap()), answered, "{address}");
        }
    }

    #[test]
    fn a_call_names_this_computer() {
        let (own, here): (IpAddr, IpAddr) = ("192.168.1.20".parse().unwrap(), "127.0.0.1".parse().unwrap());
        let computer = Some("Library-PC");
        for host in ["192.168.1.20", "192.168.1.20:8380", "library-pc", "LIBRARY-PC:8380", "library-pc.local:8380", "library-pc.lan"] {
            assert!(named(host, own, computer), "{host}");
        }
        for host in ["127.0.0.1:8380", "localhost", "LocalHost:8380", "library-pc:8380"] {
            assert!(named(host, here, computer), "{host}");
        }
        for host in [
            "",
            ":8380",
            "evil.example",
            "library-pc.evil.example",
            "192.168.1.20.evil.example",
            "192.168.1.21",
            "127.0.0.1",
            "localhost",
            "localhost.evil.example",
            "192.168.1.20:port",
            "a:b:80",
            "library-pc.",
            "[::1]:8380",
            "0.0.0.0",
        ] {
            assert!(!named(host, own, computer), "{host}");
        }
        assert!(!named("library-pc", own, None) && !named(".local", own, None) && !named("evil.example:8380", here, computer));
        // (this computer has a name, and it is one a network takes)
        assert!(computer_name().is_none_or(|name| !name.contains(['.', ' '])));
    }

    #[test]
    fn ten_wrong_passwords_and_an_address_waits_a_minute() {
        let (mut waits, begun) = (Waits::default(), Instant::now());
        let (one, other): (IpAddr, IpAddr) = ("192.168.1.30".parse().unwrap(), "192.168.1.31".parse().unwrap());
        let (right, wrong) = (asked(Some(&basic("any", b"sesame"))), asked(Some(&basic("any", b"guess"))));
        let mut ask = |from, request: &Request, seconds| waits.refuse(from, request, Some("sesame"), begun + Duration::from_secs(seconds)).map(|refused| refused.status);

        // asking without a password is no wrong one, however often
        for _ in 0..30 {
            assert_eq!(ask(one, &asked(None), 0), Some(401));
        }
        // a right one forgets the wrong ones before it
        for _ in 0..9 {
            assert_eq!(ask(one, &wrong, 0), Some(401));
        }
        assert_eq!(ask(one, &right, 0), None);
        // ten: then even the right one waits, and nobody else does
        for _ in 0..10 {
            assert_eq!(ask(one, &wrong, 10), Some(401));
        }
        assert_eq!((ask(one, &wrong, 10), ask(one, &right, 69), ask(other, &right, 11)), (Some(429), Some(429), None));
        // the minute gone, it may try again, ten times
        assert_eq!(ask(one, &wrong, 71), Some(401));
        assert_eq!(ask(one, &right, 71), None);
    }

    #[test]
    fn a_password_is_read_however_its_letters_are_written() {
        let refused = |authorization: &str, password: Option<&str>| Waits::default().refuse("127.0.0.1".parse().unwrap(), &asked(Some(authorization)), password, Instant::now()).is_some();
        let key = Some("clé: d'été");
        assert!(!refused(&basic("", "clé: d'été".as_bytes()), key));
        assert!(!refused(&basic("me", "cle\u{301}: d'e\u{301}te\u{301}".as_bytes()), key), "accents typed apart");
        assert!(!refused(&basic("me", b"cl\xe9: d'\xe9t\xe9"), key), "Latin-1");
        assert!(!refused(&basic("me", b" sesame ").replacen("Basic", "bAsIc", 1), Some("sesame")));
        for wrong in [basic("sesame", b""), basic("", b"SESAME"), "Basic sesame".into(), "Basic ".into(), "Bearer sesame".into(), "sesame".into()] {
            assert!(refused(&wrong, Some("sesame")), "{wrong}");
        }
        // no password kept lets nobody in, not even with an empty one
        assert!(refused(&basic("", b""), None));
    }

    #[test]
    fn the_addresses_remembered_are_so_many() {
        let (mut waits, now) = (Waits::default(), Instant::now());
        let wrong = asked(Some(&basic("", b"guess")));
        for n in 0..(REMEMBERED as u32 + 50) {
            waits.refuse(IpAddr::V4(Ipv4Addr::from(0x0A00_0000 + n)), &wrong, Some("sesame"), now + Duration::from_millis(u64::from(n)));
        }
        assert_eq!(waits.wrong.len(), REMEMBERED);
        waits.refuse("10.9.9.9".parse().unwrap(), &wrong, Some("sesame"), now + FORGOTTEN * 2);
        assert_eq!(waits.wrong.len(), 1);
    }
}
