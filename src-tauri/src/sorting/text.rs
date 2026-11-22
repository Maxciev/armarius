//! Small text helpers shared by the engine, matching the reference scripts exactly.

use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use std::sync::LazyLock;

/// Normalised form used to compare titles and series names (lower case, ASCII letters and
/// digits only, leading article removed). Same as `norm` in the reference scripts.
pub fn norm(s: &str) -> String {
    static NON_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-z0-9' ]+").unwrap());
    static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
    static ARTICLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(the|a|an) ").unwrap());
    let s = s.to_lowercase().replace('’', "'").replace('&', "and");
    let s = NON_WORD.replace_all(&s, " ").replace('\'', "");
    let s = SPACES.replace_all(&s, " ");
    ARTICLE.replace(s.trim(), "").into_owned()
}

/// First `n` characters (Python `s[:n]`).
pub fn head(s: &str, n: usize) -> &str {
    match s.char_indices().nth(n) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

/// Characters `a..b` (Python `s[a:b]`).
pub fn slice(s: &str, a: usize, b: usize) -> &str {
    let tail = match s.char_indices().nth(a) {
        Some((i, _)) => &s[i..],
        None => "",
    };
    head(tail, b.saturating_sub(a))
}

pub fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// Length of a text once its HTML tags are removed.
pub fn text_len(html: &str) -> usize {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());
    char_len(&TAG.replace_all(html, ""))
}

/// Number formatted like Python's `{:g}` (1.0 → "1", 1.5 → "1.5").
pub fn fmt_g(x: f64) -> String {
    if x == x.trunc() && x.abs() < 1e6 {
        return format!("{}", x as i64);
    }
    let digits = 6 - (x.abs().log10().floor() as i32 + 1);
    let s = format!("{:.*}", digits.clamp(0, 15) as usize, x);
    
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// Python's `float(text)` for the numbers found in sources.
pub fn parse_num(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok()
}

/// Keeps only simple formatting tags (p, br, b, i, em, strong) and makes paragraphs.
pub fn clean_html(s: &str) -> String {
    static SCRIPT: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(r"(?is)<(script|style)[^>]*>.*?</\1>").unwrap());
    static KEEP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<\s*(/?)\s*(p|br|b|i|em|strong)\b[^>]*>").unwrap());
    static OTHER: LazyLock<FancyRegex> = LazyLock::new(|| FancyRegex::new(r"<(?!/?(?:p|br|b|i|em|strong)>)[^>]*>").unwrap());
    static BREAKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:<br>\s*){2,}|\n\s*\n").unwrap());
    let s = s.trim();
    if s.is_empty() {
        return String::new();
    }
    let s = SCRIPT.replace_all(s, "").into_owned();
    let s = KEEP.replace_all(&s, |c: &regex::Captures| format!("<{}{}>", &c[1], c[2].to_lowercase())).into_owned();
    let s = OTHER.replace_all(&s, "").into_owned();
    if s.contains("<p>") {
        return s;
    }
    BREAKS.split(&s).map(str::trim).filter(|p| !p.is_empty()).map(|p| format!("<p>{p}</p>")).collect()
}

/// Plain text with blank lines between paragraphs → HTML paragraphs.
pub fn paragraphs(text: &str) -> String {
    static BLANK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n\s*\n").unwrap());
    BLANK
        .split(text)
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| format!("<p>{}</p>", escape_html(p)))
        .collect()
}

/// Python's `html.escape` (quotes included).
pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn norm_matches_reference() {
        assert_eq!(norm("The Ship Who Sang"), "ship who sang");
        assert_eq!(norm("Pern’s Dragons & Co."), "perns dragons and co");
        assert_eq!(norm("  A  Tale "), "tale");
    }

    #[test]
    fn fmt_g_matches_python() {
        assert_eq!(fmt_g(3.0), "3");
        assert_eq!(fmt_g(1.5), "1.5");
        assert_eq!(fmt_g(0.25), "0.25");
        assert_eq!(fmt_g(12.75), "12.75");
    }

    #[test]
    fn clean_html_keeps_simple_tags() {
        assert_eq!(clean_html("<P class='x'>Hi <span>there</span></P>"), "<p>Hi there</p>");
        assert_eq!(clean_html("One<br/><br />Two"), "<p>One</p><p>Two</p>");
        assert_eq!(clean_html("<script>x</script>Text"), "<p>Text</p>");
    }

    #[test]
    fn slices_by_character() {
        assert_eq!(head("été 1999", 3), "été");
        assert_eq!(slice("1999-05-01", 5, 7), "05");
        assert_eq!(slice("1999", 5, 7), "");
    }
}
