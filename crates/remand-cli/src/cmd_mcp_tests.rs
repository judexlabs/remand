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
    if let Err(err) = std::fs::write(
        dir.path().join("remand.toml"),
        "version = 1\n\n[evidence]\nrequire_receipt = true\n",
    ) {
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

    // INVARIANT: remand_diff_audit omits evidence and ratchet checks even when require_receipt = true.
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
    assert_eq!(diff_json["evidence_summary"], Value::Null);
    assert_eq!(diff_json["ratchet_summary"], Value::Null);

    assert_eq!(responses[8]["result"]["isError"], true);
}

#[test]
fn mcp_test_receipt_reports_missing_fresh_stale_and_corrupt() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    git(dir.path(), &["init", "-b", "main"]);
    if let Err(err) = std::fs::write(dir.path().join("lib.rs"), "pub fn a() -> i32 { 1 }\n") {
        panic!("write lib.rs failed: {err}");
    }
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "init"]);

    let call = format!(
        "{}\n",
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "remand_test_receipt", "arguments": {} } })
    );
    let read_payload = |root: &Path| -> Value {
        let out = run_lines(root, &call);
        assert_eq!(out[0]["result"]["isError"], false);
        let text = match out[0]["result"]["content"][0]["text"].as_str() {
            Some(t) => t,
            None => panic!("missing text"),
        };
        match serde_json::from_str::<Value>(text) {
            Ok(v) => v,
            Err(err) => panic!("invalid json: {err}"),
        }
    };

    let missing = read_payload(dir.path());
    assert_eq!(missing["exists"], false);
    assert_eq!(missing["fresh"], Value::Null);

    let cfg = remand_core::config::RemandConfig::default();
    let hash = match remand_core::diff::compute_tree_hash(dir.path(), &cfg.ignore.paths, true) {
        Ok(h) => h,
        Err(err) => panic!("tree hash failed: {err}"),
    };
    let receipt = remand_core::evidence::TestReceipt {
        schema_version: remand_core::evidence::RECEIPT_SCHEMA_VERSION,
        tree_hash: hash,
        generated_at_epoch_s: 1_700_000_000,
        scopes: vec![],
    };
    if let Err(err) = remand_core::evidence::write_receipt(dir.path(), &cfg, &receipt) {
        panic!("write_receipt failed: {err}");
    }
    let fresh = read_payload(dir.path());
    assert_eq!(fresh["exists"], true);
    assert_eq!(fresh["fresh"], true);

    if let Err(err) = std::fs::write(dir.path().join("lib.rs"), "pub fn a() -> i32 { 2 }\n") {
        panic!("edit lib.rs failed: {err}");
    }
    let stale = read_payload(dir.path());
    assert_eq!(stale["exists"], true);
    assert_eq!(stale["fresh"], false);

    if let Err(err) = std::fs::write(dir.path().join(".remand/receipt.json"), "{corrupt") {
        panic!("write corrupt receipt failed: {err}");
    }
    let corrupt = read_payload(dir.path());
    assert_eq!(corrupt["exists"], true);
    assert_eq!(corrupt["fresh"], false);
    assert!(corrupt["error"].is_string());
}
