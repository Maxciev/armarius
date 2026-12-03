//! Small MOBI, PalmDOC, HUFF/CDIC and KF8 files made byte by byte, read back.

use super::index::tests::{encint, index_records};
use super::*;
use crate::convert::book::{Toc, resolve, strip_doctype};
use crate::convert::palm::{compress, write_pdb};

const NULL32: u32 = 0xFFFF_FFFF;
const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0\x00\x10JFIF\x00fake jpeg data";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake png data";

/// The FDST (record, count), NCX, fragment, skeleton and guide records of a KF8 header.
type Kf8Indexes = ((u32, u32), u32, u32, u32, u32);

/// What record 0 of a test book says.
struct Head {
    compression: u16,
    text_length: usize,
    text_records: usize,
    encryption: u16,
    version: u32,
    first_image: u32,
    extra_flags: u16,
    huff: Option<(u32, u32)>,
    kf8: Option<Kf8Indexes>,
    ncx: u32,
    exth: Vec<(u32, Vec<u8>)>,
    title: &'static str,
}

impl Default for Head {
    fn default() -> Self {
        Head {
            compression: 2,
            text_length: 0,
            text_records: 0,
            encryption: 0,
            version: 6,
            first_image: NULL32,
            extra_flags: 0,
            huff: None,
            kf8: None,
            ncx: NULL32,
            exth: Vec::new(),
            title: "Test_Book",
        }
    }
}

fn record0(h: &Head) -> Vec<u8> {
    let mut r = vec![0u8; 16 + 264];
    let put16 = |r: &mut Vec<u8>, at: usize, v: u16| r[at..at + 2].copy_from_slice(&v.to_be_bytes());
    let put32 = |r: &mut Vec<u8>, at: usize, v: u32| r[at..at + 4].copy_from_slice(&v.to_be_bytes());
    put16(&mut r, 0, h.compression);
    put32(&mut r, 4, h.text_length as u32);
    put16(&mut r, 8, h.text_records as u16);
    put16(&mut r, 10, 4096);
    put16(&mut r, 12, h.encryption);
    r[16..20].copy_from_slice(b"MOBI");
    put32(&mut r, 20, 264);
    put32(&mut r, 24, 2);
    put32(&mut r, 28, 65001);
    put32(&mut r, 36, h.version);
    for at in (0x6C..0x118).step_by(4) {
        put32(&mut r, at, NULL32);
    }
    put32(&mut r, 0x5C, 0x0409);
    put32(&mut r, 0x68, h.version);
    put32(&mut r, 0x6C, h.first_image);
    if let Some((first, count)) = h.huff {
        put32(&mut r, 0x70, first);
        put32(&mut r, 0x74, count);
    }
    put32(&mut r, 0x80, if h.exth.is_empty() { 0 } else { 0x40 });
    put32(&mut r, 0xC0, NULL32);
    put32(&mut r, 0xC4, 0);
    put16(&mut r, 0xF2, h.extra_flags);
    put16(&mut r, 0xF0, 0);
    put32(&mut r, 0xF4, h.ncx);
    if let Some(((fdst, count), ncx, frag, skel, guide)) = h.kf8 {
        put32(&mut r, 0xC0, fdst);
        put32(&mut r, 0xC4, count);
        put32(&mut r, 0xF4, ncx);
        put32(&mut r, 0xF8, frag);
        put32(&mut r, 0xFC, skel);
        put32(&mut r, 0x104, guide);
    }
    if !h.exth.is_empty() {
        let mut exth = b"EXTH".to_vec();
        let body: Vec<u8> = h.exth.iter().flat_map(|(id, v)| [id.to_be_bytes().to_vec(), ((v.len() + 8) as u32).to_be_bytes().to_vec(), v.clone()].concat()).collect();
        exth.extend_from_slice(&((body.len() + 12) as u32).to_be_bytes());
        exth.extend_from_slice(&(h.exth.len() as u32).to_be_bytes());
        exth.extend_from_slice(&body);
        while !exth.len().is_multiple_of(4) {
            exth.push(0);
        }
        r.extend_from_slice(&exth);
    }
    let title_at = r.len() as u32;
    r.extend_from_slice(h.title.as_bytes());
    r.extend_from_slice(&[0, 0]);
    put32(&mut r, 0x54, title_at);
    put32(&mut r, 0x58, h.title.len() as u32);
    r
}

/// Text cut in records of 4,096 bytes, PalmDoc-compressed, each with trailing entries for
/// `extra_flags` 3: a "multibyte" entry of two bytes, then one entry of 3 bytes.
fn text_records(text: &[u8], extra: bool) -> Vec<Vec<u8>> {
    text.chunks(4096)
        .map(|c| {
            let mut r = compress(c);
            if extra {
                r.extend_from_slice(&[b'X', b'Y', 0x02]);
                r.extend_from_slice(&[0xAA, 0xBB, 0x83]);
            }
            r
        })
        .collect()
}

fn exth_text(id: u32, v: &str) -> (u32, Vec<u8>) {
    (id, v.as_bytes().to_vec())
}

/// Checks what every book must be: pages that are well-formed XHTML, links to files and places
/// of the book, a table of contents pointing into it.
fn check(book: &Book) {
    let href_re = regex::Regex::new(r#"(?:href|src)="([^"]*)""#).unwrap();
    let ids = |href: &str| -> Vec<String> {
        let text = String::from_utf8_lossy(&book.item(href).unwrap().data).into_owned();

        roxmltree::Document::parse(&strip_doctype(&text)).unwrap_or_else(|e| panic!("{href}: {e}\n{text}")).descendants().filter_map(|n| n.attribute("id").map(str::to_string)).collect::<Vec<_>>()
    };
    assert!(!book.spine.is_empty());
    for page in &book.spine {
        let _ = ids(page);
        let text = String::from_utf8_lossy(&book.item(page).unwrap().data).into_owned();
        for c in href_re.captures_iter(&text) {
            let link = html_escape::decode_html_entities(&c[1]).into_owned();
            let Some((target, fragment)) = resolve(page, &link) else { continue };
            let item = book.item(&target).unwrap_or_else(|| panic!("{page}: {link} is not in the book"));
            if let Some(f) = fragment.filter(|f| !f.is_empty())
                && item.media_type == crate::convert::book::XHTML
            {
                assert!(ids(&target).contains(&f), "{page}: #{f} is not in {target}");
            }
        }
    }
    fn walk(toc: &[Toc], book: &Book) {
        for entry in toc {
            let (path, _) = entry.href.split_once('#').unwrap_or((&entry.href, ""));
            assert!(book.item(path).is_some(), "contents: {} is not in the book", entry.href);
            walk(&entry.children, book);
        }
    }
    walk(&book.toc, book);
    if let Some(cover) = &book.cover {
        assert!(book.item(cover).is_some_and(|i| i.media_type.starts_with("image/")));
    }
}

fn titles(toc: &[Toc]) -> Vec<String> {
    toc.iter().map(|t| if t.children.is_empty() { t.title.clone() } else { format!("{}({})", t.title, titles(&t.children).join(",")) }).collect()
}

/// A MOBI 6 page with fixed-width filepos links filled in once the places are known.
fn mobi6_html() -> Vec<u8> {
    let template = concat!(
        "<html><head><guide><reference type=\"toc\" title=\"Contents\" filepos=@TOC@ /></guide></head><body>",
        "@@TOC<p>Contents</p><div><a filepos=@ONE@>Chapter One</a></div><blockquote><a filepos=@PART@>A part</a></blockquote>",
        "<div><a filepos=@TWO@>Chapter Two</a></div><mbp:pagebreak/>",
        "@@ONE<h1>Chapter One</h1><p width=\"-19pt\">Death rode out <mbp:nu>of</mbp:nu> the mist.<img recindex=\"00001\"><p>He @@PARTwas tall &amp; thin.",
        "<mbp:pagebreak/>@@TWO<h2>Chapter Two</h2><p>The end. <a filepos=@ONE@>Back</a> <img recindex=\"00009\"></p></body></html>"
    );
    // links are 10 digits wide, so places can be found before they are written in
    let mut html = template.to_string();
    for name in ["TOC", "ONE", "PART", "TWO"] {
        html = html.replace(&format!("@{name}@"), "0000000000");
    }
    let mut places = Vec::new();
    for name in ["TOC", "ONE", "PART", "TWO"] {
        let marker = format!("@@{name}");
        let at = html.find(&marker).unwrap();
        html = html.replacen(&marker, "", 1);
        places.push((name, at));
    }
    let mut out = template.to_string();
    for (name, at) in places {
        out = out.replace(&format!("@{name}@"), &format!("{at:010}")).replacen(&format!("@@{name}"), "", 1);
    }
    out.into_bytes()
}

#[test]
fn reads_a_mobi6_book() {
    let html = mobi6_html();
    let text = text_records(&html, true);
    let n = text.len();
    let head = Head {
        text_length: html.len(),
        text_records: n,
        extra_flags: 3,
        first_image: (n + 1) as u32,
        exth: vec![
            exth_text(100, "Pratchett, Terry"),
            exth_text(101, "Corgi"),
            exth_text(104, "978-0-552-13106-3"),
            exth_text(105, "Fantasy; Humour"),
            exth_text(106, "1987-11-12"),
            exth_text(503, "Mort"),
            exth_text(524, "en-gb"),
            (201, 0u32.to_be_bytes().to_vec()),
        ],
        ..Head::default()
    };
    let mut records = vec![record0(&head)];
    records.extend(text);
    records.push(JPEG.to_vec());
    records.push(PNG.to_vec());
    records.push(b"FLIS\0\0\0\x08".to_vec());
    let file = write_pdb("Mort", b"BOOKMOBI", &records);
    let book = read_bytes(&file).unwrap();
    check(&book);
    assert_eq!(book.meta.title, "Mort");
    assert_eq!(book.meta.authors, ["Terry Pratchett"]);
    assert_eq!(book.meta.publisher.as_deref(), Some("Corgi"));
    assert_eq!(book.meta.isbn.as_deref(), Some("9780552131063"));
    assert_eq!(book.meta.tags, ["Fantasy", "Humour"]);
    assert_eq!(book.meta.published.as_deref(), Some("1987-11-12"));
    assert_eq!(book.meta.language.as_deref(), Some("en-GB"));
    assert_eq!(book.spine.len(), 3, "{:?}", book.spine);
    assert_eq!(titles(&book.toc), ["Chapter One(A part)", "Chapter Two"]);
    assert!(book.toc[0].href.starts_with("text/part0001.xhtml#filepos"), "{}", book.toc[0].href);
    assert!(book.toc[0].children[0].href.starts_with("text/part0001.xhtml#filepos"));
    assert_eq!(book.cover.as_deref(), Some("images/00001.jpg"));
    // the PNG is used by no page: left out
    assert!(book.item("images/00002.png").is_none());
    let text = book.plain_text();
    assert!(text.contains("Death rode out of the mist."), "{text}");
    assert!(text.contains("tall & thin"));
    assert!(!text.contains("mbp"));
    let one = String::from_utf8_lossy(&book.item("text/part0001.xhtml").unwrap().data).into_owned();
    assert!(one.contains("src=\"../images/00001.jpg\""), "{one}");
    assert!(one.contains("text-indent: -19pt"), "{one}");
    let two = String::from_utf8_lossy(&book.item("text/part0002.xhtml").unwrap().data).into_owned();
    assert!(two.contains("href=\"part0001.xhtml#filepos"), "{two}");
    // a picture that is not there is left out
    assert!(!two.contains("00009"));
}

#[test]
fn reads_palmdoc_text() {
    let text = "Once upon a time.\r\n\r\nThere was a <b>dragon</b> & a knight.\r\n\r\nThe end.".repeat(200);
    let records: Vec<Vec<u8>> = text.as_bytes().chunks(4096).map(compress).collect();
    let mut head = vec![0u8; 16];
    head[0..2].copy_from_slice(&2u16.to_be_bytes());
    head[4..8].copy_from_slice(&(text.len() as u32).to_be_bytes());
    head[8..10].copy_from_slice(&(records.len() as u16).to_be_bytes());
    head[10..12].copy_from_slice(&4096u16.to_be_bytes());
    // a reading position the old Palm readers kept: not a DRM field
    head[12..16].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    let mut all = vec![head];
    all.extend(records);
    let file = write_pdb("The_Dragon", b"TEXtREAd", &all);
    let book = read_bytes(&file).unwrap();
    check(&book);
    assert_eq!(book.meta.title, "The Dragon");
    let words = book.plain_text().split_whitespace().count();
    assert_eq!(words, text.replace("<b>", " ").replace("</b>", " ").split_whitespace().count());
}

#[test]
fn refuses_drm_and_what_is_not_a_book() {
    let html = b"<html><body><p>Secret</p></body></html>";
    let head = Head { text_length: html.len(), text_records: 1, encryption: 2, ..Head::default() };
    let file = write_pdb("x", b"BOOKMOBI", &[record0(&head), compress(html)]);
    assert_eq!(read_bytes(&file).unwrap_err().code, "convertDrm");
    let file = write_pdb("x", b"PNRdPPrs", &[vec![0; 20], vec![0; 20]]);
    assert_eq!(read_bytes(&file).unwrap_err().code, "convertFailed");
    assert_eq!(read_bytes(b"TPZ0 a topaz book").unwrap_err().code, "convertFailed");
    assert!(read_bytes(&[0u8; 200]).is_err());
}

#[test]
fn reads_huff_cdic_text() {
    // codes of 8 bits: byte c stands for phrase 255 - c
    let mut huff = b"HUFF\x00\x00\x00\x18".to_vec();
    huff.extend_from_slice(&24u32.to_be_bytes());
    huff.extend_from_slice(&(24u32 + 1024).to_be_bytes());
    huff.extend_from_slice(&[0u8; 8]);
    for _ in 0..256 {
        huff.extend_from_slice(&((255u32 << 8) | 0x80 | 8).to_be_bytes());
    }
    huff.extend_from_slice(&[0u8; 256]);
    let mut phrases: Vec<(Vec<u8>, bool)> = (0..256).map(|i| (format!("w{i} ").into_bytes(), true)).collect();
    // phrase 0 is itself packed: phrases 1 and 2
    phrases[0] = (vec![254, 253], false);
    let mut cdic = b"CDIC\x00\x00\x00\x10".to_vec();
    cdic.extend_from_slice(&256u32.to_be_bytes());
    cdic.extend_from_slice(&8u32.to_be_bytes());
    let mut offsets = Vec::new();
    let mut data = Vec::new();
    for (bytes, literal) in &phrases {
        offsets.push((256 * 2 + data.len()) as u16);
        data.extend_from_slice(&((bytes.len() as u16) | if *literal { 0x8000 } else { 0 }).to_be_bytes());
        data.extend_from_slice(bytes);
    }
    for o in offsets {
        cdic.extend_from_slice(&o.to_be_bytes());
    }
    cdic.extend_from_slice(&data);
    let mut reader = huffcdic::Huff::new(&huff, &[&cdic]).unwrap();
    // phrases 5, 0 (= 1 and 2), 0 again (now unpacked)
    assert_eq!(reader.unpack(&[250, 255, 255]), b"w5 w1 w2 w1 w2 ");

    // and in a book
    let html: Vec<u8> = b"<html><body><p>".to_vec();
    let codes: Vec<u8> = html.iter().map(|_| 250u8).collect();
    let head = Head { compression: 0x4448, text_length: 30, text_records: 1, huff: Some((2, 2)), ..Head::default() };
    let file = write_pdb("H", b"BOOKMOBI", &[record0(&head), codes, huff, cdic]);
    let book = read_bytes(&file).unwrap();
    assert!(book.plain_text().contains("w5 w5 w5"));
}

#[test]
fn reads_trailing_entries() {
    assert_eq!(trailing_size(b"text\x00\xAA\x82", 3), 3);
    assert_eq!(trailing_size(b"textXY\x02", 1), 3);
    assert_eq!(trailing_size(b"text", 0), 0);
    // two entries, sizes written backwards over two bytes
    let mut record = b"text".to_vec();
    record.extend(std::iter::repeat_n(b'z', 130));
    record.extend_from_slice(&[0x81, 0x04]);
    record.extend_from_slice(&[0x11, 0x82]);
    assert_eq!(trailing_size(&record, 0b110), 134);
}

fn kf8_book(joint: bool) -> Vec<u8> {
    let css = "p { color: red } h1 { background: url(kindle:embed:0001?mime=image/jpeg) }";
    let skel0 = "<?xml version=\"1.0\" encoding=\"utf-8\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>T</title><link rel=\"stylesheet\" type=\"text/css\" href=\"kindle:flow:0001?mime=text/css\"/></head><body aid=\"0\"></body></html>";
    let frag0 = "<h1 id=\"c1\">Chapter One</h1><p aid=\"1\">Death <a href=\"kindle:pos:fid:0001:off:0000000000\">next</a> rode <a href=\"kindle:pos:fid:0000:off:000000001A\">here</a>.<img src=\"kindle:embed:0001?mime=image/jpeg\" alt=\"\"/></p>";
    let skel1 = "<?xml version=\"1.0\" encoding=\"utf-8\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>T</title><link rel=\"stylesheet\" href=\"page-template.xpgt\"/></head><body aid=\"2\"></body></html>";
    let frag1 = "<h1 id=\"c2\">Chapter Two</h1><p aid=\"3\">Mist &amp; more. <a href=\"cover.html\">Cover</a></p>";
    let insert0 = skel0.find("<body aid=\"0\">").unwrap() + "<body aid=\"0\">".len();
    let start1 = skel0.len() + frag0.len();
    let insert1 = start1 + skel1.find("<body aid=\"2\">").unwrap() + "<body aid=\"2\">".len();
    let pages = format!("{skel0}{frag0}{skel1}{frag1}");
    let raw = format!("{pages}{css}");
    let text = text_records(raw.as_bytes(), false);
    let n = text.len();

    // indexes: skeletons, fragments (with their aid texts), the NCX (with its labels)
    let skel_tagx = [(1, 1, 0x03, 0), (6, 2, 0x0C, 0), (0, 0, 0, 1)];
    let skel_tags = |start: usize, len: usize| [vec![0x05], encint(1), encint(start as u64), encint(len as u64)].concat();
    let skeletons = index_records(&skel_tagx, &[("SKEL0000000000", skel_tags(0, skel0.len())), ("SKEL0000000001", skel_tags(start1, skel1.len()))], 0);
    let frag_tagx = [(2, 1, 0x01, 0), (3, 1, 0x02, 0), (4, 1, 0x04, 0), (6, 2, 0x08, 0), (0, 0, 0, 1)];
    let frag_tags = |cncx: u64, file: u64, len: usize| [vec![0x0F], encint(cncx), encint(file), encint(file), encint(0), encint(len as u64)].concat();
    let mut fragments = index_records(&frag_tagx, &[(&format!("{insert0:010}"), frag_tags(0, 0, frag0.len())), (&format!("{insert1:010}"), frag_tags(0, 1, frag1.len()))], 1);
    fragments.push([encint(15), b"P-//*[@aid='0']".to_vec()].concat());
    let ncx_tagx = [(1, 1, 0x01, 0), (3, 1, 0x02, 0), (4, 1, 0x04, 0), (6, 2, 0x08, 0), (21, 1, 0x10, 0), (0, 0, 0, 1)];
    let mut labels = Vec::new();
    let mut label = |t: &str| {
        let at = labels.len() as u64;
        labels.extend(encint(t.len() as u64));
        labels.extend_from_slice(t.as_bytes());
        at
    };
    let (one, two, part) = (label("Chapter One"), label("Chapter Two"), label("Part &amp; more"));
    let ncx_entry = |pos: u64, label: u64, level: u64, (fid, off): (u64, u64), parent: Option<u64>| {
        let mut e = vec![if parent.is_some() { 0x1F } else { 0x0F }];
        e.extend([encint(pos), encint(label), encint(level), encint(fid), encint(off)].concat());
        if let Some(p) = parent {
            e.extend(encint(p));
        }
        e
    };
    let mut ncx = index_records(&ncx_tagx, &[("0", ncx_entry(0, one, 0, (0, 0), None)), ("1", ncx_entry(0, two, 0, (1, 0), None)), ("2", ncx_entry(0, part, 1, (1, 40), Some(1)))], 1);
    ncx.push(labels);

    let mut fdst = b"FDST".to_vec();
    fdst.extend_from_slice(&12u32.to_be_bytes());
    fdst.extend_from_slice(&2u32.to_be_bytes());
    for v in [0, pages.len(), pages.len(), raw.len()] {
        fdst.extend_from_slice(&(v as u32).to_be_bytes());
    }

    // the KF8 records, numbered from its header
    let skel_at = n + 1;
    let frag_at = skel_at + 2;
    let ncx_at = frag_at + 3;
    let fdst_at = ncx_at + 3;
    let image_at = fdst_at + 1;
    let exth = vec![exth_text(503, "Two Chapters"), exth_text(100, "Wolfe, Gene"), exth_text(524, "en"), (201, 0u32.to_be_bytes().to_vec())];
    let mut kf8 = vec![record0(&Head {
        version: 8,
        text_length: raw.len(),
        text_records: n,
        first_image: image_at as u32,
        kf8: Some(((fdst_at as u32, 2), ncx_at as u32, frag_at as u32, skel_at as u32, NULL32)),
        exth: exth.clone(),
        ..Head::default()
    })];
    kf8.extend(text);
    kf8.extend(skeletons);
    kf8.extend(fragments);
    kf8.extend(ncx);
    kf8.push(fdst);
    kf8.push(JPEG.to_vec());
    kf8.push(b"\xe9\x8e\r\n".to_vec());
    if !joint {
        return write_pdb("Two", b"BOOKMOBI", &kf8);
    }
    // a MOBI 6 book first, then BOUNDARY, then the KF8 one; pictures in the MOBI 6 part
    let html = b"<html><body><p>The old book.</p></body></html>";
    let mut mobi6 = vec![Vec::new(), compress(html), JPEG.to_vec()];
    let boundary = mobi6.len();
    let mut exth6 = exth;
    exth6.push((121, ((boundary + 1) as u32).to_be_bytes().to_vec()));
    mobi6[0] = record0(&Head { text_length: html.len(), text_records: 1, first_image: 2, exth: exth6, ..Head::default() });
    mobi6.push(b"BOUNDARY".to_vec());
    // in the KF8 half, pictures are those of the MOBI 6 half: no first picture of its own
    let mut kf8_joint = kf8;
    kf8_joint.truncate(kf8_joint.len() - 2);
    let head = Head {
        version: 8,
        text_length: raw.len(),
        text_records: n,
        first_image: NULL32,
        kf8: Some(((fdst_at as u32, 2), ncx_at as u32, frag_at as u32, skel_at as u32, NULL32)),
        exth: vec![exth_text(503, "Two Chapters"), exth_text(100, "Wolfe, Gene"), (201, 0u32.to_be_bytes().to_vec())],
        ..Head::default()
    };
    kf8_joint[0] = record0(&head);
    mobi6.extend(kf8_joint);
    mobi6.push(b"\xe9\x8e\r\n".to_vec());
    write_pdb("Two", b"BOOKMOBI", &mobi6)
}

fn check_kf8(book: &Book) {
    check(book);
    assert_eq!(book.meta.title, "Two Chapters");
    assert_eq!(book.meta.authors, ["Gene Wolfe"]);
    assert_eq!(book.spine, ["text/part0000.xhtml", "text/part0001.xhtml"]);
    assert_eq!(titles(&book.toc), ["Chapter One", "Chapter Two(Part & more)"]);
    assert_eq!(book.toc[0].href, "text/part0000.xhtml#c1");
    assert_eq!(book.toc[1].href, "text/part0001.xhtml#c2");
    // a place only the contents name, on a paragraph with an aid
    assert_eq!(book.toc[1].children[0].href, "text/part0001.xhtml#aid-3");
    let two = String::from_utf8_lossy(&book.item("text/part0001.xhtml").unwrap().data).into_owned();
    assert!(two.contains("id=\"aid-3\""), "{two}");
    // links to files kindlegen did not keep are taken out
    assert!(!two.contains("page-template") && !two.contains("cover.html") && two.contains(">Cover</a>"), "{two}");
    let one = String::from_utf8_lossy(&book.item("text/part0000.xhtml").unwrap().data).into_owned();
    assert!(one.contains("href=\"part0001.xhtml#c2\""), "{one}");
    // a place inside a paragraph with only an aid: the aid becomes its id
    assert!(one.contains("id=\"aid-1\"") && one.contains("href=\"part0000.xhtml#aid-1\""), "{one}");
    assert!(!one.contains("aid=\""), "{one}");
    assert!(one.contains("src=\"../images/"), "{one}");
    assert!(one.contains("href=\"../styles/0001.css\""), "{one}");
    let css = String::from_utf8_lossy(&book.item("styles/0001.css").unwrap().data).into_owned();
    assert!(css.contains("url(\"../images/"), "{css}");
    assert!(book.cover.as_deref().is_some_and(|c| c.starts_with("images/") && c.ends_with(".jpg")), "{:?}", book.cover);
    assert!(book.plain_text().contains("Mist & more."));
}

#[test]
fn reads_a_kf8_book() {
    let book = read_bytes(&kf8_book(false)).unwrap();
    check_kf8(&book);
    assert_eq!(book.meta.language.as_deref(), Some("en"));
}

#[test]
fn reads_the_kf8_half_of_a_joint_file() {
    let book = read_bytes(&kf8_book(true)).unwrap();
    check_kf8(&book);
    assert!(!book.plain_text().contains("The old book"));
}

#[test]
fn reads_fonts() {
    // a font obfuscated and zlib-packed (a stored deflate block), as kindlegen writes them
    let ttf = [b"\0\x01\0\0".to_vec(), vec![7u8; 1500]].concat();
    let mut zlib = vec![0x78, 0x01, 0x01];
    zlib.extend_from_slice(&(ttf.len() as u16).to_le_bytes());
    zlib.extend_from_slice(&(!(ttf.len() as u16)).to_le_bytes());
    zlib.extend_from_slice(&ttf);
    zlib.extend_from_slice(&[0, 0, 0, 0]);
    let key = b"0123456789abcdef";
    let mut obfuscated = zlib.clone();
    for n in 0..obfuscated.len().min(1040) {
        obfuscated[n] ^= key[n % key.len()];
    }
    let mut record = b"FONT".to_vec();
    for v in [ttf.len() as u32, 0b11, 24 + key.len() as u32, key.len() as u32, 24] {
        record.extend_from_slice(&v.to_be_bytes());
    }
    record.extend_from_slice(key);
    record.extend_from_slice(&obfuscated);
    let mut book = Book::default();
    let map = kf8_resources_for_tests(&[&record], &mut book);
    assert_eq!(map, [Some("fonts/00001.ttf".to_string())]);
    assert_eq!(book.item("fonts/00001.ttf").unwrap().data, ttf);
}

#[test]
fn reads_the_details_alone() {
    // MOBI 6, protected against copying: the headers are still there to read
    let head = Head {
        text_records: 1,
        encryption: 2,
        first_image: 2,
        exth: vec![
            exth_text(100, "Pratchett, Terry"),
            exth_text(101, "Corgi"),
            exth_text(103, "Death takes an apprentice."),
            exth_text(104, "978-0-552-13106-3"),
            exth_text(113, "B000W94FE6"),
            exth_text(503, "Mort"),
            (201, 1u32.to_be_bytes().to_vec()),
        ],
        ..Head::default()
    };
    let file = write_pdb("Mort-Terry_Pratchett", b"BOOKMOBI", &[record0(&head), b"secret".to_vec(), PNG.to_vec(), JPEG.to_vec()]);
    let details = details_of(&file).unwrap();
    assert_eq!((details.meta.title.as_str(), details.meta.authors.clone()), ("Mort", vec!["Terry Pratchett".to_string()]));
    assert_eq!((details.meta.publisher.as_deref(), details.meta.isbn.as_deref()), (Some("Corgi"), Some("9780552131063")));
    assert_eq!(details.meta.description.as_deref(), Some("Death takes an apprentice."));
    assert_eq!(details.asin.as_deref(), Some("B000W94FE6"));
    assert_eq!(details.cover.as_deref(), Some(JPEG));

    // without an EXTH block: the header's title, the Windows language id, no cover
    let bare = write_pdb("Bare_Book", b"BOOKMOBI", &[record0(&Head { text_records: 1, ..Head::default() }), b"text".to_vec()]);
    let details = details_of(&bare).unwrap();
    assert_eq!((details.meta.title.as_str(), details.meta.language.as_deref()), ("Test_Book", Some("en")));
    assert!(details.cover.is_none() && details.asin.is_none());

    // AZW3 and a joint file: the cover picture each names
    for joint in [false, true] {
        let details = details_of(&kf8_book(joint)).unwrap();
        assert_eq!((details.meta.title.as_str(), details.meta.authors.clone()), ("Two Chapters", vec!["Gene Wolfe".to_string()]));
        assert_eq!(details.cover.as_deref(), Some(JPEG), "joint: {joint}");
    }
    assert!(details_of(b"PK\x03\x04 a zip file, long enough to be taken for a Palm database by its length alone, if not by its type").is_none());
}

fn kf8_resources_for_tests(records: &[&[u8]], book: &mut Book) -> Vec<Option<String>> {
    kf8::resources_for_tests(records, book)
}
