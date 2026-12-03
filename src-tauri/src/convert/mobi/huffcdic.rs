//! HUFF/CDIC, the compression of Amazon's own MOBI and AZW3 files: each text record is a stream
//! of Huffman codes, each code standing for a phrase of a dictionary (the CDIC records), and a
//! phrase may itself be compressed the same way, so it is unpacked the first time it is used.

use super::headers::{be16, be32};
use crate::error::{AppError, AppResult};

/// Codes nested deeper than this are a broken file, not a book.
const MAX_DEPTH: usize = 32;
/// What unpacking may make in all, the phrases kept and the text given: a phrase may stand for
/// others, 32 deep, so a few kilobytes made to harm could stand for terabytes. Twice the most a
/// book's text may be (`mobi::text`), which is far more than a real book's dictionary and text.
pub const MOST: usize = 2 * crate::convert::bounds::PART_BYTES as usize;

pub struct Huff {
    /// For each first byte of a code: its length, whether that length is final, its max code.
    table1: Vec<(u32, bool, u64)>,
    min_code: Vec<u64>,
    max_code: Vec<u64>,
    /// Phrases, with whether they are unpacked already.
    phrases: Vec<(Vec<u8>, bool)>,
    /// What may still be made (`MOST` at first).
    left: usize,
}

fn invalid(what: &str) -> AppError {
    AppError::new("convertFailed", format!("HUFF/CDIC: {what}"))
}

impl Huff {
    /// Reads the HUFF record and the CDIC records after it.
    pub fn new(huff: &[u8], cdics: &[&[u8]]) -> AppResult<Huff> {
        if huff.get(..8) != Some(b"HUFF\x00\x00\x00\x18") {
            return Err(invalid("no HUFF record"));
        }
        let off1 = be32(huff, 8).ok_or_else(|| invalid("short HUFF"))? as usize;
        let off2 = be32(huff, 12).ok_or_else(|| invalid("short HUFF"))? as usize;
        let mut table1 = Vec::with_capacity(256);
        for n in 0..256 {
            let v = be32(huff, off1 + 4 * n).ok_or_else(|| invalid("short HUFF table"))?;
            let length = v & 0x1F;
            if length == 0 {
                return Err(invalid("a code of no length"));
            }
            let max = (((v >> 8) as u64 + 1) << (32 - length)) - 1;
            table1.push((length, v & 0x80 != 0, max));
        }
        let mut min_code = vec![0u64];
        let mut max_code = vec![u32::MAX as u64];
        for length in 1..=32u32 {
            let at = off2 + 8 * (length as usize - 1);
            let min = be32(huff, at).ok_or_else(|| invalid("short HUFF table"))? as u64;
            let max = be32(huff, at + 4).ok_or_else(|| invalid("short HUFF table"))? as u64;
            min_code.push(min << (32 - length));
            max_code.push(((max + 1) << (32 - length)) - 1);
        }
        let mut phrases = Vec::new();
        for cdic in cdics {
            if cdic.get(..8) != Some(b"CDIC\x00\x00\x00\x10") {
                return Err(invalid("no CDIC record"));
            }
            let total = be32(cdic, 8).ok_or_else(|| invalid("short CDIC"))? as usize;
            let bits = be32(cdic, 12).ok_or_else(|| invalid("short CDIC"))?.min(31);
            let count = (1usize << bits).min(total.saturating_sub(phrases.len()));
            for n in 0..count {
                let off = be16(cdic, 16 + 2 * n).ok_or_else(|| invalid("short CDIC"))? as usize;
                let blen = be16(cdic, 16 + off).ok_or_else(|| invalid("phrase out of its record"))?;
                let start = 18 + off;
                let end = (start + (blen & 0x7FFF) as usize).min(cdic.len());
                phrases.push((cdic.get(start..end).unwrap_or_default().to_vec(), blen & 0x8000 != 0));
            }
        }
        Ok(Huff { table1, min_code, max_code, phrases, left: MOST })
    }

    /// True once unpacking made all it may: what it gives since is cut short.
    pub fn spent(&self) -> bool {
        self.left == 0
    }

    /// The text of one record.
    pub fn unpack(&mut self, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len() * 3);
        self.unpack_into(data, &mut out, 0);
        out
    }

    fn unpack_into(&mut self, data: &[u8], out: &mut Vec<u8>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        // read 64 bits at a time from where we are, 32 of them used for the next code
        let mut padded = data.to_vec();
        padded.extend_from_slice(&[0; 8]);
        let word = |pos: usize| u64::from_be_bytes(padded[pos..pos + 8].try_into().expect("8 bytes"));
        let mut bits_left = data.len() as i64 * 8;
        let mut pos = 0;
        let mut x = word(pos);
        let mut n: i32 = 32;
        loop {
            if n <= 0 {
                pos += 4;
                if pos + 8 > padded.len() {
                    break;
                }
                x = word(pos);
                n += 32;
            }
            let code = (x >> n) & 0xFFFF_FFFF;
            let (mut length, term, mut max) = self.table1[(code >> 24) as usize];
            if !term {
                while length < 32 && code < self.min_code[length as usize] {
                    length += 1;
                }
                max = self.max_code[length as usize];
            }
            n -= length as i32;
            bits_left -= length as i64;
            if bits_left < 0 {
                break;
            }
            let index = (max.wrapping_sub(code) >> (32 - length)) as usize;
            let Some((phrase, done)) = self.phrases.get_mut(index) else { break };
            if *done {
                if phrase.len() > self.left {
                    self.left = 0;
                    return;
                }
                self.left -= phrase.len();
                out.extend_from_slice(phrase);
            } else {
                // unpacked once, then kept; while it is unpacked it stands for nothing, so a
                // phrase that holds itself cannot loop
                let packed = std::mem::take(phrase);
                *done = true;
                let mut unpacked = Vec::with_capacity(packed.len() * 2);
                self.unpack_into(&packed, &mut unpacked, depth + 1);
                if unpacked.len() > self.left {
                    self.left = 0;
                    return;
                }
                self.left -= unpacked.len();
                out.extend_from_slice(&unpacked);
                self.phrases[index] = (unpacked, true);
            }
        }
    }
}
