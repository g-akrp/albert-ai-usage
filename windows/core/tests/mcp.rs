use ai_usage_core::{
    card_model::Run,
    mcp::{serve, McpServer},
    report::{Meter, Report, Window},
    snapshot::{UsageSnapshot, MISSING_MESSAGE},
};
use serde_json::Value;
use std::io::Cursor;

fn make_run(id: &str, name: &str, used: f64) -> Run {
    Run {
        id: id.into(),
        config_id: id.into(),
        name: name.into(),
        label: id.chars().take(3).collect::<String>().to_uppercase(),
        color: [140, 140, 140],
        account: None,
        stale_error: None,
        result: Some(Ok(Report {
            plan: None,
            available: None,
            access: None,
            meters: vec![Meter {
                id: "plan".into(),
                label: "Plan".into(),
                windows: vec![Window {
                    id: "s".into(),
                    label: Some("Session".into()),
                    used: Some(used),
                    resets_at: None,
                    duration: None,
                    count: None,
                }],
            }],
        })),
    }
}

#[test]
fn mcp_initialize_and_tools_list() {
    let mut server = McpServer::new("1.18.0", || Ok(Vec::new()), || 1_700_000_000);

    let init_reply = server
        .reply(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#)
        .unwrap();
    let init_obj: Value = serde_json::from_str(&init_reply).unwrap();
    assert_eq!(init_obj["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(init_obj["result"]["serverInfo"]["name"], "aiusage");
    assert_eq!(init_obj["result"]["serverInfo"]["version"], "1.18.0");
    assert_eq!(init_obj["id"], 1);

    let list_reply = server
        .reply(r#"{"jsonrpc":"2.0","id":"req-2","method":"tools/list"}"#)
        .unwrap();
    let list_obj: Value = serde_json::from_str(&list_reply).unwrap();
    assert_eq!(list_obj["result"]["tools"][0]["name"], "usage");
    assert_eq!(list_obj["id"], "req-2");
}

#[test]
fn mcp_tools_call_usage_returns_sorted_view_with_age_and_stale() {
    let now = 1_700_000_000;
    let snap = UsageSnapshot::from_runs(
        &[make_run("low", "Low", 80.0), make_run("high", "High", 10.0)],
        now,
        60,
    );
    let data = snap.encode();
    let mut server = McpServer::new("1.18.0", move || Ok(data.clone()), move || now + 15);

    let reply = server
        .reply(r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"usage"}}"#)
        .unwrap();
    let obj: Value = serde_json::from_str(&reply).unwrap();
    let text = obj["result"]["content"][0]["text"].as_str().unwrap();
    let payload: Value = serde_json::from_str(text).unwrap();
    let providers = payload["providers"].as_array().unwrap();
    assert_eq!(providers.len(), 2);
    assert_eq!(providers[0]["id"], "high");
    assert_eq!(providers[0]["remainingPercent"], 90.0);
    assert_eq!(payload["ageSeconds"], 15);
    assert_eq!(payload["stale"], false);
}

#[test]
fn mcp_missing_and_corrupt_snapshot_return_tool_errors() {
    let mut missing = McpServer::new(
        "1.18.0",
        || Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
        || 1_700_000_000,
    );
    let miss_reply = missing
        .reply(r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"usage"}}"#)
        .unwrap();
    let miss_obj: Value = serde_json::from_str(&miss_reply).unwrap();
    assert_eq!(miss_obj["result"]["isError"], true);
    assert_eq!(miss_obj["result"]["content"][0]["text"], MISSING_MESSAGE);

    let mut corrupt = McpServer::new("1.18.0", || Ok(b"{".to_vec()), || 1_700_000_000);
    let bad_reply = corrupt
        .reply(r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"usage"}}"#)
        .unwrap();
    let bad_obj: Value = serde_json::from_str(&bad_reply).unwrap();
    assert_eq!(bad_obj["result"]["isError"], true);
}

#[test]
fn mcp_notifications_blank_lines_and_protocol_errors() {
    let mut server = McpServer::new("1.18.0", || Ok(Vec::new()), || 1_700_000_000);

    assert!(server
        .reply(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
        .is_none());
    assert!(server.reply("   \n").is_none());

    let parse_err: Value = serde_json::from_str(&server.reply("{bad").unwrap()).unwrap();
    assert_eq!(parse_err["error"]["code"], -32700);
    assert_eq!(parse_err["id"], Value::Null);

    let invalid_req: Value = serde_json::from_str(&server.reply("[]").unwrap()).unwrap();
    assert_eq!(invalid_req["error"]["code"], -32600);
    assert_eq!(invalid_req["id"], Value::Null);

    let unknown_method: Value = serde_json::from_str(
        &server
            .reply(r#"{"jsonrpc":"2.0","id":"u1","method":"bogus/method"}"#)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(unknown_method["error"]["code"], -32601);
    assert_eq!(unknown_method["id"], "u1");

    let unknown_tool: Value = serde_json::from_str(
        &server
            .reply(r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"other"}}"#)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(unknown_tool["error"]["code"], -32602);
    assert_eq!(unknown_tool["id"], 6);
}

#[test]
fn mcp_stdio_framing_processes_multiple_lines() {
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n",
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
        "\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n"
    );
    let mut out = Vec::new();
    serve(
        Cursor::new(input.as_bytes()),
        &mut out,
        "1.18.0",
        || Ok(Vec::new()),
        || 1_700_000_000,
    )
    .unwrap();
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    let first: Value = serde_json::from_str(lines[0]).unwrap();
    let second: Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(first["id"], 1);
    assert_eq!(second["id"], 2);
}
