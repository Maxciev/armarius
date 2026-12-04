//! Files made to harm, given to the converter whole (audit, finding 7; session 6 left them
//! without a test): a real zip bomb, a few megabytes that unpack to 300 MB, and MOBI text whose
//! dictionary nests deeper than a book's, or holds itself.
//!
//! Not here: the budgets themselves (HUFF/CDIC's 512 MB in all, the text's 256 MB), which only a
//! file that makes that much can reach, and a test would then hold that much in memory.

use super::scratch;
use crate::convert::book::Book;
use crate::convert::palm::write_pdb;
use std::fs;

// ---------------------------------------------------------------- A zip bomb

/// What the zip bomb unpacks to: 300 MB of zeros, more than a part may (`PART_BYTES`, 256 MB).
const BOMB_BYTES: u64 = 300 << 20;

/// A deflate stream of `length` zeros, written by hand: one zero, then copies of 258 bytes from
/// one byte back, each in 13 bits (fixed Huffman codes), so 300 MB fit in about 2 MB.
fn deflated_zeros(length: u64) -> Vec<u8> {
    struct Bits {
        out: Vec<u8>,
        held: u32,
        count: u32,
    }
    impl Bits {
        /// Bits as numbers are, least significant first (block headers).
        fn number(&mut self, value: u32, count: u32) {
            for i in 0..count {
                self.bit((value >> i) & 1);
            }
        }
        /// A Huffman code, most significant bit first.
        fn code(&mut self, value: u32, count: u32) {
            for i in (0..count).rev() {
                self.bit((value >> i) & 1);
            }
        }
        fn bit(&mut self, bit: u32) {
            self.held |= bit << self.count;
            self.count += 1;
            if self.count == 8 {
                self.out.push(self.held as u8);
                (self.held, self.count) = (0, 0);
            }
        }
    }
    let mut bits = Bits { out: Vec::with_capacity((length / 258 * 13 / 8) as usize + 16), held: 0, count: 0 };
    // last block, fixed codes
    bits.number(1, 1);
    bits.number(1, 2);
    // the literal 0: code 0x30 in 8 bits
    bits.code(0x30, 8);
    let mut left = length - 1;
    while left >= 258 {
        // length 258: code 285, 0xC5 in 8 bits; distance 1: code 0 in 5 bits
        bits.code(0xC5, 8);
        bits.code(0, 5);
        left -= 258;
    }
    for _ in 0..left {
        bits.code(0x30, 8);
    }
    // end of block: code 256, seven zeros
    bits.code(0, 7);
    if bits.count > 0 {
        bits.out.push(bits.held as u8);
    }
    bits.out
}

/// The CRC-32 of `length` zeros.
fn crc_of_zeros(length: u64) -> u32 {
    let mut crc = flate2::Crc::new();
    let block = vec![0u8; 1 << 20];
    let mut left = length;
    while left > 0 {
        let n = left.min(block.len() as u64) as usize;
        crc.update(&block[..n]);
        left -= n as u64;
    }
    crc.sum()
}

/// One part of a zip: its name, its method (0 stored, 8 deflated), its CRC, its bytes as stored,
/// and the size it says it unpacks to.
struct Part {
    name: &'static str,
    method: u16,
    crc: u32,
    stored: Vec<u8>,
    said: u32,
}

fn stored(name: &'static str, data: &[u8]) -> Part {
    let mut crc = flate2::Crc::new();
    crc.update(data);
    Part { name, method: 0, crc: crc.sum(), stored: data.to_vec(), said: data.len() as u32 }
}

/// A zip of these parts, written by hand: the zip library would not write a part whose size it
/// is told wrong.
fn zip_by_hand(parts: &[Part]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for part in parts {
        let at = out.len() as u32;
        let head = |signature: u32, central: bool| {
            let mut h = signature.to_le_bytes().to_vec();
            if central {
                h.extend_from_slice(&20u16.to_le_bytes());
            }
            h.extend_from_slice(&20u16.to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes());
            h.extend_from_slice(&part.method.to_le_bytes());
            h.extend_from_slice(&[0; 4]);
            h.extend_from_slice(&part.crc.to_le_bytes());
            h.extend_from_slice(&(part.stored.len() as u32).to_le_bytes());
            h.extend_from_slice(&part.said.to_le_bytes());
            h.extend_from_slice(&(part.name.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes());
            if central {
                h.extend_from_slice(&[0; 8]);
                h.extend_from_slice(&0u32.to_le_bytes()[..2]);
                h.extend_from_slice(&at.to_le_bytes());
            }
            h.extend_from_slice(part.name.as_bytes());
            h
        };
        out.extend(head(0x0403_4b50, false));
        out.extend_from_slice(&part.stored);
        central.extend(head(0x0201_4b50, true));
    }
    let (central_at, central_size) = (out.len() as u32, central.len() as u32);
    out.extend(central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(parts.len() as u16).to_le_bytes());
    out.extend_from_slice(&(parts.len() as u16).to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_at.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

const CONTAINER: &[u8] = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;

/// An EPUB whose one picture is the zip bomb, saying it unpacks to `said` bytes.
fn bomb(said: u32) -> Vec<u8> {
    let zeros = Part { name: "OEBPS/zeros.png", method: 8, crc: crc_of_zeros(BOMB_BYTES), stored: deflated_zeros(BOMB_BYTES), said };
    zip_by_hand(&[stored("mimetype", b"application/epub+zip"), stored("META-INF/container.xml", CONTAINER), zeros])
}

#[test]
fn the_zip_bomb_is_a_real_one() {
    // the stream is read by an ordinary inflater as 300 MB of zeros (read in pieces here)
    let packed = deflated_zeros(BOMB_BYTES);
    assert!(packed.len() < 3 << 20, "{} bytes", packed.len());
    let mut inflater = flate2::read::DeflateDecoder::new(packed.as_slice());
    let mut piece = vec![0u8; 1 << 20];
    let (mut total, mut all_zeros) = (0u64, true);
    loop {
        let n = std::io::Read::read(&mut inflater, &mut piece).unwrap();
        if n == 0 {
            break;
        }
        all_zeros &= piece[..n].iter().all(|&b| b == 0);
        total += n as u64;
    }
    assert_eq!((total, all_zeros), (BOMB_BYTES, true));
}

#[test]
fn a_zip_bomb_that_says_its_size_is_refused_before_it_is_unpacked() {
    let dir = scratch("bomb-said");
    let path = dir.join("bomb.epub");
    fs::write(&path, bomb(BOMB_BYTES as u32)).unwrap();
    let said = "OEBPS/zeros.png unpacks to more than 256 MB: the file is damaged or made to harm, it is not read";
    assert_eq!(Book::read_epub(&path).unwrap_err().detail, said);
    // DOCX, ODT and HTMLZ go through the same reader of zips
    assert_eq!(crate::convert::input::unzip(&path).unwrap_err().detail, said);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_zip_bomb_that_lies_about_its_size_is_refused_once_it_unpacks_past_it() {
    // it says it is a small picture: it is read until it holds more than it said
    let dir = scratch("bomb-lies");
    let path = dir.join("bomb.epub");
    fs::write(&path, bomb(40_000)).unwrap();
    let error = Book::read_epub(&path).unwrap_err();
    assert_eq!(error.code, "convertFailed");
    assert!(error.detail.starts_with("OEBPS/zeros.png unpacks to more than the archive says"), "{}", error.detail);
    let error = crate::convert::input::unzip(&path).unwrap_err();
    assert!(error.detail.starts_with("OEBPS/zeros.png unpacks to more than the archive says"), "{}", error.detail);
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- MOBI text in HUFF/CDIC

const NULL32: u32 = 0xFFFF_FFFF;

/// A MOBI 6 book whose text is the codes `text`, in HUFF/CDIC: codes of 8 bits, the byte `c`
/// standing for the phrase `255 - c`, each phrase given as its bytes and whether they are plain
/// (else they are codes again).
fn huff_book(text: &[u8], phrases: &[(Vec<u8>, bool)]) -> Vec<u8> {
    // record 0: PalmDOC header, then the MOBI header (264 bytes), then the title
    let mut r = vec![0u8; 16 + 264];
    let put16 = |r: &mut Vec<u8>, at: usize, v: u16| r[at..at + 2].copy_from_slice(&v.to_be_bytes());
    let put32 = |r: &mut Vec<u8>, at: usize, v: u32| r[at..at + 4].copy_from_slice(&v.to_be_bytes());
    put16(&mut r, 0, 0x4448);
    put32(&mut r, 4, 4096);
    put16(&mut r, 8, 1);
    put16(&mut r, 10, 4096);
    r[16..20].copy_from_slice(b"MOBI");
    put32(&mut r, 20, 264);
    put32(&mut r, 24, 2);
    put32(&mut r, 28, 65001);
    put32(&mut r, 36, 6);
    for at in (0x6C..0x118).step_by(4) {
        put32(&mut r, at, NULL32);
    }
    put32(&mut r, 0x5C, 0x0409);
    put32(&mut r, 0x68, 6);
    // the HUFF record and its one CDIC record: records 2 and 3
    put32(&mut r, 0x70, 2);
    put32(&mut r, 0x74, 2);
    put32(&mut r, 0x80, 0);
    put32(&mut r, 0xC4, 0);
    put16(&mut r, 0xF0, 0);
    put16(&mut r, 0xF2, 0);
    let title = b"Nested";
    let title_at = r.len() as u32;
    r.extend_from_slice(title);
    r.extend_from_slice(&[0, 0]);
    put32(&mut r, 0x54, title_at);
    put32(&mut r, 0x58, title.len() as u32);

    let mut huff = b"HUFF\x00\x00\x00\x18".to_vec();
    huff.extend_from_slice(&24u32.to_be_bytes());
    huff.extend_from_slice(&(24u32 + 1024).to_be_bytes());
    huff.extend_from_slice(&[0u8; 8]);
    for _ in 0..256 {
        huff.extend_from_slice(&((255u32 << 8) | 0x80 | 8).to_be_bytes());
    }
    huff.extend_from_slice(&[0u8; 256]);

    let mut cdic = b"CDIC\x00\x00\x00\x10".to_vec();
    cdic.extend_from_slice(&256u32.to_be_bytes());
    cdic.extend_from_slice(&8u32.to_be_bytes());
    let (mut offsets, mut data) = (Vec::new(), Vec::new());
    for (bytes, plain) in phrases {
        offsets.extend_from_slice(&((256 * 2 + data.len()) as u16).to_be_bytes());
        data.extend_from_slice(&((bytes.len() as u16) | if *plain { 0x8000 } else { 0 }).to_be_bytes());
        data.extend_from_slice(bytes);
    }
    cdic.extend(offsets);
    cdic.extend(data);
    write_pdb("Nested", b"BOOKMOBI", &[r, text.to_vec(), huff, cdic])
}

/// The code standing for phrase `n`.
fn code(n: usize) -> u8 {
    255 - n as u8
}

/// 256 phrases: 200, 201 and 202 open the page, close it and say "again"; those not set, a word.
fn dictionary(set: &[(usize, Vec<u8>, bool)]) -> Vec<(Vec<u8>, bool)> {
    let mut phrases: Vec<(Vec<u8>, bool)> = (0..256).map(|n| (format!("w{n} ").into_bytes(), true)).collect();
    phrases[200] = (b"<html><body><p>start ".to_vec(), true);
    phrases[201] = (b"end</p></body></html>".to_vec(), true);
    phrases[202] = (b"again ".to_vec(), true);
    for (n, bytes, plain) in set {
        phrases[*n] = (bytes.clone(), *plain);
    }
    phrases
}

/// A chain of `depth` phrases, each standing for the next, the last one "deep".
fn chain(depth: usize) -> Vec<(Vec<u8>, bool)> {
    let mut set: Vec<(usize, Vec<u8>, bool)> = (0..depth).map(|n| (n, vec![code(n + 1)], false)).collect();
    set.push((depth, b"deep ".to_vec(), true));
    dictionary(&set)
}

fn text_of(file: &[u8]) -> String {
    crate::convert::mobi::read_bytes(file).unwrap().plain_text()
}

#[test]
fn phrases_nested_deeper_than_a_book_are_left_out() {
    let text = [code(200), code(0), code(201)];
    // twenty deep, as a real dictionary could be: read
    assert!(text_of(&huff_book(&text, &chain(20))).contains("start deep end"));
    // forty deep, past the 32 a book never needs: what is below is left out, and the rest is read
    let deep = text_of(&huff_book(&text, &chain(40)));
    assert!(deep.contains("start") && deep.contains("end"), "{deep}");
    assert!(!deep.contains("deep"), "{deep}");
}

#[test]
fn a_phrase_that_holds_itself_does_not_loop() {
    // phrase 50 is itself, then "again": it stands for "again" alone
    let phrases = dictionary(&[(50, vec![code(50), code(202)], false)]);
    let text = text_of(&huff_book(&[code(200), code(50), code(50), code(201)], &phrases));
    assert!(text.contains("start again again end"), "{text}");
    // two phrases that hold each other
    let phrases = dictionary(&[(60, vec![code(61), code(202)], false), (61, vec![code(60), code(202)], false)]);
    let text = text_of(&huff_book(&[code(200), code(60), code(201)], &phrases));
    assert!(text.contains("start again again end"), "{text}");
}
