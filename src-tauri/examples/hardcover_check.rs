//! Signs in to the real Hardcover, once, to check the whole path: the consent page in the
//! browser, the return to the local address, the exchange, a catalogue request with the access
//! token, its renewal, and signing out. Nothing is saved: the connection lives in memory and is
//! revoked at the end. No token is printed, only what it looks like.
//!
//!   cargo run --example hardcover_check -- <client id>
//!
//! (or the ARMARIUS_HARDCOVER_CLIENT_ID variable). Someone has to approve in the browser.

use armarius_lib::hardcover_auth::{self, Endpoints, Page, TokenError};
use armarius_lib::releases;
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// What a token looks like, without showing it.
fn shape(token: &str) -> String {
    format!("{}… ({} characters)", token.chars().take(6).collect::<String>(), token.chars().count())
}

fn graphql(token: &str, query: &str) -> Result<Value, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(30))).build().into();
    let mut response = agent
        .post("https://api.hardcover.app/v1/graphql")
        .header("User-Agent", releases::http::USER_AGENT)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(json!({ "query": query }))
        .map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if status != 200 || body.get("errors").is_some() || body.get("error").is_some() {
        return Err(format!("HTTP {status}: {body}"));
    }
    Ok(body["data"].clone())
}

fn main() {
    let Some(client) = std::env::args().nth(1).or_else(hardcover_auth::client_id) else {
        eprintln!("usage: hardcover_check <client id>");
        std::process::exit(2);
    };
    let endpoints = Endpoints::hardcover();
    println!("scopes asked: {}", hardcover_auth::SCOPE);

    let pending = hardcover_auth::begin(&endpoints, &client).expect("local address");
    println!("consent page: {}", pending.url);
    println!("browser opened: {:?}", tauri_plugin_opener::open_url(&pending.url, None::<&str>).map_err(|e| e.to_string()));
    println!("waiting for the approval in the browser (ten minutes at most)…");
    let page = Page { done: "Vous êtes connecté. Vous pouvez fermer cet onglet et revenir à Armarius.", failed: "La connexion n’a pas abouti. Revenez à Armarius et réessayez." };
    let session = match hardcover_auth::finish(&endpoints, &client, pending, &AtomicBool::new(false), Duration::from_secs(600), &page, now()) {
        Ok(Some(session)) => session,
        other => {
            println!("SIGN-IN FAILED: {other:?}");
            std::process::exit(1);
        }
    };
    println!(
        "signed in: access token {}, refresh token {}, good for {} s",
        shape(&session.access_token),
        session.refresh_token.as_deref().map(shape).unwrap_or_else(|| "NONE".into()),
        session.expires_at.saturating_sub(now())
    );

    println!("who: {:?}", releases::hardcover_username(&session.access_token).map_err(|e| e.to_string()));
    // what "Missing books" needs: the search, then a direct lookup
    let search = graphql(&session.access_token, r#"query { search(query: "Discworld", query_type: "Series", per_page: 1, page: 1) { results } }"#);
    println!("catalogue search: {}", search.map(|d| format!("ok, {} hit(s)", d["search"]["results"]["hits"].as_array().map(Vec::len).unwrap_or(0))).unwrap_or_else(|e| format!("REFUSED — {e}")));
    let lookup = graphql(&session.access_token, r#"query { series(limit: 1, where: {name: {_eq: "Discworld"}}) { id name books_count } }"#);
    println!("catalogue lookup: {}", lookup.map(|d| format!("ok, {}", d["series"])).unwrap_or_else(|e| format!("REFUSED — {e}")));

    // the renewal Armarius does by itself before the access token runs out
    let renewed = match hardcover_auth::renew(&endpoints, &client, &session, now()) {
        Ok(renewed) => {
            println!(
                "renewed: new access token {}, refresh token {}, good for {} s",
                renewed.access_token != session.access_token,
                if renewed.refresh_token != session.refresh_token { "replaced" } else { "kept" },
                renewed.expires_at.saturating_sub(now())
            );
            println!("renewed token accepted: {:?}", releases::check_key(&renewed.access_token).map_err(|e| e.to_string()));
            renewed
        }
        Err(error) => {
            println!("RENEWAL FAILED: {error:?}");
            session.clone()
        }
    };

    // signing out: Hardcover is told, and takes nothing of this connection afterwards
    // what Hardcover answers to each revocation, to tell a refused request from one it accepted
    for (token, hint) in [(renewed.refresh_token.as_deref().unwrap_or_default(), "refresh_token"), (renewed.access_token.as_str(), "access_token")] {
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(30))).build().into();
        let answer = agent.post(&endpoints.revoke).header("User-Agent", releases::http::USER_AGENT).send_form([("token", token), ("token_type_hint", hint), ("client_id", client.as_str())]);
        println!(
            "revoking the {hint}: {}",
            answer.map(|mut r| format!("HTTP {} {}", r.status().as_u16(), r.body_mut().read_to_string().unwrap_or_default().chars().take(200).collect::<String>())).unwrap_or_else(|e| e.to_string())
        );
    }
    hardcover_auth::revoke(&endpoints, &client, &renewed);
    println!("after signing out, access token refused: {}", releases::check_key(&renewed.access_token).is_err());
    for wait in [20, 60] {
        std::thread::sleep(Duration::from_secs(wait));
        println!("{wait} more seconds later, access token refused: {}", releases::check_key(&renewed.access_token).is_err());
    }
    println!("after signing out, renewal refused: {}", matches!(hardcover_auth::renew(&endpoints, &client, &renewed, now()), Err(TokenError::Refused(_))));
}
