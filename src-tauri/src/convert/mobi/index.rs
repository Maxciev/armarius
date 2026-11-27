//! The indexes of a MOBI file (INDX records): tables of entries, each a name and tagged numbers,
//! with their texts kept apart in CNCX records. KF8 books keep in them how their pages are cut
//! (skeletons and fragments), their guide, and the table of contents of every MOBI.

use super::headers::{be32, Codec, NULL};
use std::collections::HashMap;

/// A variable-width number, 7 bits a byte, the last byte marked by its high bit; and how many
/// bytes it took.
pub fn decint(data: &[u8]) -> (u64, usize) {
    let mut value = 0u64;
    for (n, &b) in data.iter().enumerate() {
        value = (value << 7) | (b & 0x7F) as u64;
        if b & 0x80 != 0 || n == 9 {
            return (value, n + 1);
        }
    }
    (value, data.len())
}

/// One entry of an index: its name, and its tags with their values.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub name: String,
    pub tags: HashMap<u8, Vec<u64>>,
}

impl Entry {
    pub fn first(&self, tag: u8) -> Option<u64> {
        self.tags.get(&tag).and_then(|v| v.first().copied())
    }
}

/// The texts of an index, by their offset (each record counts for 0x10000).
#[derive(Default)]
pub struct Cncx(HashMap<u64, String>);

impl Cncx {
    fn read(records: &[&[u8]], codec: Codec) -> Cncx {
        let mut texts = HashMap::new();
        for (n, raw) in records.iter().enumerate() {
            let mut pos = 0;
            while pos < raw.len() {
                let (length, used) = decint(&raw[pos..]);
                if length > 0 {
                    let end = (pos + used + length as usize).min(raw.len());
                    texts.insert(pos as u64 + 0x10000 * n as u64, codec.decode(&raw[pos + used..end]));
                }
                pos += used + length as usize;
            }
        }
        Cncx(texts)
    }

    pub fn get(&self, offset: u64) -> Option<&str> {
        self.0.get(&offset).map(String::as_str)
    }
}

struct TagX {
    tag: u8,
    values: u8,
    mask: u8,
    end: bool,
}

/// The tags of one entry, read after its name.
fn tag_map(control_count: usize, tagx: &[TagX], data: &[u8]) -> HashMap<u8, Vec<u64>> {
    let mut controls: &[u8] = data.get(..control_count).unwrap_or(data);
    let mut data = data.get(control_count..).unwrap_or_default();
    // which tags are there, with how many values or how many bytes of values
    let mut present: Vec<(u8, Option<u64>, Option<u64>, u8)> = Vec::new();
    for x in tagx {
        if x.end {
            controls = controls.get(1..).unwrap_or_default();
            continue;
        }
        let Some(&control) = controls.first() else { break };
        let value = control & x.mask;
        if value == 0 {
            continue;
        }
        if value == x.mask {
            if x.mask.count_ones() > 1 {
                // all bits set: a number of bytes of values follows
                let (bytes, used) = decint(data);
                data = data.get(used..).unwrap_or_default();
                present.push((x.tag, None, Some(bytes), x.values));
            } else {
                present.push((x.tag, Some(1), None, x.values));
            }
        } else {
            let shift = x.mask.trailing_zeros();
            present.push((x.tag, Some((value >> shift) as u64), None, x.values));
        }
    }
    let mut tags = HashMap::new();
    for (tag, count, bytes, per) in present {
        let mut values = Vec::new();
        if let Some(count) = count {
            for _ in 0..count * per as u64 {
                if data.is_empty() {
                    break;
                }
                let (v, used) = decint(data);
                data = &data[used..];
                values.push(v);
            }
        } else if let Some(bytes) = bytes {
            let mut used_total = 0u64;
            while used_total < bytes && !data.is_empty() {
                let (v, used) = decint(data);
                data = &data[used..];
                used_total += used as u64;
                values.push(v);
            }
        }
        tags.insert(tag, values);
    }
    tags
}

/// The fields of an INDX header we need.
struct IndxHeader {
    /// Where the IDXT (positions of the entries) starts.
    start: usize,
    count: usize,
    ncncx: usize,
    tagx: usize,
    /// For code page 65002 names: what each byte of a name stands for.
    ordt: Option<Vec<u8>>,
}

fn indx_header(data: &[u8]) -> Option<IndxHeader> {
    if data.get(..4)? != b"INDX" {
        return None;
    }
    let field = |n: usize| be32(data, 4 + 4 * n).unwrap_or(0) as usize;
    let (code, oentries, ordt2) = (field(6), field(41), field(43));
    let ordt = (ordt2 > 0 && code == 65002 && data.get(ordt2..ordt2 + 4) == Some(b"ORDT")).then(|| {
        // an EBCDIC-like table; every second byte read as ASCII, as calibre does
        (0..oentries).map(|i| data.get(ordt2 + 4 + 2 * i + 1).copied().filter(|b| (0x21..0x7F).contains(b)).unwrap_or(b'?')).collect()
    });
    Some(IndxHeader { start: field(4), count: field(5), ncncx: field(12), tagx: field(44), ordt })
}

/// The entries of the index starting at record `first` of `records`, and its texts.
pub fn read(records: &[&[u8]], first: u32, codec: Codec) -> (Vec<Entry>, Cncx) {
    let mut entries = Vec::new();
    if first == NULL {
        return (entries, Cncx::default());
    }
    let first = first as usize;
    let Some(main) = records.get(first).and_then(|d| indx_header(d)) else { return (entries, Cncx::default()) };
    let data = records[first];
    let cncx_from = first + main.count + 1;
    let cncx = Cncx::read(records.get(cncx_from..(cncx_from + main.ncncx).min(records.len())).unwrap_or_default(), codec);
    // the TAGX section, where the header says or after it
    let mut tagx_at = main.tagx;
    if data.get(tagx_at..tagx_at + 4) != Some(b"TAGX") {
        match data.windows(4).skip(184).position(|w| w == b"TAGX") {
            Some(p) => tagx_at = p + 184,
            None => return (entries, cncx),
        }
    }
    let section_end = be32(data, tagx_at + 4).unwrap_or(0) as usize;
    let control_count = be32(data, tagx_at + 8).unwrap_or(0) as usize;
    let tagx: Vec<TagX> = (12..section_end)
        .step_by(4)
        .filter_map(|i| data.get(tagx_at + i..tagx_at + i + 4))
        .map(|t| TagX { tag: t[0], values: t[1], mask: t[2], end: t[3] == 1 })
        .collect();

    for record in records.iter().skip(first + 1).take(main.count) {
        let Some(header) = indx_header(record) else { continue };
        let idxt = header.start;
        let mut positions: Vec<usize> = (0..header.count).filter_map(|j| super::headers::be16(record, idxt + 4 + 2 * j).map(|p| p as usize)).collect();
        positions.push(idxt);
        for pair in positions.windows(2) {
            let (start, end) = (pair[0], pair[1]);
            let Some(rec) = record.get(start..end.max(start)) else { continue };
            let Some(&len) = rec.first() else { continue };
            let name_bytes = rec.get(1..1 + len as usize).unwrap_or_default();
            let name = match &main.ordt {
                Some(map) => name_bytes.iter().map(|&b| map.get(b as usize).copied().unwrap_or(b'?') as char).collect(),
                None => {
                    let text = codec.decode(name_bytes);
                    // names in UTF-16 (seen in guides with non-ASCII types)
                    if text.contains('\0') && name_bytes.len() % 2 == 0 {
                        String::from_utf16_lossy(&name_bytes.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>())
                    } else {
                        text
                    }
                }
            };
            let tags = tag_map(control_count, &tagx, rec.get(1 + len as usize..).unwrap_or_default());
            entries.push(Entry { name, tags });
        }
    }
    (entries, cncx)
}

/// An entry of the table of contents (NCX index).
#[derive(Clone, Debug)]
pub struct NcxEntry {
    pub text: String,
    /// A position in the text (MOBI 6 and old KF8).
    pub pos: Option<u64>,
    /// A fragment and an offset in it (KF8).
    pub pos_fid: Option<(u64, u64)>,
    pub parent: Option<usize>,
}

pub fn read_ncx(records: &[&[u8]], first: u32, codec: Codec) -> Vec<NcxEntry> {
    let (entries, cncx) = read(records, first, codec);
    entries
        .iter()
        .map(|e| NcxEntry {
            text: e.first(3).and_then(|o| cncx.get(o)).unwrap_or("").to_string(),
            pos: e.first(1),
            pos_fid: e.tags.get(&6).filter(|v| v.len() >= 2).map(|v| (v[0], v[1])),
            parent: e.first(21).map(|p| p as usize),
        })
        .collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A forward variable-width number, as indexes write them.
    pub fn encint(mut value: u64) -> Vec<u8> {
        let mut bytes = vec![(value & 0x7F) as u8 | 0x80];
        value >>= 7;
        while value > 0 {
            bytes.push((value & 0x7F) as u8);
            value >>= 7;
        }
        bytes.reverse();
        bytes
    }

    /// An INDX record holding `entries` (name, bytes of tags after the control byte), and the
    /// main record before it, with a TAGX of `tagx` (tag, values, mask, end).
    pub fn index_records(tagx: &[(u8, u8, u8, u8)], entries: &[(&str, Vec<u8>)], ncncx: u32) -> Vec<Vec<u8>> {
        let header = |start: u32, count: u32, tagx_at: u32| {
            let mut h = b"INDX".to_vec();
            let mut fields = vec![0u32; 45];
            fields[0] = 192;
            fields[4] = start;
            fields[5] = count;
            fields[6] = 65001;
            fields[12] = ncncx;
            fields[44] = tagx_at;
            for f in fields {
                h.extend_from_slice(&f.to_be_bytes());
            }
            h.resize(192, 0);
            h
        };
        let mut main = header(0, 1, 192);
        main.extend_from_slice(b"TAGX");
        main.extend_from_slice(&(12 + 4 * tagx.len() as u32).to_be_bytes());
        main.extend_from_slice(&1u32.to_be_bytes());
        for t in tagx {
            main.extend_from_slice(&[t.0, t.1, t.2, t.3]);
        }
        let mut body = Vec::new();
        let mut positions = Vec::new();
        for (name, tags) in entries {
            positions.push(192 + body.len() as u16);
            body.push(name.len() as u8);
            body.extend_from_slice(name.as_bytes());
            body.extend_from_slice(tags);
        }
        let idxt = 192 + body.len() as u32;
        let mut rec = header(idxt, entries.len() as u32, 0);
        rec.extend_from_slice(&body);
        rec.extend_from_slice(b"IDXT");
        for p in positions {
            rec.extend_from_slice(&p.to_be_bytes());
        }
        vec![main, rec]
    }

    #[test]
    fn reads_numbers_and_indexes() {
        assert_eq!(decint(&[0x04, 0x22, 0x91]), (0x11111, 3));
        assert_eq!(decint(&encint(300)), (300, 2));
        // tag 1 with one value (mask 1), tag 6 with two values (mask 2)
        let tagx = [(1, 1, 0x01, 0), (6, 2, 0x02, 0), (0, 0, 0, 1)];
        let mut tags = vec![0x03];
        tags.extend(encint(7));
        tags.extend(encint(10));
        tags.extend(encint(4000));
        let mut records = index_records(&tagx, &[("0001", tags)], 1);
        let mut cncx = encint(5);
        cncx.extend_from_slice(b"Death");
        records.push(cncx);
        let refs: Vec<&[u8]> = records.iter().map(Vec::as_slice).collect();
        let (entries, texts) = read(&refs, 0, Codec::Utf8);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "0001");
        assert_eq!(entries[0].tags[&1], [7]);
        assert_eq!(entries[0].tags[&6], [10, 4000]);
        assert_eq!(texts.get(0), Some("Death"));
    }
}
