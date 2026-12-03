//! Any HTML, however loose (old MOBI files, HTML pages, text marked up by hand), made into the
//! well-formed XHTML a book's pages must be. The HTML is read by html5ever (through `dom_query`,
//! which Armarius's window already uses), the way a browser reads it, then written back as XML.

use super::book::escape;
use dom_query::{Document, NodeRef};

const VOID: [&str; 14] = ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];
/// Never kept in a book's page: they run code, or have no place in a book.
const DROPPED: [&str; 7] = ["script", "noscript", "iframe", "object", "applet", "frame", "frameset"];

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const MATHML_NS: &str = "http://www.w3.org/1998/Math/MathML";

fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn write_node(node: &NodeRef, out: &mut String, in_foreign: bool) {
    if node.is_text() {
        out.push_str(&escape(&node.text()));
        return;
    }
    if !node.is_element() {
        // comments, doctypes, processing instructions: left out
        for child in node.children() {
            write_node(&child, out, in_foreign);
        }
        return;
    }
    let Some(qual) = node.qual_name_ref().map(|q| (q.local.to_string(), q.ns.to_string())) else { return };
    let (local, ns) = qual;
    let foreign = ns == SVG_NS || ns == MATHML_NS;
    let name = if foreign { local.clone() } else { local.to_lowercase() };
    if DROPPED.contains(&name.as_str()) {
        return;
    }
    // an element of a vocabulary the page does not declare (`mbp:nu`, `o:p`…): its text is kept
    if !valid_name(&name) {
        for child in node.children() {
            write_node(&child, out, in_foreign);
        }
        return;
    }
    out.push('<');
    out.push_str(&name);
    if foreign && !in_foreign {
        out.push_str(&format!(" xmlns=\"{ns}\""));
        if ns == SVG_NS {
            out.push_str(" xmlns:xlink=\"http://www.w3.org/1999/xlink\"");
        }
    }
    for attr in node.attrs() {
        let local = attr.name.local.to_string();
        let prefix = attr.name.prefix.as_ref().map(|p| p.to_string());
        let attr_name = match prefix.as_deref() {
            Some("xlink") => format!("xlink:{local}"),
            Some("xml") => format!("xml:{local}"),
            Some(_) => continue,
            None if local == "xmlns" || local.starts_with("xmlns:") => continue,
            None => {
                if foreign {
                    local
                } else {
                    local.to_lowercase()
                }
            }
        };
        // event handlers run code
        if attr_name.starts_with("on") || !(valid_name(&attr_name) || attr_name.starts_with("xlink:") || attr_name.starts_with("xml:")) {
            continue;
        }
        if attr_name.starts_with("xlink:") && !(foreign || in_foreign) {
            continue;
        }
        out.push_str(&format!(" {attr_name}=\"{}\"", escape(&attr.value)));
    }
    let children = node.children();
    if (VOID.contains(&name.as_str()) && !foreign) || (foreign && children.is_empty()) {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for child in &children {
        write_node(child, out, foreign || in_foreign);
    }
    out.push_str("</");
    out.push_str(&name);
    out.push('>');
}

/// The page `html` as XHTML: an `<html>` in the XHTML namespace, a head with `title` and the
/// page's own styles and links, its body. Scripts and event handlers are left out.
pub fn to_xhtml(html: &str, title: &str, lang: Option<&str>) -> String {
    let doc = Document::from(html);
    let mut head = String::new();
    let mut body = String::new();
    let mut body_attrs = String::new();
    if let Some(h) = doc.select("head").nodes().first() {
        for child in h.children() {
            let name = child.node_name().map(|n| n.to_lowercase()).unwrap_or_default();
            if matches!(name.as_str(), "style" | "link") {
                write_node(&child, &mut head, false);
            }
        }
    }
    if let Some(b) = doc.select("body").nodes().first() {
        for attr in b.attrs() {
            let name = attr.name.local.to_lowercase();
            if valid_name(&name) && !name.starts_with("on") && attr.name.prefix.is_none() {
                body_attrs.push_str(&format!(" {name}=\"{}\"", escape(&attr.value)));
            }
        }
        for child in b.children() {
            write_node(&child, &mut body, false);
        }
    }
    let lang = lang.map(|l| format!(" xml:lang=\"{0}\" lang=\"{0}\"", escape(l))).unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<html xmlns=\"http://www.w3.org/1999/xhtml\"{lang}>\n<head>\n<meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\"/>\n<title>{}</title>\n{head}\n</head>\n<body{body_attrs}>{body}</body>\n</html>\n",
        escape(title)
    )
}

/// A page from paragraphs of plain text.
pub fn from_paragraphs<'a>(paragraphs: impl IntoIterator<Item = &'a str>, title: &str, lang: Option<&str>) -> String {
    let body: String = paragraphs.into_iter().map(|p| format!("<p>{}</p>\n", escape(p.trim()))).collect();
    let lang = lang.map(|l| format!(" xml:lang=\"{0}\" lang=\"{0}\"", escape(l))).unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<html xmlns=\"http://www.w3.org/1999/xhtml\"{lang}>\n<head>\n<meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\"/>\n<title>{}</title>\n</head>\n<body>\n{body}</body>\n</html>\n",
        escape(title)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_loose_html_well_formed() {
        let loose = r#"<HTML><head><style>p > b { color: red }</style><script>alert(1)</script></head><BODY onload="x()" class=main><P ALIGN=center>Death &amp; taxes<br>are <b><i>sure</b></i><img src="a.jpg" recindex="00001"><p>Next & last<!-- note --></body>"#;
        let xhtml = to_xhtml(loose, "Mort & co", Some("en"));
        assert!(roxmltree::Document::parse(&xhtml).is_ok(), "{xhtml}");
        assert!(xhtml.contains(r#"<body class="main">"#), "{xhtml}");
        assert!(xhtml.contains(r#"<p align="center">Death &amp; taxes<br/>are <b><i>sure</i></b>"#), "{xhtml}");
        assert!(xhtml.contains(r#"<img src="a.jpg" recindex="00001"/>"#));
        assert!(xhtml.contains("<p>Next &amp; last</p>"));
        assert!(xhtml.contains("<style>p &gt; b { color: red }</style>"));
        assert!(!xhtml.contains("alert") && !xhtml.contains("onload") && !xhtml.contains("note"));
        assert!(xhtml.contains("<title>Mort &amp; co</title>"));
    }

    #[test]
    fn keeps_pictures_drawn_in_svg() {
        let html = r#"<html><body><svg viewBox="0 0 10 10"><image xlink:href="c.jpg" width="10" height="10"/></svg></body></html>"#;
        let xhtml = to_xhtml(html, "c", None);
        let doc = roxmltree::Document::parse(&xhtml).expect("well formed");
        let svg = doc.descendants().find(|n| n.tag_name().name() == "svg").unwrap();
        assert_eq!(svg.tag_name().namespace(), Some(SVG_NS));
        assert_eq!(svg.attribute("viewBox"), Some("0 0 10 10"));
        assert!(xhtml.contains(r#"xlink:href="c.jpg""#), "{xhtml}");
    }

    #[test]
    fn writes_paragraphs_of_text() {
        let page = from_paragraphs(["One <two>", "Three"], "T", None);
        assert!(roxmltree::Document::parse(&page).is_ok());
        assert!(page.contains("<p>One &lt;two&gt;</p>"));
    }
}
