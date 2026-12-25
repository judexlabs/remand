use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use remand_adapters::tools::{ToolError, ToolId, ToolProvisioner, ToolResolution, ToolStatusEntry};
use remand_core::config::{Mode, OutputFormat, RemandConfig};
use remand_core::diagnostic::Verdict;
use serde_json::{Value, json};

use super::{McpRuntime, serve_mcp, serve_mcp_with};
use crate::cmd_check::CheckOptions;
use crate::cmd_fmt::FmtOptions;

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

fn new_tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    }
}

fn parse_response_lines(output: &[u8]) -> Vec<Value> {
    String::from_utf8_lossy(output)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| match serde_json::from_str::<Value>(l) {
            Ok(v) => v,
            Err(err) => panic!("invalid JSON response `{l}`: {err}"),
        })
        .collect()
}

fn run_lines(repo_root: &Path, input: &str) -> Vec<Value> {
    let mut output = Vec::new();
    if let Err(err) = serve_mcp(repo_root, Cursor::new(input.as_bytes()), &mut output) {
        panic!("serve_mcp failed: {err}");
    }
    parse_response_lines(&output)
}

fn parse_tool_json(response: &Value) -> Value {
    assert_eq!(
        response["result"]["isError"], false,
        "unexpected tool error: {response}"
    );
    let text = response["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("missing text in tool response: {response}"));
    serde_json::from_str::<Value>(text)
        .unwrap_or_else(|err| panic!("invalid tool JSON `{text}`: {err}"))
}

fn rpc_call(id: i64, name: &str, args: Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "tools/call",
        "params": { "name": name, "arguments": args }
    })
    .to_string()
}

fn write_file(path: &Path, content: &str) {
    if let Err(err) = std::fs::write(path, content) {
        panic!("write {} failed: {err}", path.display());
    }
}

fn read_file(path: &Path) -> String {
    match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) => panic!("read {} failed: {err}", path.display()),
    }
}

fn assert_has_props(tool: &Value, keys: &[&str]) {
    let props = &tool["inputSchema"]["properties"];
    for key in keys {
        assert!(props.get(key).is_some(), "{} missing `{key}`", tool["name"]);
    }
}

fn assert_has_diag(verdict: &Value, rule_id: &str, file: &str) {
    assert!(
        verdict["diagnostics"].as_array().is_some_and(|list| {
            list.iter()
                .any(|d| d["rule_id"] == rule_id && d["file"] == file)
        }),
        "expected {rule_id} on {file}: {verdict}"
    );
}

fn write_cache_config(dir: &Path) -> PathBuf {
    let cache_dir = dir.join("cache");
    let escaped = toml::Value::String(cache_dir.display().to_string()).to_string();
    write_file(
        &dir.join("remand.toml"),
        &format!("version = 2\n\n[tools]\ncache_dir = {escaped}\n"),
    );
    cache_dir
}

#[test]
fn mcp_lists_exact_eight_tools_with_annotations_and_schemas() {
    let dir = new_tempdir();
    let req = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }).to_string();
    let responses = run_lines(dir.path(), &format!("{req}\n"));
    assert_eq!(responses.len(), 1);
    let tools = match responses[0]["result"]["tools"].as_array() {
        Some(list) => list,
        None => panic!("missing tools array: {}", responses[0]),
    };

    let names: Vec<&str> = tools
        .iter()
        .map(|tool| match tool["name"].as_str() {
            Some(name) => name,
            None => panic!("tool missing name: {tool}"),
        })
        .collect();
    assert_eq!(
        names,
        vec![
            "remand_check",
            "remand_lint",
            "remand_diff_audit",
            "remand_ratchet_status",
            "remand_tools_status",
            "remand_explain_rule",
            "remand_fmt",
            "remand_fix",
        ]
    );

    for (idx, tool) in tools.iter().enumerate() {
        let expected_readonly = idx < 6;
        assert_eq!(
            tool["annotations"]["readOnlyHint"], expected_readonly,
            "unexpected readOnlyHint for {}",
            tool["name"]
        );
        assert_eq!(tool["annotations"]["destructiveHint"], false);
        assert_eq!(tool["annotations"]["idempotentHint"], true);
    }

    assert_has_props(&tools[0], &["offline"]);
    assert!(
        tools[0]["inputSchema"]["properties"]
            .get("require_evidence")
            .is_none()
    );
    assert_has_props(&tools[1], &["offline"]);
    assert_eq!(
        tools[4]["inputSchema"]["properties"]
            .as_object()
            .map(serde_json::Map::len),
        Some(0)
    );
    assert_has_props(&tools[6], &["changed", "offline"]);
    assert_has_props(&tools[7], &["mode", "changed", "offline"]);
}

#[test]
fn mcp_handles_protocol_errors_and_invalid_tool_arguments() {
    let dir = new_tempdir();
    git(dir.path(), &["init", "-b", "main"]);
    write_file(&dir.path().join("remand.toml"), "version = 2\n");
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "init"]);

    let input = [
        "{not json".to_owned(),
        json!({ "jsonrpc": "1.0", "id": 1, "method": "initialize" }).to_string(),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } }).to_string(),
        json!({ "jsonrpc": "2.0", "method": "notifications/unknown" }).to_string(),
        rpc_call(3, "remand_check", json!("bad")),
        rpc_call(4, "remand_check", json!({ "mode": "bogus" })),
        rpc_call(5, "remand_check", json!({ "require_evidence": true })),
        rpc_call(6, "remand_test_receipt", json!({})),
        rpc_call(7, "remand_diff_audit", json!({})),
        rpc_call(8, "remand_explain_rule", json!({ "rule_id": "" })),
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
    assert!(
        responses[5]["result"]["content"][0]["text"]
            .as_str()
            .is_some_and(|t| t.contains("require_evidence"))
    );
    assert_eq!(responses[6]["result"]["isError"], true);
    assert!(
        responses[6]["result"]["content"][0]["text"]
            .as_str()
            .is_some_and(|t| t.contains("unknown tool"))
    );

    // INVARIANT: remand_diff_audit omits ratchet checks and emits schema v2.
    let diff_json = parse_tool_json(&responses[7]);
    assert_eq!(diff_json["schema_version"], 2);
    assert_eq!(diff_json["mode"], "agent");
    assert_eq!(diff_json["issue_count"], 0);
    assert!(diff_json.get("evidence_summary").is_none());
    assert_eq!(diff_json["ratchet_summary"], Value::Null);

    assert_eq!(responses[8]["result"]["isError"], true);
}

#[test]
fn mcp_runs_check_lint_tools_status_and_fmt_offline_with_schema_v2() {
    let dir = new_tempdir();
    git(dir.path(), &["init", "-b", "main"]);
    let cache_dir = write_cache_config(dir.path());
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "init"]);

    let input = [
        rpc_call(
            1,
            "remand_check",
            json!({ "mode": "agent", "offline": true }),
        ),
        rpc_call(
            2,
            "remand_lint",
            json!({ "mode": "agent", "changed": true, "offline": true }),
        ),
        rpc_call(3, "remand_tools_status", json!({})),
        rpc_call(4, "remand_fmt", json!({ "changed": true, "offline": true })),
    ]
    .join("\n");

    let responses = run_lines(dir.path(), &format!("{input}\n"));
    assert_eq!(responses.len(), 4);

    let check_json = parse_tool_json(&responses[0]);
    assert_eq!(check_json["schema_version"], 2);
    assert!(check_json.get("evidence_summary").is_none());

    let lint_json = parse_tool_json(&responses[1]);
    assert_eq!(lint_json["schema_version"], 2);
    assert!(lint_json.get("evidence_summary").is_none());

    let tools_json = parse_tool_json(&responses[2]);
    assert_eq!(tools_json["action"], "status");
    assert_eq!(tools_json["cache_root"], cache_dir.display().to_string());
    assert!(tools_json["tools"].is_array());

    let fmt_json = parse_tool_json(&responses[3]);
    assert_eq!(fmt_json["schema_version"], 2);
    assert_eq!(fmt_json["ratchet_summary"], Value::Null);
}

#[test]
fn mcp_fix_preserves_config_lock_and_leaves_remand_toml_unmodified() {
    let dir = new_tempdir();
    git(dir.path(), &["init", "-b", "main"]);
    let base_toml =
        "version = 2\n\n[gate]\ndefault_mode = \"agent\"\nfail_on_missing_tool = true\n";
    write_file(&dir.path().join("remand.toml"), base_toml);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "init"]);

    let tampered =
        "version = 2\n\n[gate]\ndefault_mode = \"agent\"\nfail_on_missing_tool = false\n";
    write_file(&dir.path().join("remand.toml"), tampered);

    let req = rpc_call(1, "remand_fix", json!({ "mode": "agent", "offline": true }));
    let responses = run_lines(dir.path(), &format!("{req}\n"));
    let fix_json = parse_tool_json(&responses[0]);
    assert_eq!(fix_json["schema_version"], 2);
    assert_eq!(fix_json["exit_code"], 2);
    assert_has_diag(&fix_json, "RMD-CFG-001", "remand.toml");
    assert_eq!(read_file(&dir.path().join("remand.toml")), tampered);

    write_file(&dir.path().join("remand.toml"), base_toml);
    git(dir.path(), &["mv", "remand.toml", "remand.bak"]);
    let renamed_responses = run_lines(dir.path(), &format!("{req}\n"));
    let renamed_json = parse_tool_json(&renamed_responses[0]);
    assert_eq!(renamed_json["schema_version"], 2);
    assert_eq!(renamed_json["exit_code"], 2);
    assert_has_diag(&renamed_json, "RMD-CFG-001", "remand.bak");
    assert_eq!(read_file(&dir.path().join("remand.bak")), base_toml);
    assert!(!dir.path().join("remand.toml").exists());
}

struct FakeProvisioner {
    entries: Vec<ToolStatusEntry>,
}

impl ToolProvisioner for FakeProvisioner {
    fn resolve(
        &self,
        id: &ToolId,
        _config: &RemandConfig,
        _offline: bool,
    ) -> Result<ToolResolution, ToolError> {
        Err(ToolError::OfflineOrDisabled {
            tool: id.id_str(),
            detail: "fake".to_owned(),
        })
    }

    fn sync(
        &self,
        _ids: &[ToolId],
        _config: &RemandConfig,
    ) -> Result<Vec<ToolStatusEntry>, ToolError> {
        Ok(self.entries.clone())
    }

    fn status(&self, _ids: &[ToolId], _config: &RemandConfig) -> Vec<ToolStatusEntry> {
        self.entries.clone()
    }

    fn clean(&self, _config: &RemandConfig) -> Result<usize, ToolError> {
        Ok(0)
    }
}

fn empty_verdict(mode: Mode) -> Verdict {
    Verdict {
        mode,
        elapsed_ms: 1,
        tree_hash: "0".repeat(64),
        diagnostics: Vec::new(),
        ratchet_summary: None,
    }
}

#[test]
fn mcp_forwards_exact_options_for_check_lint_tools_status_fmt_and_fix() {
    let dir = new_tempdir();
    let cache_dir = write_cache_config(dir.path());

    let check_calls = Mutex::new(Vec::<CheckOptions>::new());
    let fmt_calls = Mutex::new(Vec::<FmtOptions>::new());
    let run_check = |_root: &Path, opts: &CheckOptions| {
        if let Ok(mut list) = check_calls.lock() {
            list.push(opts.clone());
        }
        Ok(empty_verdict(opts.mode.unwrap_or(Mode::Agent)))
    };
    let run_fmt = |_root: &Path, opts: &FmtOptions| {
        if let Ok(mut list) = fmt_calls.lock() {
            list.push(opts.clone());
        }
        Ok(empty_verdict(Mode::Agent))
    };
    let provisioner = FakeProvisioner {
        entries: vec![ToolStatusEntry {
            id: "ruff".to_owned(),
            provider: "binary",
            version: "0.17.8".to_owned(),
            installed: true,
            path: Some(PathBuf::from("cache/ruff")),
            detail: None,
        }],
    };
    let runtime = McpRuntime {
        run_check: &run_check,
        run_fmt: &run_fmt,
        provisioner: &provisioner,
    };

    let input = [
        rpc_call(
            1,
            "remand_check",
            json!({ "mode": "ci", "changed": true, "fast": true, "offline": true }),
        ),
        rpc_call(
            2,
            "remand_lint",
            json!({ "mode": "human", "changed": true, "offline": true }),
        ),
        rpc_call(3, "remand_tools_status", json!({})),
        rpc_call(4, "remand_fmt", json!({ "changed": true, "offline": true })),
        rpc_call(
            5,
            "remand_fix",
            json!({ "mode": "agent", "changed": true, "offline": true }),
        ),
    ]
    .join("\n");

    let mut output = Vec::new();
    if let Err(err) = serve_mcp_with(
        dir.path(),
        Cursor::new(format!("{input}\n").into_bytes()),
        &mut output,
        &runtime,
    ) {
        panic!("serve_mcp_with failed: {err}");
    }
    let responses = parse_response_lines(&output);
    assert_eq!(responses.len(), 5);
    assert_eq!(parse_tool_json(&responses[0])["schema_version"], 2);
    assert_eq!(parse_tool_json(&responses[1])["schema_version"], 2);

    let tools_json = parse_tool_json(&responses[2]);
    assert_eq!(tools_json["cache_root"], cache_dir.display().to_string());
    assert_eq!(tools_json["installed"], 1);
    assert_eq!(tools_json["missing"], 0);
    assert_eq!(tools_json["tools"][0]["id"], "ruff");

    assert_eq!(parse_tool_json(&responses[3])["schema_version"], 2);
    assert_eq!(parse_tool_json(&responses[4])["schema_version"], 2);

    let recorded_checks = match check_calls.lock() {
        Ok(guard) => guard.clone(),
        Err(err) => panic!("lock poisoned: {err}"),
    };
    assert_eq!(recorded_checks.len(), 3);
    assert_eq!(
        recorded_checks[0],
        CheckOptions {
            mode: Some(Mode::Ci),
            format: OutputFormat::Json,
            changed: true,
            fast: true,
            include_fmt: true,
            fix: false,
            offline: true,
            ..CheckOptions::default()
        }
    );
    assert_eq!(
        recorded_checks[1],
        CheckOptions {
            mode: Some(Mode::Human),
            format: OutputFormat::Json,
            changed: true,
            fast: false,
            include_fmt: false,
            fix: false,
            offline: true,
            ..CheckOptions::default()
        }
    );
    assert_eq!(
        recorded_checks[2],
        CheckOptions {
            mode: Some(Mode::Agent),
            format: OutputFormat::Json,
            changed: true,
            fast: false,
            include_fmt: true,
            fix: true,
            offline: true,
            ..CheckOptions::default()
        }
    );

    let recorded_fmts = match fmt_calls.lock() {
        Ok(guard) => guard.clone(),
        Err(err) => panic!("lock poisoned: {err}"),
    };
    assert_eq!(
        recorded_fmts,
        vec![FmtOptions {
            check: false,
            changed: true,
            staged: false,
            format: OutputFormat::Json,
            offline: true,
        }]
    );
}
