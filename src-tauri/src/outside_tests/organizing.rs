//! "To organize", whole: a batch of two books, from the sources asked (`folder::gather::run`) to
//! the proposals (`sorting`), the user's choices, the cards, the covers and the folders written
//! (`folder::apply`), and all of it taken back. The sources are a small server on this computer
//! (`net::testing::stand_in_for_the_internet`), which notes what it is asked: nothing outside the
//! computer is. The pauses between two requests to one source are the real ones: some seconds.

use super::{jpeg, scratch};
use crate::folder::card::{BookFile, CARD_FORMAT, COVER_FILE, Card, SeriesRef};
use crate::folder::rules::{self, Rules};
use crate::folder::{apply, gather, index};
use crate::net::testing::stand_in_for_the_internet;
use crate::releases::isfdb::{backup::dump_of, file::keep_for_a_test};
use crate::sorting::evidence::Guess;
use crate::sorting::proposal::Proposal;
use crate::sorting::review::{self, Answer, BookChoice, OwnValues};
use crate::sorting::{Decision, Message};
use crate::z3950::testing as z3950;
use serde_json::json;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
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

/// ISFDB's file: two books of a series, by an author it knows.
fn isfdb() -> String {
    dump_of(&[
        ("languages", "(17,'eng')".into()),
        ("authors", "(185,'Terry Pratchett',17)".into()),
        ("series", "(500,'Discworld',NULL,NULL)".into()),
        ("titles", "(1234,'Mort','NOVEL',0,500,'4',NULL,'1987-11-12',17,NULL,'No')".into()),
        ("titles", "(1235,'Sourcery','NOVEL',0,500,'5',NULL,'1988-05-26',17,NULL,'No')".into()),
        ("canonical_author", "(1234,185,1),(1235,185,1)".into()),
    ])
}

/// What the sources of the test say of a request, its address as the internet would have it
/// (`host/path?query`): the status, and the body.
fn said(address: &str, cover: &[u8]) -> (u16, Vec<u8>) {
    let json = |value: serde_json::Value| (200, value.to_string().into_bytes());
    let page = |html: &str| (200, html.as_bytes().to_vec());
    let (place, query) = address.split_once('?').unwrap_or((address, ""));
    match place {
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
        // Germany's: one book, two editions
        "services.dnb.de/sru/dnb" => page(&dnb(&["2004", "1983"])),
        // Spain's: the same, by two publishers
        "catalogo.bne.es/view/sru/34BNE_INST" => page(&bne(&[("1985", "Destino"), ("2009", "Alamut")])),
        // Poland's: the same
        "data.bn.org.pl/api/institutions/bibs.marcxml" => page(&bn_pl(&["2004", "1983"])),
        _ => (404, NOTHING.into()),
    }
}

/// The records of the Deutsche Nationalbibliothek of a book, one for each of these years.
fn dnb(years: &[&str]) -> String {
    let record = |year: &&str| {
        format!(
            r#"<record><recordData><record xmlns="http://www.loc.gov/MARC21/slim" type="Bibliographic"><leader>00000nam a2200000 c 4500</leader>
<controlfield tag="001">{year}</controlfield><controlfield tag="008">080502s{year}    gw ||||| |||| 00||||ger  </controlfield>
<datafield tag="041" ind1=" " ind2=" "><subfield code="a">ger</subfield></datafield>
<datafield tag="100" ind1="1" ind2=" "><subfield code="a">Lestrade, Anna</subfield><subfield code="4">aut</subfield></datafield>
<datafield tag="245" ind1="1" ind2="0"><subfield code="a">Der Leuchtturm im Sand</subfield><subfield code="b">Roman</subfield></datafield>
<datafield tag="800" ind1="1" ind2=" "><subfield code="a">Lestrade, Anna</subfield><subfield code="t">Die Hüter des Salzes</subfield><subfield code="v">2. Band</subfield></datafield>
</record></recordData></record>"#
        )
    };
    let records: String = years.iter().map(record).collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><searchRetrieveResponse xmlns="http://www.loc.gov/zing/srw/"><numberOfRecords>{}</numberOfRecords><records>{records}</records></searchRetrieveResponse>"#,
        years.len()
    )
}

/// The records of the Biblioteca Nacional de España of a book, one for each year and publisher.
fn bne(editions: &[(&str, &str)]) -> String {
    let record = |(year, house): &(&str, &str)| {
        format!(
            r#"<record><recordSchema>marcxml</recordSchema><recordData><record xmlns="http://www.loc.gov/MARC21/slim"><leader>00000nam a2200000 c 4500</leader>
<controlfield tag="001">{year}</controlfield><controlfield tag="008">130124s{year}    sp     | |||| 00| 1 spa  </controlfield>
<datafield ind1="1" ind2=" " tag="100"><subfield code="a">Lestrade, Anna</subfield></datafield>
<datafield ind1="0" ind2="3" tag="245"><subfield code="a">El faro de las arenas</subfield><subfield code="c">Anna Lestrade</subfield></datafield>
<datafield ind1=" " ind2=" " tag="260"><subfield code="a">Madrid</subfield><subfield code="b">{house}</subfield><subfield code="c">{year}</subfield></datafield>
<datafield ind1="0" ind2=" " tag="490"><subfield code="a">Los guardianes de la sal</subfield><subfield code="v">2</subfield></datafield>
</record></recordData></record>"#
        )
    };
    let records: String = editions.iter().map(record).collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><searchRetrieveResponse xmlns="http://www.loc.gov/zing/srw/"><numberOfRecords>{}</numberOfRecords><records>{records}</records></searchRetrieveResponse>"#,
        editions.len()
    )
}

/// The records of the Biblioteka Narodowa of a book, one for each of these years.
fn bn_pl(years: &[&str]) -> String {
    let record = |year: &&str| {
        format!(
            r#"<record xmlns='http://www.loc.gov/MARC21/slim'><leader>02313nam a2200673 i 4500</leader><controlfield tag='001'>b{year}</controlfield><controlfield tag='008'>010629s{year}    pl           |000 f pol  </controlfield>
<datafield ind1='1' ind2=' ' tag='100'><subfield code='a'>Lestrade, Anna</subfield><subfield code='d'>(1948- )</subfield></datafield>
<datafield ind1='1' ind2='0' tag='245'><subfield code='a'>Latarnia w piaskach /</subfield><subfield code='c'>Anna Lestrade.</subfield></datafield>
<datafield ind1='1' ind2=' ' tag='490'><subfield code='a'>Strażnicy soli / Anna Lestrade ;</subfield><subfield code='v'>t. 2</subfield></datafield></record>"#
        )
    };
    let records: String = years.iter().map(record).collect();
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<resp>\n  <nextPage></nextPage>\n  <collection>{records}</collection>\n</resp>")
}

/// What the catalogue of Italy's libraries has of these terms: one book, two editions.
fn sbn(terms: &[String]) -> Vec<Vec<u8>> {
    if !terms.iter().any(|term| term == "il faro delle sabbie") {
        return Vec::new();
    }
    let edition = |id: &str, year: &str| {
        let (general, printed) = (format!("  $a20200101d{year}    ||||0itac50      ba"), format!("  $aPalermo$cSale$dstampa {year}"));
        let whole = " 1$1001IT\\ICCU\\X\\1$12001 $aI guardiani del sale$fAnna Lestrade$v2";
        z3950::record(
            "nam2",
            &[
                ("001", id),
                ("100", &general),
                ("101", "  $aita"),
                ("200", "1 $a\u{88}2: Il \u{89}faro delle sabbie$fAnna Lestrade"),
                ("210", &printed),
                ("461", whole),
                ("700", " 1$aLestrade$b, Anna$4070"),
            ],
        )
    };
    vec![edition("IT\\ICCU\\X\\2", "1998"), edition("IT\\ICCU\\X\\3", "1981")]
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
                // (a catalogue asked by Z39.50 has its own way of saying hello)
                let mut first = [0u8; 1];
                if stream.peek(&mut first).is_ok_and(|n| n == 1) && !first[0].is_ascii() {
                    z3950::answer(stream, Vec::new(), &|terms| {
                        noted.lock().unwrap().push(format!("opac.sbn.it {}", terms.join(" + ")));
                        Some(sbn(&terms))
                    });
                    return;
                }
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

/// A book in Italian asks Italy's catalogue, one in German Germany's, one in Spanish Spain's, one in
/// Polish Poland's, and no
/// other book does; the general sources are asked of them as before.
#[test]
fn a_book_is_asked_of_the_catalogue_of_its_language() {
    use crate::sorting::collect::{Net, collect_book};
    use crate::sorting::evidence::{Evidence, Override};
    use crate::sorting::{SortConfig, arbitrate, isfdb::Authors};
    let (at, asked) = sources(Vec::new());
    let _standing = stand_in_for_the_internet(&at);
    let data = scratch("italian");
    keep_for_a_test(&data, &isfdb());
    let net = Net::new(Arc::new(AtomicBool::new(false)), None, None);
    let authors = Authors::kept_in(data, Default::default());
    let of = |title: &str, author: &str, language: &str| {
        let current = json!({ "id": 1, "title": title, "authors": [author], "languages": [language], "pubdate": "2015-01-01", "identifiers": { "isbn": "978-88-04-66823-7" } });
        let names = RefCell::new(Vec::new());
        let found = collect_book(&net, &authors, &current, None, &|name| names.borrow_mut().push(name.to_string()));
        (found, names.into_inner())
    };
    let (found, names) = of("Il faro delle sabbie", "Anna Lestrade", "ita");
    assert_eq!(names, ["OPAC SBN", "ISFDB", "Apple Books", "Open Library", "Google Books", "Hardcover"]);
    let catalogue = || asked.lock().unwrap().iter().filter(|a| a.starts_with("opac.sbn.it")).cloned().collect::<Vec<_>>();
    // by its ISBN in both its lengths, then by its title and author
    assert_eq!(catalogue(), ["opac.sbn.it 9788804668237 + 8804668237", "opac.sbn.it il faro delle sabbie + lestrade"]);
    let evidence: Evidence = serde_json::from_value(found).unwrap();
    let d = arbitrate(&evidence, &Override::default(), &SortConfig { own_rules: true, ..Default::default() });
    assert!(evidence.known());
    assert_eq!((d.proposed.series.as_deref(), d.proposed.series_index, d.proposed.pubdate.as_deref()), (Some("I guardiani del sale"), Some(2.0), Some("1981-01-01")));
    let named = |code: &str| vec![Message::new(code).with("name", "OPAC SBN")];
    assert_eq!((&d.sources["series"], &d.sources["pubdate"]), (&named("catalogue"), &named("catalogueOldest")));
    // in German: one question for its ISBN and for its title and author, among the books on paper
    let (found, names) = of("Der Leuchtturm im Sand", "Anna Lestrade", "deu");
    assert_eq!(names, ["DNB", "ISFDB", "Apple Books", "Open Library", "Google Books", "Hardcover"]);
    let german = || asked.lock().unwrap().iter().filter_map(|a| a.strip_prefix("services.dnb.de/sru/dnb?")).filter_map(|a| Some(a.split_once("&query=")?.1.to_string())).collect::<Vec<_>>();
    assert_eq!(german(), ["%28num%3D9788804668237%29%20or%20%28tit%3D%22Der%20Leuchtturm%20im%20Sand%22%20and%20per%3D%22Lestrade%22%20and%20spr%3Dger%20and%20mat%3Dbooks%29"]);
    let evidence: Evidence = serde_json::from_value(found).unwrap();
    let d = arbitrate(&evidence, &Override::default(), &SortConfig { own_rules: true, ..Default::default() });
    assert_eq!((d.proposed.series.as_deref(), d.proposed.series_index, d.proposed.pubdate.as_deref()), (Some("Die Hüter des Salzes"), Some(2.0), Some("1983-01-01")));
    let named = |code: &str| vec![Message::new(code).with("name", "DNB")];
    assert_eq!((&d.sources["series"], &d.sources["pubdate"]), (&named("catalogue"), &named("catalogueOldest")));
    // in Spanish: one question too, with each of the names the author may be filed under
    let (found, names) = of("El faro de las arenas", "Anna Lestrade", "spa");
    assert_eq!(names, ["BNE", "ISFDB", "Apple Books", "Open Library", "Google Books", "Hardcover"]);
    let spanish =
        || asked.lock().unwrap().iter().filter_map(|a| a.strip_prefix("catalogo.bne.es/view/sru/34BNE_INST?")).filter_map(|a| Some(a.split_once("&query=")?.1.to_string())).collect::<Vec<_>>();
    assert_eq!(
        spanish(),
        [
            "%28alma.isbn%3D9788804668237%29%20or%20%28alma.isbn%3D8804668237%29%20or%20%28alma.title%3D%3D%22El%20faro%20de%20las%20arenas%22%20and%20alma.creator%3D%22Lestrade%22%20and%20alma.language%3Dspa%20and%20alma.mms_material_type%3DBK%29%20sortBy%20alma.main_pub_date%2Fsort.ascending"
        ]
    );
    let evidence: Evidence = serde_json::from_value(found).unwrap();
    let d = arbitrate(&evidence, &Override::default(), &SortConfig { own_rules: true, ..Default::default() });
    assert_eq!((d.proposed.series.as_deref(), d.proposed.series_index, d.proposed.pubdate.as_deref()), (Some("Los guardianes de la sal"), Some(2.0), Some("1985-01-01")));
    let named = |code: &str| vec![Message::new(code).with("name", "BNE")];
    assert_eq!((&d.sources["series"], &d.sources["pubdate"]), (&named("catalogue"), &named("catalogueOldest")));
    // in Polish: one question, for its title and author
    let (found, names) = of("Latarnia w piaskach", "Anna Lestrade", "pol");
    assert_eq!(names, ["Biblioteka Narodowa", "ISFDB", "Apple Books", "Open Library", "Google Books", "Hardcover"]);
    let polish = || asked.lock().unwrap().iter().filter_map(|a| a.strip_prefix("data.bn.org.pl/api/institutions/bibs.marcxml?").map(str::to_string)).collect::<Vec<_>>();
    assert_eq!(polish(), ["title=Latarnia%20w%20piaskach&language=polski&kind=ksi%C4%85%C5%BCka&author=Lestrade&limit=100"]);
    let evidence: Evidence = serde_json::from_value(found).unwrap();
    let d = arbitrate(&evidence, &Override::default(), &SortConfig { own_rules: true, ..Default::default() });
    assert_eq!((d.proposed.series.as_deref(), d.proposed.series_index, d.proposed.pubdate.as_deref()), (Some("Strażnicy soli"), Some(2.0), Some("1983-01-01")));
    let named = |code: &str| vec![Message::new(code).with("name", "Biblioteka Narodowa")];
    assert_eq!((&d.sources["series"], &d.sources["pubdate"]), (&named("catalogue"), &named("catalogueOldest")));
    // no other language asks them
    for (language, first) in [("fra", "BnF"), ("eng", "ISFDB"), ("por", "ISFDB"), ("nld", "ISFDB")] {
        assert_eq!(of("Il faro delle sabbie", "Anna Lestrade", language).1[0], first, "{language}");
    }
    assert_eq!((catalogue().len(), german().len(), spanish().len(), polish().len()), (2, 1, 1, 1));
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
    keep_for_a_test(&data, &isfdb());

    // --- Collected: every source asked about the two books, on the server of the test only
    let cover = jpeg(1000, 1500);
    let (at, asked) = sources(cover.clone());
    let _standing = stand_in_for_the_internet(&at);
    let steps = Mutex::new(Vec::new());
    let progress = |done: usize, total: usize, what: &str| steps.lock().unwrap().push((done, total, what.to_string()));
    let batch = gather::run(&library, &data, "Two books", &[mort, phare], &Default::default(), (None, None), NOW, Arc::new(AtomicBool::new(false)), progress).unwrap();
    let steps = steps.into_inner().unwrap();
    assert_eq!((steps.first().unwrap().0, steps.last().unwrap().0, steps.last().unwrap().1), (0, 2, 2));
    assert!(steps.iter().any(|(_, _, what)| what == "Mort [4] · Apple Books") && steps.iter().any(|(_, _, what)| what == "Le phare des sables · BnF"), "{steps:?}");
    let requests = asked.lock().unwrap().clone();
    for (source, times) in [
        // (ISFDB is a file on the computer, looked at less than a day ago)
        ("www.isfdb.org/", 0),
        ("armarius.app/", 0),
        ("itunes.apple.com/search?term=Mort%20", 2),
        ("itunes.apple.com/search?term=Le%20phare", 1),
        ("openlibrary.org/search.json", 2),
        ("www.googleapis.com/books/v1/volumes", 2),
        // the national catalogue of France about the book in French alone, Wikipedia in English about the other
        ("catalogue.bnf.fr/api/SRU", 1),
        ("opac.sbn.it", 0),
        ("services.dnb.de", 0),
        ("catalogo.bne.es", 0),
        ("data.bn.org.pl", 0),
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

/// Session C4 of the audit: an assistant's words go where the engine's go. A translated edition no
/// source knows is searched under the name an assistant gives it, asked about again under another,
/// then given its series and number with reasons; the user's own choices stay, and only their
/// "Write" writes. A rule kept with the library changes the next batch, and no card.
#[test]
fn an_assistants_words_go_through_the_engine_and_are_written_by_the_user_alone() {
    let root = scratch("organizing-assistant");
    let (library, data) = (root.join("library"), root.join("data"));
    crate::folder::ensure_marker(&library, 0).unwrap();
    for (folder, id, title, author, published) in
        [("Inconnu/LIVRE_02", "card-bare", "LIVRE_02", "Inconnu", None), ("Anne Lestrade/Le phare des sables", "card-phare", "Le phare des sables", "Anne Lestrade", Some("1998-01-01"))]
    {
        let dir = library.join(folder);
        fs::create_dir_all(&dir).unwrap();
        let name = format!("{title} - {author}.epub");
        fs::write(dir.join(&name), b"the book").unwrap();
        let files = vec![BookFile { name, format: "EPUB".into(), size: 8, sha256: None, converted: None }];
        let card = Card {
            format: CARD_FORMAT,
            id: id.into(),
            title: title.into(),
            authors: vec![author.into()],
            languages: vec!["fra".into()],
            published: published.map(String::from),
            tags: vec!["Signed".into()],
            files,
            ..Default::default()
        };
        card.write(&dir).unwrap();
    }
    index::scan(&library, &data, |_, _| {}).unwrap();
    let number = |card: &str| index::by_card_id(&data, card).unwrap().unwrap().id;
    let (bare, phare) = (number("card-bare"), number("card-phare"));
    let before = files(&library);
    // (ISFDB has none of them)
    keep_for_a_test(&data, &dump_of(&[]));
    let (at, asked) = sources(jpeg(1000, 1500));
    let _standing = stand_in_for_the_internet(&at);
    let guess = |value: serde_json::Value| -> Guess { serde_json::from_value(value).unwrap() };
    let collect =
        |name: &str, books: &[i64], guesses: HashMap<i64, Guess>, now: i64| gather::run(&library, &data, name, books, &guesses, (None, None), now, Arc::new(AtomicBool::new(false)), |_, _, _| {});

    // --- A guess the engine does not take: said by its field and its book, and no source is asked
    let odd = guess(json!({ "title": "La marée de verre", "authors": ["Jeanne Corvin"], "pubdate": "soon" }));
    let error = collect("Odd", &[bare], [(bare, odd)].into(), NOW).unwrap_err();
    assert_eq!(error.code, "proposalRefused");
    assert!(error.detail.starts_with("pubdate: ") && error.detail.ends_with(&format!("(book {bare})")), "{}", error.detail);
    assert!(asked.lock().unwrap().is_empty() && review::list(&data).is_empty());

    // --- A guess: the sources are asked under the name it gives, never under the file's
    let first = guess(json!({ "title": "La marée de verre et de sel", "authors": ["Jeanne Corvin"], "note": "The title page reads so." }));
    let batch = collect("Two books", &[bare, phare], [(bare, first)].into(), NOW).unwrap();
    let requests = asked.lock().unwrap().join("\n");
    assert!(requests.contains("author=Corvin") && requests.contains("mar%C3%A9e%20de%20verre%20et%20de%20sel"), "{requests}");
    assert!(!requests.contains("LIVRE") && !requests.contains("Inconnu"), "{requests}");
    let id = batch.id.clone();
    let now_in = |id: &str, book: i64| review::load(&data, id).unwrap().batch.books.into_iter().find(|d| d.id == book).unwrap();
    let flag = |d: &Decision| d.flags.iter().find(|f| f.code == "aiPlacement").map(|f| f.str("note").to_string());
    let d = now_in(&id, bare);
    assert_eq!((d.current.title.as_str(), d.proposed.title.as_str(), d.proposed.authors.join(" & ").as_str()), ("LIVRE_02", "La marée de verre et de sel", "Jeanne Corvin"));
    // no source knows the book: it stays as the assistant said it, as its own, and is to look at
    assert_eq!(
        (d.sources["title"].as_slice(), d.sources["authors"].as_slice()),
        ([Message::assistant("The title page reads so.")].as_slice(), [Message::assistant("The title page reads so.")].as_slice())
    );
    assert_eq!(
        (flag(&d).as_deref(), d.flags.iter().map(|f| f.code.as_str()).collect::<Vec<_>>()),
        (Some("The title page reads so."), vec!["noSourceKnows", "noSummaryInLanguage", "noBetterCover", "noGenre", "aiPlacement"])
    );
    // the book it said nothing of is as the sources have it, with no word of an assistant
    let p = now_in(&id, phare);
    assert_eq!((p.proposed.series.as_deref(), p.proposed.series_index, flag(&p)), (Some("Les Gardiens du sel"), Some(2.0), None));

    // --- Asked again under another title: the same book of the same batch, the other one untouched
    let second = guess(json!({ "title": "La marée de verre", "authors": ["Jeanne Corvin"], "note": "The copyright page has the short title." }));
    let stopped = gather::ask_again(&library, &data, &id, bare, &second, (None, None), NOW, Arc::new(AtomicBool::new(true)), &|_| {});
    assert_eq!((stopped.unwrap_err().code, now_in(&id, bare)), ("cancelled", d.clone()));
    let steps = RefCell::new(Vec::new());
    assert!(gather::ask_again(&library, &data, &id, bare, &second, (None, None), NOW, Arc::new(AtomicBool::new(false)), &|step| steps.borrow_mut().push(step.to_string())).unwrap());
    assert!(steps.borrow().iter().any(|step| step == "LIVRE_02 · BnF"), "{steps:?}");
    let again = now_in(&id, bare);
    assert_eq!((again.proposed.title.as_str(), flag(&again).as_deref()), ("La marée de verre", Some("The copyright page has the short title.")));
    assert_eq!(now_in(&id, phare), p);

    // --- The user has chosen: a date typed by hand, the languages refused, the book accepted
    let typed = OwnValues { pubdate: Some("1981-05-02".into()), ..Default::default() };
    review::set_choice(&data, &id, bare, BookChoice { status: "validated".into(), refused: vec!["languages".into()], own: typed.clone(), ..Default::default() }).unwrap();
    let choice = || review::load(&data, &id).unwrap().choices[&bare].clone();

    // --- A value refused says its field, and changes nothing; the other book of the call is answered
    let said = |value: serde_json::Value| -> Proposal { serde_json::from_value(value).unwrap() };
    let wrong = said(json!({ "proposed": { "series": "Les marées", "seriesIndex": "two" }, "reasons": { "series": "The cover." } }));
    let dated = said(json!({ "proposed": { "pubdate": "1979-03" }, "reasons": { "pubdate": "Printed in March 1979, says the last page." } }));
    let none = Rules::default();
    let answers = review::propose(&data, &id, &[(bare, wrong), (phare, dated)].into(), &none).unwrap();
    assert!(matches!(&answers[&bare], Answer::Refused { code: "proposalRefused", detail } if detail.starts_with("seriesIndex: ")), "{answers:?}");
    assert!(matches!(&answers[&phare], Answer::Kept { changed: true, decision } if decision.proposed.pubdate.as_deref() == Some("1979-03-01")), "{answers:?}");
    assert_eq!((now_in(&id, bare), choice().status.as_str()), (again, "validated"));

    // --- Its series and its number, with reasons: taken, marked as the assistant's, to be accepted
    // again; what the user chose for other fields is kept
    let right = said(json!({
        "proposed": { "series": "Les marées", "seriesIndex": 2 },
        "reasons": { "series": "The publisher's page lists it in Les marées.", "seriesIndex": "The cover says: tome 2." },
        "note": "A translation, which ISFDB does not have.",
        "dropFlags": ["noGenre", "aiPlacement"],
    }));
    let answers = review::propose(&data, &id, &[(bare, right)].into(), &none).unwrap();
    assert!(matches!(&answers[&bare], Answer::Kept { changed: true, .. }), "{answers:?}");
    let d = now_in(&id, bare);
    assert_eq!((d.proposed.title.as_str(), d.proposed.series.as_deref(), d.proposed.series_index), ("La marée de verre", Some("Les marées"), Some(2.0)));
    assert_eq!(d.sources["series"], [Message::assistant("The publisher's page lists it in Les marées."), Message::assistant("The cover says: tome 2.")]);
    assert_eq!(d.sources["seriesIndex"], [Message::assistant("The cover says: tome 2.")]);
    assert_eq!((flag(&d).as_deref(), d.flags.iter().any(|f| f.code == "noGenre")), (Some("A translation, which ISFDB does not have."), false));
    assert_eq!((choice().status.as_str(), choice().own, choice().refused), ("pending", typed, vec!["languages".to_string()]));
    assert!(files(&library) == before, "an assistant's words wrote in the library");

    // --- A rule proposed waits; kept, it is in the library's own folder, and nothing else changed:
    // neither a card nor the batch there was
    let proposed =
        serde_json::from_value(json!({ "seriesAliases": { "Les Gardiens du sel": "Gardiens du sel" }, "tagsProtected": ["Signed"], "reason": "The books of the shelf say it so." })).unwrap();
    let waiting = rules::propose(&library, &data, &proposed).unwrap();
    assert!(files(&library) == before && waiting.len() == 2);
    for rule in &waiting {
        rules::settle(&library, &data, &rule.id, true).unwrap();
    }
    let mut with_rules = files(&library);
    assert!(with_rules.remove(".armarius/rules.json").is_some() && with_rules == before, "a rule changed a card");
    let p = now_in(&id, phare);
    assert_eq!(p.proposed.series.as_deref(), Some("Les Gardiens du sel"));
    // the next batch follows it, and still no card does
    let next = collect("The next", &[phare], HashMap::new(), NOW + 60).unwrap();
    let d = now_in(&next.id, phare);
    assert_eq!((d.proposed.series.as_deref(), d.proposed.series_index, flag(&d)), (Some("Gardiens du sel"), Some(2.0), None));
    let mut with_rules = files(&library);
    assert!(with_rules.remove(".armarius/rules.json").is_some() && with_rules == before, "a batch made wrote in the library");

    // --- Written by the user's own "Write": the card says what is the assistant's, and why
    let accepted = BookChoice { status: "validated".into(), ..choice() };
    let revision = review::load(&data, &id).unwrap().revisions[&bare];
    assert_eq!(review::set_choice_seen(&data, &id, bare, accepted.clone(), Some(revision - 1)).unwrap_err().code, "batchChanged");
    review::set_choice_seen(&data, &id, bare, accepted, Some(revision)).unwrap();
    let written = apply::apply_batch(&library, &data, &id, NOW + 120, &apply::download_cover, |_, _| {}).unwrap();
    assert_eq!((written.applied.iter().map(|w| w.book).collect::<Vec<_>>(), written.failed.len()), (vec![bare], 0));
    let card = Card::read(&library.join(&written.applied[0].applied.folder)).unwrap();
    assert_eq!((card.id.as_str(), card.title.as_str(), card.authors.join(" & ").as_str()), ("card-bare", "La marée de verre", "Jeanne Corvin"));
    assert_eq!((card.series.clone(), card.published.as_deref()), (Some(SeriesRef { name: "Les marées".into(), index: Some(2.0) }), Some("1981-05-02")));
    assert_eq!((card.sources["series"][0].clone(), card.sources["published"][0].code.as_str()), (Message::assistant("The publisher's page lists it in Les marées."), "manual"));
    // (what is written keeps the proposal it was written from)
    let late = said(json!({ "proposed": { "seriesIndex": 3 }, "reasons": { "seriesIndex": "No, 3." } }));
    assert!(matches!(&review::propose(&data, &id, &[(bare, late)].into(), &none).unwrap()[&bare], Answer::Refused { code: "proposalRefused", detail } if detail.starts_with("book: ")));
    // and it is taken back as any other
    assert_eq!(apply::revert_in_batch(&library, &data, &id, bare).unwrap().title, "LIVRE_02");
    let mut after = files(&library);
    assert!(after.remove(".armarius/rules.json").is_some() && after == before, "taken back, the library is not as it was");

    let unforeseen: Vec<String> = asked.lock().unwrap().iter().filter(|address| self::said(address, &[]).0 != 200).cloned().collect();
    assert!(unforeseen.is_empty(), "{unforeseen:?}");
    index::close(&data);
    let _ = fs::remove_dir_all(&root);
}
