//! Store offers for a missing book. Only Apple Books has an open search API with
//! prices; the other stores are reached through their own search pages.

use crate::error::AppResult;
use crate::releases::http::{Body, Http};
use crate::titles::{norm, same_work};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

/// Apple asks for about 20 requests a minute at most.
const APPLE_INTERVAL: Duration = Duration::from_millis(3300);

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub store: &'static str,
    pub title: String,
    pub url: String,
    /// Price as the store formats it ("9,99 €"), when known.
    pub formatted_price: Option<String>,
}

fn last_name(author: &str) -> String {
    norm(author).split(' ').next_back().unwrap_or_default().to_string()
}

/// The Apple Books edition of a title in a given storefront (country code), if any.
pub fn apple(http: &Http, title: &str, authors: &[String], storefront: &str) -> AppResult<Option<Offer>> {
    let author = authors.first().map(String::as_str).unwrap_or("");
    let term = format!("{title} {}", last_name(author)).trim().to_string();
    let answer = http.json(
        "apple",
        APPLE_INTERVAL,
        "GET",
        "https://itunes.apple.com/search",
        &[("term", &term), ("entity", "ebook"), ("country", storefront), ("limit", "10")],
        &[],
        Body::None,
        "source",
    )?;
    let wanted = last_name(author);
    let found = answer["results"].as_array().cloned().unwrap_or_default().into_iter().find(|r: &Value| {
        let name = r["trackName"].as_str().unwrap_or("");
        let artist = norm(r["artistName"].as_str().unwrap_or(""));
        same_work(name, title) && (wanted.is_empty() || artist.split(' ').any(|w| w == wanted))
    });
    Ok(found.and_then(|r| {
        Some(Offer {
            store: "apple",
            title: r["trackName"].as_str()?.to_string(),
            url: r["trackViewUrl"].as_str()?.to_string(),
            formatted_price: r["formattedPrice"].as_str().map(str::to_string),
        })
    }))
}
