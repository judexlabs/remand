use std::io::Cursor;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

use super::serve_mcp;

fn git(dir: &Path, args: &[&str]) {
    let out = match Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Test User")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test User")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()
    {
        Ok(o) => o,
        Err(err) => panic!("failed to run git {args:?}: {err}"),
    };
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn run_lines(repo_root: &Path, input: &str) -> Vec<Value> {
    let mut output = Vec::new();
    if let Err(err) = serve_mcp(repo_root, Cursor::new(input.as_bytes()), &mut output) {
        panic!("serve_mcp failed: {err}");
    }
    let text = String::from_utf8_lossy(&output);
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| match serde_json::from_str::<Value>(l) {
            Ok(v) => v,
            Err(err) => panic!("invalid JSON response `{l}`: {err}"),
        })
        .collect()
}

#[test]
fn mcp_handles_protocol_errors_and_invalid_tool_arguments() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    git(dir.path(), &["init", "-b", "main"]);
    if let Err(err) = std::fs::write(dir.path().join("remand.toml"), "version = 2\n") {
        panic!("write remand.toml failed: {err}");
    }
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "init"]);

    let input = [
        "{not json".to_owned(),
        json!({ "jsonrpc": "1.0", "id": 1, "method": "initialize" }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } }).to_string(),
        json!({ "jsonrpc": "2.0", "method": "notifications/unknown" }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "remand_check", "arguments": "bad" } }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "remand_check", "arguments": { "mode": "bogus" } } }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "remand_check", "arguments": { "extra": true } } }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "no_such_tool", "arguments": {} } }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "remand_diff_audit", "arguments": {} } }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": { "name": "remand_explain_rule", "arguments": { "rule_id": "" } } }).to_string(),
    ]
    .join("\n");

    let responses = run_lines(dir.path(), &format!("{input}\n"));
    assert_eq!(responses.len(), 9);
    assert_eq!(responses[0]["error"]["code"], -32700);
    assert_eq!(responses[1]["error"]["code"], -32600);
    assert_eq!(responses[2]["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(responses[3]["error"]["code"], -32602);
    assert_eq!(responses[4]["result"]["isError"], true);
    assert_eq!(responses[5]["result"]["isError"], true);
    assert_eq!(responses[6]["result"]["isError"], true);

    // INVARIANT: remand_diff_audit omits ratchet checks.
    assert_eq!(responses[7]["result"]["isError"], false);
    let diff_text = match responses[7]["result"]["content"][0]["text"].as_str() {
        Some(t) => t,
        None => panic!("missing text in diff_audit response"),
    };
    let diff_json: Value = match serde_json::from_str(diff_text) {
        Ok(v) => v,
        Err(err) => panic!("invalid diff_audit json: {err}"),
    };
    assert_eq!(diff_json["mode"], "agent");
    assert_eq!(diff_json["issue_count"], 0);
    assert!(diff_json.get("evidence_summary").is_none());
    assert_eq!(diff_json["ratchet_summary"], Value::Null);

    assert_eq!(responses[8]["result"]["isError"], true);
}
