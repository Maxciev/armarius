//! Writing a book's details into a COPY of its EPUB file, for a device that only knows what the
//! file says: the title, authors and series of the card, and the library's cover.
//!
//! The file in the library is never changed. Only the record (the OPF file) and the cover image
//! are rewritten; every other part of the book is copied byte for byte. If anything is unclear,
//! nothing is embedded and the caller sends the file as it is.

use super::{MAX_OPF_BYTES, cover_item, parse, read_epub, zip_text};
use std::fs::File;
use std::io::Write;
use std::path::Path;

/// What to write into the copy.
#[derive(Clone, Debug, Default)]
pub struct Embed<'a> {
    pub title: &'a str,
    pub authors: &'a [String],
    /// Series name and number; a series without a number is written without one.
    pub series: Option<(&'a str, Option<f64>)>,
    /// The library's cover (a JPEG file), put in place of the file's own when that one is a JPEG.
    pub cover: Option<&'a [u8]>,
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn number(n: f64) -> String {
    if n.fract() == 0.0 { format!("{n:.0}") } else { format!("{n}") }
}

/// The record with the title, authors and series replaced; None when it cannot be done safely.
pub fn rewrite_opf(opf: &str, meta: &Embed) -> Option<String> {
    let doc = parse(opf)?;
    let element = |name: &'static str| doc.descendants().filter(move |n| n.is_element() && n.tag_name().name() == name);
    let metadata = element("metadata").next()?;
    let title = element("title").find(|n| n.ancestors().any(|a| a == metadata))?;
    // the prefix this file uses for Dublin Core elements ("dc:" nearly always)
    let opening = &opf[title.range().start..];
    let qualified = opening.strip_prefix('<')?.split(|c: char| c.is_whitespace() || c == '>' || c == '/').next()?;
    let prefix = qualified.strip_suffix("title")?;
    let epub3 = doc.root_element().attribute("version").is_some_and(|v| v.trim().starts_with('3'));

    // (range to replace, replacement); applied from the end of the file backwards
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let id_attr = |n: roxmltree::Node| n.attribute("id").map(|id| format!(" id=\"{}\"", escape(id))).unwrap_or_default();
    edits.push((title.range(), format!("<{prefix}title{}>{}</{prefix}title>", id_attr(title), escape(meta.title))));

    let refines = |id: &str| format!("#{id}");
    let role_of = |n: roxmltree::Node| {
        n.attributes().find(|a| a.name() == "role").map(|a| a.value().to_lowercase()).or_else(|| {
            let id = n.attribute("id")?;
            element("meta").find(|m| m.attribute("refines") == Some(&refines(id)) && m.attribute("property") == Some("role")).and_then(|m| m.text()).map(|t| t.trim().to_lowercase())
        })
    };
    let mut removed_ids: Vec<String> = Vec::new();
    if !meta.authors.is_empty() {
        for creator in element("creator").filter(|n| role_of(*n).is_none_or(|r| r == "aut")) {
            if let Some(id) = creator.attribute("id") {
                removed_ids.push(id.to_string());
            }
            edits.push((creator.range(), String::new()));
        }
    }
    // the series, however the file wrote it
    for node in element("meta") {
        let name = node.attribute("name").unwrap_or("");
        if name == "calibre:series" || name == "calibre:series_index" {
            edits.push((node.range(), String::new()));
        } else if node.attribute("property") == Some("belongs-to-collection") {
            if let Some(id) = node.attribute("id") {
                removed_ids.push(id.to_string());
            }
            edits.push((node.range(), String::new()));
        }
    }
    // what described the elements just removed (roles, sort names, positions)
    for node in element("meta") {
        if node.attribute("refines").is_some_and(|r| removed_ids.iter().any(|id| r == refines(id))) {
            edits.push((node.range(), String::new()));
        }
    }

    let mut added = String::new();
    for (n, author) in meta.authors.iter().enumerate() {
        if epub3 {
            added.push_str(&format!(
                "<{prefix}creator id=\"armarius-creator-{n}\">{}</{prefix}creator><meta refines=\"#armarius-creator-{n}\" property=\"role\" scheme=\"marc:relators\">aut</meta>",
                escape(author)
            ));
        } else {
            added.push_str(&format!("<{prefix}creator>{}</{prefix}creator>", escape(author)));
        }
    }
    if let Some((series, index)) = meta.series {
        // (a book without a number: neither field of a number, which EPUB 3 allows; calibre reads 1)
        added.push_str(&format!("<meta name=\"calibre:series\" content=\"{}\"/>", escape(series)));
        if let Some(index) = index {
            added.push_str(&format!("<meta name=\"calibre:series_index\" content=\"{}\"/>", number(index)));
        }
        if epub3 {
            added.push_str(&format!(
                "<meta property=\"belongs-to-collection\" id=\"armarius-series\">{}</meta><meta refines=\"#armarius-series\" property=\"collection-type\">series</meta>",
                escape(series)
            ));
            if let Some(index) = index {
                added.push_str(&format!("<meta refines=\"#armarius-series\" property=\"group-position\">{}</meta>", number(index)));
            }
        }
    }
    // new elements go at the end of <metadata>
    let closing = opf[metadata.range()].rfind("</")? + metadata.range().start;
    edits.push((closing..closing, added));

    edits.sort_by_key(|(range, _)| (range.start, range.end));
    if edits.windows(2).any(|pair| pair[0].0.end > pair[1].0.start) {
        return None;
    }
    let mut out = opf.to_string();
    for (range, replacement) in edits.into_iter().rev() {
        out.replace_range(range, &replacement);
    }
    parse(&out)?;
    Some(out)
}

/// True when the file already says what the card says: nothing to embed.
pub fn already_says(path: &Path, meta: &Embed) -> bool {
    let Some(file) = read_epub(path) else { return false };
    let series = file.series.as_deref().map(|s| (s, file.series_index));
    let same_series = match (series, meta.series) {
        (None, None) => true,
        (Some((a, i)), Some((b, j))) => a == b && crate::folder::card::same_number(i, j),
        _ => false,
    };
    file.title == meta.title && file.authors == meta.authors && same_series && meta.cover.is_none_or(|cover| file.cover.as_deref() == Some(cover))
}

/// Writes to `target` a copy of the EPUB `source` whose record carries `meta`. The copy is read
/// back before it is trusted.
pub fn write_copy(source: &Path, target: &Path, meta: &Embed) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(File::open(source).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let container = zip_text(&mut archive, "META-INF/container.xml", 1 << 20).ok_or("no container")?;
    let opf_path = {
        let doc = parse(&container).ok_or("unreadable container")?;
        doc.descendants().find(|n| n.has_tag_name("rootfile")).and_then(|n| n.attribute("full-path")).map(super::percent_decode).ok_or("no record")?
    };
    let opf = zip_text(&mut archive, &opf_path, MAX_OPF_BYTES).ok_or("no record")?;
    let new_opf = rewrite_opf(&opf, meta).ok_or("the record cannot be rewritten safely")?;
    // the cover is replaced only where a JPEG already is
    let cover_entry = parse(&opf).and_then(|doc| cover_item(&doc, &opf_path)).filter(|(_, kind)| kind == "image/jpeg").map(|(name, _)| name);

    let outcome = (|| -> Result<(), String> {
        let mut writer = zip::ZipWriter::new(File::create(target).map_err(|e| e.to_string())?);
        let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for index in 0..archive.len() {
            let entry = archive.by_index_raw(index).map_err(|e| e.to_string())?;
            let name = entry.name().map_err(|e| e.to_string())?.to_string();
            if name == "mimetype" {
                // readers want this part first and not compressed; some files have it compressed
                drop(entry);
                writer.start_file(name, stored).map_err(|e| e.to_string())?;
                writer.write_all(b"application/epub+zip").map_err(|e| e.to_string())?;
            } else if name == opf_path {
                drop(entry);
                writer.start_file(name, deflated).map_err(|e| e.to_string())?;
                writer.write_all(new_opf.as_bytes()).map_err(|e| e.to_string())?;
            } else if let (Some(cover), true) = (meta.cover, cover_entry.as_deref() == Some(name.as_str())) {
                drop(entry);
                writer.start_file(name, stored).map_err(|e| e.to_string())?;
                writer.write_all(cover).map_err(|e| e.to_string())?;
            } else {
                writer.raw_copy_file(entry).map_err(|e| e.to_string())?;
            }
        }
        // on the disk before it is read back and given its name: a reader is unplugged without warning
        let file = writer.finish().map_err(|e| e.to_string())?;
        crate::durable::sync(&file).map_err(|e| e.to_string())?;
        drop(file);
        // the copy must be a book that says what was asked, with as many parts as the original
        let copy = read_epub(target).ok_or("the copy cannot be read back")?;
        let parts = zip::ZipArchive::new(File::open(target).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?.len();
        if copy.title != meta.title || (!meta.authors.is_empty() && copy.authors != meta.authors) || parts != archive.len() {
            return Err("the copy does not say what was asked".into());
        }
        Ok(())
    })();
    if outcome.is_err() {
        let _ = std::fs::remove_file(target);
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::super::tests::{MORT_OPF, png, write_epub};
    use super::*;
    use crate::bookfile::{read, to_jpeg};

    #[test]
    fn writes_the_card_into_a_copy() {
        let tmp = std::env::temp_dir().join(format!("armarius-embed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        // an EPUB whose cover is a JPEG, with a messy title
        let old_cover = to_jpeg(&png(80, 120)).unwrap();
        let opf = MORT_OPF
            .replace("<dc:title>Mort</dc:title>", "<dc:title id=\"t\">Mort [4] &amp; co</dc:title>")
            .replace("images/the%20cover.png\" media-type=\"image/png\"", "images/cover.jpg\" media-type=\"image/jpeg\"");
        let source = tmp.join("source.epub");
        write_epub(&source, &opf, Some(("images/cover.jpg", &old_cover)));
        let before = std::fs::read(&source).unwrap();

        let new_cover = to_jpeg(&png(300, 450)).unwrap();
        let authors = vec!["Terry Pratchett".to_string(), "A & B <Editors>".to_string()];
        let meta = Embed { title: "Mort", authors: &authors, series: Some(("Discworld: Death", Some(1.5))), cover: Some(&new_cover) };
        assert!(!already_says(&source, &meta));
        let target = tmp.join("copy.epub");
        write_copy(&source, &target, &meta).unwrap();

        let copy = read(&target);
        assert_eq!(copy.title, "Mort");
        assert_eq!(copy.authors, authors);
        assert_eq!((copy.series.as_deref(), copy.series_index), (Some("Discworld: Death"), Some(1.5)));
        assert_eq!(copy.cover.as_deref(), Some(new_cover.as_slice()));
        // what was not asked is kept: the illustrator, the ISBN, the summary
        assert_eq!(copy.identifiers["isbn"], "9780552131063");
        assert_eq!(copy.publisher.as_deref(), Some("Gollancz"));
        assert!(already_says(&target, &meta));
        // "mimetype" is still the first part, not compressed, as readers require
        let mut archive = zip::ZipArchive::new(File::open(&target).unwrap()).unwrap();
        let first = archive.by_index(0).unwrap();
        assert_eq!((first.name().unwrap().as_ref(), first.compression()), ("mimetype", zip::CompressionMethod::Stored));
        drop(first);
        let record = zip_text(&mut archive, "OEBPS/content.opf", MAX_OPF_BYTES).unwrap();
        assert!(record.contains("Josh Kirby") && record.contains("<dc:title id=\"t\">Mort</dc:title>") && !record.contains("[4]"));
        // the source is untouched
        assert_eq!(std::fs::read(&source).unwrap(), before);

        // EPUB 3: roles and the series are written the EPUB 3 way, and the old ones leave no trace
        let epub3 = r##"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
            <dc:title>Horde [1]</dc:title>
            <dc:creator id="a1">A. Damasio</dc:creator><meta refines="#a1" property="role" scheme="marc:relators">aut</meta><meta refines="#a1" property="file-as">Damasio, A.</meta>
            <dc:creator id="a2">Someone Else</dc:creator><meta refines="#a2" property="role" scheme="marc:relators">trl</meta>
            <meta property="belongs-to-collection" id="c1">Old</meta><meta refines="#c1" property="group-position">7</meta>
            </metadata><manifest><item id="x" href="c.png" media-type="image/png" properties="cover-image"/></manifest></package>"##;
        let authors = vec!["Alain Damasio".to_string()];
        let meta = Embed { title: "La Horde du Contrevent", authors: &authors, series: None, cover: Some(&new_cover) };
        let out = rewrite_opf(epub3, &meta).unwrap();
        assert!(out.contains("<dc:creator id=\"armarius-creator-0\">Alain Damasio</dc:creator>") && out.contains("Someone Else"));
        assert!(!out.contains("#a1") && !out.contains("belongs-to-collection") && !out.contains("#c1") && out.contains("#a2"));
        // a PNG cover is left alone: the file would lie about its type
        let source3 = tmp.join("three.epub");
        write_epub(&source3, epub3, Some(("c.png", &png(60, 90))));
        let target3 = tmp.join("three-copy.epub");
        write_copy(&source3, &target3, &meta).unwrap();
        let copy = read(&target3);
        assert_eq!((copy.title.as_str(), copy.authors.clone(), copy.series.clone()), ("La Horde du Contrevent", authors.clone(), None));
        assert_ne!(copy.cover.as_deref(), Some(new_cover.as_slice()));

        // a file that is not an EPUB: nothing is written
        std::fs::write(tmp.join("broken.epub"), b"not a zip").unwrap();
        assert!(write_copy(&tmp.join("broken.epub"), &tmp.join("broken-copy.epub"), &meta).is_err());
        assert!(!tmp.join("broken-copy.epub").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_series_without_a_number_is_written_without_one() {
        let authors = vec!["Terry Pratchett".to_string()];
        let meta = Embed { title: "Mort", authors: &authors, series: Some(("Discworld", None)), cover: None };
        // calibre's fields: the series, and no field of a number (the file's own goes)
        assert!(MORT_OPF.contains("calibre:series_index"));
        let out = rewrite_opf(MORT_OPF, &meta).unwrap();
        assert!(out.contains("<meta name=\"calibre:series\" content=\"Discworld\"/>") && !out.contains("calibre:series_index"), "{out}");
        // EPUB 3: the collection, and no position in it
        let epub3 = r##"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
            <dc:title>Mort</dc:title><dc:creator id="a1">Terry Pratchett</dc:creator>
            <meta property="belongs-to-collection" id="c1">Discworld</meta><meta refines="#c1" property="group-position">1</meta>
            </metadata><manifest><item id="x" href="c.png" media-type="image/png" properties="cover-image"/></manifest></package>"##;
        let out = rewrite_opf(epub3, &meta).unwrap();
        assert!(out.contains("id=\"armarius-series\">Discworld</meta>") && out.contains("collection-type") && !out.contains("group-position") && !out.contains("series_index"), "{out}");
        // read back: in the series, without a number; and a file that says 1 does not say that
        let tmp = std::env::temp_dir().join(format!("armarius-embed-unnumbered-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let (source, target) = (tmp.join("source.epub"), tmp.join("copy.epub"));
        write_epub(
            &source,
            &MORT_OPF.replace("<dc:title>Mort</dc:title>", "<dc:title>Mort</dc:title><meta name=\"calibre:series\" content=\"Discworld\"/><meta name=\"calibre:series_index\" content=\"1.0\"/>"),
            None,
        );
        assert!(!already_says(&source, &meta));
        write_copy(&source, &target, &meta).unwrap();
        let copy = read(&target);
        assert_eq!((copy.series.as_deref(), copy.series_index), (Some("Discworld"), None));
        assert!(already_says(&target, &meta) && !already_says(&target, &Embed { series: Some(("Discworld", Some(1.0))), ..meta.clone() }));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
