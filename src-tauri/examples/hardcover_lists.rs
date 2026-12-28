//! Check tool for "Missing books": what Hardcover answers to the search of a series (the lists
//! it proposes, with the titles the search gives for each) and, for a list named by its slug,
//! every row of it, the books holding several volumes included. Reads only; prints no key.
//!
//!   cargo run --example hardcover_lists -- "<data folder>" search "<series name>"
//!   cargo run --example hardcover_lists -- "<data folder>" list <slug>
//!
//! The data folder is one that holds a copy of `settings.json` (the key comes from the system's
//! secure store, or from HARDCOVER_API_TOKEN).

use armarius_lib::{releases, settings};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;

fn graphql(token: &str, query: &str, variables: Value) -> Result<Value, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(30))).build().into();
    let mut response = agent
        .post("https://api.hardcover.app/v1/graphql")
        .header("User-Agent", releases::http::USER_AGENT)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(json!({ "query": query, "variables": variables }))
        .map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if status != 200 || body.get("errors").is_some() || body.get("error").is_some() {
        return Err(format!("HTTP {status}: {body}"));
    }
    Ok(body["data"].clone())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(data), Some(what), Some(name)) = (args.first(), args.get(1), args.get(2)) else {
        eprintln!("usage: hardcover_lists <data folder> search <series name> | list <slug>");
        std::process::exit(2);
    };
    let Some(token) = settings::hardcover_token(&settings::load(&PathBuf::from(data))) else {
        eprintln!("no Hardcover key");
        std::process::exit(1);
    };
    match what.as_str() {
        "search" => {
            let per_page: i64 = args.get(3).and_then(|n| n.parse().ok()).unwrap_or(8);
            let query = r#"query($q: String!, $n: Int!) { search(query: $q, query_type: "Series", per_page: $n, page: 1) { results } }"#;
            let data = graphql(&token, query, json!({ "q": name, "n": per_page })).unwrap_or_else(|e| {
                eprintln!("refused: {e}");
                std::process::exit(1);
            });
            for hit in data["search"]["results"]["hits"].as_array().cloned().unwrap_or_default() {
                let doc = &hit["document"];
                println!("#{} {} — {} · books {} · primary {} · readers {}", doc["id"], doc["name"], doc["author_name"], doc["books_count"], doc["primary_books_count"], doc["readers_count"]);
                println!("    slug {}", doc["slug"]);
                for title in doc["books"].as_array().cloned().unwrap_or_default() {
                    println!("    · {}", title.as_str().unwrap_or_default());
                }
            }
        }
        _ => {
            let query = r#"query($slug: String!) { series(where: {slug: {_eq: $slug}}, limit: 1) {
                id name slug books_count primary_books_count
                book_series(order_by: {position: asc}) { position details featured book { title compilation users_count release_year } }
            } }"#;
            let data = graphql(&token, query, json!({ "slug": name })).unwrap_or_else(|e| {
                eprintln!("refused: {e}");
                std::process::exit(1);
            });
            let series = &data["series"][0];
            println!("#{} {} · books {} · primary {}", series["id"], series["name"], series["books_count"], series["primary_books_count"]);
            for row in series["book_series"].as_array().cloned().unwrap_or_default() {
                let book = &row["book"];
                println!(
                    "  {:>6} | details {} | featured {} | compilation {} | readers {} | {} | {}",
                    row["position"], row["details"], row["featured"], book["compilation"], book["users_count"], book["release_year"], book["title"]
                );
            }
        }
    }
}
