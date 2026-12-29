//! What a comic says of itself: the `ComicInfo.xml` that ComicRack first wrote and that many
//! programs write since, beside the pictures of a CBZ or a CBR. Of all it may hold, only which
//! way the pages turn is read here.

use crate::convert::cbr;
use crate::reading::Direction;
use std::path::Path;

/// Which way the pages of the comic at `path` turn, by its own details: from right to left for
/// "YesAndRightToLeft", from left to right for "No". A manga whose details do not say ("Yes"),
/// a comic with no details or with details that do not read says nothing.
pub fn direction(path: &Path) -> Option<Direction> {
    let details = cbr::details_of(path).ok()??;
    let text = String::from_utf8_lossy(&details);
    let doc = super::parse(text.trim_start_matches('\u{feff}'))?;
    let said = doc.root_element().children().find(|n| n.tag_name().name().eq_ignore_ascii_case("Manga"))?.text()?.trim();
    match said.to_ascii_lowercase().as_str() {
        "yesandrighttoleft" => Some(Direction::Rtl),
        "no" => Some(Direction::Ltr),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::cbr::tests::{rar_of, zip_of};

    #[test]
    fn a_comic_says_which_way_its_pages_turn() {
        let dir = std::env::temp_dir().join(format!("armarius-comic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let of = |name: &str, bytes: Vec<u8>| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            direction(&path)
        };
        let manga = |said: &str| format!("\u{feff}<?xml version=\"1.0\"?>\n<ComicInfo xmlns:xsi=\"x\"><Title>One</Title><Manga> {said} </Manga></ComicInfo>");
        let zip = |details: &str| zip_of(&[("001.jpg", b"a page"), ("ComicInfo.xml", details.as_bytes())]);

        assert_eq!(of("a.cbz", zip(&manga("YesAndRightToLeft"))), Some(Direction::Rtl));
        assert_eq!(of("b.cbz", zip(&manga("No"))), Some(Direction::Ltr));
        // a manga that does not say which way, and details that say nothing of it
        for (at, details) in [manga("Yes"), manga("Unknown"), "<ComicInfo/>".into(), "<ComicInfo><Manga/></ComicInfo>".into(), "<ComicInfo><Manga>".into()].iter().enumerate() {
            assert_eq!(of(&format!("c{at}.cbz"), zip(details)), None, "{details}");
        }
        assert_eq!(of("d.cbz", zip_of(&[("001.jpg", b"a page")])), None);
        assert_eq!(of("e.cbz", b"no archive".to_vec()), None);
        assert_eq!(direction(&dir.join("gone.cbz")), None);

        // a RAR's, whatever folder they are in and however their name is written; the outer ones first
        let inner = manga("No");
        let outer = manga("yesandrighttoleft");
        let rar = |locked| rar_of(&[("Album/Extra/ComicInfo.xml", inner.as_bytes()), ("Album/1.jpg", b"a page"), ("Album/COMICINFO.XML", outer.as_bytes())], locked);
        assert_eq!(of("f.cbr", rar(false)), Some(Direction::Rtl));
        assert_eq!(of("g.cbr", rar(true)), None);
        std::fs::remove_dir_all(&dir).ok();
    }
}
