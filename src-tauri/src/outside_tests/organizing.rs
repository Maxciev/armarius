//! "To organize", whole: a batch of two books, from the sources asked (`folder::gather::run`) to
//! the proposals (`sorting`), the user's choices, the cards, the covers and the folders written
//! (`folder::apply`), and all of it taken back. The sources are a small server on this computer
//! (`net::testing::stand_in_for_the_internet`), which notes what it is asked: nothing outside the
//! computer is. The pauses between two requests to one source are the real ones: some seconds.

use super::{jpeg, scratch};
use crate::folder::card::{BookFile, CARD_FORMAT, COVER_FILE, Card, SeriesRef};
use crate::folder::{apply, gather, index};
use crate::net::testing::stand_in_for_the_internet;
use crate::sorting::review::{self, BookChoice};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// 2026-11-23, 10:30 UTC.
const NOW: i64 = 1_795_429_800;
const NOTHING: &str = r#"{"error": "nothing here"}"#;
const SUMMARY: &str = "Death takes on an apprentice, who learns that ushering souls into the next world is a trade like another, \
    until he meets a princess whose time has come and cannot bring himself to do what the work asks of him.";

/// What the sources of the test say of a request, its address as the internet would have it
/// (`host/path?query`): the status, and the body.
fn said(address: &str, cover: &[u8]) -> (u16, Vec<u8>) {
    let json = |value: serde_json::Value| (200, value.to_string().into_bytes());
    let page = |html: &str| (200, html.as_bytes().to_vec());
    let (place, query) = address.split_once('?').unwrap_or((address, ""));
    match place {
        "www.isfdb.org/cgi-bin/ea.cgi" if query.contains("Pratchett") => page(r#"<a href="https://www.isfdb.org/cgi-bin/title.cgi?1234" dir="ltr">Mort</a>"#),
        // (an author it does not know: a page with no title)
        "www.isfdb.org/cgi-bin/ea.cgi" => page("<p>No such author</p>"),
        "www.isfdb.org/cgi-bin/title.cgi" if query == "1234" => page(
            "<div>Author Directory</div>\n<b>Title:</b> Mort<br>\n<b>Author:</b> <a>Terry Pratchett</a><br>\n<b>Date:</b> 1987-11-12<br>\n<b>Type:</b> NOVEL<br>\n\
             <b>Series:</b> <a href=\"https://www.isfdb.org/cgi-bin/pe.cgi?500\">Discworld</a><br>\n<b>Series Number:</b> 4<br>\n<b>Language:</b> English<br>\n",
        ),
        "www.isfdb.org/cgi-bin/pe.cgi" if query == "500" => page(
            r#"<ul><li>4 <a class="italic" href="https://www.isfdb.org/cgi-bin/title.cgi?1234" dir="ltr">Mort</a> (<b>1987</b>) <b>by</b> <a href="https://www.isfdb.org/cgi-bin/ea.cgi?185" dir="ltr">Terry Pratchett</a>
               <li>5 <a class="italic" href="https://www.isfdb.org/cgi-bin/title.cgi?1235" dir="ltr">Sourcery</a> (<b>1988</b>) <b>by</b> <a href="https://www.isfdb.org/cgi-bin/ea.cgi?185" dir="ltr">Terry Pratchett</a></ul>"#,
        ),
        "itunes.apple.com/search" if query.contains("Mort%20") => json(serde_json::json!({ "resultCount": 1, "results": [{
            "trackId": 77, "trackName": "Mort", "artistName": "Terry Pratchett", "releaseDate": "2009-10-13T07:00:00Z", "description": SUMMARY,
            "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/mort/100x100bb.jpg", "trackViewUrl": "https://books.apple.com/us/book/id77", "genres": ["Fantasy"],
        }] })),
        "itunes.apple.com/search" => json(serde_json::json!({ "resultCount": 0, "results": [] })),
        // (the picture measured, then the one written)
        "is1-ssl.mzstatic.com/image/thumb/mort/3000x3000bb.jpg" | "is1-ssl.mzstatic.com/image/thumb/mort/1000x1500bb.jpg" => (200, cover.to_vec()),
        "openlibrary.org/search.json" => json(serde_json::json!({ "numFound": 0, "docs": [] })),
        "www.googleapis.com/books/v1/volumes" => json(serde_json::json!({ "totalItems": 0 })),
        "en.wikipedia.org/w/api.php" => json(serde_json::json!({ "query": { "search": [] } })),
        "catalogue.bnf.fr/api/SRU" => page(
            r#"<?xml version="1.0" encoding="UTF-8"?><srw:searchRetrieveResponse xmlns:srw="http://www.loc.gov/zing/srw/"><srw:records>
<srw:record><srw:recordData><mxc:record xmlns:mxc="info:lc/xmlns/marcxchange-v2" format="UNIMARC" id="ark:/12148/cb1" type="Bibliographic">
<mxc:datafield tag="100" ind1=" " ind2=" "><mxc:subfield code="a">19790112d1979    m  y0frey50      ba</mxc:subfield></mxc:datafield>
<mxc:datafield tag="101" ind1="0" ind2=" "><mxc:subfield code="a">fre</mxc:subfield></mxc:datafield>
<mxc:datafield tag="200" ind1="1" ind2=" "><mxc:subfield code="a">Le phare des sables</mxc:subfield><mxc:subfield code="b">Texte imprimé</mxc:subfield></mxc:datafield>
<mxc:datafield tag="461" ind1=" " ind2="0"><mxc:subfield code="t">Les gardiens du sel.</mxc:subfield><mxc:subfield code="v">2</mxc:subfield></mxc:datafield>
<mxc:datafield tag="700" ind1=" " ind2="|"><mxc:subfield code="a">Lestrade</mxc:subfield><mxc:subfield code="b">Anne</mxc:subfield><mxc:subfield code="4">070</mxc:subfield></mxc:datafield>
</mxc:record></srw:recordData></srw:record></srw:records></srw:searchRetrieveResponse>"#,
        ),
        _ => (404, NOTHING.into()),
    }
}

/// A server that answers as `said`, each request on a thread of its own: its address, and what it
/// was asked, in order.
fn sources(cover: Vec<u8>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let noted = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let (noted, cover) = (noted.clone(), cover.clone());
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let _ = reader.read_line(&mut line);
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
                        break;
                    }
                }
                let address = line.split(' ').nth(1).unwrap_or("").trim_start_matches('/').to_string();
                let (status, body) = said(&address, &cover);
                noted.lock().unwrap().push(address);
                let _ = write!(stream, "HTTP/1.1 {status} Answer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&body);
            });
        }
    });
    (at, asked)
}

/// Every file of a folder, by its path in it, with its bytes.
fn files(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut left = vec![folder.to_path_buf()];
    while let Some(dir) = left.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                left.push(path);
            } else {
                found.insert(path.strip_prefix(folder).unwrap().to_string_lossy().replace('\\', "/"), fs::read(&path).unwrap());
            }
        }
    }
    found
}

#[test]
fn a_batch_goes_from_the_sources_to_the_cards_and_back() {
    let root = scratch("organizing");
    let (library, data) = (root.join("library"), root.join("data"));
    crate::folder::ensure_marker(&library, 0).unwrap();
    let book = |folder: &str, card: Card| {
        let dir = library.join(folder);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(&card.files[0].name), b"the book").unwrap();
        fs::write(dir.join(COVER_FILE), jpeg(200, 300)).unwrap();
        card.write(&dir).unwrap();
    };
    let file = |name: &str| vec![BookFile { name: name.into(), format: "EPUB".into(), size: 8, sha256: None, converted: None }];
    book(
        "Terry Pratchett/Mort [4]",
        Card {
            format: CARD_FORMAT,
            id: "card-mort".into(),
            title: "Mort [4]".into(),
            authors: vec!["Terry Pratchett".into()],
            languages: vec!["eng".into()],
            published: Some("2009-10-13".into()),
            cover: Some(COVER_FILE.into()),
            files: file("Mort [4] - Terry Pratchett.epub"),
            ..Default::default()
        },
    );
    book(
        "Anne Lestrade/Le phare des sables",
        Card {
            format: CARD_FORMAT,
            id: "card-phare".into(),
            title: "Le phare des sables".into(),
            authors: vec!["Anne Lestrade".into()],
            languages: vec!["fra".into()],
            published: Some("1998-01-01".into()),
            cover: Some(COVER_FILE.into()),
            files: file("Le phare des sables - Anne Lestrade.epub"),
            ..Default::default()
        },
    );
    index::scan(&library, &data, |_, _| {}).unwrap();
    let number = |card: &str| index::by_card_id(&data, card).unwrap().unwrap().id;
    let (mort, phare) = (number("card-mort"), number("card-phare"));
    let before = files(&library);

    // --- Collected: every source asked about the two books, on the server of the test only
    let cover = jpeg(1000, 1500);
    let (at, asked) = sources(cover.clone());
    let _standing = stand_in_for_the_internet(&at);
    let steps = Mutex::new(Vec::new());
    let progress = |done: usize, total: usize, what: &str| steps.lock().unwrap().push((done, total, what.to_string()));
    let batch = gather::run(&library, &data, "Two books", &[mort, phare], (None, None), NOW, Arc::new(AtomicBool::new(false)), progress).unwrap();
    let steps = steps.into_inner().unwrap();
    assert_eq!((steps.first().unwrap().0, steps.last().unwrap().0, steps.last().unwrap().1), (0, 2, 2));
    assert!(steps.iter().any(|(_, _, what)| what == "Mort [4] · Apple Books") && steps.iter().any(|(_, _, what)| what == "Le phare des sables · BnF"), "{steps:?}");
    let requests = asked.lock().unwrap().clone();
    for (source, times) in [
        ("www.isfdb.org/cgi-bin/ea.cgi?Terry%20Pratchett", 1),
        ("www.isfdb.org/cgi-bin/ea.cgi?Anne%20Lestrade", 1),
        ("itunes.apple.com/search?term=Mort%20", 2),
        ("itunes.apple.com/search?term=Le%20phare", 1),
        ("openlibrary.org/search.json", 2),
        ("www.googleapis.com/books/v1/volumes", 2),
        // the national catalogue of France about the book in French alone, Wikipedia in English about the other
        ("catalogue.bnf.fr/api/SRU", 1),
        ("en.wikipedia.org/w/api.php", 1),
        // no key, no question
        ("api.hardcover.app", 0),
    ] {
        assert_eq!(requests.iter().filter(|r| r.starts_with(source)).count(), times, "{source} in {requests:#?}");
    }
    assert!(batch.warnings.is_empty(), "{:?}", batch.warnings);
    assert_eq!(batch.cards, BTreeMap::from([(mort, "card-mort".to_string()), (phare, "card-phare".to_string())]));

    // --- Arbitrated: what each source said, field by field, with where it comes from
    let decision = |id: i64| batch.batch.books.iter().find(|d| d.id == id).unwrap();
    let from = |id: i64, field: &str| decision(id).sources.get(field).map(|s| s[0].code.clone()).unwrap_or_default();
    let m = decision(mort);
    assert_eq!((m.proposed.title.as_str(), m.proposed.series.as_deref(), m.proposed.series_index), ("Mort", Some("Discworld"), Some(4.0)));
    assert_eq!((m.proposed.pubdate.as_deref(), from(mort, "pubdate").as_str(), from(mort, "series").as_str()), (Some("1987-11-01"), "isfdb", "isfdb"));
    assert!(m.proposed.comments_html.as_deref().is_some_and(|c| c.contains("Death takes on an apprentice")), "{:?}", m.proposed.comments_html);
    assert_eq!((m.cover_recommended.as_deref(), m.covers.len(), m.covers[0].w, m.covers[0].h), (Some("apple:us:77"), 1, 1000, 1500));
    let p = decision(phare);
    assert_eq!((p.proposed.series.as_deref(), p.proposed.series_index), (Some("Les Gardiens du sel"), Some(2.0)));
    assert_eq!((p.proposed.pubdate.as_deref(), from(phare, "pubdate").as_str(), from(phare, "series").as_str()), (Some("1979-01-01"), "bnfOldest", "bnf"));
    assert_eq!(p.cover_recommended, None);

    // the page is given the same batch when it opens it again, each book with its number; the library is untouched
    let again = apply::placed(&data, review::load(&data, &batch.id).unwrap());
    assert_eq!(again.batch.books.iter().map(|d| (d.id, d.proposed.clone())).collect::<Vec<_>>(), batch.batch.books.iter().map(|d| (d.id, d.proposed.clone())).collect::<Vec<_>>());
    assert_eq!(again.in_library, Some(BTreeMap::from([(mort, mort), (phare, phare)])));
    assert!(files(&library) == before, "collecting wrote in the library");

    // --- Validated, one book, its summary refused; then written: that book alone
    let validated = |refused: &[&str]| BookChoice { status: "validated".into(), refused: refused.iter().map(|f| f.to_string()).collect(), ..Default::default() };
    let status = |id: i64| review::load(&data, &batch.id).unwrap().choices.get(&id).map(|c| c.status.clone()).unwrap_or_default();
    review::set_choice(&data, &batch.id, mort, validated(&["comments"])).unwrap();
    let written = apply::apply_batch(&library, &data, &batch.id, NOW, &apply::download_cover, |_, _| {}).unwrap();
    assert!(written.failed.is_empty(), "{:?}", written.failed.iter().map(|f| (&f.title, f.code, &f.detail)).collect::<Vec<_>>());
    assert_eq!(written.applied.iter().map(|w| w.book).collect::<Vec<_>>(), [mort]);
    let applied = &written.applied[0].applied;
    assert_eq!((applied.fields.join(" "), applied.cover, applied.folder.as_str()), ("title series pubdate tags".into(), true, "Terry Pratchett/Mort"));
    assert_eq!(asked.lock().unwrap().last().map(String::as_str), Some("is1-ssl.mzstatic.com/image/thumb/mort/1000x1500bb.jpg"));
    let dir = library.join("Terry Pratchett/Mort");
    let card = Card::read(&dir).unwrap();
    assert_eq!((card.id.as_str(), card.title.as_str(), card.published.as_deref(), card.description.as_deref()), ("card-mort", "Mort", Some("1987-11-01"), None));
    assert_eq!(card.series, Some(SeriesRef { name: "Discworld".into(), index: Some(4.0) }));
    // (the book had no tag: the store's genre, in Armarius's words)
    assert!(card.tags.iter().any(|t| t == "Fantasy") && m.proposed.tags.as_ref() == Some(&card.tags), "{:?}, proposed {:?}", card.tags, m.proposed.tags);
    assert_eq!(card.organized.as_deref(), Some("2026-11-23T10:30:00Z"));
    assert!(fs::read(dir.join(COVER_FILE)).unwrap() == cover, "the cover written is not the one the store gave");
    assert_eq!(fs::read(dir.join("Mort - Terry Pratchett.epub")).unwrap(), b"the book");
    assert!(!library.join("Terry Pratchett/Mort [4]").exists());
    let shown = |id: i64| index::load(&data).unwrap().into_iter().find(|b| b.id == id).unwrap();
    assert_eq!((shown(mort).title.as_str(), shown(mort).organized), ("Mort", true));
    // the book not validated is as it was, to its last byte
    let of_phare = |all: &BTreeMap<String, Vec<u8>>| all.iter().filter(|(path, _)| path.starts_with("Anne Lestrade/")).map(|(path, bytes)| (path.clone(), bytes.clone())).collect::<Vec<_>>();
    assert!(of_phare(&files(&library)) == of_phare(&before), "a book not validated was written");
    assert_eq!((status(mort).as_str(), status(phare).as_str()), ("applied", ""));

    // the other one, then: the first is not written again
    review::set_choice(&data, &batch.id, phare, validated(&[])).unwrap();
    let written = apply::apply_batch(&library, &data, &batch.id, NOW + 60, &apply::download_cover, |_, _| {}).unwrap();
    assert_eq!((written.applied.iter().map(|w| w.book).collect::<Vec<_>>(), written.failed.len()), (vec![phare], 0));
    let card = Card::read(&library.join(&written.applied[0].applied.folder)).unwrap();
    assert_eq!((card.series.map(|s| (s.name, s.index)), card.published.as_deref()), (Some(("Les Gardiens du sel".into(), Some(2.0))), Some("1979-01-01")));

    // --- Taken back, book by book: the cards, the covers, the names and the folders of before
    assert_eq!(apply::revert_in_batch(&library, &data, &batch.id, mort).unwrap().title, "Mort [4]");
    assert_eq!((status(mort).as_str(), status(phare).as_str()), ("pending", "applied"));
    apply::revert_in_batch(&library, &data, &batch.id, phare).unwrap();
    assert_eq!(status(phare), "pending");
    let mut after = files(&library);
    // (one thing is left: the store's cover, kept in reserve; the book's own is in use, and only
    // there: its copy put in reserve when the store's was written is gone. Session 75d of the audit)
    assert!(after.remove("Terry Pratchett/Mort [4]/extras/cover-reserve.jpg") == Some(cover), "the reserve is not the store's cover");
    assert_eq!(after.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
    for (path, bytes) in &before {
        assert!(&after[path] == bytes, "{path} is not as it was:\n{}", String::from_utf8_lossy(&after[path]));
    }
    assert_eq!((shown(mort).title.as_str(), shown(mort).organized, shown(phare).organized), ("Mort [4]", false, false));

    // nothing asked that the test did not foresee
    let unforeseen: Vec<String> = asked.lock().unwrap().iter().filter(|address| said(address, &[]).0 != 200).cloned().collect();
    assert!(unforeseen.is_empty(), "{unforeseen:?}");
    index::close(&data);
    let _ = fs::remove_dir_all(&root);
}
