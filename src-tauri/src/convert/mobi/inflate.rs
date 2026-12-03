//! A small zlib/DEFLATE decoder (RFC 1950/1951), for the fonts of KF8 books, which are kept
//! zlib-compressed. Fonts are rare and small, so this favours being short over being fast; it
//! saves a dependency for one use.

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u32,
    count: u32,
}

impl Bits<'_> {
    fn need(&mut self, n: u32) -> Option<u32> {
        while self.count < n {
            let byte = *self.data.get(self.pos)?;
            self.pos += 1;
            self.bit |= (byte as u32) << self.count;
            self.count += 8;
        }
        let value = self.bit & ((1u64 << n) - 1) as u32;
        self.bit = if n == 32 { 0 } else { self.bit >> n };
        self.count -= n;
        Some(value)
    }
}

/// A Huffman code: how many codes of each length, and the symbols in code order.
struct Code {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Code {
    fn new(lengths: &[u8]) -> Code {
        let mut counts = [0u16; 16];
        for &l in lengths {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let mut offsets = [0u16; 16];
        for l in 1..16 {
            offsets[l] = offsets[l - 1] + counts[l - 1];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbols[offsets[l as usize] as usize] = s as u16;
                offsets[l as usize] += 1;
            }
        }
        Code { counts, symbols }
    }

    fn decode(&self, bits: &mut Bits) -> Option<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= bits.need(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return self.symbols.get((index + (code - first)) as usize).copied();
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        None
    }
}

const LENGTH_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

fn block(bits: &mut Bits, out: &mut Vec<u8>, lit: &Code, dist: &Code, most: usize) -> Option<()> {
    loop {
        if out.len() > most {
            return None;
        }
        let symbol = lit.decode(bits)?;
        match symbol {
            0..=255 => out.push(symbol as u8),
            256 => return Some(()),
            _ => {
                let s = (symbol - 257) as usize;
                let length = *LENGTH_BASE.get(s)? as usize + bits.need(*LENGTH_EXTRA.get(s)? as u32)? as usize;
                let d = dist.decode(bits)? as usize;
                let distance = *DIST_BASE.get(d)? as usize + bits.need(*DIST_EXTRA.get(d)? as u32)? as usize;
                if distance > out.len() {
                    return None;
                }
                let start = out.len() - distance;
                for k in 0..length {
                    out.push(out[start + k]);
                }
            }
        }
    }
}

/// Undoes raw DEFLATE; None past `most` bytes (a few kilobytes of DEFLATE can stand for gigabytes).
pub fn inflate(data: &[u8], most: usize) -> Option<Vec<u8>> {
    let mut bits = Bits { data, pos: 0, bit: 0, count: 0 };
    let mut out = Vec::with_capacity((data.len() * 3).min(most));
    loop {
        if out.len() > most {
            return None;
        }
        let last = bits.need(1)?;
        match bits.need(2)? {
            0 => {
                // stored: from the next byte, a length and its complement
                bits.bit = 0;
                bits.count = 0;
                let p = bits.pos;
                let len = u16::from_le_bytes([*data.get(p)?, *data.get(p + 1)?]) as usize;
                let end = p + 4 + len;
                out.extend_from_slice(data.get(p + 4..end)?);
                bits.pos = end;
            }
            1 => {
                let mut lengths = [0u8; 288];
                lengths[..144].fill(8);
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                lengths[280..].fill(8);
                block(&mut bits, &mut out, &Code::new(&lengths), &Code::new(&[5u8; 30]), most)?;
            }
            2 => {
                let nlen = bits.need(5)? as usize + 257;
                let ndist = bits.need(5)? as usize + 1;
                let ncode = bits.need(4)? as usize + 4;
                const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut code_lengths = [0u8; 19];
                for &o in ORDER.iter().take(ncode) {
                    code_lengths[o] = bits.need(3)? as u8;
                }
                let lencode = Code::new(&code_lengths);
                let mut lengths = Vec::with_capacity(nlen + ndist);
                while lengths.len() < nlen + ndist {
                    let symbol = lencode.decode(&mut bits)?;
                    let (value, repeat) = match symbol {
                        0..=15 => (symbol as u8, 1),
                        16 => (*lengths.last()?, 3 + bits.need(2)? as usize),
                        17 => (0, 3 + bits.need(3)? as usize),
                        _ => (0, 11 + bits.need(7)? as usize),
                    };
                    lengths.extend(std::iter::repeat_n(value, repeat));
                }
                lengths.truncate(nlen + ndist);
                block(&mut bits, &mut out, &Code::new(&lengths[..nlen]), &Code::new(&lengths[nlen..]), most)?;
            }
            _ => return None,
        }
        if last == 1 {
            return (out.len() <= most).then_some(out);
        }
    }
}

/// Undoes zlib: a 2-byte header, DEFLATE, a checksum (not checked: the size is); None past
/// `most` bytes.
pub fn zlib(data: &[u8], most: usize) -> Option<Vec<u8>> {
    let (cmf, flg) = (*data.first()?, *data.get(1)?);
    if cmf & 0x0F != 8 || !((cmf as u16) << 8 | flg as u16).is_multiple_of(31) || flg & 0x20 != 0 {
        return None;
    }
    inflate(&data[2..], most)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn inflates_what_zip_deflates() {
        // the zip crate's deflate, read back here
        let text: Vec<u8> = "Death rode out of the morning mist. ".repeat(300).into_bytes().into_iter().chain((0..=255u8).cycle().take(5000)).collect();
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buffer);
            zip.start_file("f", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
            zip.write_all(&text).unwrap();
            zip.finish().unwrap();
        }
        let bytes = buffer.into_inner();
        // the raw deflate stream of the one entry: after its 30-byte local header and name
        let name_len = u16::from_le_bytes([bytes[26], bytes[27]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[28], bytes[29]]) as usize;
        let size = u32::from_le_bytes(bytes[18..22].try_into().unwrap()) as usize;
        let start = 30 + name_len + extra_len;
        assert_eq!(inflate(&bytes[start..start + size], text.len()).unwrap(), text);
        // nothing past what is allowed
        assert_eq!(inflate(&bytes[start..start + size], text.len() - 1), None);
        // a stored block
        let stored = [0x01, 0x03, 0x00, 0xFC, 0xFF, b'a', b'b', b'c'];
        assert_eq!(inflate(&stored, 3).unwrap(), b"abc");
        assert!(zlib(&[0x78, 0x9C, 0x01, 0x03, 0x00, 0xFC, 0xFF, b'a', b'b', b'c', 0, 0, 0, 0], 3).is_some());
    }
}
