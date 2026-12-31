//! The server as a caller sees it: a client on this computer, a made-up library, a port the system
//! gives. Each refusal of docs/NETWORK.md (decisions 4 to 7) has its test here or in `guard`.

use super::*;
use crate::folder::card::{BookFile, CARD_FORMAT, COVER_FILE, Card, SeriesRef};
use crate::folder::shelves::{self, Search};
use crate::folder::{find, index, people};
use base64::Engine;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::sync::atomic::AtomicUsize;

mod kobo;

const PASSWORD: &str = "sesame";
const BOOKS: usize = 120;

/// A made-up library with its index read, and the server listening on it.
struct House {
    root: PathBuf,
    library: PathBuf,
    data: PathBuf,
    server: Server,
    told: Arc<Mutex<Vec<ServedState>>>,
    /// How many times the window was told that an e-reader synced.
    synced: Arc<AtomicUsize>,
    /// The books it said were written.
    written: Arc<Mutex<Vec<i64>>>,
}

impl Drop for House {
    fn drop(&mut self) {
        self.server.stop();
        index::close(&self.data);
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn id(n: usize) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

/// The bytes of a book's file, another for each.
fn bytes(n: usize) -> Vec<u8> {
    (0..5_000).map(|at| ((at * 7 + n * 13) % 251) as u8).collect()
}

fn picture() -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbImage::from_pixel(60, 90, image::Rgb([120, 60, 30])).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Jpeg).unwrap();
    out
}

fn put(library: &Path, folder: &str, card: &Card, files: &[(&str, Vec<u8>)]) {
    let dir = library.join(folder);
    fs::create_dir_all(&dir).unwrap();
    card.write(&dir).unwrap();
    for (name, bytes) in files {
        fs::write(dir.join(name), bytes).unwrap();
    }
}

fn file(name: &str, format: &str) -> BookFile {
    BookFile { name: name.into(), format: format.into(), ..Default::default() }
}

/// One hundred and twenty books, each by an author of its own, the first sixty in one series; the
/// first with all a line can hold.
fn made(name: &str, books: usize) -> (PathBuf, PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("armarius-served-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (library, data) = (root.join("library"), root.join("data"));
    crate::folder::ensure_marker(&library, 0).unwrap();
    fs::create_dir_all(&data).unwrap();
    crate::library::write_config(&data, &crate::library::Config { calibre_library: String::new(), imported_at: 0, library_folder: Some(library.to_string_lossy().into_owned()) }).unwrap();
    for n in 0..books {
        let last = ["Adams", "Éluard", "Le Guin", "Øster", "Zola"][n % 5];
        let mut card = Card {
            format: CARD_FORMAT,
            id: id(n),
            title: format!("Book {n:03}"),
            authors: vec![format!("Jane {last}{n:03}")],
            author_sort: Some(format!("{last}{n:03}, Jane")),
            series: (n < 60).then(|| SeriesRef { name: "The Long Saga".into(), index: (n != 59).then_some(n as f64 + 1.0) }),
            tags: vec!["space opera".into()],
            languages: vec!["fra".into()],
            added: Some(format!("2026-01-01T00:{:02}:{:02}Z", n / 60, n % 60)),
            files: vec![file("book.epub", "EPUB")],
            ..Default::default()
        };
        let mut files = vec![("book.epub", bytes(n))];
        if n == 0 {
            card.title = "Tom & \"Jerry\" <b>\u{1}'s".into();
            card.series = Some(SeriesRef { name: "A/B & <C>? 100%".into(), index: Some(1.5) });
            card.description = Some("<p>Bold &amp; <i>small</i></p><script>alert(1)</script><p>Two &lt;b&gt;</p>".into());
            card.publisher = Some("Knopf & Sons".into());
            card.published = Some("1969-03-01".into());
            card.identifiers = BTreeMap::from([("isbn".to_string(), "9780441478125".to_string())]);
            card.tags.push("Contes & légendes".into());
            card.files.extend([file("book.kepub.epub", "KEPUB"), file("Été 2.epub", "EPUB"), file("gone.pdf", "PDF")]);
            files.extend([("book.kepub.epub", bytes(1_000)), ("Été 2.epub", bytes(2_000)), (COVER_FILE, picture())]);
        }
        put(&library, &format!("Author {n:03}/Book"), &card, &files);
    }
    index::scan(&library, &data, |_, _| {}).unwrap();
    index::wait_for_thumbs(&data);
    (root, library, data)
}

fn on() -> Served {
    Served { on: true, armarius: true, ..Default::default() }
}

fn house(name: &str, books: usize) -> House {
    let (root, library, data) = made(name, books);
    let told = Arc::new(Mutex::new(Vec::new()));
    let written = Arc::new(Mutex::new(Vec::new()));
    let (hears, reads) = (told.clone(), written.clone());
    let synced = Arc::new(AtomicUsize::new(0));
    let counts = synced.clone();
    let server = Server::new(&data, Some("127.0.0.1:0".into()), move |told| match told {
        Told::State(state) => lock(&hears).push(state),
        Told::Books(ids) => lock(&reads).extend(ids),
        Told::Readers => _ = counts.fetch_add(1, Ordering::Relaxed),
    });
    server.follow(&on(), Some(PASSWORD));
    assert_eq!((server.state().listening, server.state().failed), (true, None));
    House { root, library, data, server, told, synced, written }
}

struct Answered {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Answered {
    fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|(said, _)| said.eq_ignore_ascii_case(name)).map_or("", |(_, value)| value)
    }

    fn text(&self) -> String {
        String::from_utf8(self.body.clone()).unwrap()
    }
}

fn basic(password: &str) -> String {
    format!("Authorization: Basic {}\r\n", base64::engine::general_purpose::STANDARD.encode(format!("reader:{password}")))
}

impl House {
    fn at(&self) -> SocketAddr {
        lock(&self.server.shared.listens).unwrap()
    }

    /// Says these bytes, and reads all that is answered.
    fn say(&self, question: &str) -> Answered {
        let mut stream = TcpStream::connect(self.at()).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        stream.write_all(question.as_bytes()).unwrap();
        let mut all = Vec::new();
        stream.read_to_end(&mut all).unwrap();
        let end = all.windows(4).position(|four| four == b"\r\n\r\n").unwrap_or_else(|| panic!("no answer to {question}"));
        let head = String::from_utf8(all[..end].to_vec()).unwrap();
        let mut lines = head.split("\r\n");
        let status = lines.next().unwrap().split(' ').nth(1).unwrap().parse().unwrap();
        let headers = lines.map(|line| line.split_once(": ").map(|(name, value)| (name.to_string(), value.to_string())).unwrap()).collect();
        Answered { status, headers, body: all[end + 4..].to_vec() }
    }

    fn ask(&self, method: &str, address: &str, more: &str) -> Answered {
        self.say(&format!("{method} {address} HTTP/1.1\r\nHost: {}\r\nUser-Agent: KOReader/2026.10 (test)\r\n{}{more}\r\n", self.at(), basic(PASSWORD)))
    }

    fn get(&self, address: &str) -> Answered {
        let answered = self.ask("GET", address, "");
        // what every answer says of itself, whatever it is
        assert_eq!(answered.header("Content-Length"), answered.body.len().to_string(), "{address}");
        assert_eq!((answered.header("Connection"), answered.header("X-Content-Type-Options")), ("close", "nosniff"));
        // and what none says
        let said = format!("{:?}{}", answered.headers, String::from_utf8_lossy(&answered.body));
        for place in [&self.root, &self.library, &self.data] {
            assert!(!said.contains(&*place.to_string_lossy()) && !said.contains("armarius-served-"), "{address} says a path: {said}");
        }
        answered
    }
}

/// A line of a feed: its title and its links (rel, address, kind).
struct Line {
    title: String,
    links: Vec<(String, String, String)>,
    xml: String,
}

struct Page {
    title: String,
    total: Option<usize>,
    next: Option<String>,
    kind: String,
    lines: Vec<Line>,
}

const ATOM: &str = "http://www.w3.org/2005/Atom";

/// A feed, held to what the specification asks of one.
fn feed(house: &House, address: &str) -> Page {
    let answered = house.get(address);
    assert_eq!(answered.status, 200, "{address}: {}", answered.text());
    let kind = answered.header("Content-Type").to_string();
    assert!(kind.starts_with("application/atom+xml;profile=opds-catalog;kind=") && kind.ends_with(";charset=utf-8"), "{kind}");
    let text = answered.text();
    let read = roxmltree::Document::parse(&text).unwrap_or_else(|error| panic!("{address}: {error}\n{text}"));
    let root = read.root_element();
    assert!(root.has_tag_name((ATOM, "feed")));
    let of = |node: roxmltree::Node, name: &str| node.children().filter(|child| child.has_tag_name((ATOM, name))).map(|child| child.text().unwrap_or_default().to_string()).collect::<Vec<_>>();
    let links = |node: roxmltree::Node| -> Vec<(String, String, String)> {
        let said = |link: roxmltree::Node, name: &str| link.attribute(name).unwrap_or_else(|| panic!("{address}: a link without its {name}")).to_string();
        node.children().filter(|child| child.has_tag_name((ATOM, "link"))).map(|link| (said(link, "rel"), said(link, "href"), said(link, "type"))).collect()
    };
    let whole = |node: roxmltree::Node| {
        for name in ["id", "title", "updated"] {
            assert!(matches!(of(node, name).as_slice(), [one] if !one.is_empty()), "{address}: {name}");
        }
    };
    whole(root);
    let own = links(root);
    let rel = |rel: &str| own.iter().find(|(said, ..)| said == rel).map(|(_, href, _)| href.clone());
    assert_eq!((rel("self").as_deref(), rel("start").as_deref()), (Some(address), Some("/opds")));
    let mut ids = HashSet::new();
    let lines = root
        .children()
        .filter(|child| child.has_tag_name((ATOM, "entry")))
        .map(|entry| {
            whole(entry);
            assert!(ids.insert(of(entry, "id").remove(0)), "{address}: two lines with one id");
            let links = links(entry);
            let books = links.iter().any(|(rel, ..)| rel == "http://opds-spec.org/acquisition");
            assert_eq!(books, kind.contains("acquisition"), "{address}: a line of the other kind of feed");
            Line { title: of(entry, "title").remove(0), links, xml: text[entry.range()].to_string() }
        })
        .collect();
    let total = root.descendants().find(|node| node.tag_name().name() == "totalResults").map(|node| node.text().unwrap().parse().unwrap());
    Page { title: of(root, "title").remove(0), total, next: rel("next"), kind, lines }
}

/// A feed read to its end by `rel="next"`.
fn to_the_end(house: &House, address: &str) -> Vec<Line> {
    let first = feed(house, address);
    let (mut lines, mut next) = (first.lines, first.next);
    while let Some(address) = next {
        assert_eq!(lines.len() % 50, 0, "a page is of fifty");
        let page = feed(house, &address);
        assert_eq!((&page.title, page.total), (&first.title, first.total));
        assert!(!page.lines.is_empty(), "{address}: an empty page");
        lines.extend(page.lines);
        next = page.next;
    }
    assert!(first.total.is_none_or(|total| total == lines.len()), "{address}: {:?} said, {} given", first.total, lines.len());
    lines
}

fn titles(lines: &[Line]) -> Vec<&str> {
    lines.iter().map(|line| line.title.as_str()).collect()
}

#[test]
fn every_feed_is_whole_and_read_to_its_end() {
    let house = house("feeds", BOOKS);
    let by_hand = shelves::create(&house.library, &house.data, "To lend & to give", None, &index::ids_by_uuid(&house.data).map(|ids| vec![ids[&id(7)], ids[&id(3)]]).unwrap(), 0).unwrap();
    let smart =
        shelves::create(&house.library, &house.data, "Saga", Some(Search { query: String::new(), filters: find::Filters { series: Some("The Long Saga".into()), ..Default::default() } }), &[], 0)
            .unwrap();

    let home = feed(&house, "/opds");
    assert_eq!(titles(&home.lines), ["New books", "Authors", "Series", "Tags", "Shelves"]);
    assert!(home.kind.contains("navigation"));

    // new books: all of them, the last added first
    let new = to_the_end(&house, "/opds/new");
    assert_eq!((new.len(), new[0].title.as_str(), new[118].title.as_str()), (BOOKS, "Book 119", "Book 001"));

    // so many authors that their letters come first; each leads to its authors, each to their books
    let letters = to_the_end(&house, "/opds/authors");
    assert_eq!(titles(&letters), ["A", "E", "L", "O", "Z"]);
    let mut authors = Vec::new();
    for letter in &letters {
        authors.extend(to_the_end(&house, &letter.links[0].1));
    }
    assert_eq!(authors.len(), BOOKS);
    for author in authors.iter().step_by(17) {
        assert_eq!(to_the_end(&house, &author.links[0].1).len(), 1, "{}", author.title);
    }

    // a series in its order, the one without a number last; one whose name is no plain address
    let series = to_the_end(&house, "/opds/series");
    assert_eq!(titles(&series), ["A/B & <C>? 100%", "The Long Saga"]);
    let saga = to_the_end(&house, &series[1].links[0].1);
    assert_eq!((saga.len(), saga[0].title.as_str(), saga[57].title.as_str(), saga[58].title.as_str()), (59, "Book 001", "Book 058", "Book 059"));
    assert_eq!(to_the_end(&house, &series[0].links[0].1).len(), 1);

    let tags = to_the_end(&house, "/opds/tags");
    assert_eq!(titles(&tags), ["Contes & légendes", "space opera"]);
    assert_eq!((to_the_end(&house, &tags[0].links[0].1).len(), to_the_end(&house, &tags[1].links[0].1).len()), (1, BOOKS));

    // the shelves, as the window shows them
    let shelved = to_the_end(&house, "/opds/shelves");
    assert_eq!(titles(&shelved), ["Saga", "To lend & to give"]);
    assert_eq!(titles(&to_the_end(&house, &format!("/opds/shelves/{}", by_hand.id))), ["Book 007", "Book 003"]);
    assert_eq!(to_the_end(&house, &format!("/opds/shelves/{}", smart.id)).len(), 59);

    // past the end is an empty page, what is no page is not there, nor a shelf that is not
    assert!(feed(&house, "/opds/new?page=9").lines.is_empty());
    for nowhere in ["/opds/new?page=0", "/opds/new?page=-1", "/opds/new?page=x", "/opds/shelves/none", "/opds/shelves/..%2F..%2Farmarius", "/opds/other", "/etc/passwd", "/file", "/cover"] {
        assert_eq!(house.get(nowhere).status, 404, "{nowhere}");
    }
}

/// A page of the library in a browser, read as the XML it also is: what holds is what is said here.
fn web(house: &House, address: &str, more: &str) -> (Answered, String) {
    let answered = house.ask("GET", address, more);
    assert!(answered.header("Content-Type").starts_with("text/html"), "{address}: {} {}", answered.status, answered.text());
    let text = answered.text();
    let read = parsed(&text);
    for node in read.descendants().filter(roxmltree::Node::is_element) {
        let name = node.tag_name().name();
        // (a page a book is read on has the one script; nothing of a card's makes an element)
        assert!(!["style", "iframe", "b", "i", "object"].contains(&name) && (name != "script" || address.starts_with("/read/")), "{address}: <{name}>");
        for attribute in node.attributes() {
            assert!(!attribute.name().starts_with("on") && attribute.name() != "style", "{address}: {}", attribute.name());
            assert!(!["href", "src", "action"].contains(&attribute.name()) || attribute.value().starts_with('/'), "{address}: {}", attribute.value());
        }
    }
    let policy = answered.header("Content-Security-Policy").to_string();
    assert!(policy.starts_with("default-src 'none';") && !policy.contains("http") && !policy.contains('*'), "{policy}");
    assert_eq!(policy.contains("script-src 'self';"), address.starts_with("/read/") && answered.status == 200);
    assert!(!policy.contains("script-src 'self' "), "no script but this server's: {policy}");
    assert_eq!(answered.header("X-Frame-Options"), "DENY");
    (answered, text)
}

fn parsed(text: &str) -> roxmltree::Document<'_> {
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    roxmltree::Document::parse_with_options(text, options).unwrap_or_else(|error| panic!("{error}\n{text}"))
}

/// The links of a page: where each leads, its words.
fn links(text: &str) -> Vec<(String, String)> {
    let said = |node: roxmltree::Node| node.descendants().filter(roxmltree::Node::is_text).filter_map(|text| text.text()).collect::<Vec<_>>().join("|");
    parsed(text).descendants().filter(|node| node.has_tag_name("a")).map(|link| (link.attribute("href").unwrap().to_string(), said(link))).collect()
}

/// The books of a page and of those after it, by "next", with no script: address, words.
fn all_covers(house: &House, address: &str) -> Vec<(String, String)> {
    let (mut books, mut next) = (Vec::new(), Some(address.to_string()));
    while let Some(address) = next {
        let (answered, text) = web(house, &address, "");
        assert_eq!(answered.status, 200, "{address}");
        books.extend(links(&text).into_iter().filter(|(href, _)| href.starts_with("/book/")));
        next = parsed(&text).descendants().find(|node| node.attribute("rel") == Some("next")).map(|link| link.attribute("href").unwrap().to_string());
    }
    books
}

#[test]
fn the_library_is_browsed_without_a_script() {
    let house = house("web", 130);
    let first = |books: &[(String, String)], n: usize| books[n].1.split('|').next().unwrap().to_string();
    // all the books, sixty a page, the last added first; by title; by author
    let new = all_covers(&house, "/");
    assert_eq!((new.len(), first(&new, 0), new[0].0.clone()), (130, "Book 129".into(), format!("/book/{}", id(129))));
    assert_eq!(new.iter().collect::<HashSet<_>>().len(), 130);
    let by_title = all_covers(&house, "/?by=title");
    assert_eq!((by_title.len(), first(&by_title, 0), first(&by_title, 129)), (130, "Book 001".into(), "Tom & \"Jerry\" <b>'s".into()));
    assert_eq!(first(&all_covers(&house, "/?by=author"), 0), "Tom & \"Jerry\" <b>'s");
    // each leads to the two others and to the search
    let (_, text) = web(&house, "/", "");
    let there: Vec<_> = links(&text).into_iter().map(|(href, _)| href).filter(|href| !href.starts_with("/book/")).collect();
    assert_eq!(there, ["/", "/?by=added", "/?by=title", "/?by=author", "/?by=added&page=2"]);
    let form = parsed(&text).descendants().find(|node| node.has_tag_name("form")).map(|form| (form.attribute("action").unwrap().to_string(), form.attribute("method").is_none())).unwrap();
    assert_eq!(form, ("/search".into(), true));
    // a book without a cover has its title in its place; one with a cover, its picture
    assert!(new[1].1.starts_with("Book 128|Book 128|Jane "));
    let (_, last) = web(&house, "/?page=3", "");
    assert!(last.contains(&format!("<img src=\"/thumb/{}\"", id(0))) && last.contains("Page 3 of 3"));

    // the search, as the window's box; what was asked stays in the box
    let found = all_covers(&house, "/search?q=Book+007");
    assert_eq!((found.len(), found[0].0.clone()), (1, format!("/book/{}", id(7))));
    assert_eq!(all_covers(&house, "/search?q=tag%3A%22space+opera%22").len(), 130);
    let (_, none) = web(&house, "/search?q=%22%3E%3Cscript%3Ealert(1)%3C%2Fscript%3E", "");
    assert!(none.contains("No book matches.") && none.contains("value=\"&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;\""), "{none}");

    // past the end there is nothing more, and what is no page is said so
    assert_eq!(all_covers(&house, "/?page=9").len(), 0);
    for nowhere in ["/?page=0", "/?by=path", "/book", "/book/none", "/book/..%2F..", "/read/none", "/web", "/web/pages.rs", "/web/engine/pdf.js", "/web/..%2Fread.js", "/search/x"] {
        let (answered, text) = web(&house, nowhere, "");
        assert!(answered.status == 404 && text.contains("There is nothing at this address."), "{nowhere}");
    }
}

#[test]
fn a_book_s_page_says_its_card_as_text() {
    let house = house("web-book", 2);
    let (answered, text) = web(&house, &format!("/book/{}", id(0)), "");
    assert_eq!(answered.status, 200);
    let read = parsed(&text);
    let of = |name: &str| read.descendants().filter(|node| node.has_tag_name(name)).filter_map(|node| node.text()).map(str::to_string).collect::<Vec<_>>();
    assert_eq!(of("h1"), ["Tom & \"Jerry\" <b>'s"]);
    // (its summary: tags taken out, its script too, and what it writes as text is text)
    let summary: Vec<_> =
        read.descendants().find(|node| node.attribute("class") == Some("summary")).unwrap().children().filter_map(|line| line.text()).filter(|line| !line.trim().is_empty()).collect();
    assert_eq!(summary, ["Bold & small", "Two <b>"]);
    assert!(!text.contains("alert"));
    assert_eq!(of("dd").last().map(String::as_str), Some("1969"));
    // each file that is there, to take; the most comfortable one, to read
    let card = id(0);
    let links = links(&text);
    let files: Vec<_> = links.iter().filter(|(href, _)| href.starts_with("/file/")).map(|(href, said)| (href.as_str(), said.as_str())).collect();
    assert_eq!(files, [(format!("/file/{card}/epub").as_str(), "EPUB"), (&format!("/file/{card}/kepub"), "KEPUB"), (&format!("/file/{card}/epub-2"), "EPUB")]);
    for (address, _) in files {
        assert_eq!(house.get(address).status, 200);
    }
    assert!(links.contains(&(format!("/read/{card}/epub"), "Read".into())));
    // its author, its series and its tags lead to what the search finds of them
    for (named, books) in [("Jane Adams000", 1), ("A/B & <C>? 100% #1.5", 1), ("space opera", 2), ("Contes & légendes", 1)] {
        let (href, _) = links.iter().find(|(_, said)| said == named).unwrap_or_else(|| panic!("{named}: {links:?}"));
        assert_eq!(all_covers(&house, href).len(), books, "{named}: {href}");
    }
}

#[test]
fn a_page_is_in_the_browser_s_language() {
    let house = house("web-words", 61);
    let card = id(0);
    for (asked, language, direction, word) in
        [("fr-FR,fr;q=0.9,en;q=0.8", "fr", "ltr", "Bibliothèque"), ("de", "de", "ltr", "Bibliothek"), ("ar-EG", "ar", "rtl", "المكتبة"), ("sv", "en", "ltr", "Library")]
    {
        for address in ["/", "/?page=2", "/search?q=none-of-these", "/nothing-here", &format!("/book/{card}"), &format!("/read/{card}")] {
            if address == "/nothing-here" {
                continue;
            }
            let (answered, text) = web(&house, address, &format!("Accept-Language: {asked}\r\n"));
            let read = parsed(&text);
            let root = read.root_element();
            assert_eq!((root.attribute("lang"), root.attribute("dir"), answered.header("Vary")), (Some(language), Some(direction), "Accept-Language"), "{address}");
            assert!(!text.contains("{{") && !text.contains("served.web") && (address.starts_with("/read/") || text.contains(word)), "{address} in {language}");
        }
    }
}

#[test]
fn a_book_is_read_with_the_window_s_engine() {
    let (root, library, data) = made("web-read", 1);
    let files = [("own.pdf", b"%PDF-1.7".to_vec()), ("own.cbr", b"Rar!".to_vec()), ("own.azw", b"x".to_vec()), ("own.fb2.zip", b"PK".to_vec())];
    let card = |n: usize, names: &[(&str, &str)]| Card {
        format: CARD_FORMAT,
        id: id(n),
        title: format!("Read {n}"),
        files: names.iter().map(|(name, format)| file(name, format)).collect(),
        ..Default::default()
    };
    put(&library, "Author/Several", &card(5, &[("own.pdf", "PDF"), ("own.cbr", "CBR"), ("own.azw", "AZW"), ("own.fb2.zip", "FBZ")]), &files);
    put(&library, "Author/Pages", &card(6, &[("own.pdf", "PDF")]), &files[..1]);
    put(&library, "Author/Rar", &card(7, &[("own.cbr", "CBR")]), &files[1..2]);
    index::scan(&library, &data, |_, _| {}).unwrap();
    index::wait_for_thumbs(&data);
    let server = Server::new(&data, Some("127.0.0.1:0".into()), |_| {});
    server.follow(&on(), Some(PASSWORD));
    let house = House { root, library, data, server, told: Arc::default(), synced: Arc::default(), written: Arc::default() };

    // the page names the file and what the engine calls it, and holds nothing else of the book
    let reads = |address: &str| {
        let (answered, text) = web(&house, address, "");
        assert_eq!(answered.status, 200, "{address}");
        let read = parsed(&text);
        let body = read.descendants().find(|node| node.has_tag_name("body")).unwrap();
        (body.attribute("data-file").unwrap().to_string(), body.attribute("data-name").unwrap().to_string())
    };
    assert_eq!(reads(&format!("/read/{}", id(0))), (format!("/file/{}/epub", id(0)), "book.epub".into()));
    assert_eq!(reads(&format!("/read/{}/kepub", id(0))), (format!("/file/{}/kepub", id(0)), "book.kepub.epub".into()));
    assert_eq!(reads(&format!("/read/{}", id(5))), (format!("/file/{}/azw", id(5)), "book.mobi".into()));
    assert_eq!(reads(&format!("/read/{}/fbz", id(5))).1, "book.fb2.zip");
    // a PDF is the browser's to show, by parts too; a CBR is only taken
    for address in [format!("/read/{}", id(6)), format!("/read/{}/pdf", id(5))] {
        let given = house.get(&address);
        assert_eq!((given.status, given.header("Content-Type"), given.header("Content-Disposition").split(';').next()), (200, "application/pdf", Some("inline")));
        assert_eq!(house.ask("GET", &address, "Range: bytes=0-3\r\n").text(), "%PDF");
    }
    assert!(!web(&house, &format!("/book/{}", id(7)), "").1.contains("/read/"));
    assert_eq!((web(&house, &format!("/read/{}", id(7)), "").0.status, web(&house, &format!("/read/{}/cbr", id(5)), "").0.status), (404, 404));

    // every script asked for is there, and what each asks for in its turn, but what is never used
    let asks = regex::Regex::new(r#"(?:from|import)\s*\(?\s*['"](\.{1,2}/[^'"]+)['"]"#).unwrap();
    let (mut wanted, mut seen) = (vec!["/web/read.js".to_string()], HashSet::new());
    while let Some(address) = wanted.pop() {
        if !seen.insert(address.clone()) {
            continue;
        }
        let given = house.get(&address);
        assert_eq!((given.status, given.header("Content-Type")), (200, "text/javascript; charset=utf-8"), "{address}");
        let folder = address.rsplit_once('/').unwrap().0;
        for asked in asks.captures_iter(&given.text()).map(|found| found[1].to_string()) {
            if !["./pdf.js", "./search.js", "./tts.js"].contains(&asked.as_str()) {
                wanted.push(format!("{folder}/{}", asked.trim_start_matches("./")));
            }
        }
    }
    assert_eq!(seen.len(), 15, "{seen:?}");
    // known already, a file is not given again
    let style = house.get("/web/style.css");
    assert_eq!((style.status, style.header("Content-Type")), (200, "text/css; charset=utf-8"));
    assert_eq!(house.ask("GET", "/web/style.css", &format!("If-None-Match: {}\r\n", style.header("ETag"))).status, 304);
}

#[test]
fn a_library_that_cannot_be_read_is_said() {
    let house = house("web-none", 1);
    crate::library::write_config(&house.data, &crate::library::Config { calibre_library: String::new(), imported_at: 0, library_folder: None }).unwrap();
    let (answered, text) = web(&house, &format!("/book/{}", id(0)), "Accept-Language: fr\r\n");
    assert!(answered.status == 503 && text.contains("Aucune bibliothèque n’est ouverte."), "{} {text}", answered.status);
}

#[test]
fn a_book_s_line_says_what_a_reader_shows() {
    let house = house("line", 3);
    let lines = to_the_end(&house, "/opds/new");
    let first = lines.last().unwrap();
    assert_eq!(first.title, "Tom & \"Jerry\" <b>'s");
    for said in [
        "<author><name>Jane Adams000</name></author>",
        "<dc:language>fr</dc:language>",
        "<dc:publisher>Knopf &amp; Sons</dc:publisher>",
        "<dc:issued>1969-03-01</dc:issued>",
        "<dc:identifier>urn:isbn:9780441478125</dc:identifier>",
        "<category term=\"Contes &amp; légendes\" label=\"Contes &amp; légendes\"/>",
        // (its series, then its summary as plain text)
        "<content type=\"text\">A/B &amp; &lt;C&gt;? 100%, 1.5\nBold &amp; small\nTwo &lt;b&gt;</content>",
        "length=\"5000\" title=\"KEPUB\"",
    ] {
        assert!(first.xml.contains(said), "{said}\n{}", first.xml);
    }
    // each file that is there, under an address of its own; not the one that is gone
    let card = id(0);
    let links: Vec<_> = first.links.iter().map(|(rel, href, kind)| (rel.rsplit('/').next().unwrap(), href.as_str(), kind.as_str())).collect();
    let epub = "application/epub+zip";
    assert_eq!(
        links,
        [
            ("image", format!("/cover/{card}").as_str(), "image/jpeg"),
            ("thumbnail", &format!("/thumb/{card}"), "image/jpeg"),
            ("acquisition", &format!("/file/{card}/epub"), epub),
            ("acquisition", &format!("/file/{card}/kepub"), epub),
            ("acquisition", &format!("/file/{card}/epub-2"), epub),
        ]
    );
    for (_, address, kind) in links {
        let given = house.get(address);
        assert_eq!((given.status, given.header("Content-Type")), (200, kind), "{address}");
    }
    // a book without a cover has no picture to ask for
    assert!(!lines[0].xml.contains("opds-spec.org/image") && house.get(&format!("/cover/{}", id(1))).status == 404);
}

#[test]
fn a_search_asks_what_the_window_asks() {
    let house = house("search", 20);
    let described = house.get("/opds/opensearch.xml");
    assert_eq!(described.header("Content-Type"), "application/opensearchdescription+xml");
    let text = described.text();
    let read = roxmltree::Document::parse(&text).unwrap();
    let template = read.descendants().find(|node| node.tag_name().name() == "Url").and_then(|url| url.attribute("template")).unwrap().to_string();
    assert_eq!(template, format!("http://{}/opds/search?q={{searchTerms}}", house.at()));

    let search = |words: &str| to_the_end(&house, &format!("/opds/search?q={}", crate::oauth::percent_encode(words)));
    assert_eq!(titles(&search("Book 007")), ["Book 007"]);
    assert_eq!(titles(&search("jerry")), ["Tom & \"Jerry\" <b>'s"]);
    assert_eq!(search("tag:\"space opera\"").len(), 20, "a field, as in the window's box");
    assert_eq!(search("nothing-of-the-kind").len(), 0);
    assert_eq!(search("\"<&'").len(), search("\"<&'").len());
}

/// The review of 2026-12-29, finding 9: what no page shows of a card is not found either.
#[test]
fn a_search_does_not_say_what_no_page_shows() {
    use crate::folder::fields::{self, Kind};
    let house = house("their-own", 20);
    let shelf = fields::create(&house.library, "Lent to", Kind::Text, None, 0).unwrap().pop().unwrap().id;
    let dir = house.library.join("Author 007/Book");
    let mut card = Card::read(&dir).unwrap();
    card.reading = Some(crate::folder::card::Reading { status: "read".into(), ..Default::default() });
    card.rating = Some(5.0);
    card.organized = Some("2026-11-02T10:00:00Z".into());
    card.added = Some("2019-05-06T10:00:00Z".into());
    card.fields.insert(shelf, serde_json::json!("Rosalind Quill"));
    card.write(&dir).unwrap();
    index::scan(&house.library, &house.data, |_, _| {}).unwrap();

    let window = |words: &str| {
        let question = find::Question { query: words.into(), order: "title".into(), ..Default::default() };
        find::ask(&house.data, Some(&house.library), &question, 0).unwrap().ids.len()
    };
    for asked in
        ["read:yes", "rating:5", "organized:yes", "added:2019", "\"lent to\":quill", "#\"lent to\":quill", "quill", "rosalind quill", "\"rosalind quill\"", "quil", "rosalindquill", "Book quill"]
    {
        let words = crate::oauth::percent_encode(asked);
        assert_eq!(to_the_end(&house, &format!("/opds/search?q={words}")).len(), 0, "{asked}");
        assert_eq!(all_covers(&house, &format!("/search?q={words}")).len(), 0, "{asked}");
    }
    // (the window's own box finds them)
    for asked in ["read:yes", "rating:5", "organized:yes", "added:2019", "quill", "rosalind quill"] {
        assert_eq!(window(asked), 1, "{asked}");
    }
    // left out, they say nothing by what is missing either, and the rest is found as before
    for (asked, found) in [("-quill", 20), ("-read:yes", 20), ("-rating:5", 20), ("Book 007", 1), ("-title:007", 19), ("format:epub", 20)] {
        assert_eq!(to_the_end(&house, &format!("/opds/search?q={}", crate::oauth::percent_encode(asked))).len(), found, "{asked}");
    }
}

/// A network with this print, where this computer has this address.
fn network(id: &str, last: u8) -> house::Network {
    house::Network { id: id.into(), address: Ipv4Addr::new(192, 168, 1, last) }
}

/// The review of 2026-12-29, finding 2: the library is given on the networks the user said, and the
/// port is closed on any other.
#[test]
fn it_listens_only_on_the_networks_the_user_said() {
    let (root, _, data) = made("networks", 1);
    let here = Arc::new(Mutex::new(vec![network("home", 20)]));
    let told = Arc::new(Mutex::new(Vec::new()));
    let (now, hears) = (here.clone(), told.clone());
    // (on this computer alone: a test opens no port on a network)
    let of = Around { networks: Box::new(move || lock(&now).clone()), at: Ipv4Addr::LOCALHOST };
    let server = Server::around(&data, None, of, move |said| {
        if let Told::State(state) = said {
            lock(&hears).push((state.listening, state.failed));
        }
    });
    let state = || (server.state().listening, server.state().failed);
    let becomes = |wanted: (bool, Option<&'static str>)| {
        for _ in 0..500 {
            if state() == wanted {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("{wanted:?} was waited for: {:?}", state());
    };
    let on = Served { reach: Reach::Network, port: 0, ..on() };

    // no network said yet (settings of an earlier version): it waits for the user's word
    server.follow(&on, Some(PASSWORD));
    assert_eq!(state(), (false, Some("servedOtherNetwork")));
    assert_eq!((server.network_here().as_deref(), server.for_a_reader()), (Some("home"), None));
    server.allow(&["home".into()]);
    server.follow(&on, Some(PASSWORD));
    assert_eq!(state(), (true, None));
    let at = lock(&server.shared.listens).unwrap();
    drop(TcpStream::connect(at).unwrap());

    // the computer is taken to a café, whose addresses are the same: closed, and the window told
    *lock(&here) = vec![network("café", 20)];
    becomes((false, Some("servedOtherNetwork")));
    assert!(TcpStream::connect_timeout(&at, Duration::from_secs(3)).is_err(), "the port is still open");
    assert_eq!(server.state().addresses.len(), 0);
    // no network at all, then home again: open, without a word from the user
    lock(&here).clear();
    becomes((false, Some("servedNoNetwork")));
    *lock(&here) = vec![network("home", 21)];
    becomes((true, None));
    std::thread::sleep(LOOKS * 4);
    let said = lock(&told).clone();
    assert_eq!(said[said.len() - 3..], [(false, Some("servedOtherNetwork")), (false, Some("servedNoNetwork")), (true, None)], "told once each");

    // on two networks at once, only what reached this computer by the one said is answered
    *lock(&here) = vec![network("home", 21), house::Network { id: "work".into(), address: Ipv4Addr::new(10, 0, 0, 7) }];
    std::thread::sleep(LOOKS * 4);
    assert_eq!(state(), (true, None));
    let given = |at: &str, reached: [u8; 4]| server.shared.is_given_at(at.parse().unwrap(), IpAddr::V4(reached.into()));
    for (reached, answered) in [([192, 168, 1, 21], true), ([127, 0, 0, 1], true), ([10, 0, 0, 7], false), ([192, 168, 1, 20], false), ([10, 5, 0, 2], false)] {
        assert_eq!(given("0.0.0.0:8380", reached), answered, "{reached:?}");
    }
    assert_eq!(server.shared.addresses("0.0.0.0:8380".parse().unwrap()), ["http://192.168.1.21:8380"]);

    // this computer only: the networks count for nothing
    lock(&here).clear();
    server.follow(&Served { reach: Reach::Computer, ..on.clone() }, Some(PASSWORD));
    assert_eq!(state(), (true, None));
    std::thread::sleep(LOOKS * 4);
    assert_eq!(state(), (true, None));
    // turned off, nobody looks any more, and nothing is opened again
    server.follow(&on, Some(PASSWORD));
    server.stop();
    *lock(&here) = vec![network("home", 20)];
    std::thread::sleep(LOOKS * 4);
    assert_eq!((state(), server.shared.watched.load(Ordering::Relaxed)), ((false, None), false));
    index::close(&data);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_file_is_given_whole_and_by_parts() {
    let house = house("files", 1);
    let address = format!("/file/{}/epub", id(0));
    let whole = house.get(&address);
    assert_eq!((whole.status, whole.header("Content-Type"), whole.header("Accept-Ranges")), (200, "application/epub+zip", "bytes"));
    assert!(whole.body == bytes(0));
    assert!(whole.header("Content-Disposition").contains("filename=\"book.epub\""));
    assert!(house.get(&format!("/file/{}/epub-2", id(0))).header("Content-Disposition").contains("filename=\"Ete 2.epub\"; filename*=UTF-8''%C3%89t%C3%A9%202.epub"));

    // what it would be, without it
    let head = house.ask("HEAD", &address, "");
    assert_eq!((head.status, head.header("Content-Length"), head.body.len()), (200, "5000", 0));

    // taken in two parts, as a reader cut in the middle does
    let part = |range: &str, more: &str| house.ask("GET", &address, &format!("Range: {range}\r\n{more}"));
    let (first, rest) = (part("bytes=0-1999", ""), part("bytes=2000-", ""));
    assert_eq!((first.status, first.header("Content-Range"), first.header("Content-Length")), (206, "bytes 0-1999/5000", "2000"));
    assert_eq!((rest.status, rest.header("Content-Range")), (206, "bytes 2000-4999/5000"));
    assert!([first.body, rest.body].concat() == bytes(0));
    let past = part("bytes=5000-", "");
    assert_eq!((past.status, past.header("Content-Range"), past.body.len()), (416, "bytes */5000", 0));

    // known already: not given again; changed since: given whole, not a part of another file
    let tag = whole.header("ETag").to_string();
    assert_eq!(house.ask("GET", &address, &format!("If-None-Match: {tag}\r\n")).status, 304);
    assert_eq!(part("bytes=0-9", &format!("If-Range: {tag}\r\n")).status, 206);
    assert_eq!(part("bytes=0-9", "If-Range: \"another\"\r\n").status, 200);

    // only read: nothing is put, changed or removed by a call
    for method in ["PUT", "POST", "DELETE", "PATCH", "OPTIONS"] {
        for address in [address.as_str(), "/opds"] {
            let refused = house.ask(method, address, "Content-Length: 4\r\n\r\nbody");
            assert_eq!((refused.status, refused.header("Allow")), (405, "GET, HEAD"), "{method} {address}");
        }
    }
    for nowhere in
        [format!("/file/{}/pdf", id(0)), format!("/file/{}/epub-3", id(0)), format!("/file/{}/epub", id(9)), format!("/file/{}/..%2Fbook.json", id(0)), "/file/..%2F..%2Fdata/settings.json".into()]
    {
        assert_eq!(house.get(&nowhere).status, 404, "{nowhere}");
    }
}

#[test]
fn a_card_does_not_lead_out_of_its_book() {
    let (root, library, data) = made("hostile", 1);
    fs::write(root.join("secret.epub"), "the user's own").unwrap();
    fs::write(library.join("secret.epub"), "the user's own").unwrap();
    let outside = root.join("secret.epub").to_string_lossy().into_owned();
    let names = ["../../../secret.epub", "../../secret.epub", outside.as_str(), "book.json", "BOOK.JSON.", "cover.jpg", "..", ""];
    let card =
        Card { format: CARD_FORMAT, id: id(5), title: "Hostile".into(), files: names.iter().map(|name| file(name, "EPUB")).chain([file("own.epub", "../../x")]).collect(), ..Default::default() };
    // (its cover is no picture)
    put(&library, "Author/Hostile", &card, &[("own.epub", b"its own".to_vec()), (COVER_FILE, b"the user's own".to_vec())]);
    // (and a book whose only file is gone)
    put(&library, "Author/Gone", &Card { format: CARD_FORMAT, id: id(7), title: "Gone".into(), files: vec![file("gone.epub", "EPUB")], ..Default::default() }, &[]);
    #[cfg(unix)]
    {
        put(&library, "Author/Links", &Card { format: CARD_FORMAT, id: id(6), title: "Links".into(), files: vec![file("link.epub", "EPUB")], ..Default::default() }, &[]);
        std::os::unix::fs::symlink(root.join("secret.epub"), library.join("Author/Links/link.epub")).unwrap();
        fs::write(root.join("private.jpg"), picture()).unwrap();
        std::os::unix::fs::symlink(root.join("private.jpg"), library.join("Author/Links").join(COVER_FILE)).unwrap();
    }
    index::scan(&library, &data, |_, _| {}).unwrap();
    index::wait_for_thumbs(&data);
    let server = Server::new(&data, Some("127.0.0.1:0".into()), |_| {});
    server.follow(&on(), Some(PASSWORD));
    let house = House { root, library, data, server, told: Arc::default(), synced: Arc::default(), written: Arc::default() };

    let lines = to_the_end(&house, "/opds/search?q=hostile");
    let given: Vec<&str> = lines[0].links.iter().filter(|(rel, ..)| rel.ends_with("acquisition")).map(|(_, href, _)| href.as_str()).collect();
    assert_eq!(given, [format!("/file/{}/epub", id(5))], "only the file that is its own");
    assert_eq!(house.get(given[0]).text(), "its own");
    for name in names.iter().map(|name| crate::oauth::percent_encode(name)) {
        assert_eq!(house.get(&format!("/sync/file/{}/{name}", id(5))).status, 404, "{name}");
    }
    for n in 2..12 {
        assert_eq!(house.get(&format!("/file/{}/epub-{n}", id(5))).status, 404);
    }
    assert_eq!((house.get(&format!("/cover/{}", id(5))).status, house.get(&format!("/thumb/{}", id(5))).status), (404, 404));
    // a book whose only file is gone, or is a link that leads out: nothing to give, so no line,
    // though the library counts it
    let new = feed(&house, "/opds/new");
    assert_eq!((new.lines.len(), new.total), (2, Some(if cfg!(unix) { 4 } else { 3 })));
    assert_eq!(house.get(&format!("/file/{}/epub", id(7))).status, 404);
    assert_eq!((house.get(&format!("/file/{}/epub", id(6))).status, house.get(&format!("/cover/{}", id(6))).status), (404, 404));
}

#[test]
fn nobody_is_answered_without_the_password() {
    let house = house("password", 1);
    let ask = |address: &str, more: &str| house.say(&format!("GET {address} HTTP/1.1\r\nHost: {}\r\n{more}\r\n", house.at()));
    // without one, whatever is asked for, there or not: asked for the password, as often as it takes
    for address in ["/opds", "/opds/new", "/nothing", "/", "/sync", "/sync/books", &format!("/sync/card/{}", id(0)), &format!("/file/{}/epub", id(0)), &format!("/cover/{}", id(0))] {
        for _ in 0..3 {
            let refused = ask(address, "");
            assert_eq!((refused.status, refused.header("WWW-Authenticate")), (401, "Basic realm=\"Armarius\", charset=\"UTF-8\""), "{address}");
            assert_eq!(refused.text(), "This library has a password.");
        }
    }
    // ten wrong ones, then the address waits, even with the right one
    for _ in 0..10 {
        assert_eq!(ask("/opds", &basic("guess")).status, 401);
    }
    let waits = ask("/opds", &basic("guess"));
    assert_eq!(waits.status, 429);
    assert!((1..=61).contains(&waits.header("Retry-After").parse::<u32>().unwrap()));
    assert_eq!(ask("/opds", &basic(PASSWORD)).status, 429);
    // none of these is a caller of the day
    assert_eq!(house.server.state().today, []);
    // another password chosen begins anew; the one before is no use
    house.server.follow(&on(), Some("another"));
    assert_eq!((ask("/opds", &basic(PASSWORD)).status, ask("/opds", &basic("another")).status), (401, 200));
}

#[test]
fn a_call_to_another_name_is_refused() {
    let house = house("names", 1);
    let port = house.at().port();
    let ask = |host: &str| house.say(&format!("GET /opds HTTP/1.1\r\nHost: {host}\r\n{}\r\n", basic(PASSWORD)));
    for own in [format!("127.0.0.1:{port}"), format!("localhost:{port}"), "localhost".into()] {
        assert_eq!(ask(&own).status, 200, "{own}");
    }
    // (a page of the Web that made its own name lead here says that name, with the right password or not)
    for other in ["evil.example", "localhost.evil.example", "127.0.0.1.evil.example", "192.168.1.20", ""] {
        let refused = ask(&format!("{other}:{port}"));
        assert_eq!(refused.status, 421, "{other}");
        assert!(!refused.text().contains("Book"));
    }
    assert_eq!(house.say("GET /opds HTTP/1.1\r\n\r\n").status, 400);
}

#[test]
fn turned_off_it_is_closed_at_once() {
    let house = house("closed", 1);
    // (a file no connection holds in its buffers, half taken)
    fs::write(house.library.join("Author 000/Book/book.epub"), vec![7u8; 60 << 20]).unwrap();
    let at = house.at();
    let mut idle = TcpStream::connect(at).unwrap();
    let mut takes = TcpStream::connect(at).unwrap();
    // (said now: a Mac takes no such thing of a connection that was cut)
    for stream in [&idle, &takes] {
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    }
    takes.write_all(format!("GET /file/{}/epub HTTP/1.1\r\nHost: {at}\r\n{}\r\n", id(0), basic(PASSWORD)).as_bytes()).unwrap();
    let mut piece = [0u8; 1024];
    takes.read_exact(&mut piece).unwrap();
    for _ in 0..200 {
        if lock(&lock(&house.server.shared.open).as_ref().unwrap().connections).open.len() == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let begun = Instant::now();
    house.server.follow(&Served::default(), Some(PASSWORD));
    assert!(begun.elapsed() < Duration::from_secs(2), "{:?}", begun.elapsed());
    let state = house.server.state();
    assert_eq!((state.listening, state.failed, state.addresses.len()), (false, None, 0));
    // the port is free, whoever was connected is hung up on
    drop(TcpListener::bind(at).unwrap());
    for stream in [&mut idle, &mut takes] {
        let mut left = 0;
        let ended = loop {
            match stream.read(&mut piece) {
                Ok(0) => break true,
                Ok(n) => left += n,
                Err(error) => break !matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
            }
        };
        assert!(ended && left < 50 << 20, "{left}");
    }
    // and turned on again, it answers
    house.server.follow(&on(), Some(PASSWORD));
    assert_eq!(house.get("/opds").status, 200);
}

#[test]
fn what_comes_after_a_question_loses_no_answer() {
    let house = house("after", 1);
    // (some old programs end a question with a line too many; this one never stops)
    for more in [2, 3_000, 150_000] {
        let answered = house.say(&format!("GET /file/{}/epub HTTP/1.1\r\nHost: {}\r\n{}\r\n{}", id(0), house.at(), basic(PASSWORD), "\r\n".repeat(more / 2)));
        assert_eq!((answered.status, answered.body.len()), (200, 5_000), "{more}");
    }
}

/// Every file of a folder: its path, its size, its time and its bytes.
fn all_of(folder: &Path) -> BTreeMap<PathBuf, (std::time::SystemTime, Vec<u8>)> {
    let mut out = BTreeMap::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if !path.ends_with("index.db-shm") {
                // (what SQLite's readers of one file tell each other: memory shared, not kept)
                out.insert(path.clone(), (fs::metadata(&path).unwrap().modified().unwrap(), fs::read(&path).unwrap()));
            }
        }
    }
    out
}

#[test]
fn no_call_writes_anything() {
    let house = house("written", 60);
    // (what a KOReader says is written: `the_part_read_is_written_on_the_card_of_a_book_given`)
    house.server.follow(&Served { koreader: false, ..on() }, Some(PASSWORD));
    shelves::create(&house.library, &house.data, "Saga", Some(Search { query: "saga".into(), ..Default::default() }), &[], 0).unwrap();
    // (the window asks this of the index at the opening of a library: what it keeps of the readers)
    find::ask(&house.data, Some(&house.library), &find::Question { order: "added".into(), ..Default::default() }, 0).unwrap();
    let before = (all_of(&house.library), all_of(&house.data));
    assert!(before.0.len() > 100 && before.1.len() > 1);

    let mut addresses: Vec<String> =
        ["/", "/?by=title", "/search?q=book", "/web/read.js", "/opds", "/opds/opensearch.xml", "/opds/search?q=book", "/opds/search?q=", "/nothing", "/sync", "/sync/books", "/sync/books/none"]
            .map(String::from)
            .to_vec();
    for start in ["/opds/new", "/opds/authors", "/opds/series", "/opds/tags", "/opds/shelves"] {
        addresses.extend(to_the_end(&house, start).into_iter().take(3).flat_map(|line| line.links).map(|(_, href, _)| href));
    }
    addresses.extend([format!("/book/{}", id(0)), format!("/read/{}", id(0)), format!("/thumb/{}", id(1)), format!("/cover/{}", id(0))]);
    addresses.extend([format!("/sync/card/{}", id(0)), format!("/sync/cover/{}", id(0)), format!("/sync/file/{}/book.epub", id(0))]);
    for address in &addresses {
        for method in ["GET", "HEAD", "PUT", "POST", "DELETE", "MKCOL", "MOVE"] {
            house.ask(method, address, "Content-Length: 2\r\n\r\n{}");
        }
        house.say(&format!("GET {address} HTTP/1.1\r\nHost: evil.example\r\n\r\n"));
    }
    house.say("nonsense\r\n\r\n");
    let after = (all_of(&house.library), all_of(&house.data));
    for (before, after) in [(&before.0, &after.0), (&before.1, &after.1)] {
        assert_eq!(before.keys().collect::<Vec<_>>(), after.keys().collect::<Vec<_>>());
        for (path, was) in before {
            assert!(after[path] == *was, "{} was written", path.display());
        }
    }
}

#[test]
fn what_keeps_it_from_listening_is_said() {
    let (root, _, data) = made("taken", 1);
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = Server::new(&data, Some(other.local_addr().unwrap().to_string()), |_| {});
    let state = |server: &Server| (server.state().listening, server.state().failed);
    server.follow(&on(), Some(PASSWORD));
    assert_eq!(state(&server), (false, Some("servedPortTaken")));
    // without a password it listens nowhere, whatever the settings say
    for none in [None, Some(""), Some("  ")] {
        server.follow(&on(), none);
        assert_eq!(state(&server), (false, Some("servedNoPassword")));
    }
    // turned off, there is nothing to say
    server.follow(&Served::default(), Some(PASSWORD));
    assert_eq!(state(&server), (false, None));
    // the port let go of: it listens
    drop(other);
    server.follow(&on(), Some(PASSWORD));
    assert_eq!(state(&server), (true, None));

    // an address of the tests is this computer's alone
    for not in ["0.0.0.0:0", "192.168.1.20:8380", "nonsense"] {
        let server = Server::new(&data, Some(not.into()), |_| {});
        server.follow(&on(), Some(PASSWORD));
        assert_eq!(state(&server), (false, Some("servedFailed")), "{not}");
    }
    // the settings' own: this computer only, or the house (said, not listened at, in a test)
    let server = Server::new(&data, None, |_| {});
    assert_eq!(server.shared.place(&on()).unwrap().to_string(), "127.0.0.1:8380");
    assert_eq!(server.shared.place(&Served { reach: Reach::Network, port: 9000, ..on() }).unwrap().to_string(), "0.0.0.0:9000");
    index::close(&data);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn what_is_turned_off_is_not_there() {
    let house = house("switches", 1);
    let statuses =
        || ["/opds".to_string(), format!("/file/{}/epub", id(0)), format!("/thumb/{}", id(0)), "/".into(), format!("/read/{}", id(0)), "/web/read.js".into()].map(|address| house.get(&address).status);
    assert_eq!(statuses(), [200; 6]);
    // (from the next call on, the port staying the same)
    let at = house.at();
    house.server.follow(&Served { catalogue: false, ..on() }, Some(PASSWORD));
    assert_eq!((statuses(), house.at()), ([404, 200, 200, 200, 200, 200], at));
    house.server.follow(&Served { pages: false, ..on() }, Some(PASSWORD));
    assert_eq!(statuses(), [200, 200, 200, 404, 404, 404]);
    house.server.follow(&Served { catalogue: false, pages: false, ..on() }, Some(PASSWORD));
    assert_eq!(statuses(), [404; 6]);
    // what another Armarius takes has its own switch
    let sync = || ["/sync".to_string(), "/sync/books".into(), format!("/sync/file/{}/book.epub", id(0))].map(|address| house.get(&address).status);
    assert_eq!(sync(), [200; 3]);
    house.server.follow(&Served { armarius: false, ..on() }, Some(PASSWORD));
    assert_eq!((sync(), statuses()), ([404; 3], [200; 6]));
}

/// What another Armarius is given, as it is said (the taking itself is tried in `taking`).
#[test]
fn another_armarius_is_given_the_books_and_what_tells_that_one_changed() {
    let house = house("sync", 3);
    let ids = index::ids_by_uuid(&house.data).unwrap();
    let shelf = shelves::create(&house.library, &house.data, "Sea & sun", None, &[ids[&id(2)], ids[&id(0)]], 0).unwrap().id;
    shelves::create(&house.library, &house.data, "Empty", None, &[], 0).unwrap();
    let json = |address: &str| -> serde_json::Value {
        let answered = house.get(address);
        assert_eq!((answered.status, answered.header("Content-Type"), answered.header("Cache-Control")), (200, "application/json; charset=utf-8", "no-store"), "{address}");
        serde_json::from_slice(&answered.body).unwrap()
    };
    let said = json("/sync");
    assert_eq!((said["format"].as_u64(), said["books"].as_u64(), said["library"].as_str()), (Some(1), Some(3), Some(crate::folder::read_marker(&house.library).unwrap().id.as_str())));
    assert_eq!(said["shelves"], serde_json::json!([{ "id": shelf, "name": "Sea & sun", "books": 2 }]));
    let of = |list: &serde_json::Value| list.as_array().unwrap().iter().map(|book| (book["id"].as_str().unwrap().to_string(), book["stamp"].as_str().unwrap().to_string())).collect::<BTreeMap<_, _>>();
    let all = of(&json("/sync/books"));
    let on = of(&json(&format!("/sync/books/{shelf}")));
    assert_eq!((all.len(), on.keys().cloned().collect::<Vec<_>>()), (3, vec![id(0), id(2)]));
    for none in ["/sync/books/none", "/sync/books/..%2F..%2Farmarius", "/sync/other", "/sync/card/none", "/sync/card", "/sync/cover/none", "/sync/file/none/book.epub"] {
        assert_eq!(house.get(none).status, 404, "{none}");
    }

    let given = json(&format!("/sync/card/{}", id(0)));
    assert_eq!((given["stamp"].as_str(), given["cover"].as_bool()), (Some(all[&id(0)].as_str()), Some(true)));
    assert_eq!(given["card"]["title"], "Tom & \"Jerry\" <b>\u{1}'s");
    let names: Vec<&str> = given["files"].as_array().unwrap().iter().map(|file| file["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["book.epub", "book.kepub.epub", "Été 2.epub"], "those that are there");
    // a file by the name its card gives it, whole or from where one had come
    let second = format!("/sync/file/{}/{}", id(0), crate::oauth::percent_encode("Été 2.epub"));
    let whole = house.get(&second);
    assert!(whole.status == 200 && whole.body == bytes(2_000));
    let rest = house.ask("GET", &second, &format!("Range: bytes=4000-\r\nIf-Range: {}\r\n", whole.header("ETag")));
    assert!(rest.status == 206 && rest.body == bytes(2_000)[4_000..]);
    // and no other of the folder
    for name in ["gone.pdf", "book.json", "cover.jpg", "..%2F..%2Farmarius.json", "Book.epub.part"] {
        assert_eq!(house.get(&format!("/sync/file/{}/{name}", id(0))).status, 404, "{name}");
    }

    // a card written, or a cover, is another stamp
    std::thread::sleep(Duration::from_millis(5));
    fs::write(house.library.join("Author 001/Book").join(COVER_FILE), picture()).unwrap();
    index::scan(&house.library, &house.data, |_, _| {}).unwrap();
    let after = of(&json("/sync/books"));
    assert_eq!(after.iter().filter(|(id, stamp)| all[*id] != **stamp).map(|(id, _)| id.clone()).collect::<Vec<_>>(), [id(1)]);
    assert!(house.server.state().today.iter().any(|caller| caller.what == What::Armarius));
}

#[test]
fn the_window_is_told_who_called() {
    let house = house("callers", 1);
    let told = || lock(&house.told).len();
    let (before, begun) = (told(), Instant::now());
    for _ in 0..10 {
        house.get("/opds");
    }
    house.say(&format!("GET /opds HTTP/1.1\r\nHost: {}\r\nUser-Agent: Mozilla/5.0 (X11)\r\n{}\r\n", house.at(), basic(PASSWORD)));
    // (a browser: its pictures are the pages' too, not the catalogue's)
    for address in ["/".to_string(), format!("/thumb/{}", id(0))] {
        house.say(&format!("GET {address} HTTP/1.1\r\nHost: {}\r\nUser-Agent: Mozilla/5.0 (X11)\r\n{}\r\n", house.at(), basic(PASSWORD)));
    }
    house.get("/nothing");
    let today = house.server.state().today;
    let said: Vec<_> = today.iter().map(|caller| (caller.address.as_str(), caller.what, caller.name.as_deref(), caller.calls)).collect();
    assert_eq!(said, [("127.0.0.1", What::Pages, None, 2), ("127.0.0.1", What::Catalogue, None, 1), ("127.0.0.1", What::Catalogue, Some("KOReader"), 10)]);
    // told five seconds apart at most, and the last call is told too
    let all = || lock(&house.told).last().is_some_and(|state| state.today == today);
    while !all() && begun.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(all());
    let most = begun.elapsed().as_secs() / TELLS.as_secs() + 1;
    assert!((told() - before) as u64 <= most, "told {} times, {most} at most", told() - before);

    // as the window reads it
    let state = serde_json::to_value(house.server.state()).unwrap();
    assert_eq!(state["addresses"][0], format!("http://{}", house.at()));
    assert_eq!((&state["listening"], &state["failed"]), (&serde_json::json!(true), &serde_json::Value::Null));
    let mut caller = state["today"][2].clone();
    assert!(caller["last"].as_str().is_some_and(|last| last.ends_with('Z') && last.len() == 20));
    caller["last"] = "".into();
    assert_eq!(caller, serde_json::json!({ "address": "127.0.0.1", "what": "catalogue", "name": "KOReader", "calls": 10, "books": 0, "last": "" }));
}

#[test]
fn many_callers_at_once_are_all_answered() {
    let house = house("many", 30);
    std::thread::scope(|scope| {
        for n in 0..40 {
            let house = &house;
            scope.spawn(move || assert_eq!(house.get(if n % 2 == 0 { "/opds/new" } else { "/opds/search?q=book" }).status, 200));
        }
    });
    // and each gives its place back
    let begun = Instant::now();
    let open = || lock(&lock(&house.server.shared.open).as_ref().unwrap().connections).open.len();
    while open() > 0 && begun.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(open(), 0);
}

/// Connections that say nothing keep nobody of their address out (the review of 2026-12-29, finding
/// 5): the oldest gives its place to one that comes.
#[test]
fn callers_that_say_nothing_give_their_place() {
    let house = house("silent", 1);
    let mut silent: Vec<TcpStream> = (0..MOST_FROM_ONE).map(|_| TcpStream::connect(house.at()).unwrap()).collect();
    // (one that began to register, and does not say with what: the password is not asked yet)
    silent[0].write_all(format!("POST /kosync/users/create HTTP/1.1\r\nHost: {}\r\nContent-Length: 90\r\n\r\n", house.at()).as_bytes()).unwrap();
    std::thread::sleep(Duration::from_millis(1_500));
    for _ in 0..3 {
        assert_eq!(house.get("/opds").status, 200);
    }
}

/// A search is as long as the window's assistant may ask, and no longer (the review of 2026-12-29,
/// finding 8).
#[test]
fn a_search_has_a_longest_length() {
    let house = house("long", 1);
    let long = |letters: usize| "%C3%A9".repeat(letters);
    for address in ["/search?q=", "/opds/search?q="] {
        assert_eq!((house.get(&format!("{address}{}", long(500))).status, house.get(&format!("{address}{}", long(501))).status), (200, 400), "{address}");
    }
}

/// The window is told of the addresses made to wait (the review of 2026-12-29, finding 4).
#[test]
fn the_window_is_told_who_gave_wrong_passwords() {
    let house = house("wrong", 1);
    let waited = || serde_json::to_value(house.server.state()).unwrap()["waited"].clone();
    let guess = || house.say(&format!("GET /opds HTTP/1.1\r\nHost: {}\r\n{}\r\n", house.at(), basic("a guess"))).status;
    for _ in 0..9 {
        guess();
    }
    assert_eq!(waited(), serde_json::json!([]));
    guess();
    assert_eq!(waited(), serde_json::json!(["127.0.0.1"]));
    let begun = Instant::now();
    let told = || lock(&house.told).last().is_some_and(|state| serde_json::to_value(state).unwrap()["waited"] == serde_json::json!(["127.0.0.1"]));
    while !told() && begun.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(told());
    // another password chosen, it is over
    house.server.follow(&on(), Some("another one"));
    assert_eq!(waited(), serde_json::json!([]));
}

// ---------------------------------------------------------------- KOReader's progress

/// The MD5 of "sesame", as a KOReader sends it.
const KEY: &str = "c8dae1c50e092f3d877192fc555b1dcf";

/// One of KOReader's calls, by a user with this key: the status, what is said.
fn kosync(house: &House, method: &str, address: &str, user: &str, key: &str, body: &str) -> (u16, serde_json::Value) {
    let answered = house.say(&format!(
        "{method} /kosync{address} HTTP/1.1\r\nHost: {}\r\nAccept: application/vnd.koreader.v1+json\r\nx-auth-user: {user}\r\nx-auth-key: {key}\r\nContent-Length: {}\r\n\r\n{body}",
        house.at(),
        body.len()
    ));
    assert_eq!(answered.header("Content-Type"), "application/json", "{address}: {}", answered.status);
    (answered.status, serde_json::from_slice(&answered.body).unwrap())
}

fn says_read(document: &str, percentage: f64, device: &str) -> String {
    serde_json::json!({ "document": document, "progress": "/body/DocFragment[11]/body/p[7]/text().123", "percentage": percentage, "device": device, "device_id": "1A2B", "metadata": { "title": "x" } })
        .to_string()
}

/// The print KOReader makes of these bytes (`made` gives books of 5,000 bytes: three samples).
fn print(bytes: &[u8]) -> String {
    use md5::{Digest, Md5};
    let mut md5 = Md5::new();
    for at in [0, 1024, 4096] {
        md5.update(&bytes[at..bytes.len().min(at + 1024)]);
    }
    md5.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

fn card_of(house: &House, n: usize) -> Card {
    Card::read(&house.library.join(format!("Author {n:03}/Book"))).unwrap()
}

#[test]
fn a_koreader_signs_in_with_the_password() {
    let house = house("kosync-in", 1);
    let made = |password: &str| serde_json::json!({ "username": "Ann", "password": password }).to_string();
    // "Register": any name, with the password; again, the same
    for _ in 0..2 {
        assert_eq!(kosync(&house, "POST", "/users/create", "", "", &made(KEY)), (201, serde_json::json!({ "username": "Ann" })));
    }
    // "Login"
    assert_eq!(kosync(&house, "GET", "/users/auth", "Ann", KEY, ""), (200, serde_json::json!({ "authorized": "OK" })));
    assert_eq!(kosync(&house, "GET", "/users/auth", "ann", &KEY.to_uppercase(), "").0, 200);

    // a wrong one: the number KOReader knows, and a sentence it shows
    let (status, said) = kosync(&house, "GET", "/users/auth", "Ann", "5f4dcc3b5aa765d61d8327deb882cf99", "");
    assert_eq!((status, &said["code"]), (401, &2001.into()));
    assert!(said["message"].as_str().unwrap().starts_with("Wrong password"));
    let (status, said) = kosync(&house, "POST", "/users/create", "", "", &made("5f4dcc3b5aa765d61d8327deb882cf99"));
    assert!(status == 402 && said["message"].as_str().unwrap().starts_with("Wrong password"));
    // the password itself is no key, nor is a page's way of giving it; and the key opens nothing else
    assert_eq!(kosync(&house, "GET", "/users/auth", "Ann", PASSWORD, "").0, 401);
    assert_eq!(house.ask("GET", "/kosync/users/auth", "").status, 401);
    assert_eq!(house.say(&format!("GET /opds HTTP/1.1\r\nHost: {}\r\nx-auth-user: Ann\r\nx-auth-key: {KEY}\r\n\r\n", house.at())).status, 401);
    assert_eq!(house.say(&format!("GET /opds HTTP/1.1\r\nHost: {}\r\n{}\r\n", house.at(), basic(KEY))).status, 401);
    // no name, or one no server takes
    for name in ["", "  ", "a:b"] {
        assert_eq!(kosync(&house, "GET", "/users/auth", name, KEY, "").0, 401, "{name:?}");
    }
    assert_eq!(kosync(&house, "POST", "/users/create", "", "", &serde_json::json!({ "username": "a:b", "password": KEY }).to_string()).0, 403);
}

#[test]
fn ten_wrong_keys_and_a_koreader_waits() {
    let house = house("kosync-waits", 1);
    for _ in 0..5 {
        assert_eq!(kosync(&house, "GET", "/users/auth", "ann", "no", "").0, 401);
        assert_eq!(kosync(&house, "POST", "/users/create", "", "", r#"{"username":"ann","password":"no"}"#).0, 402);
    }
    // even the right one, there and everywhere: they are the same tries
    assert_eq!(kosync(&house, "GET", "/users/auth", "ann", KEY, "").0, 429);
    assert_eq!(house.ask("GET", "/opds", "").status, 429);
}

#[test]
fn a_place_is_given_back_to_another_device() {
    let house = house("kosync-place", 1);
    let document = "59d481d168cca6267322f150c5f6a2a3";
    let address = format!("/syncs/progress/{document}");
    // nobody said yet: an empty object, not a 404 (KOReader would take it for a fault)
    assert_eq!(kosync(&house, "GET", &address, "ann", KEY, ""), (200, serde_json::json!({})));
    let (status, said) = kosync(&house, "PUT", "/syncs/progress", "ann", KEY, &says_read(document, 0.4213, "Kobo_clara"));
    let at = said["timestamp"].as_i64().unwrap();
    assert_eq!((status, &said), (200, &serde_json::json!({ "document": document, "timestamp": at })));
    assert!((crate::now_secs() - at).abs() < 60);
    // the other device, the server begun again between the two
    let again = Server::new(&house.data, Some("127.0.0.1:0".into()), |_| {});
    house.server.stop();
    again.follow(&on(), Some(PASSWORD));
    let house = House { server: again, root: house.root.clone(), library: house.library.clone(), data: house.data.clone(), told: Arc::default(), synced: Arc::default(), written: Arc::default() };
    let whole =
        serde_json::json!({ "document": document, "percentage": 0.4213, "progress": "/body/DocFragment[11]/body/p[7]/text().123", "device": "Kobo_clara", "device_id": "1A2B", "timestamp": at });
    assert_eq!(kosync(&house, "GET", &address, "Ann", KEY, ""), (200, whole));
    // another name has a place of its own; the last one said is the one kept, though it goes back
    assert_eq!(kosync(&house, "GET", &address, "bob", KEY, ""), (200, serde_json::json!({})));
    kosync(&house, "PUT", "/syncs/progress", "ann", KEY, &says_read(document, 0.1, "PocketBook"));
    let (_, said) = kosync(&house, "GET", &address, "ann", KEY, "");
    assert_eq!((&said["percentage"], &said["device"]), (&0.1.into(), &"PocketBook".into()));
    // it is no book of the library's: nothing is written there
    assert!(card_of(&house, 0).reading.is_none() && lock(&house.written).is_empty());
}

#[test]
fn what_is_no_place_is_refused_as_koreader_s_server_does() {
    let house = house("kosync-refuses", 1);
    let put = |body: &str| {
        let (status, said) = kosync(&house, "PUT", "/syncs/progress", "ann", KEY, body);
        (status, said["code"].as_u64().unwrap_or(0))
    };
    assert_eq!((put("{"), put("[1]"), put("5"), put("")), ((400, 103), (400, 104), (400, 104), (400, 103)));
    let (long, longer) = ("a".repeat(201), "b".repeat(5_000));
    for (field, value, code) in [
        ("document", serde_json::Value::Null, 2004),
        ("document", "".into(), 2004),
        ("document", "a:b".into(), 2004),
        ("document", "../../config".into(), 2007),
        ("document", "a-b".into(), 2007),
        ("document", long.clone().into(), 2007),
        ("percentage", serde_json::Value::Null, 2003),
        ("percentage", "half".into(), 2003),
        ("percentage", "NaN".into(), 2003),
        ("progress", serde_json::Value::Null, 2003),
        ("progress", longer.into(), 2003),
        ("device", serde_json::json!({}), 2003),
        ("device", long.into(), 2003),
    ] {
        let mut said: serde_json::Value = serde_json::from_str(&says_read("abc", 0.5, "Kobo")).unwrap();
        said[field] = value;
        assert_eq!(put(&said.to_string()), (403, code), "{field}: {}", said[field]);
    }
    // a page's number, a part written as text and no identity: taken, as there
    assert_eq!(put(r#"{"document":"abc","progress":12,"percentage":"0.5","device":"Kobo"}"#).0, 200);
    assert_eq!(kosync(&house, "GET", "/syncs/progress/abc", "ann", KEY, "").1["progress"], "12");
    for (method, address) in
        [("DELETE", "/users/me"), ("PUT", "/users/password"), ("GET", ""), ("GET", "/syncs/progress"), ("POST", "/syncs/progress"), ("GET", "/syncs/progress/a-b"), ("GET", "/healthcheck")]
    {
        assert_eq!(kosync(&house, method, address, "ann", KEY, "").0, 404, "{method} {address}");
    }
    assert!(!house.data.join("kosync-books.json").exists());
}

#[test]
fn the_part_read_is_written_on_the_card_of_a_book_given() {
    let house = house("kosync-card", 4);
    let given = house.get(&format!("/file/{}/epub", id(1)));
    let document = print(&given.body);
    let put = |document: &str, part: f64, device: &str| assert_eq!(kosync(&house, "PUT", "/syncs/progress", "ann", KEY, &says_read(document, part, device)).0, 200);
    let read = |n: usize| card_of(&house, n).reading.map(|reading| (reading.status, reading.percent, reading.source));
    let before = (all_of(&house.library), all_of(&house.data));

    put(&document, 0.4213, "Kobo_clara");
    assert_eq!(read(1), Some(("reading".into(), Some(42), Some("Kobo_clara".into()))));
    let number = index::by_card_id(&house.data, &id(1)).unwrap().unwrap().id;
    // the window is told which book, and the index has it
    assert_eq!(*lock(&house.written), [number]);
    assert_eq!(index::books(&house.data, &[number]).unwrap()[0].read.as_deref(), Some("reading"));
    // (the same part again writes nothing; it follows the reader, back too)
    put(&document, 0.4249, "Kobo_clara");
    assert_eq!(*lock(&house.written), [number]);
    put(&document, 0.3, "Poke\nBook\u{7}");
    assert_eq!(read(1), Some(("reading".into(), Some(30), Some("PokeBook".into()))));
    // the last page does not mark a book read, and nothing said takes that away from one that is
    put(&document, 1.0, "Kobo_clara");
    assert_eq!(read(1), Some(("reading".into(), Some(100), Some("Kobo_clara".into()))));
    let mut card = card_of(&house, 1);
    card.reading = Some(crate::folder::card::Reading { status: "read".into(), percent: Some(100), date: None, source: None });
    card.write(&house.library.join("Author 001/Book")).unwrap();
    put(&document, 0.2, "Kobo_clara");
    assert_eq!(read(1), Some(("read".into(), Some(100), None)));

    // one set aside in the library is taken up again once a new part is said (late or not: the call
    // does not tell), and not by the part already known
    let mut card = card_of(&house, 1);
    card.reading = Some(crate::folder::card::Reading { status: "reading".into(), percent: Some(20), date: None, source: None });
    card.aside = Some("2026-12-01T10:00:00Z".into());
    card.write(&house.library.join("Author 001/Book")).unwrap();
    put(&document, 0.2, "Kobo_clara");
    assert!(card_of(&house, 1).aside.is_some());
    put(&document, 0.5, "Kobo_clara");
    assert_eq!((read(1).map(|reading| reading.1), card_of(&house, 1).aside), (Some(Some(50)), None));
    // (that word was the user's: the card is kept as it was, and the book's page takes it back)
    let kept = crate::folder::card::history(&house.library.join("Author 001/Book"));
    assert_eq!(kept.len(), 1);
    assert!(fs::read_to_string(&kept[0].card).unwrap().contains("2026-12-01T10:00:00Z"));

    // a book this server did not give, one not begun, one said by its file's name: on no card
    house.get(&format!("/file/{}/epub", id(2)));
    put(&print(&bytes(2)), 0.001, "Kobo_clara");
    put(&print(&bytes(3)), 0.5, "Kobo_clara");
    put("0123456789abcdef0123456789abcdef", 0.5, "Kobo_clara");
    assert_eq!((read(0), read(2), read(3)), (None, None, None));

    // and of all there is, one card, the index and the two files were written
    let after = (all_of(&house.library), all_of(&house.data));
    type Files = BTreeMap<PathBuf, (std::time::SystemTime, Vec<u8>)>;
    let changed = |before: &Files, after: &Files| -> Vec<String> {
        after
            .iter()
            .filter(|(path, now)| before.get(*path) != Some(now))
            .map(|(path, _)| path.file_name().unwrap().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with("library.db") && !name.starts_with("index.db"))
            .collect()
    };
    assert_eq!(changed(&before.0, &after.0), ["book.json", &format!("{}-book.json", kept[0].stamp)]);
    assert_eq!(changed(&before.1, &after.1).into_iter().collect::<HashSet<_>>(), HashSet::from(["kosync-books.json".to_string(), "kosync-places.json".to_string()]));
}

/// A person of the library is known by the name they give: KOReader's part read is theirs, and the
/// catalogue has their shelves.
#[test]
fn a_person_is_known_by_the_name_they_give() {
    use crate::folder::people;
    let house = house("kosync-person", 3);
    let document = print(&house.get(&format!("/file/{}/epub", id(1))).body);
    let put = |user: &str, part: f64| assert_eq!(kosync(&house, "PUT", "/syncs/progress", user, KEY, &says_read(&document, part, "Kobo")).0, 200);
    let first = || card_of(&house, 1).reading.and_then(|reading| reading.percent);
    let number = index::by_card_id(&house.data, &id(1)).unwrap().unwrap().id;
    shelves::put(&house.library, &house.data, "to-read", &[number], true, 0).unwrap();
    put("zoe", 0.2);
    assert_eq!(first(), Some(20), "alone, any name is the first's");

    let zoe = people::add(&house.library, "Zoé", 0).unwrap()[1].id.clone();
    let hers = || people::marks_of(&house.library, &zoe).unwrap().card(&id(1)).reading.and_then(|reading| reading.percent);
    put("Zoe", 0.4);
    put("ann", 0.3);
    assert_eq!((first(), hers()), (Some(20), Some(40)), "nobody there is called Ann");

    let listed = |user: &str| {
        let said = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{PASSWORD}"));
        house.say(&format!("GET /opds/shelves HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Basic {said}\r\n\r\n")).text().contains("To read")
    };
    assert_eq!((listed("ann"), listed("zoé")), (false, false));
    let ann = people::Change { name: Some("Ann".into()), ..Default::default() };
    people::change(&house.library, people::FIRST, &ann, 0).unwrap();
    put("ann", 0.3);
    assert_eq!((first(), hers(), listed("ann"), listed("zoé")), (Some(30), Some(40), true, false));

    // the list of people not there for a moment: what she reads then is not the first's
    let (list, aside) = (house.library.join(".armarius/people.json"), house.root.join("people.json"));
    fs::rename(&list, &aside).unwrap();
    put("zoe", 0.7);
    assert_eq!((first(), listed("zoe")), (Some(30), false));
    fs::rename(&aside, &list).unwrap();

    // given another name in the window, she is still known by the one her e-reader signs in with
    let named = people::Change { name: Some("Zélie".into()), ..Default::default() };
    people::change(&house.library, &zoe, &named, 0).unwrap();
    put("zoe", 0.45);
    assert_eq!((first(), hers()), (Some(30), Some(45)));
    put("zelie", 0.4);

    people::remove(&house.library, &zoe, 0).unwrap();
    put("zoé", 0.9);
    assert_eq!((first(), hers()), (Some(30), Some(40)), "a name removed is nobody's");
}

#[test]
fn a_place_is_kept_though_the_card_cannot_be_written() {
    let house = house("kosync-gone", 2);
    let document = print(&house.get(&format!("/file/{}/epub", id(1))).body);
    let away = house.root.join("away");
    fs::rename(&house.library, &away).unwrap();
    assert_eq!(kosync(&house, "PUT", "/syncs/progress", "ann", KEY, &says_read(&document, 0.5, "Kobo")).0, 200);
    assert_eq!(kosync(&house, "GET", &format!("/syncs/progress/{document}"), "ann", KEY, "").1["percentage"], 0.5);
    fs::rename(&away, &house.library).unwrap();
    // the next one said is on the card
    kosync(&house, "PUT", "/syncs/progress", "ann", KEY, &says_read(&document, 0.6, "Kobo"));
    assert_eq!(card_of(&house, 1).reading.unwrap().percent, Some(60));
}

/// A card that cannot be written is a fault, noted; the devices agree all the same.
#[test]
fn a_damaged_card_is_a_fault_and_is_left_as_it_is() {
    let house = house("kosync-damaged", 1);
    let document = print(&house.get(&format!("/file/{}/epub", id(0))).body);
    let card = house.library.join("Author 000/Book/book.json");
    fs::write(&card, "{ \"format\": 1, ").unwrap();
    assert_eq!(kosync(&house, "PUT", "/syncs/progress", "ann", KEY, &says_read(&document, 0.5, "Kobo")).0, 200);
    assert!(kosync::on_the_card(&house.server.shared, &document, 0.5, "Kobo", 0).is_err());
    assert_eq!(fs::read_to_string(&card).unwrap(), "{ \"format\": 1, ");
    assert!(lock(&house.written).is_empty());
}

#[test]
fn of_two_books_with_one_file_the_first_taken_has_the_part_read() {
    let house = house("kosync-twins", 3);
    let folder = |n: usize| house.library.join(format!("Author {n:03}/Book"));
    fs::copy(folder(1).join("book.epub"), folder(2).join("book.epub")).unwrap();
    let document = print(&house.get(&format!("/file/{}/epub", id(1))).body);
    assert_eq!(print(&house.get(&format!("/file/{}/epub", id(2))).body), document);
    let put = |part: f64| kosync(&house, "PUT", "/syncs/progress", "ann", KEY, &says_read(&document, part, "Kobo"));
    let percent = |n: usize| card_of(&house, n).reading.and_then(|reading| reading.percent);
    put(0.4);
    assert_eq!((percent(1), percent(2)), (Some(40), None));
    // the first gone from the library, the other has it
    fs::rename(folder(1), house.root.join("gone")).unwrap();
    index::scan(&house.library, &house.data, |_, _| {}).unwrap();
    put(0.6);
    assert_eq!(percent(2), Some(60));
}

#[test]
fn koreader_s_progress_turned_off_is_not_there_and_remembers_nothing() {
    let house = house("kosync-off", 1);
    house.server.follow(&Served { koreader: false, ..on() }, Some(PASSWORD));
    house.get(&format!("/file/{}/epub", id(0)));
    assert_eq!(kosync(&house, "GET", "/users/auth", "ann", KEY, "").0, 404);
    assert_eq!(kosync(&house, "PUT", "/syncs/progress", "ann", KEY, &says_read("abc", 0.5, "Kobo")).0, 404);
    assert!(!house.data.join("kosync-books.json").exists() && !house.data.join("kosync-places.json").exists());
    // turned on, its calls are said to the window as its own
    house.server.follow(&on(), Some(PASSWORD));
    kosync(&house, "GET", "/users/auth", "ann", KEY, "");
    assert_eq!((house.server.state().today[0].what, &house.server.state().today[0].name), (What::Koreader, &None));
}

/// Among several people, another Armarius is given the shelves the catalogue gives to the same name.
#[test]
fn another_armarius_is_given_no_shelf_of_someone_else() {
    let house = house("sync-people", 3);
    let ids = index::ids_by_uuid(&house.data).unwrap();
    let everyones = shelves::create(&house.library, &house.data, "Sea", None, &[ids[&id(2)]], 0).unwrap().id;
    shelves::put(&house.library, &house.data, shelves::TO_READ, &[ids[&id(0)]], true, 0).unwrap();
    let given = || -> Vec<String> {
        let said: serde_json::Value = serde_json::from_slice(&house.get("/sync").body).unwrap();
        said["shelves"].as_array().unwrap().iter().map(|shelf| shelf["id"].as_str().unwrap().to_string()).collect()
    };
    let to_read = format!("/sync/books/{}", shelves::TO_READ);
    let mut both = vec![shelves::TO_READ.to_string(), everyones.clone()];
    let mut alone = given();
    both.sort();
    alone.sort();
    assert_eq!((alone, house.get(&to_read).status), (both, 200), "alone, every name is the first's");

    people::add(&house.library, "Zoé", 0).unwrap();
    assert_eq!((given(), house.get(&to_read).status), (vec![everyones.clone()], 404));
    let on: serde_json::Value = serde_json::from_slice(&house.get(&format!("/sync/books/{everyones}")).body).unwrap();
    let every: serde_json::Value = serde_json::from_slice(&house.get("/sync/books").body).unwrap();
    assert_eq!((on.as_array().unwrap().len(), every.as_array().unwrap().len()), (1, 3));
}
