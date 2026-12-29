//! What opens Armarius, and what the relay answers before: the relay started as a program, on a
//! data folder of the tests' own.

use super::*;

impl Relay {
    fn say(&mut self, line: &str) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{line}").unwrap();
    }
}

/// The words are the server's own: what an assistant may say before it calls a tool is said to an
/// Armarius that is open, by its door, and to a relay with none open; the lines answered are the same.
#[test]
fn asleep_the_relay_says_what_armarius_says() {
    let (open, closed) = (made("words-open"), made("words-closed"));
    let (connector, _) = connector(&open.data);
    connector.follow(&everything_on());
    settings_say(&closed.data, everything_on());
    let ask = |id: u64, method: &str| request(Revision::Of2025, id, method, json!({}));
    let hello = |version: &str| {
        let mut hello = hello();
        hello["protocolVersion"] = version.into();
        request(Revision::Of2025, 1, "initialize", hello)
    };
    let initialized = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    // (each request, and what is said without an answer before it)
    let mut talks: Vec<Vec<Value>> = REVISIONS.iter().map(|version| vec![hello(version), initialized.clone(), ask(2, "tools/list"), ask(3, "ping")]).collect();
    talks.push(vec![hello("2199-01-01"), hello("2025-11-25"), json!([ask(4, "ping")]), json!({ "id": 5, "hello": true })]);
    talks.push(vec![ask(1, "tools/list"), ask(2, "ping"), json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "library_overview" } })]);
    talks.push(["resources/list", "resources/templates/list", "prompts/list", "completion/complete", "logging/setLevel", "of/tomorrow"].iter().fold(
        vec![hello("2025-11-25"), initialized.clone()],
        |mut talk, method| {
            talk.push(ask(talk.len() as u64, method));
            talk
        },
    ));
    talks.push(["server/discover", "tools/list", "ping", "prompts/list", "subscriptions/listen"].iter().zip(1..).map(|(method, id)| request(Revision::Of2026, id, method, json!({}))).collect());
    for talk in talks {
        let runtime = runtime();
        let (read, mut write) = tokio::io::split(runtime.block_on(knock(&Name::of(&open.data))).unwrap());
        let mut lines = tokio::io::BufReader::new(read).lines();
        let mut relay = Relay::of(&closed.data);
        for message in talk {
            relay.say(&message.to_string());
            runtime.block_on(write.write_all(format!("{message}\n").as_bytes())).unwrap();
            if message == initialized {
                continue;
            }
            let line = runtime.block_on(async { tokio::time::timeout(Duration::from_secs(20), lines.next_line()).await }).expect("an answer in time").unwrap().unwrap();
            let answer: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(relay.next().unwrap(), answer, "{message}");
        }
        assert_eq!(relay.ended(), (Some(0), String::new()));
    }
    assert!(!closed.data.join("asked to start").exists(), "an Armarius was started for a word");
}

/// The answer of the relay's own to a call has the shape of a tool's refusal, in both revisions.
#[test]
fn a_call_not_answered_is_told_as_a_refusal_is() {
    let made = made("refused-shape");
    let (connector, _) = connector(&made.data);
    connector.follow(&ConnectorSettings { areas: ConnectorAreas::default(), ..everything_on() });
    for revision in BOTH {
        let names = |value: &Value| value.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        let told = Assistant::at(&made.data, revision).ask("tools/call", json!({ "name": "theme_format", "arguments": {} }))["result"].clone();
        let ours = super::super::server::not_answered("connectorNoDoor", "why", revision == Revision::Of2026);
        assert_eq!((names(&ours), names(&ours["structuredContent"]), &ours["isError"]), (names(&told), names(&told["structuredContent"]), &told["isError"]), "{told}");
        assert_eq!(serde_json::from_str::<Value>(ours["content"][0]["text"].as_str().unwrap()).unwrap(), ours["structuredContent"]);
    }
}

#[test]
fn armarius_is_opened_by_the_first_call_and_again_once_closed() {
    let made = made("opening");
    settings_say(&made.data, everything_on());
    let file = |name: &str| made.data.join(name);
    let call = |id| request(Revision::Of2025, id, "tools/call", json!({ "name": "library_overview", "arguments": {} }));
    let mut relay = Relay::of(&made.data);
    relay.ask(&request(Revision::Of2025, 1, "initialize", hello()));
    relay.say(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string());
    assert_eq!(relay.ask(&request(Revision::Of2025, 2, "tools/list", json!({})))["result"]["tools"].as_array().unwrap().len(), tools::all().count());
    std::thread::sleep(Duration::from_secs(1));
    assert!(!file("asked to start").exists());
    for round in 0..2 {
        // (its only answer: the greeting's are not given again)
        let answer = relay.ask(&call(10 + round));
        assert_eq!((&answer["id"], &answer["result"]["structuredContent"]["books"]), (&json!(10 + round), &json!(60)), "{answer}");
        assert!(file("asked to start").exists());
        // it closes: the relay stays, and starts nothing by itself
        std::fs::write(file("stop"), "").unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while presence::who(&identifier(&made.data), &made.data) != presence::Who::Nobody {
            assert!(Instant::now() < until, "it does not close");
            std::thread::sleep(Duration::from_millis(50));
        }
        ["stop", "asked to start"].iter().for_each(|name| std::fs::remove_file(file(name)).unwrap());
        assert_eq!(relay.ask(&request(Revision::Of2025, 20 + round, "ping", json!({})))["id"], 20 + round);
        std::thread::sleep(Duration::from_secs(1));
        assert!(!file("asked to start").exists());
    }
    let (code, said) = relay.ended();
    assert!(code == Some(0) && said.matches("closed the connection").count() == 2, "{code:?} {said}");
}

/// Turned off, or closed, while a call is under way: the call is told so, and not that the user
/// stopped it, whether Armarius had the time to say it or the relay does.
#[test]
fn a_call_under_way_is_told_that_armarius_closed() {
    let made = made("under-way");
    let (connector, told) = connector(&made.data);
    for revision in BOTH {
        connector.follow(&everything_on());
        told.lock().unwrap().clear();
        let mut relay = Relay::of(&made.data);
        if revision == Revision::Of2025 {
            relay.ask(&request(revision, 1, "initialize", hello()));
            relay.say(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string());
        }
        // (a window that does not answer: ten seconds)
        for id in 2..5 {
            relay.say(&request(revision, id, "tools/call", json!({ "name": "themes_list", "arguments": {} })).to_string());
        }
        // (two run at a time: they are under way once the window was asked, and the third waits its turn,
        // Armarius having read it before it answers this)
        assert_eq!(relay.ask(&request(revision, 9, "tools/list", json!({})))["id"], 9);
        let until = Instant::now() + Duration::from_secs(20);
        while told.lock().unwrap().iter().filter(|what| matches!(what, Told::Ask { .. })).count() < 2 {
            assert!(Instant::now() < until, "the window was not asked");
            std::thread::sleep(Duration::from_millis(10));
        }
        connector.follow(&ConnectorSettings::default());
        let mut ids: Vec<u64> = (2..5)
            .map(|_| {
                let answer = relay.next().unwrap();
                assert_eq!((&answer["result"]["isError"], &answer["result"]["structuredContent"]["code"]), (&json!(true), &json!("connectorClosed")), "{answer}");
                answer["id"].as_u64().unwrap()
            })
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, [2, 3, 4], "each once");
        assert_eq!(relay.ended().0, Some(0));
    }
}
