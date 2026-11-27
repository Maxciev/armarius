//! The Palm database that MOBI, AZW and AZW3 files are, and the PalmDoc compression of their
//! text (a small LZ77: matches of 3 to 10 bytes within the last 2,047, and a space and a letter
//! in one byte).

use crate::error::{AppError, AppResult};

fn be16(d: &[u8], at: usize) -> Option<u16> {
    d.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]))
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    d.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// A Palm database read from a file's bytes.
pub struct Pdb<'a> {
    pub name: String,
    /// "BOOKMOBI", "TEXtREAd"…
    pub kind: [u8; 8],
    pub records: Vec<&'a [u8]>,
}

impl<'a> Pdb<'a> {
    pub fn parse(data: &'a [u8]) -> AppResult<Pdb<'a>> {
        let corrupt = |what: &str| AppError::new("convertFailed", format!("not a Palm database: {what}"));
        if data.len() < 78 {
            return Err(corrupt("too short"));
        }
        let name = String::from_utf8_lossy(&data[..32]).trim_end_matches('\0').to_string();
        let mut kind = [0u8; 8];
        kind.copy_from_slice(&data[60..68]);
        let count = be16(data, 76).ok_or_else(|| corrupt("no record count"))? as usize;
        let mut offsets = Vec::with_capacity(count);
        for n in 0..count {
            offsets.push(be32(data, 78 + n * 8).ok_or_else(|| corrupt("record list cut"))? as usize);
        }
        let mut records = Vec::with_capacity(count);
        for n in 0..count {
            let start = offsets[n];
            let end = if n + 1 < count { offsets[n + 1] } else { data.len() };
            if start > end || end > data.len() {
                return Err(corrupt("record out of the file"));
            }
            records.push(&data[start..end]);
        }
        Ok(Pdb { name, kind, records })
    }
}

/// Writes a Palm database of `kind` ("BOOKMOBI") named `name` holding `records`.
pub fn write_pdb(name: &str, kind: &[u8; 8], records: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(78 + records.len() * 8 + 2 + records.iter().map(Vec::len).sum::<usize>());
    // a name of at most 31 bytes, without what Palm names cannot hold
    let mut title: Vec<u8> = name.bytes().map(|b| if b.is_ascii_alphanumeric() { b } else { b'_' }).take(31).collect();
    title.resize(32, 0);
    out.extend_from_slice(&title);
    let now = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) + 2_082_844_800) as u32;
    out.extend_from_slice(&0u16.to_be_bytes()); // attributes
    out.extend_from_slice(&0u16.to_be_bytes()); // version
    out.extend_from_slice(&now.to_be_bytes()); // created
    out.extend_from_slice(&now.to_be_bytes()); // modified
    out.extend_from_slice(&0u32.to_be_bytes()); // backed up
    out.extend_from_slice(&0u32.to_be_bytes()); // modification number
    out.extend_from_slice(&0u32.to_be_bytes()); // app info
    out.extend_from_slice(&0u32.to_be_bytes()); // sort info
    out.extend_from_slice(kind);
    out.extend_from_slice(&((2 * records.len() - 1) as u32).to_be_bytes()); // unique id seed
    out.extend_from_slice(&0u32.to_be_bytes()); // next record list
    out.extend_from_slice(&(records.len() as u16).to_be_bytes());
    let mut offset = 78 + records.len() * 8 + 2;
    for (n, record) in records.iter().enumerate() {
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        // attributes 0, then a unique id of 3 bytes
        let id = (2 * n) as u32;
        out.extend_from_slice(&id.to_be_bytes());
        offset += record.len();
    }
    out.extend_from_slice(&[0, 0]);
    for record in records {
        out.extend_from_slice(record);
    }
    out
}

/// Undoes PalmDoc compression.
pub fn decompress(data: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(data.len() * 2);
    let mut i = 0;
    while i < data.len() {
        let c = data[i];
        i += 1;
        match c {
            0x01..=0x08 => {
                let end = (i + c as usize).min(data.len());
                out.extend_from_slice(&data[i..end]);
                i = end;
            }
            0x00 | 0x09..=0x7F => out.push(c),
            0xC0..=0xFF => {
                out.push(b' ');
                out.push(c ^ 0x80);
            }
            0x80..=0xBF => {
                let Some(&next) = data.get(i) else { break };
                i += 1;
                let m = (((c as usize) << 8) | next as usize) & 0x3FFF;
                let distance = m >> 3;
                let length = (m & 7) + 3;
                if distance == 0 || distance > out.len() {
                    // a broken file: what can be read is kept
                    continue;
                }
                let start = out.len() - distance;
                for k in 0..length {
                    let b = out[start + k];
                    out.push(b);
                }
            }
        }
    }
    out
}

/// PalmDoc compression of one text record (at most 4,096 bytes, as MOBI files cut them).
pub fn compress(data: &[u8]) -> Vec<u8> {
    const WINDOW: usize = 2047;
    let mut out = Vec::with_capacity(data.len());
    // for each 3-byte key, the positions where it starts, latest last
    let mut seen: std::collections::HashMap<[u8; 3], Vec<usize>> = std::collections::HashMap::new();
    let remember = |seen: &mut std::collections::HashMap<[u8; 3], Vec<usize>>, at: usize| {
        if at + 3 <= data.len() {
            seen.entry([data[at], data[at + 1], data[at + 2]]).or_default().push(at);
        }
    };
    let mut i = 0;
    while i < data.len() {
        // the longest match (3 to 10 bytes, closest first) within the window
        if i + 3 <= data.len() {
            let key = [data[i], data[i + 1], data[i + 2]];
            let mut best: Option<(usize, usize)> = None;
            if let Some(places) = seen.get(&key) {
                for &at in places.iter().rev() {
                    let distance = i - at;
                    if distance > WINDOW {
                        break;
                    }
                    let max = 10.min(data.len() - i);
                    let mut length = 3;
                    while length < max && data[at + length] == data[i + length] {
                        length += 1;
                    }
                    if best.is_none_or(|(_, l)| length > l) {
                        best = Some((distance, length));
                        if length == max {
                            break;
                        }
                    }
                }
            }
            if let Some((distance, length)) = best {
                let compound = (distance << 3) | (length - 3);
                out.push(0x80 | (compound >> 8) as u8);
                out.push((compound & 0xFF) as u8);
                for k in i..i + length {
                    remember(&mut seen, k);
                }
                i += length;
                continue;
            }
        }
        let c = data[i];
        // a space and a letter or sign in one byte
        if c == b' ' && i + 1 < data.len() && (0x40..=0x7F).contains(&data[i + 1]) {
            out.push(data[i + 1] ^ 0x80);
            remember(&mut seen, i);
            remember(&mut seen, i + 1);
            i += 2;
            continue;
        }
        if c == 0 || (0x09..0x80).contains(&c) {
            out.push(c);
            remember(&mut seen, i);
            i += 1;
            continue;
        }
        // bytes that cannot stand for themselves: up to 8 of them, after their count
        let mut end = i + 1;
        while end < data.len() && end - i < 8 && !(data[end] == 0 || (0x09..0x80).contains(&data[end])) {
            end += 1;
        }
        out.push((end - i) as u8);
        out.extend_from_slice(&data[i..end]);
        for k in i..end {
            remember(&mut seen, k);
        }
        i = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compresses_and_gives_the_same_bytes_back() {
        let texts: Vec<Vec<u8>> = vec![
            b"".to_vec(),
            b"a".to_vec(),
            "<p>Death rode out of the morning mist. Death rode out of the morning mist, again.</p>".repeat(40).into_bytes(),
            "Ça a été « dur » — très dur… élève, ŒUVRE".repeat(30).into_bytes(),
            (0..=255u8).cycle().take(4096).collect(),
            vec![0x80; 100],
            b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa   bbbb  @@@  ".to_vec(),
        ];
        for text in texts {
            for record in text.chunks(4096) {
                let packed = compress(record);
                assert_eq!(decompress(&packed), record, "{:?}", String::from_utf8_lossy(record));
            }
        }
        let prose = "<p>Death rode out of the morning mist. </p>".repeat(100);
        assert!(compress(&prose.as_bytes()[..4096]).len() < 1500);
    }

    #[test]
    fn reads_the_databases_it_writes() {
        let records = vec![b"zero".to_vec(), vec![], b"two two".to_vec()];
        let file = write_pdb("Mort: a tale", b"BOOKMOBI", &records);
        let pdb = Pdb::parse(&file).unwrap();
        assert_eq!(pdb.name, "Mort__a_tale");
        assert_eq!(&pdb.kind, b"BOOKMOBI");
        assert_eq!(pdb.records, [&b"zero"[..], &b""[..], &b"two two"[..]]);
        assert!(Pdb::parse(b"short").is_err());
    }
}
