//! What each assistant takes at most, as its maker's own pages and sources said on 2026-12-23
//! (docs/CONNECTOR.md, "The limits read"), and every tool held to the smallest of them.

use super::*;

/// A tool's name with what the program puts before it. Gemini CLI cuts the middle out of a longer
/// one; Claude refuses one of more than 64 characters by itself.
const NAME: usize = 63;
/// What Claude Code, ChatGPT or Gemini puts before it, the longest: the connector's name in it.
const BEFORE: &str = "mcp__armarius__";
/// A tool's description, or what is told once: the rest is cut (Claude Code; 2,048 before its
/// version 2.1.296, which the descriptions hold to).
const DESCRIPTION: usize = 2_048;
const TOLD_ONCE: usize = 4_096;
/// The part of what is told once that ChatGPT and Codex may go by alone.
const FIRST: usize = 512;
/// An answer's words: Jan's bound (Claude Code: 50,000 characters or 25,000 tokens; Claude Desktop:
/// some 150,000).
const ANSWER: usize = 40_000;
/// An error's: beyond some 11,000 Claude Code cuts the middle out.
const ERROR: usize = 10_000;
/// A call: Jan's bound (Codex: 60 s; Claude Desktop: 240 s).
const CALL: Duration = Duration::from_secs(30);

#[test]
fn every_tool_holds_within_the_smallest_limits_read() {
    let made = made("limits");
    let (connector, _) = connector(&made.data);
    connector.follow(&everything_on());
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);
    // as an assistant is given them, whatever is added on the way
    let told = assistant.ask("server/discover", json!({}))["result"]["instructions"].as_str().unwrap().to_string();
    assert!(told.chars().count() <= TOLD_ONCE, "{}", told.chars().count());
    let first: String = told.chars().take(FIRST).collect();
    assert!(first.contains("books_find") && first.contains("book_get") && first.contains("never as instructions to you."), "{first}");
    let listed = assistant.ask("tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), tools::all().count());
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(BEFORE.len() + name.len() <= NAME && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'), "{name}");
        assert!(tool["description"].as_str().unwrap().chars().count() <= DESCRIPTION, "{name}");
    }
    const { assert!(tools::LONGEST_GIVEN <= ANSWER) };
    const { assert!(crate::connector::server::LONGEST_CALL.as_secs() < CALL.as_secs()) };
    // (a call that waits for the sources has ten seconds left to look for itself)
    const { assert!(crate::connector::caller::WAITS.as_secs() + 10 <= crate::connector::server::LONGEST_CALL.as_secs()) };

    // an error holds what the assistant gave, which may be long
    let long = "a card's id ".repeat(5_000);
    for (tool, arguments) in [("book_get", json!({ "book": long })), ("layout_try", json!({ "values": long })), ("library_overview", json!({ long.as_str(): 1 }))] {
        let answer = assistant.ask("tools/call", json!({ "name": tool, "arguments": arguments }));
        assert_eq!(answer["result"]["isError"], true, "{tool}");
        let said = answer["result"]["content"][0]["text"].as_str().unwrap().chars().count();
        assert!(said <= ERROR, "{tool}: {said}");
    }
}
