//! A Kobo, as its sync is known to call: one made from a folder, its settings file written, then
//! asking for what its file now leads to.

use super::*;
use crate::device::Device;
use crate::device::kobo_sync::tests::{SETTINGS, device, settings_of};
use crate::folder::card::Reading;
use serde_json::{Value, json};

const TOKEN: &str = "x-kobo-synctoken";

struct Kobo {
    device: Device,
    /// The token of its addresses.
    token: String,
    /// What its last answer was known by.
    mark: String,
}

/// An EPUB of one page.
fn epub(words: &str) -> Vec<u8> {
    crate::convert::bounds::tests::zip_of(
        &[
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", br#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="a.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#),
            ("a.opf", br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="i"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="i">x</dc:identifier><dc:title>T</dc:title><dc:language>en</dc:language></metadata><manifest><item id="p" href="p.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="p"/></spine></package>"#),
            ("p.xhtml", format!("<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>T</title></head><body><p>{words}</p></body></html>").as_bytes()),
        ],
        true,
    )
}

/// A Kobo plugged in, its sync turned on for this shelf.
fn kobo(house: &House, shelf: Option<&str>) -> Kobo {
    let reader = house.root.join("KOBOeReader");
    fs::create_dir_all(reader.join(".kobo").join("Kobo")).unwrap();
    fs::write(reader.join(".kobo").join("Kobo").join("Kobo eReader.conf"), SETTINGS).unwrap();
    let device = device(&reader);
    let library = crate::folder::read_marker(&house.library).unwrap().id;
    kobo_sync::turn_on(&house.data, &device, &house.server.for_a_reader().unwrap(), &library, shelf, 0).unwrap();
    let token = kobo_sync::all(&house.data).unwrap()[&device.key].token.clone();
    assert!(String::from_utf8_lossy(&settings_of(&device)).contains(&format!("api_endpoint=http://{}/kobo/{token}\n", house.at())));
    Kobo { device, token, mark: String::new() }
}

impl Kobo {
    /// Asks as a Kobo does: without a password, and without the port in the name it calls.
    fn ask(&self, house: &House, method: &str, address: &str, more: &str, body: &str) -> Answered {
        let answered = house.say(&format!(
            "{method} /kobo/{}{address} HTTP/1.1\r\nHost: 127.0.0.1\r\nUser-Agent: Mozilla/5.0 (Kobo Touch)\r\nx-kobo-userkey: me\r\n{more}Content-Length: {}\r\n\r\n{body}",
            self.token,
            body.len()
        ));
        assert!(!format!("{:?}{}", answered.headers, String::from_utf8_lossy(&answered.body)).contains("armarius-served-"), "{address} says a path");
        answered
    }

    fn json(&self, house: &House, method: &str, address: &str, body: &Value) -> Value {
        let answered = self.ask(house, method, address, "", &if body.is_null() { String::new() } else { body.to_string() });
        assert_eq!((answered.status, answered.header("Content-Type")), (200, "application/json; charset=utf-8"), "{method} {address}: {}", answered.text());
        serde_json::from_slice(&answered.body).unwrap()
    }

    /// One answer of the sync, and whether there is more.
    fn piece(&mut self, house: &House) -> (Vec<Value>, bool) {
        let answered = self.ask(house, "GET", "/v1/library/sync?Filter=ALL", &format!("{TOKEN}: {}\r\n", self.mark), "");
        assert_eq!(answered.status, 200, "{}", answered.text());
        self.mark = answered.header(TOKEN).to_string();
        (serde_json::from_slice(&answered.body).unwrap(), answered.header("x-kobo-sync") == "continue")
    }

    /// All that is new, a line each: "new 3", "changed 3", "read 3", "gone 3".
    fn sync(&mut self, house: &House) -> Vec<String> {
        let mut all = Vec::new();
        loop {
            let (entries, more) = self.piece(house);
            all.extend(entries.iter().map(said));
            if !more {
                return all;
            }
        }
    }
}

fn number(id: &Value) -> usize {
    id.as_str().unwrap()[24..].parse().unwrap()
}

fn said(entry: &Value) -> String {
    let (kind, of) = entry.as_object().unwrap().iter().next().unwrap();
    match kind.as_str() {
        "NewEntitlement" => format!("new {}", number(&of["BookEntitlement"]["Id"])),
        "ChangedProductMetadata" => format!("changed {}", number(&of["BookMetadata"]["EntitlementId"])),
        "ChangedReadingState" => format!("read {}", number(&of["ReadingState"]["EntitlementId"])),
        "ChangedEntitlement" if of["BookEntitlement"]["IsRemoved"] == true => format!("gone {}", number(&of["BookEntitlement"]["Id"])),
        other => panic!("{other}"),
    }
}

/// Changes a book's card as the application does: the index knows at once.
fn change(house: &House, n: usize, change: impl Fn(&mut Card)) {
    let dir = house.library.join(format!("Author {n:03}/Book"));
    let mut card = Card::read(&dir).unwrap();
    change(&mut card);
    // (a file system that tells two seconds apart sees it changed)
    std::thread::sleep(Duration::from_millis(20));
    card.write(&dir).unwrap();
    index::scan(&house.library, &house.data, |_, _| {}).unwrap();
}

fn index_of(house: &House, n: usize) -> i64 {
    index::by_card_id(&house.data, &id(n)).unwrap().unwrap().id
}

fn shelf_of(house: &House, books: &[usize]) -> String {
    let books: Vec<i64> = books.iter().map(|n| index_of(house, *n)).collect();
    shelves::create(&house.library, &house.data, "Kobo", None, &books, 0).unwrap().id
}

fn put_on(house: &House, shelf: &str, n: usize, on: bool) {
    shelves::put(&house.library, &house.data, shelf, &[index_of(house, n)], on, 0).unwrap();
}

fn says(n: usize, status: &str, percent: Value, when: &str) -> Value {
    let mut mark = json!({ "LastModified": when, "Location": { "Source": "p.xhtml", "Type": "KoboSpan", "Value": "kobo.2.1" } });
    if !percent.is_null() {
        mark["ProgressPercent"] = percent;
    }
    json!({ "ReadingStates": [{ "EntitlementId": id(n), "CurrentBookmark": mark, "Statistics": { "LastModified": when, "SpentReadingMinutes": 5 }, "StatusInfo": { "LastModified": when, "Status": status } }] })
}

#[test]
fn its_first_question_leads_every_call_here_and_nothing_to_the_shop() {
    let house = house("kobo-first", 1);
    let kobo = kobo(&house, None);
    let here = format!("http://{}", house.at());
    let answered = kobo.ask(&house, "GET", "/v1/initialization", "", "");
    assert_eq!((answered.status, answered.header("x-kobo-apitoken")), (200, "e30="));
    let all: Value = serde_json::from_slice(&answered.body).unwrap();
    let all = &all["Resources"];
    assert!(!answered.text().contains("storeapi.kobo.com") && !answered.text().contains("readingservices.kobo.com"));
    assert_eq!(all["library_sync"], format!("{here}/kobo/{}/v1/library/sync", kobo.token));
    assert_eq!(all["user_loyalty_benefits"], format!("{here}/kobo/{}/v1/user/loyalty/benefits", kobo.token));
    assert_eq!((&all["image_host"], &all["reading_services_host"]), (&json!(here), &json!(here)));
    assert_eq!(all["image_url_template"], format!("{here}/kobo/{}/cover/{{ImageId}}/{{Width}}/{{Height}}/image.jpg", kobo.token));
    assert_eq!(all["kobo_subscriptions_enabled"], "False");

    let account = kobo.json(&house, "POST", "/v1/auth/device", &json!({ "UserKey": "abc" }));
    assert!(account["UserKey"] == "abc" && account["TokenType"] == "Bearer" && account["AccessToken"].as_str().is_some_and(|word| !word.is_empty()));
    assert_eq!(kobo.json(&house, "POST", "/v1/auth/refresh", &Value::Null)["UserKey"], "");
    assert_eq!(kobo.json(&house, "GET", "/v1/user/loyalty/benefits", &Value::Null), json!({ "Benefits": {} }));
    assert_eq!(kobo.json(&house, "POST", "/v1/analytics/gettests", &Value::Null), json!({ "Result": "Success", "TestKey": "me", "Tests": {} }));
    assert_eq!(kobo.json(&house, "GET", "/v1/library/tags", &Value::Null), json!([]));
    assert_eq!(kobo.ask(&house, "POST", "/v1/library/tags", "", "{\"Name\":\"Mine\"}").status, 201);
    // what is asked and not known here is answered nothing, and ends no sync
    for (method, address) in [("GET", "/v1/deals"), ("POST", "/v1/analytics/event"), ("POST", "/v1/library/sync"), ("PUT", "/v1/library/tags/x"), ("GET", "/v2/anything/at/all")] {
        assert_eq!(kobo.json(&house, method, address, &Value::Null), json!({}), "{address}");
    }
    let today = house.server.state().today;
    assert_eq!((today.len(), today[0].what, today[0].name.as_deref()), (1, What::Kobo, Some("Kobo Clara BW")));
}

/// What real ones ask between their first question and their books, in this order, as written by those
/// whose servers they called (docs/NETWORK.md, "By the maintainer's first trial"): the software 4.38,
/// 4.46 and 6.1. They stop at the first that is refused.
const BEFORE_THE_BOOKS: [(&str, &str); 9] = [
    ("GET", "/v1/affiliate?PlatformID=00000000-0000-0000-0000-000000000390&SerialNumber=N000"),
    ("GET", "/v1/initialization"),
    ("GET", "/v1/user/profile"),
    ("GET", "/v1/user/loyalty/benefits"),
    ("GET", "/v1/products/books/subscriptions"),
    ("GET", "/v1/deals"),
    ("GET", "/v1/assets"),
    ("POST", "/v1/analytics/gettests"),
    ("POST", "/v1/user/add-device"),
];

#[test]
fn what_real_ones_ask_before_their_books_is_answered() {
    let house = house("kobo-real", 2);
    let kobo = kobo(&house, None);
    // (its maker's account comes with every call, and the mark of its maker's last sync with the first
    // one here: 4,300 letters were seen)
    let account = format!("Authorization: Bearer {}\r\nAccept-Encoding: gzip\r\nAccept-Language: fr-FR\r\n", "j".repeat(1_800));
    for (method, address) in BEFORE_THE_BOOKS {
        let answered = kobo.ask(&house, method, address, &account, if method == "POST" { "{\"UserKey\":\"abc\"}" } else { "" });
        assert_eq!((answered.status, answered.header("Content-Type")), (200, "application/json; charset=utf-8"), "{address}");
    }
    let first = kobo.ask(&house, "GET", "/v1/library/sync?Filter=ALL&DownloadUrlFilter=Generic,Android&PrioritizeRecentReads=true", &format!("{account}{TOKEN}: {}\r\n", "e".repeat(4_300)), "");
    assert_eq!((first.status, serde_json::from_slice::<Vec<Value>>(&first.body).unwrap().len()), (200, 2));
}

/// It says "failed" on its screen and nothing more: what it asked last is all there is to know why.
#[test]
fn one_that_stops_before_its_books_leaves_what_it_asked() {
    let house = house("kobo-stops", 1);
    let kobo = kobo(&house, None);
    let over = || house.server.shared.kobo_trails.lock().unwrap().over();
    let line = |asked: &str| Some(format!("a Kobo called and got no list of books in the two minutes after. It asked: {asked}"));
    // one that has its books leaves nothing, whatever it says after them
    kobo.ask(&house, "GET", "/v1/initialization", "", "");
    assert_eq!(kobo.ask(&house, "GET", "/v1/library/sync", "", "").status, 200);
    kobo.ask(&house, "GET", "/v1/deals", "", "");
    assert_eq!(over(), None);

    // neither the book, nor the token, nor the number of the reader is written
    kobo.ask(&house, "GET", "/v1/initialization?SerialNumber=N123", "", "");
    kobo.ask(&house, "GET", &format!("/v1/library/{}/state", id(0)), "", "");
    kobo.ask(&house, "POST", "/v1/user/add-device", "", "{\"UserKey\":\"abc\"}");
    assert_eq!(over(), line("v1/initialization 200, v1/library/…/state 200, POST v1/user/add-device 200"));
    assert_eq!(over(), None, "written once");

    // one that stops at the very first call, and one that brings more than is read
    kobo.ask(&house, "GET", "/v1/affiliate?PlatformID=0", "", "");
    assert_eq!(over(), line("v1/affiliate 200"));
    kobo.ask(&house, "GET", "/v1/initialization", "", "");
    assert_eq!(kobo.ask(&house, "POST", "/v1/user/add-device", "", &"a".repeat(70_000)).status, 413);
    assert_eq!(over(), line("v1/initialization 200, POST v1/user/add-device 413"));

    // a sync refused, its library being away, after more calls than a line holds: the last is there
    fs::rename(&house.library, house.root.join("away")).unwrap();
    kobo.ask(&house, "GET", "/v1/initialization", "", "");
    for _ in 0..30 {
        kobo.ask(&house, "POST", "/v1/analytics/event", "", "");
    }
    assert_eq!(kobo.ask(&house, "GET", "/v1/library/sync", "", "").status, 503);
    let long = over().unwrap();
    assert!(long.contains(" calls, then POST v1/analytics/event 200, ") && long.ends_with(", v1/library/sync 503"), "{long}");
    assert!(long.chars().count() < crate::faults::DETAIL, "{long}");
    fs::rename(house.root.join("away"), &house.library).unwrap();
}

#[test]
fn a_kobo_that_stopped_is_waited_for_then_written() {
    let house = house("kobo-waited", 1);
    let kobo = kobo(&house, None);
    house.server.shared.kobo_trails.lock().unwrap().begins = Duration::from_millis(100);
    kobo.ask(&house, "GET", "/v1/initialization", "", "");
    let written = (0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        house.server.shared.kobo_trails.lock().unwrap().was_written()
    });
    assert!(written);
}

/// Whether real ones bring it is not known: the first that does is written, and never what it says.
#[test]
fn the_word_of_its_makers_account_is_told_from_the_one_given_here() {
    let asks = |word: &str| Request::with_headers(&[("authorization", word)]);
    let mut trails = crate::served::kobo::Trails::default();
    let house = house("kobo-account", 1);
    let given = kobo(&house, None).json(&house, "POST", "/v1/auth/device", &json!({ "UserKey": "abc" }));
    assert!(!trails.brings_an_account(&Request::default()));
    assert!(!trails.brings_an_account(&asks(&format!("Bearer {}", given["AccessToken"].as_str().unwrap()))));
    assert!(trails.brings_an_account(&asks("Bearer eyJhbGciOiJub25lIn0.eyJhIjoxfQ.c2ln")));
    assert!(!trails.brings_an_account(&asks("Bearer eyJhbGciOiJub25lIn0.eyJhIjoxfQ.c2ln")), "said once");
}

/// Its maker's mark comes in a header: past what is read, the refusal is written, for nothing else
/// tells it from a Kobo that stopped by itself.
#[test]
fn a_question_that_cannot_be_read_is_written() {
    let house = house("kobo-long", 1);
    let kobo = kobo(&house, None);
    let sync = |header: &str| kobo.ask(&house, "GET", "/v1/library/sync", header, "").status;
    let written = || house.server.shared.unread.lock().unwrap().iter().copied().collect::<Vec<_>>();
    assert_eq!((sync(&format!("{TOKEN}: {}\r\n", "e".repeat(12_000))), written()), (200, vec![]));
    assert_eq!((sync(&format!("{TOKEN}: {}\r\n", "e".repeat(20_000))), written()), (431, vec![431]));
    assert_eq!((sync("Transfer-Encoding: chunked\r\n"), written()), (411, vec![411, 431]));
}

/// One never paired, or put back to its first state, asks to be before it asks for its books.
#[test]
fn one_never_paired_is_given_what_signing_in_gives() {
    let house = house("kobo-paired", 1);
    let kobo = kobo(&house, None);
    let paired = kobo.json(&house, "POST", "/v1/user/add-device", &json!({ "UserKey": "abc" }));
    assert!(paired["UserKey"] == "abc" && paired["AccessToken"].as_str().is_some_and(|word| !word.is_empty()), "{paired}");
}

#[test]
fn a_token_is_all_it_gives_and_opens_nothing_else() {
    let house = house("kobo-token", 1);
    let kobo = kobo(&house, None);
    let bare = |address: &str, more: &str| house.say(&format!("GET {address} HTTP/1.1\r\nHost: 127.0.0.1\r\n{more}\r\n"));
    // the password does not open a Kobo's calls, nor the token anything of the others
    assert_eq!(bare("/kobo/v1/library/sync", &basic(PASSWORD)).status, 401);
    assert_eq!(bare(&format!("/opds?token={}", kobo.token), "").status, 401);
    assert_eq!(bare("/opds", &basic(&kobo.token)).status, 401);
    assert_eq!(bare(&format!("/kobo/{}/v1/library/sync", &kobo.token[1..]), "").header("WWW-Authenticate"), "");
    assert_eq!(bare(&format!("/kobo/{}/../../opds", kobo.token), "").text(), "{}");
    // called by a name that is not this computer's
    assert_eq!(house.say(&format!("GET /kobo/{}/v1/library/sync HTTP/1.1\r\nHost: evil.example\r\n\r\n", kobo.token)).status, 421);
    // ten wrong ones, and it waits, the right one with it
    kobo.ask(&house, "GET", "/v1/deals", "", "");
    for n in 0..10 {
        assert_eq!(bare(&format!("/kobo/{n:032}/v1/library/sync"), "").status, 401);
    }
    assert_eq!(kobo.ask(&house, "GET", "/v1/deals", "", "").status, 429);
    house.server.shared.kobo_waits.lock().unwrap().forget();
    // turned off, it opens nothing
    kobo_sync::turn_off(&house.data, &kobo.device, 0).unwrap();
    assert_eq!(settings_of(&kobo.device), SETTINGS);
    assert_eq!(kobo.ask(&house, "GET", "/v1/deals", "", "").status, 401);
}

#[test]
fn a_shelf_is_given_in_pieces_each_known_by_its_mark() {
    let house = house("kobo-pieces", BOOKS);
    let all: Vec<usize> = (0..BOOKS).collect();
    let shelf = shelf_of(&house, &all[..110]);
    let mut kobo = kobo(&house, Some(&shelf));
    // (the first time, it may bring the mark the shop gave it)
    kobo.mark = "eyJ0eXAi.OjEsInB0".into();
    let (first, more) = kobo.piece(&house);
    assert_eq!((first.len(), more), (100, true));
    // (the window shows when it last synced)
    assert_eq!(house.synced.load(Ordering::Relaxed), 1);
    let begun = kobo.mark.clone();
    let (second, more) = kobo.piece(&house);
    assert_eq!((second.len(), more), (10, false));
    let given: HashSet<String> = first.iter().chain(&second).map(said).collect();
    assert_eq!(given, all[..110].iter().map(|n| format!("new {n}")).collect());

    // the second never came, twice: it is given again, and the first is not
    for _ in 0..2 {
        kobo.mark = begun.clone();
        let (again, more) = kobo.piece(&house);
        assert_eq!((again.iter().map(said).collect::<HashSet<_>>(), more), (second.iter().map(said).collect(), false));
    }
    assert!(kobo.sync(&house).is_empty() && kobo.sync(&house).is_empty());
    // the application begun again, it is still known what the Kobo has
    lock(&house.server.shared.kobo).forget();
    assert!(kobo.sync(&house).is_empty());
    assert!(kobo_sync::all(&house.data).unwrap()[&kobo.device.key].asked.is_some());

    // a mark nobody gave: all is said again
    kobo.mark = "ARMARIUS-0-5".into();
    assert_eq!(kobo.sync(&house).len(), 110);
    assert!(kobo.sync(&house).is_empty());
}

#[test]
fn a_book_is_told_of_with_its_series_its_cover_and_its_kepub() {
    let house = house("kobo-book", 3);
    let mut kobo = kobo(&house, None);
    let (entries, _) = kobo.piece(&house);
    let new = &entries.iter().find(|entry| said(entry) == "new 0").unwrap()["NewEntitlement"];
    let (book, right) = (&new["BookMetadata"], &new["BookEntitlement"]);
    assert_eq!((&right["Id"], &right["IsRemoved"], &right["Status"], &right["Created"]), (&json!(id(0)), &json!(false), &json!("Active"), &json!("2026-01-01T00:00:00Z")));
    assert_eq!((&book["Title"], &book["Contributors"], &book["Language"]), (&json!("Tom & \"Jerry\" <b>\u{1}'s"), &json!(["Jane Adams000"]), &json!("fr")));
    assert_eq!((&book["Series"]["Name"], &book["Series"]["Number"], &book["Series"]["NumberFloat"]), (&json!("A/B & <C>? 100%"), &json!("1.5"), &json!(1.5)));
    assert_eq!((&book["PublicationDate"], &book["Isbn"], &book["Publisher"]["Name"]), (&json!("1969-03-01T00:00:00Z"), &json!("9780441478125"), &json!("Knopf & Sons")));
    assert_eq!(book["Description"], "Bold &amp; small<br/>Two &lt;b&gt;");
    assert_eq!(kobo.json(&house, "GET", &format!("/v1/library/{}/metadata", id(0)), &Value::Null)[0], *book);
    assert_eq!(new["ReadingState"]["StatusInfo"]["Status"], "ReadyToRead");

    // its KEPUB, as the library has it, at the address told, in pieces too
    let file = &book["DownloadUrls"][0];
    let address = file["Url"].as_str().unwrap().strip_prefix(&format!("http://{}/kobo/{}", house.at(), kobo.token)).unwrap();
    assert_eq!((&file["Format"], &file["Size"], &file["DrmType"]), (&json!("KEPUB"), &json!(5_000), &json!("None")));
    let taken = kobo.ask(&house, "GET", address, "", "");
    assert_eq!((taken.status, taken.header("Content-Type")), (200, "application/epub+zip"));
    assert_eq!(taken.body, bytes(1_000));
    assert_eq!(kobo.ask(&house, "GET", address, "Range: bytes=10-19\r\n", "").body, bytes(1_000)[10..20]);

    // its cover, no larger than asked, and as it is where it is smaller
    let image = book["CoverImageId"].as_str().unwrap();
    for (size, is) in [("30/600/false", (30, 45)), ("355/530/80/True", (60, 90)), ("149/223/false", (60, 90))] {
        let picture = kobo.ask(&house, "GET", &format!("/cover/{image}/{size}/image.jpg"), "", "");
        assert_eq!((picture.status, picture.header("Content-Type")), (200, "image/jpeg"));
        let picture = image::load_from_memory(&picture.body).unwrap();
        assert_eq!((picture.width(), picture.height()), is, "{size}");
    }
    // none for a book that has none, for one that is not there, or at no size
    for address in [format!("/cover/{}-0/300/400/false/image.jpg", id(1)), "/cover/none-0/300/400/false/image.jpg".into(), format!("/cover/{image}/0/x/false/image.jpg"), "/file/none".into()] {
        assert_eq!(kobo.ask(&house, "GET", &address, "", "").status, 404, "{address}");
    }
}

#[test]
fn a_kepub_is_made_for_it_away_from_the_library() {
    let house = house("kobo-made", 2);
    let dir = house.library.join("Author 001/Book");
    fs::write(dir.join("book.epub"), epub("One sentence. And another.")).unwrap();
    let mut kobo = kobo(&house, None);
    kobo.sync(&house);
    let before: Vec<_> = fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    let card = fs::read(dir.join("book.json")).unwrap();
    let made = kobo.ask(&house, "GET", &format!("/file/{}", id(1)), "", "");
    assert_eq!(made.status, 200);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&made.body)).unwrap();
    let mut page = String::new();
    zip.by_name("p.xhtml").unwrap().read_to_string(&mut page).unwrap();
    assert!(page.contains("class=\"koboSpan\"") && page.contains("kobo.1.2"), "{page}");
    // made once, and nothing of it in the library
    assert_eq!(kobo.ask(&house, "GET", &format!("/file/{}", id(1)), "", "").body, made.body);
    assert_eq!(fs::read_dir(house.data.join("kobo-files")).unwrap().count(), 1);
    assert_eq!((fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name()).collect::<Vec<_>>(), fs::read(dir.join("book.json")).unwrap()), (before, card));
    assert_eq!(fs::read_dir(house.data.join("convert-work")).unwrap().count(), 0);

    // the file changed, it is made again; one that cannot be made is given as it is
    fs::write(dir.join("book.epub"), epub("Another book altogether.")).unwrap();
    assert_ne!(kobo.ask(&house, "GET", &format!("/file/{}", id(1)), "", "").body, made.body);
    fs::write(dir.join("book.epub"), bytes(1)).unwrap();
    assert_eq!(kobo.ask(&house, "GET", &format!("/file/{}", id(1)), "", "").body, bytes(1));
}

#[test]
fn what_changed_is_told_and_what_left_the_shelf_is_gone() {
    let house = house("kobo-changed", 6);
    let shelf = shelf_of(&house, &[0, 1, 2, 3]);
    let mut kobo = kobo(&house, Some(&shelf));
    assert_eq!(kobo.sync(&house).len(), 4);

    // what a Kobo shows changed; what it does not
    change(&house, 1, |card| card.title = "Another title".into());
    change(&house, 2, |card| card.rating = Some(4.0));
    assert_eq!(kobo.sync(&house), ["changed 1"]);
    // a new cover is one of another name
    let image = |kobo: &Kobo| kobo.json(&house, "GET", &format!("/v1/library/{}/metadata", id(2)), &Value::Null)[0]["CoverImageId"].clone();
    let before = image(&kobo);
    fs::write(house.library.join("Author 002/Book").join(COVER_FILE), picture()).unwrap();
    index::scan(&house.library, &house.data, |_, _| {}).unwrap();
    assert_eq!(kobo.sync(&house), ["changed 2"]);
    assert_ne!(image(&kobo), before);

    // read elsewhere; begun elsewhere, it is left to the Kobo
    let reading = |status: &str| Some(Reading { status: status.into(), percent: Some(30), date: Some("2026-12-01T10:00:00Z".into()), source: None });
    change(&house, 3, |card| card.reading = reading("read"));
    change(&house, 1, |card| card.reading = reading("reading"));
    assert_eq!(kobo.sync(&house), ["read 3"]);

    // off the shelf, on it, and gone from the library
    put_on(&house, &shelf, 0, false);
    put_on(&house, &shelf, 4, true);
    fs::rename(house.library.join("Author 001"), house.root.join("away")).unwrap();
    index::scan(&house.library, &house.data, |_, _| {}).unwrap();
    assert_eq!(kobo.sync(&house), ["gone 0", "gone 1", "new 4"]);
    // what is not on the shelf is not given, nor said to be there
    assert_eq!(kobo.ask(&house, "GET", &format!("/file/{}", id(5)), "", "").status, 404);
    assert_eq!(kobo.json(&house, "GET", &format!("/v1/library/{}/metadata", id(5)), &Value::Null), json!({}));

    // another shelf, then the whole library, without the reader
    let other = shelf_of(&house, &[5]);
    assert!(kobo_sync::set_shelf(&house.data, &kobo.device.key, Some(&other)).unwrap());
    assert_eq!(kobo.sync(&house), ["gone 2", "gone 3", "gone 4", "new 5"]);
    kobo_sync::set_shelf(&house.data, &kobo.device.key, None).unwrap();
    assert_eq!(kobo.sync(&house), ["new 0", "new 2", "new 3", "new 4"]);
}

/// Nothing is taken off a Kobo because something could not be read.
#[test]
fn a_shelf_or_a_library_that_is_not_there_takes_nothing_away() {
    let house = house("kobo-away", 3);
    let shelf = shelf_of(&house, &[0, 1]);
    let mut kobo = kobo(&house, Some(&shelf));
    assert_eq!(kobo.sync(&house).len(), 2);
    // the shelf removed
    fs::remove_file(house.library.join(format!(".armarius/shelves/{shelf}.json"))).unwrap();
    assert!(kobo.sync(&house).is_empty());
    // the library's disk unplugged
    let away = house.root.join("away");
    fs::rename(&house.library, &away).unwrap();
    assert_eq!(kobo.ask(&house, "GET", "/v1/library/sync", "", "").status, 503);
    fs::rename(&away, &house.library).unwrap();
    // another library open: this Kobo is not its own
    let marker = house.library.join(crate::folder::MARKER_FILE);
    let was = fs::read_to_string(&marker).unwrap();
    let known = crate::folder::read_marker(&house.library).unwrap().id;
    fs::write(&marker, was.replace(&known, "another")).unwrap();
    assert_eq!(kobo.ask(&house, "GET", "/v1/library/sync", "", "").status, 503);
    assert_eq!(kobo.ask(&house, "GET", &format!("/file/{}", id(0)), "", "").status, 503);
    fs::write(&marker, was).unwrap();
    assert!(kobo.sync(&house).is_empty());
    // what was given cannot be read: it is not written over
    lock(&house.server.shared.kobo).forget();
    let given = fs::read_dir(house.data.join("kobo-given")).unwrap().next().unwrap().unwrap().path();
    fs::remove_file(&given).unwrap();
    fs::create_dir(&given).unwrap();
    assert_eq!(kobo.ask(&house, "GET", "/v1/library/sync", "", "").status, 500);
}

#[test]
fn a_library_opened_again_and_not_read_yet_takes_nothing_away() {
    let house = house("kobo-again", 3);
    let shelf = shelf_of(&house, &[0, 1]);
    for shelf in [None, Some(shelf.as_str())] {
        let mut kobo = kobo(&house, shelf);
        let given = kobo.sync(&house).len();
        kobo.ask(&house, "DELETE", &format!("/v1/library/{}", id(0)), "", "");
        // another library was open: the index is still its own, this one's folder chosen again
        let (other, theirs, _) = made("kobo-again-other", 1);
        fs::write(theirs.join("Author 000/Book/book.json"), fs::read_to_string(theirs.join("Author 000/Book/book.json")).unwrap().replace(&id(0), &id(9))).unwrap();
        index::scan(&theirs, &house.data, |_, _| {}).unwrap();
        assert_eq!(index::seen(&house.data, None).unwrap().len(), 1);
        for address in ["/v1/library/sync".to_string(), format!("/file/{}", id(1)), format!("/v1/library/{}/state", id(1))] {
            assert_eq!(kobo.ask(&house, "GET", &address, &format!("{TOKEN}: {}\r\n", kobo.mark), "").status, 503, "{address}");
        }
        index::scan(&house.library, &house.data, |_, _| {}).unwrap();
        assert!(kobo.sync(&house).is_empty(), "{given} books given");
        kobo_sync::turn_off(&house.data, &kobo.device, 0).unwrap();
        let _ = fs::remove_dir_all(other);
    }
}

#[test]
fn a_card_that_cannot_be_read_for_a_moment_takes_nothing_away() {
    let house = house("kobo-unreadable", 4);
    let shelf = shelf_of(&house, &[0, 1, 2]);
    let mut kobo = kobo(&house, Some(&shelf));
    assert_eq!(kobo.sync(&house).len(), 3);
    kobo.sync(&house);
    kobo.ask(&house, "DELETE", &format!("/v1/library/{}", id(2)), "", "");
    // half written by a sync tool while the library is read
    let read_with = |n: usize, bytes: &[u8]| {
        let card = house.library.join(format!("Author {n:03}/Book/book.json"));
        let was = fs::read(&card).unwrap();
        fs::write(&card, bytes).unwrap();
        index::scan(&house.library, &house.data, |_, _| {}).unwrap();
        was
    };
    let cards = [read_with(0, b"{"), read_with(2, b"{")];
    assert_eq!(index::seen(&house.data, None).unwrap().len(), 2);
    assert!(kobo.sync(&house).is_empty());
    // whole again, it is as it was, and the one taken off there is not given again
    read_with(0, &cards[0]);
    read_with(2, &cards[1]);
    assert_eq!(index::seen(&house.data, None).unwrap().len(), 4);
    assert!(kobo.sync(&house).is_empty());
    // its folder renamed, then removed: gone
    let (before, after) = (house.library.join("Author 000/Book"), house.library.join("Author 000/Another"));
    fs::rename(&before, &after).unwrap();
    index::scan(&house.library, &house.data, |_, _| {}).unwrap();
    assert!(kobo.sync(&house).is_empty());
    // (renamed again since the last sync)
    let (before, after) = (after, house.library.join("Author 000/Again"));
    fs::rename(&before, &after).unwrap();
    let card = fs::read(after.join("book.json")).unwrap();
    fs::write(after.join("book.json"), "{").unwrap();
    index::scan(&house.library, &house.data, |_, _| {}).unwrap();
    assert!(kobo.sync(&house).is_empty());
    fs::write(after.join("book.json"), card).unwrap();
    fs::remove_dir_all(&after).unwrap();
    index::scan(&house.library, &house.data, |_, _| {}).unwrap();
    assert_eq!(kobo.sync(&house), ["gone 0"]);
}

#[test]
fn a_book_finished_leaves_the_shelf_of_those_to_read() {
    let house = house("kobo-to-read", 2);
    shelves::put(&house.library, &house.data, "to-read", &[index_of(&house, 0), index_of(&house, 1)], true, 0).unwrap();
    let mut kobo = kobo(&house, Some("to-read"));
    assert_eq!(kobo.sync(&house).len(), 2);
    kobo.json(&house, "PUT", &format!("/v1/library/{}/state", id(0)), &says(0, "Finished", json!(0), "2026-12-22T10:00:00Z"));
    // (the window says so before this shelf is chosen: `koboSync.leaves`)
    assert_eq!(kobo.sync(&house), ["gone 0"]);
}

#[test]
fn an_older_part_read_does_not_take_the_place_of_a_newer_one() {
    let house = house("kobo-older", 2);
    let mut kobo = kobo(&house, None);
    kobo.sync(&house);
    let said = |percent: i32, day: u8| kobo.json(&house, "PUT", &format!("/v1/library/{}/state", id(1)), &says(1, "Reading", json!(percent), &format!("2026-12-{day}T10:00:00Z")));
    let part = || card_of(&house, 1).reading.and_then(|reading| reading.percent);
    change(&house, 1, |card| card.reading = Some(Reading { status: "reading".into(), percent: Some(60), date: Some("2026-12-21T10:00:00Z".into()), source: Some("KOReader".into()) }));
    said(42, 20);
    assert_eq!(part(), Some(60));
    // opened at its first page, it was not begun again
    said(0, 22);
    assert_eq!(part(), Some(60));
    said(42, 22);
    assert_eq!(part(), Some(42));
    // marked not read here, since
    change(&house, 1, |card| {
        card.reading = None;
        card.changed.insert("reading".into(), "2026-12-24T10:00:00Z".into());
    });
    said(42, 23);
    assert_eq!(part(), None);
    said(43, 25);
    assert_eq!(part(), Some(43));
    // so is a book it finished before it was marked not read here; finished later, it is read
    change(&house, 1, |card| {
        card.reading = None;
        card.changed.insert("reading".into(), "2026-12-27T10:00:00Z".into());
    });
    let finished = |day: u8| kobo.json(&house, "PUT", &format!("/v1/library/{}/state", id(1)), &says(1, "Finished", json!(0), &format!("2026-12-{day}T10:00:00Z")));
    finished(26);
    assert_eq!(card_of(&house, 1).reading, None);
    finished(28);
    assert_eq!(card_of(&house, 1).reading.unwrap().status, "read");
}

#[test]
fn what_it_read_is_on_the_card_and_given_back() {
    let house = house("kobo-read", 3);
    let mut kobo = kobo(&house, None);
    kobo.sync(&house);
    let state = |n: usize| format!("/v1/library/{}/state", id(n));
    let of = |kobo: &Kobo, n: usize| kobo.json(&house, "GET", &state(n), &Value::Null)[0].clone();

    // not opened: nothing is written
    kobo.json(&house, "PUT", &state(1), &says(1, "ReadyToRead", json!(0), "2026-12-20T10:00:00Z"));
    assert_eq!(card_of(&house, 1).reading, None);

    let done = kobo.json(&house, "PUT", &state(1), &says(1, "Reading", json!(42), "2026-12-20T10:00:00Z"));
    assert_eq!((&done["RequestResult"], &done["UpdateResults"][0]["EntitlementId"], &done["UpdateResults"][0]["StatusInfoResult"]["Result"]), (&json!("Success"), &json!(id(1)), &json!("Success")));
    let reading = card_of(&house, 1).reading.unwrap();
    assert_eq!((reading.status.as_str(), reading.percent, reading.date.as_deref(), reading.source.as_deref()), ("reading", Some(42), Some("2026-12-20T10:00:00Z"), Some("Kobo Clara BW")));
    assert_eq!(*lock(&house.written), [index_of(&house, 1)]);
    // its place is given back in its own words, of its own day
    let said = of(&kobo, 1);
    assert_eq!((&said["StatusInfo"]["Status"], &said["LastModified"]), (&json!("Reading"), &json!("2026-12-20T10:00:00Z")));
    assert_eq!(said["CurrentBookmark"], json!({ "LastModified": "2026-12-20T10:00:00Z", "ProgressPercent": 42, "Location": { "Source": "p.xhtml", "Type": "KoboSpan", "Value": "kobo.2.1" } }));
    // read further elsewhere, the place is no longer the one to give
    change(&house, 1, |card| card.reading = Some(Reading { status: "reading".into(), percent: Some(60), date: Some("2026-12-21T10:00:00Z".into()), source: Some("KOReader".into()) }));
    assert_eq!(of(&kobo, 1)["CurrentBookmark"], json!({ "LastModified": "2026-12-21T10:00:00Z", "ProgressPercent": 60 }));

    // a part that is none, a day to come, no part said
    kobo.json(&house, "PUT", &state(2), &says(2, "Reading", json!(250), "2099-01-01T00:00:00Z"));
    let reading = card_of(&house, 2).reading.unwrap();
    assert!(reading.percent.is_none() && reading.date.unwrap().as_str() < "2099");
    kobo.json(&house, "PUT", &state(0), &says(0, "Reading", json!(10.4), "2026-12-20T10:00:00Z"));
    kobo.json(&house, "PUT", &state(0), &says(0, "Reading", Value::Null, "2026-12-20T11:00:00Z"));
    assert_eq!(card_of(&house, 0).reading.unwrap().percent, Some(10));

    // finished: its place is the first page's again; it is not told of what it said
    kobo.json(&house, "PUT", &state(1), &says(1, "Finished", json!(0), "2026-12-22T10:00:00Z"));
    let card = card_of(&house, 1);
    assert_eq!((card.reading.unwrap().status.as_str(), card.finished), ("read", vec!["2026-12-22".to_string()]));
    assert_eq!(of(&kobo, 1)["StatusInfo"]["Status"], "Finished");
    assert!(kobo.sync(&house).is_empty());

    // a book of its maker's, and what says nothing
    assert_eq!(kobo.json(&house, "PUT", "/v1/library/shop-book/state", &says(1, "Reading", json!(5), "2026-12-20T10:00:00Z"))["RequestResult"], "Success");
    assert_eq!(kobo.ask(&house, "PUT", &state(1), "", "nothing").status, 400);
}

#[test]
fn a_book_taken_off_there_stays_in_the_library_and_is_not_given_again() {
    let house = house("kobo-off", 2);
    let shelf = shelf_of(&house, &[0, 1]);
    let mut kobo = kobo(&house, Some(&shelf));
    kobo.sync(&house);
    kobo.sync(&house);
    assert_eq!(kobo.ask(&house, "DELETE", &format!("/v1/library/{}", id(0)), "", "").status, 204);
    assert!(kobo.sync(&house).is_empty());
    assert!(house.library.join("Author 000/Book/book.epub").is_file());
    // off the shelf and on it again, it is wanted
    put_on(&house, &shelf, 0, false);
    assert!(kobo.sync(&house).is_empty());
    put_on(&house, &shelf, 0, true);
    assert_eq!(kobo.sync(&house), ["new 0"]);
    // so it is when the sync is turned off and on
    kobo.ask(&house, "DELETE", &format!("/v1/library/{}", id(0)), "", "");
    let library = crate::folder::read_marker(&house.library).unwrap().id;
    kobo_sync::turn_off(&house.data, &kobo.device, 0).unwrap();
    kobo_sync::turn_on(&house.data, &kobo.device, &house.server.for_a_reader().unwrap(), &library, Some(&shelf), 0).unwrap();
    let token = kobo_sync::all(&house.data).unwrap()[&kobo.device.key].token.clone();
    assert_ne!(token, kobo.token);
    kobo.token = token;
    assert_eq!(kobo.sync(&house), ["new 0", "new 1"]);
}

/// "None" would erase the highlights a Kobo holds: it is told nothing changed, and only while one
/// syncs.
#[test]
fn its_highlights_are_never_said_to_be_none() {
    let house = house("kobo-highlights", 1);
    let bare = |method: &str, address: &str| house.say(&format!("{method} {address} HTTP/1.1\r\nHost: 127.0.0.1\r\nIf-None-Match: W/\"0\"\r\nContent-Length: 2\r\n\r\n[]"));
    let address = format!("/api/v3/content/{}/annotations", id(0));
    assert_eq!(bare("GET", &address).status, 401);
    let kobo = kobo(&house, None);
    for address in [address.clone(), "/api/v3/content/a-book-of-the-shop/annotations".into()] {
        let answered = bare("GET", &address);
        assert_eq!((answered.status, answered.header("ETag"), answered.body.len()), (304, "W/\"0\"", 0));
    }
    assert_eq!(bare("POST", "/api/v3/content/checkforchanges").text(), "[]");
    kobo.ask(&house, "GET", "/v1/initialization", "", "");
    assert_eq!((bare("PATCH", &address).status, bare("PATCH", "/api/v3/content/a-book-of-the-shop/annotations").status), (204, 503));
    assert_eq!(bare("GET", "/api/UserStorage/Metadata").text(), r#"{"continuationToken":null,"metadata":[]}"#);
    assert_eq!(bare("GET", "/api/anything").status, 401);
    kobo_sync::turn_off(&house.data, &kobo.device, 0).unwrap();
    assert_eq!(bare("GET", &address).status, 401);
}

/// Adds a person to the library; their identity.
fn person(house: &House, name: &str) -> String {
    crate::folder::people::add(&house.library, name, 0).unwrap().pop().unwrap().id
}

#[test]
fn a_kobo_is_told_of_its_owners_reading_and_says_theirs() {
    use crate::device::shelf;
    use crate::folder::marks;
    use crate::folder::people;
    let house = house("kobo-person", 3);
    let mut kobo = kobo(&house, None);
    change(&house, 0, |card| card.reading = Some(Reading { status: "read".into(), ..Default::default() }));
    shelf::remember(&house.library, &house.data, &kobo.device, &[], 0).unwrap();
    let (zoe, lea) = (person(&house, "Zoé"), person(&house, "Léa"));
    let state = |n: usize| format!("/v1/library/{}/state", id(n));
    let status = |kobo: &Kobo, n: usize| kobo.json(&house, "GET", &state(n), &Value::Null)[0]["StatusInfo"]["Status"].clone();
    // nobody said whose it is: it has its books, and is told nothing of what the first person read. That
    // it finished one is not taken, for it would not say it again; how far it is in one is
    assert_eq!(kobo.sync(&house).len(), 3);
    assert_eq!((status(&kobo, 0), kobo.finishes(&house, 1), card_of(&house, 1).reading), (json!("ReadyToRead"), 500, None));
    let part = says(1, "Reading", json!(42), "2026-12-21T10:00:00Z").to_string();
    assert_eq!((kobo.ask(&house, "PUT", &state(1), "", &part).status, card_of(&house, 1).reading), (200, None));
    // given to the first, it is as before there were others
    shelf::set_person(&house.library, &kobo.device.key, Some(people::FIRST)).unwrap();
    assert_eq!(kobo.sync(&house), ["read 0"]);
    assert_eq!((status(&kobo, 0), status(&kobo, 1)), (json!("Finished"), json!("ReadyToRead")));

    shelf::set_person(&house.library, &kobo.device.key, Some(&zoe)).unwrap();
    assert_eq!(shelf::known(&house.library, &house.data)[0].person.as_deref(), Some(zoe.as_str()));
    assert_eq!(shelf::set_person(&house.library, &kobo.device.key, Some("nobody")).unwrap_err().code, "personMissing");
    assert_eq!(status(&kobo, 0), "ReadyToRead");
    let before = card_of(&house, 1);
    kobo.json(&house, "PUT", &state(1), &says(1, "Finished", json!(0), "2026-12-22T10:00:00Z"));
    assert_eq!(card_of(&house, 1), before, "nothing on the card");
    let hers = |n: usize| people::marks_of(&house.library, &zoe).unwrap().card(&id(n));
    assert_eq!((hers(1).reading.unwrap().status.as_str(), hers(1).finished), ("read", vec!["2026-12-22".to_string()]));
    assert_eq!((status(&kobo, 1), index::load(&house.data).unwrap().iter().filter(|book| book.read.is_some()).count()), (json!("Finished"), 1));
    // (it is not told of what it said, nor of a card that did not change)
    assert!(kobo.sync(&house).is_empty());

    // she reads another at the window: it is told, though no card changed
    crate::folder::card::write_json(&house.data.join("settings.json"), &json!({ "person": zoe })).unwrap();
    people::follow(&house.library, &house.data).unwrap();
    let _ = marks::set_read(&house.library, &house.data, index_of(&house, 2), true, None, crate::now_secs(), &mut Vec::new()).unwrap();
    assert_eq!(kobo.sync(&house), ["read 2"]);
    assert!(kobo.sync(&house).is_empty());

    // given to the first again, it is told of what they read: of hers alone, for a while, it was not
    change(&house, 1, |card| card.reading = Some(Reading { status: "read".into(), ..Default::default() }));
    assert!(kobo.sync(&house).is_empty(), "it knows that this one is read");
    shelf::set_person(&house.library, &kobo.device.key, Some(people::FIRST)).unwrap();
    assert_eq!(kobo.sync(&house), ["read 0"]);
    assert!(kobo.sync(&house).is_empty());

    // of someone who left, it says nothing of anyone, and keeps its books
    shelf::set_person(&house.library, &kobo.device.key, Some(&lea)).unwrap();
    people::remove(&house.library, &lea, 0).unwrap();
    let before = (0..3).map(|n| (card_of(&house, n), hers(n))).collect::<Vec<_>>();
    kobo.json(&house, "PUT", &state(0), &says(0, "Reading", json!(42), "2026-12-23T10:00:00Z"));
    assert_eq!((0..3).map(|n| (card_of(&house, n), hers(n))).collect::<Vec<_>>(), before);
}

/// The list of people, the reader's record or her marks not there for a moment: her Kobo loses no
/// book, says nothing on the first person's cards, and is not told again of what it knows.
#[test]
fn a_kobo_whose_owner_is_not_known_for_a_moment_keeps_its_books() {
    use crate::device::shelf;
    use crate::folder::{marks, people};
    let house = house("kobo-moment", 4);
    let zoe = person(&house, "Zoé");
    crate::folder::card::write_json(&house.data.join("settings.json"), &json!({ "person": zoe })).unwrap();
    people::follow(&house.library, &house.data).unwrap();
    let now = crate::now_secs();
    for n in [0, 1] {
        marks::set_read(&house.library, &house.data, index_of(&house, n), true, None, now, &mut Vec::new()).unwrap();
    }
    let read = shelves::Search { query: "read:yes".into(), ..Default::default() };
    let smart = shelves::create(&house.library, &house.data, "Hers", Some(read), &[], now).unwrap().id;
    let own = shelves::at_window(&house.library, &house.data, shelves::TO_READ).unwrap();
    shelves::put(&house.library, &house.data, &own, &[index_of(&house, 2)], true, now).unwrap();
    let aside = house.root.join("aside");
    for (shelf, holds) in [(Some(smart.as_str()), 2), (Some(shelves::TO_READ), 1), (None, 4)] {
        let mut kobo = kobo(&house, shelf);
        shelf::remember(&house.library, &house.data, &kobo.device, &[], 0).unwrap();
        shelf::set_person(&house.library, &kobo.device.key, Some(&zoe)).unwrap();
        assert_eq!(kobo.sync(&house).iter().filter(|line| line.starts_with("new")).count(), holds, "{shelf:?}");
        assert!(kobo.sync(&house).is_empty());
        let mut records = fs::read_dir(house.library.join(shelf::READERS_DIR)).unwrap().map(|entry| entry.unwrap().path());
        let record = records.find(|path| fs::read_to_string(path).unwrap().contains(&kobo.device.key)).unwrap();
        for away in [house.library.join(".armarius/people.json"), house.library.join(people::PEOPLE_DIR), record] {
            let cards = (0..4).map(|n| card_of(&house, n)).collect::<Vec<_>>();
            fs::rename(&away, &aside).unwrap();
            // (it may be refused, and asks again; it is never told that a book is gone)
            let answer = kobo.ask(&house, "GET", "/v1/library/sync?Filter=ALL", &format!("{TOKEN}: {}\r\n", kobo.mark), "");
            if answer.status == 200 {
                assert_eq!(answer.text(), "[]", "{shelf:?} {}", away.display());
                kobo.mark = answer.header(TOKEN).to_string();
            }
            kobo.ask(&house, "PUT", &format!("/v1/library/{}/state", id(2)), "", &says(2, "Finished", json!(0), "2026-12-22T10:00:00Z").to_string());
            assert_eq!((0..4).map(|n| card_of(&house, n)).collect::<Vec<_>>(), cards);
            fs::rename(&aside, &away).unwrap();
            assert!(kobo.sync(&house).is_empty(), "{shelf:?} {}", away.display());
        }
        kobo_sync::turn_off(&house.data, &kobo.device, 0).unwrap();
    }
}

/// Four books, two of them read by Zoé, who is at the window; her identity, and a shelf by what is read.
fn read_by_zoe(name: &str) -> (House, String, String) {
    use crate::folder::{marks, people};
    let house = house(name, 4);
    let zoe = person(&house, "Zoé");
    crate::folder::card::write_json(&house.data.join("settings.json"), &json!({ "person": zoe })).unwrap();
    people::follow(&house.library, &house.data).unwrap();
    for n in [0, 1] {
        marks::set_read(&house.library, &house.data, index_of(&house, n), true, None, crate::now_secs(), &mut Vec::new()).unwrap();
    }
    let read = shelves::Search { query: "read:yes".into(), ..Default::default() };
    let smart = shelves::create(&house.library, &house.data, "Hers", Some(read), &[], crate::now_secs()).unwrap().id;
    (house, zoe, smart)
}

/// A Kobo of hers, which holds her shelf; `named`: its record has her first name alone, as an earlier
/// Armarius leaves it when it sees this reader.
fn hers(house: &House, zoe: &str, shelf: Option<&str>, named: bool) -> (Kobo, PathBuf) {
    use crate::device::shelf;
    let mut kobo = kobo(house, shelf);
    shelf::remember(&house.library, &house.data, &kobo.device, &[], 0).unwrap();
    shelf::set_person(&house.library, &kobo.device.key, Some(zoe)).unwrap();
    assert!(!kobo.sync(house).is_empty() && kobo.sync(house).is_empty());
    let record = fs::read_dir(house.library.join(shelf::READERS_DIR)).unwrap().next().unwrap().unwrap().path();
    if named {
        let mut said: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
        said.as_object_mut().unwrap().remove("person");
        fs::write(&record, said.to_string()).unwrap();
    }
    (kobo, record)
}

impl Kobo {
    /// The status of the answer to what it says of this book.
    fn finishes(&self, house: &House, n: usize) -> u16 {
        self.ask(house, "PUT", &format!("/v1/library/{}/state", id(n)), "", &says(n, "Finished", json!(0), "2026-12-22T10:00:00Z").to_string()).status
    }

    /// Asks what is new: refused or not, it is told of nothing.
    fn is_told_nothing(&mut self, house: &House, when: &str) {
        let answer = self.ask(house, "GET", "/v1/library/sync?Filter=ALL", &format!("{TOKEN}: {}\r\n", self.mark), "");
        if answer.status == 200 {
            assert_eq!(answer.text(), "[]", "{when}");
            self.mark = answer.header(TOKEN).to_string();
        }
    }
}

/// The list of people there is another computer's, which does not know her: her Kobo is not the first
/// person's for that, by her identity nor by her first name.
#[test]
fn a_list_that_does_not_name_her_takes_no_book_off_her_kobo() {
    let theirs = [
        r#"{"version":1,"people":[{"id":"0123456789abcdef","name":"Léa","changed":"","gone":false,"marks":false}]}"#,
        r#"{"version":1,"people":[{"id":"first","name":"Max","changed":"","gone":false}]}"#,
    ];
    for (n, (named, list)) in [(false, theirs[0]), (true, theirs[0]), (false, theirs[1]), (true, theirs[1])].into_iter().enumerate() {
        let (house, zoe, smart) = read_by_zoe(&format!("kobo-other-list-{n}"));
        let (mut kobo, _) = hers(&house, &zoe, Some(&smart), named);
        let cards = (0..4).map(|n| card_of(&house, n)).collect::<Vec<_>>();
        let file = house.library.join(".armarius/people.json");
        let was = fs::read(&file).unwrap();
        fs::write(&file, list).unwrap();
        crate::folder::people::opened_again(&house.library);
        kobo.is_told_nothing(&house, list);
        assert_ne!(kobo.finishes(&house, 0), 200, "it says it again later");
        assert_eq!((0..4).map(|n| card_of(&house, n)).collect::<Vec<_>>(), cards, "{named} {list}");
        fs::write(&file, was).unwrap();
        kobo.is_told_nothing(&house, "the list is back");
    }
}

/// The list is begun again while her marks are away too: they are awaited, and are not nothing said.
#[test]
fn a_list_begun_again_without_her_marks_takes_no_book_off_her_kobo() {
    use crate::folder::people;
    let (house, zoe, smart) = read_by_zoe("kobo-begun-again");
    let (mut kobo, _) = hers(&house, &zoe, Some(&smart), false);
    let (marks, aside) = (house.library.join(people::PEOPLE_DIR).join(&zoe).join("marks.json"), house.root.join("aside"));
    fs::remove_file(house.library.join(".armarius/people.json")).unwrap();
    fs::rename(&marks, &aside).unwrap();
    people::opened_again(&house.library);
    kobo.is_told_nothing(&house, "both away");
    people::begin_again(&house.library, true, crate::now_secs()).unwrap();
    people::opened_again(&house.library);
    kobo.is_told_nothing(&house, "the list is there again, her marks are not");
    assert_eq!(people::marks_of(&house.library, &zoe).unwrap_err().code, "peopleUnreadable");
    fs::rename(&aside, &marks).unwrap();
    kobo.is_told_nothing(&house, "her marks are back");
}

/// The list and the library's marker are both another computer's, which had not heard of her when it
/// wrote them: whatever else is there that names her, her Kobo is not the first person's for that.
#[test]
fn what_another_computer_wrote_before_it_knew_her_takes_no_book_off_her_kobo() {
    use crate::device::shelf;
    use crate::folder::people;
    // what else is away: nothing; her folder; her folder and the list, not come yet
    for (n, (folder_away, list_away)) in [(false, false), (true, false), (true, true)].into_iter().enumerate() {
        for shelf_too in [true, false] {
            let when = format!("folder away: {folder_away}, list away: {list_away}, a shelf: {shelf_too}");
            let (house, zoe, smart) = read_by_zoe(&format!("kobo-not-heard-{n}-{shelf_too}"));
            let (mut kobo, _) = hers(&house, &zoe, shelf_too.then_some(smart.as_str()), false);
            let cards = (0..4).map(|n| card_of(&house, n)).collect::<Vec<_>>();
            let [list, marker, folder] = [".armarius/people.json", "armarius.json", people::PEOPLE_DIR].map(|at| house.library.join(at));
            let was = [&list, &marker].map(|at| fs::read(at).unwrap());
            fs::write(&list, r#"{"version":1,"people":[{"id":"first","name":"Max","changed":"","gone":false}]}"#).unwrap();
            let mut said: Value = serde_json::from_slice(&was[1]).unwrap();
            said.as_object_mut().unwrap().remove("people").unwrap();
            fs::write(&marker, said.to_string()).unwrap();
            if folder_away {
                fs::rename(&folder, house.root.join("aside")).unwrap();
            }
            if list_away {
                fs::remove_file(&list).unwrap();
            }
            people::opened_again(&house.library);
            assert!(!matches!(shelf::owner_now(&house.library, &kobo.device.key), Ok(Some(people::Whose::First))), "{when}");
            kobo.is_told_nothing(&house, &when);
            assert_ne!(kobo.finishes(&house, 2), 200, "{when}");
            assert_eq!((0..4).map(|n| card_of(&house, n)).collect::<Vec<_>>(), cards, "{when}");
            // all of it comes: she has her books, and what is said is hers
            if folder_away {
                fs::rename(house.root.join("aside"), &folder).unwrap();
            }
            fs::write(&list, &was[0]).unwrap();
            kobo.is_told_nothing(&house, &when);
            assert_eq!((kobo.finishes(&house, 2), card_of(&house, 2).reading), (200, None), "{when}");
            // (a book it was not given says nothing)
            assert_eq!(people::marks_of(&house.library, &zoe).unwrap().card(&id(2)).reading.is_some(), !shelf_too, "{when}");
        }
    }
}

/// Everything that says there are people, away when Armarius is opened: the library itself says it.
#[test]
fn people_all_away_when_armarius_opens_are_not_a_library_of_one() {
    use crate::folder::{marks, people};
    for named in [false, true] {
        let (house, zoe, smart) = read_by_zoe(&format!("kobo-all-away-{named}"));
        let (mut kobo, _) = hers(&house, &zoe, Some(&smart), named);
        let cards = (0..4).map(|n| card_of(&house, n)).collect::<Vec<_>>();
        let places = [house.library.join(".armarius/people.json"), house.library.join(people::PEOPLE_DIR)];
        for (n, place) in places.iter().enumerate() {
            fs::rename(place, house.root.join(format!("aside-{n}"))).unwrap();
        }
        people::opened_again(&house.library);
        kobo.is_told_nothing(&house, "all away");
        assert_ne!(kobo.finishes(&house, 0), 200);
        assert_eq!(people::follow(&house.library, &house.data).unwrap_err().code, "peopleUnreadable");
        let stars = marks::rate(&house.library, &house.data, index_of(&house, 2), Some(5.0), 0, &mut Vec::new());
        assert_eq!(stars.unwrap_err().code, "peopleUnreadable");
        assert_eq!(people::add(&house.library, "Léa", 0).unwrap_err().code, "peopleUnreadable");
        assert_eq!((0..4).map(|n| card_of(&house, n)).collect::<Vec<_>>(), cards);
        assert!(!places[0].exists() && !places[1].exists(), "nothing is begun again");
        for (n, place) in places.iter().enumerate() {
            fs::rename(house.root.join(format!("aside-{n}")), place).unwrap();
        }
        kobo.is_told_nothing(&house, "all back");
    }
}

/// What a Kobo says while whose it is cannot be known is not answered as if it were taken.
#[test]
fn a_book_said_finished_while_the_people_are_away_is_said_again() {
    use crate::folder::people;
    let (house, zoe, _) = read_by_zoe("kobo-word");
    let (kobo, record) = hers(&house, &zoe, None, false);
    let read = || people::marks_of(&house.library, &zoe).unwrap().card(&id(2)).reading.map(|reading| reading.status);
    let marks = house.library.join(people::PEOPLE_DIR).join(&zoe).join("marks.json");
    for away in [house.library.join(".armarius/people.json"), marks, record] {
        let aside = house.root.join("aside");
        fs::rename(&away, &aside).unwrap();
        let status = kobo.finishes(&house, 2);
        fs::rename(&aside, &away).unwrap();
        assert!(status >= 500 && read().is_none(), "{status} {}", away.display());
    }
    assert_eq!((kobo.finishes(&house, 2), read().as_deref()), (200, Some("read")));
    // of someone removed, it is nobody's for good: it is not kept saying it
    people::remove(&house.library, &zoe, 0).unwrap();
    assert_eq!((kobo.finishes(&house, 3), card_of(&house, 3).reading), (200, None));
}

/// Whoever has a Kobo's address is held to ten wrong passwords a minute like anybody (the review of
/// 2026-12-29, finding 1): what stands for the password of one thing says nothing of the other.
#[test]
fn a_kobo_s_address_forgets_no_wrong_password() {
    let house = house("kobo-counts", 1);
    let kobo = kobo(&house, None);
    let guess = |password: &str| house.say(&format!("GET /opds HTTP/1.1\r\nHost: 127.0.0.1\r\n{}\r\n", basic(password))).status;
    for _ in 0..9 {
        assert_eq!(guess("a guess"), 401);
    }
    assert_eq!(kobo.ask(&house, "GET", "/v1/deals", "", "").status, 200);
    assert_eq!((guess("a guess"), guess("a guess"), guess(PASSWORD)), (401, 429, 429));
    // and the Kobo is not kept waiting for them
    assert_eq!(kobo.ask(&house, "GET", "/v1/deals", "", "").status, 200);
}

/// The entries of a book's `history/`, as cards, the oldest first.
fn kept_of(house: &House, n: usize) -> Vec<Card> {
    let dir = house.library.join(format!("Author {n:03}/Book"));
    crate::folder::card::history(&dir).iter().map(|entry| serde_json::from_slice(&fs::read(&entry.card).unwrap()).unwrap()).collect()
}

/// A book said finished by the network can be taken back from its page, as an edit is; and what is
/// said again and again while a book is read does not push the user's own changes out of `history/`
/// (the review of 2026-12-29, finding 12).
#[test]
fn a_book_finished_there_can_be_taken_back() {
    let house = house("kobo-back", 2);
    let mut kobo = kobo(&house, None);
    kobo.sync(&house);
    let put = |status: &str, percent: i32, when: &str| kobo.json(&house, "PUT", &format!("/v1/library/{}/state", id(1)), &says(1, status, json!(percent), when));
    for percent in 10..40 {
        put("Reading", percent, &format!("2026-12-20T10:{percent}:00Z"));
    }
    assert!(kept_of(&house, 1).is_empty(), "a part read is kept nowhere: it is said at every page");
    let before = card_of(&house, 1);
    put("Finished", 0, "2026-12-21T10:00:00Z");
    assert_eq!(card_of(&house, 1).reading.unwrap().status, "read");
    assert_eq!(kept_of(&house, 1), std::slice::from_ref(&before));
    // said once more, there is nothing new to keep
    put("Finished", 0, "2026-12-21T10:00:00Z");
    assert_eq!(kept_of(&house, 1).len(), 1);
    crate::folder::edit::undo(&house.library, &house.data, index_of(&house, 1)).unwrap();
    // (taking back gives the book's folder the name of its card, as after any edit)
    let dir = house.library.join(index::by_card_id(&house.data, &id(1)).unwrap().unwrap().folder);
    let after = Card::read(&dir).unwrap();
    assert_eq!((&after.reading, &after.finished, &after.changed), (&before.reading, &before.finished, &before.changed));
    assert!(crate::folder::card::history(&dir).is_empty());
}

/// A day before the book was in the library is not the day it was finished: a Kobo whose battery went
/// flat says such ones, and so does whoever makes it up.
#[test]
fn a_day_before_the_book_came_is_not_believed() {
    let house = house("kobo-day", 4);
    let mut kobo = kobo(&house, None);
    kobo.sync(&house);
    let put = |n: usize, status: &str, when: &str| kobo.json(&house, "PUT", &format!("/v1/library/{}/state", id(n)), &says(n, status, json!(40), when));
    let before = crate::now_secs();
    put(1, "Finished", "2001-01-01T00:00:00Z");
    let card = card_of(&house, 1);
    // (the moment is kept in universal time, the day is the one here: they part around midnight)
    let told = crate::folder::card::secs_of(&card.reading.unwrap().date.unwrap()).unwrap();
    assert!((before..=crate::now_secs()).contains(&told), "{told}, not from {before}");
    assert_eq!(card.finished, [crate::folder::days::day_of(told)]);
    // (the book came on 2026-01-01; the day before it is a clock some hours off)
    put(2, "Finished", "2025-12-31T12:00:00Z");
    assert_eq!(card_of(&house, 2).finished, ["2025-12-31"]);
    // a part read of such a day does not take the place of one known
    change(&house, 0, |card| card.reading = Some(Reading { status: "reading".into(), percent: Some(60), date: Some("2026-12-21T10:00:00Z".into()), source: Some("KOReader".into()) }));
    put(0, "Reading", "2001-01-01T00:00:00Z");
    assert_eq!(card_of(&house, 0).reading.unwrap().percent, Some(60));
    // nor does it take up again a book set aside
    change(&house, 3, |card| card.aside = Some("2026-12-21T10:00:00Z".into()));
    put(3, "Reading", "2001-01-01T00:00:00Z");
    let card = card_of(&house, 3);
    assert_eq!((card.reading, card.aside.is_some()), (None, true));
}

/// A card that cannot be written leaves nothing in `history/`, however often a Kobo says it again:
/// the user's own changes would be pushed out. (On Windows, where a file marked read-only is not
/// replaced.)
#[cfg(windows)]
#[test]
fn a_card_that_cannot_be_written_keeps_nothing() {
    let house = house("kobo-refused", 2);
    let mut kobo = kobo(&house, None);
    kobo.sync(&house);
    let file = house.library.join("Author 001/Book/book.json");
    let mark = |read_only: bool| {
        let mut rights = fs::metadata(&file).unwrap().permissions();
        rights.set_readonly(read_only);
        fs::set_permissions(&file, rights).unwrap();
    };
    mark(true);
    for _ in 0..3 {
        kobo.ask(&house, "PUT", &format!("/v1/library/{}/state", id(1)), "", &says(1, "Finished", json!(0), "2026-12-21T10:00:00Z").to_string());
    }
    mark(false);
    assert_eq!((card_of(&house, 1).reading, kept_of(&house, 1).len()), (None, 0));
}

/// The window says on how many books' cards each caller wrote.
#[test]
fn the_window_is_told_how_many_cards_were_written() {
    let house = house("kobo-written", 3);
    let mut kobo = kobo(&house, None);
    kobo.sync(&house);
    for (n, percent) in [(1, 10), (1, 20), (2, 10)] {
        kobo.json(&house, "PUT", &format!("/v1/library/{}/state", id(n)), &says(n, "Reading", json!(percent), "2026-12-20T10:00:00Z"));
    }
    let state = serde_json::to_value(house.server.state()).unwrap();
    assert_eq!((&state["today"][0]["what"], &state["today"][0]["books"]), (&json!("kobo"), &json!(2)));
}

/// The highlights' address does not say whether a book is here where no Kobo called from (the review
/// of 2026-12-29, finding 7). "Nothing changed" is still said there: a Kobo opens a book before it
/// syncs, and an answer it does not know may cost it its highlights.
#[test]
fn whether_a_book_is_here_is_said_where_a_kobo_called_from() {
    let house = house("kobo-stranger", 1);
    let bare = |method: &str, address: &str| house.say(&format!("{method} {address} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\n\r\n[]")).status;
    let kobo = kobo(&house, None);
    let address = format!("/api/v3/content/{}/annotations", id(0));
    assert_eq!((bare("GET", &address), bare("PATCH", &address), bare("PATCH", "/api/v3/content/another/annotations")), (304, 503, 503));
    kobo.ask(&house, "GET", "/v1/initialization", "", "");
    assert_eq!((bare("GET", &address), bare("PATCH", &address), bare("PATCH", "/api/v3/content/another/annotations")), (304, 204, 503));
    // (a day later, it is a stranger again)
    lock(&house.server.shared.callers).iter_mut().for_each(|caller| caller.at -= KEPT_FOR + 1);
    assert_eq!((bare("GET", &address), bare("PATCH", &address)), (304, 503));
}
