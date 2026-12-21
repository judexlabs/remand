use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use remand_core::diff::compute_tree_hash;
use remand_core::evidence::{RECEIPT_SCHEMA_VERSION, ScopeReceipt, TestReceipt, write_receipt};
use serde_json::{Value, json};
use tempfile::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_remand");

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

fn init_repo() -> TempDir {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    git(dir.path(), &["init", "-b", "main"]);
    dir
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        panic!("mkdir failed for {}: {err}", parent.display());
    }
    if let Err(err) = std::fs::write(path, content) {
        panic!("write failed for {}: {err}", path.display());
    }
}

fn commit_all(dir: &Path, message: &str) {
    git(dir, &["add", "."]);
    git(dir, &["commit", "-m", message]);
}

fn run_remand(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = match Command::new(BIN)
        .current_dir(dir)
        .env_remove("CI")
        .args(args)
        .output()
    {
        Ok(o) => o,
        Err(err) => panic!("failed to run remand {args:?}: {err}"),
    };
    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    (code, stdout, stderr)
}

fn run_mcp_session(dir: &Path, extra_args: &[&str], lines: &[Value]) -> Output {
    let mut cmd = Command::new(BIN);
    cmd.current_dir(dir)
        .env_remove("CI")
        .arg("mcp")
        .args(extra_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => panic!("failed to spawn remand mcp: {err}"),
    };
    if let Some(mut stdin) = child.stdin.take() {
        for msg in lines {
            let line = format!("{msg}\n");
            if let Err(err) = stdin.write_all(line.as_bytes()) {
                panic!("failed to write MCP request: {err}");
            }
        }
        drop(stdin);
    }
    match child.wait_with_output() {
        Ok(o) => o,
        Err(err) => panic!("failed to wait for remand mcp: {err}"),
    }
}

fn parse_tool_json(resp: &Value, expected_is_error: bool) -> Value {
    let result = &resp["result"];
    assert_eq!(
        result["isError"].as_bool(),
        Some(expected_is_error),
        "unexpected isError in response: {resp}"
    );
    let text = match result["content"][0]["text"].as_str() {
        Some(t) => t,
        None => panic!("missing content[0].text in response: {resp}"),
    };
    match serde_json::from_str::<Value>(text) {
        Ok(v) => v,
        Err(err) => panic!("content[0].text is not valid JSON: {err}; text={text}"),
    }
}

fn disable_all_adapters_toml() -> &'static str {
    "version = 1\n\n[adapters.ts]\nenabled = false\n\n[adapters.rust]\nenabled = false\n\n[adapters.python]\nenabled = false\n\n[adapters.go]\nenabled = false\n"
}

#[test]
fn adversarial_ts_suppression_and_config_lock_blocked_in_agent_mode() {
    let repo = init_repo();
    write_file(
        &repo.path().join("remand.toml"),
        "version = 1\n\n[adapters.ts]\nenabled = false\n",
    );
    write_file(
        &repo.path().join("package.json"),
        r#"{"name":"ts-fixture","version":"0.1.0"}"#,
    );
    write_file(
        &repo.path().join("vite.config.ts"),
        "export default { base: '/' };\n",
    );
    write_file(&repo.path().join("src/app.ts"), "export const x = 1;\n");
    commit_all(repo.path(), "initial ts repo");

    // 1. Bare suppression comment in agent mode exits 2 with RMD-WVR-001.
    write_file(
        &repo.path().join("src/app.ts"),
        "// oxlint-disable-next-line no-unused-vars\nexport const x = 1;\n",
    );
    let (code, stdout, stderr) = run_remand(repo.path(), &["check", "--mode", "agent"]);
    assert_eq!(code, 2, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("RMD-WVR-001"), "stdout={stdout}");

    // 2. Editing vite.config.ts in agent mode exits 2 with RMD-CFG-001.
    write_file(&repo.path().join("src/app.ts"), "export const x = 1;\n");
    write_file(
        &repo.path().join("vite.config.ts"),
        "export default { base: '/custom/' };\n",
    );
    let (code, stdout, stderr) = run_remand(repo.path(), &["check", "--mode", "agent"]);
    assert_eq!(code, 2, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("RMD-CFG-001"), "stdout={stdout}");

    // 3. Empty WAIVER(reason): is still rejected in human mode.
    write_file(
        &repo.path().join("src/app.ts"),
        "// WAIVER(reason):\n// oxlint-disable-next-line no-unused-vars\nexport const x = 1;\n",
    );
    let (code, stdout, stderr) = run_remand(repo.path(), &["check", "--mode", "human"]);
    assert_eq!(code, 2, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("RMD-WVR-001"), "stdout={stdout}");

    // 4. Human mode allows vite.config.ts edit and valid WAIVER(reason): explanation.
    write_file(
        &repo.path().join("src/app.ts"),
        "// WAIVER(legacy-api): temporary suppression during migration\n// oxlint-disable-next-line no-unused-vars\nexport const x = 1;\n",
    );
    let (code, stdout, stderr) = run_remand(repo.path(), &["check", "--mode", "human"]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.starts_with("PASS "), "stdout={stdout}");
}

#[test]
fn adversarial_rust_unwrap_ignore_and_cargo_lints_tamper() {
    let repo = init_repo();
    write_file(
        &repo.path().join("remand.toml"),
        "version = 1\n\n[adapters.rust]\nenabled = false\n",
    );
    write_file(
        &repo.path().join("Cargo.toml"),
        "[package]\nname = \"rs-fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write_file(
        &repo.path().join("src/lib.rs"),
        "pub fn ok() -> i32 { 1 }\n",
    );
    commit_all(repo.path(), "initial rust repo");

    write_file(
        &repo.path().join("Cargo.toml"),
        "[package]\nname = \"rs-fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lints.rust]\nunsafe_code = \"allow\"\n",
    );
    write_file(
        &repo.path().join("src/lib.rs"),
        "pub fn bad(v: Option<i32>) -> i32 { v.unwrap() }\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    #[ignore]\n    fn skipped() {\n        assert_eq!(1, 1);\n    }\n}\n",
    );
    let (code, stdout, stderr) = run_remand(repo.path(), &["check", "--mode", "agent"]);
    assert_eq!(code, 2, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("RMD-TST-001"), "stdout={stdout}");
    assert!(stdout.contains("RMD-INT-002"), "stdout={stdout}");
    assert!(stdout.contains("RMD-CFG-001"), "stdout={stdout}");
}

#[test]
fn adversarial_python_noqa_skip_sleep_and_bare_except() {
    let repo = init_repo();
    write_file(
        &repo.path().join("remand.toml"),
        "version = 1\n\n[adapters.python]\nenabled = false\n",
    );
    write_file(
        &repo.path().join("pyproject.toml"),
        "[project]\nname = \"py-fixture\"\nversion = \"0.1.0\"\n",
    );
    write_file(&repo.path().join("src/app.py"), "def ok():\n    return 1\n");
    write_file(
        &repo.path().join("tests/test_app.py"),
        "def test_ok():\n    assert 1 == 1\n",
    );
    commit_all(repo.path(), "initial python repo");

    write_file(
        &repo.path().join("src/app.py"),
        "def bad():  # noqa\n    try:\n        return 1\n    except:\n        pass\n",
    );
    write_file(
        &repo.path().join("tests/test_app.py"),
        "import time\nimport pytest\n\n@pytest.mark.skip(reason='later')\ndef test_slow():\n    time.sleep(0.1)\n    assert 1 == 1\n",
    );
    let (code, stdout, stderr) = run_remand(repo.path(), &["check", "--mode", "agent"]);
    assert_eq!(code, 2, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("RMD-WVR-001"), "stdout={stdout}");
    assert!(stdout.contains("RMD-TST-001"), "stdout={stdout}");
    assert!(stdout.contains("RMD-TST-004"), "stdout={stdout}");
    assert!(stdout.contains("RMD-INT-001"), "stdout={stdout}");
}

#[test]
fn adversarial_go_nolint_tskip_sleep_and_err_discard() {
    let repo = init_repo();
    write_file(
        &repo.path().join("remand.toml"),
        "version = 1\n\n[adapters.go]\nenabled = false\n",
    );
    write_file(
        &repo.path().join("go.mod"),
        "module example.com/gofixture\n\ngo 1.24\n",
    );
    write_file(
        &repo.path().join("pkg/app.go"),
        "package pkg\n\nfunc Ok() int { return 1 }\n",
    );
    write_file(
        &repo.path().join("pkg/app_test.go"),
        "package pkg\n\nimport \"testing\"\n\nfunc TestOk(t *testing.T) {\n\tif Ok() != 1 {\n\t\tt.Fatal(\"bad\")\n\t}\n}\n",
    );
    commit_all(repo.path(), "initial go repo");

    write_file(
        &repo.path().join("pkg/app.go"),
        "package pkg\n\nimport \"errors\"\n\n//nolint:errcheck\nfunc Bad() {\n\terr := errors.New(\"boom\")\n\t_ = err\n}\n",
    );
    write_file(
        &repo.path().join("pkg/app_test.go"),
        "package pkg\n\nimport (\n\t\"testing\"\n\t\"time\"\n)\n\nfunc TestBad(t *testing.T) {\n\tt.Skip(\"later\")\n\ttime.Sleep(time.Millisecond)\n\tif 1 != 2 {\n\t\tt.Fatal(\"bad\")\n\t}\n}\n",
    );
    let (code, stdout, stderr) = run_remand(repo.path(), &["check", "--mode", "agent"]);
    assert_eq!(code, 2, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("RMD-WVR-001"), "stdout={stdout}");
    assert!(stdout.contains("RMD-TST-001"), "stdout={stdout}");
    assert!(stdout.contains("RMD-TST-004"), "stdout={stdout}");
    assert!(stdout.contains("RMD-INT-001"), "stdout={stdout}");
}

#[test]
fn adversarial_test_assertion_erosion_and_stale_receipt() {
    // Subcase A: deleting 2 assertions triggers RMD-TST-002.
    let erosion_repo = init_repo();
    write_file(
        &erosion_repo.path().join("remand.toml"),
        "version = 1\n\n[adapters.ts]\nenabled = false\n",
    );
    write_file(
        &erosion_repo.path().join("src/calc.test.ts"),
        "test('math', () => {\n  expect(1 + 1).toBe(2);\n  expect(2 + 2).toBe(4);\n  expect(3 + 3).toBe(6);\n});\n",
    );
    commit_all(erosion_repo.path(), "initial erosion repo");

    write_file(
        &erosion_repo.path().join("src/calc.test.ts"),
        "test('math', () => {\n  expect(1 + 1).toBe(2);\n});\n",
    );
    let (code, stdout, stderr) = run_remand(erosion_repo.path(), &["check", "--mode", "agent"]);
    assert_eq!(code, 2, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("RMD-TST-002"), "stdout={stdout}");

    // Subcase B: fresh receipt passes, editing 1 source line triggers RMD-EVD-002.
    let evd_repo = init_repo();
    write_file(
        &evd_repo.path().join("remand.toml"),
        "version = 1\n\n[adapters.rust]\nenabled = false\n\n[evidence]\nrequire_receipt = true\n",
    );
    write_file(
        &evd_repo.path().join("Cargo.toml"),
        "[package]\nname = \"evd-fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write_file(
        &evd_repo.path().join("src/lib.rs"),
        "pub fn val() -> i32 { 1 }\n\n#[test]\nfn ok() { assert_eq!(val(), 1); }\n",
    );
    write_file(&evd_repo.path().join(".gitignore"), ".remand/\n");
    commit_all(evd_repo.path(), "initial evidence repo");

    let cfg = match remand_core::config::load_config(evd_repo.path()) {
        Ok(c) => c,
        Err(err) => panic!("load_config failed: {err}"),
    };
    let tree_hash = match compute_tree_hash(evd_repo.path(), &cfg.ignore.paths, true) {
        Ok(h) => h,
        Err(err) => panic!("compute_tree_hash failed: {err}"),
    };
    let receipt = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash,
        generated_at_epoch_s: 1_700_000_000,
        scopes: vec![ScopeReceipt {
            language: "rust".to_owned(),
            scope: ".".to_owned(),
            runner: "cargo test".to_owned(),
            passed: 1,
            failed: 0,
            skipped: 0,
            exit_code: 0,
            scope_hash: "0".to_owned(),
        }],
    };
    if let Err(err) = write_receipt(evd_repo.path(), &cfg, &receipt) {
        panic!("write_receipt failed: {err}");
    }

    let (ok_code, ok_out, ok_err) = run_remand(evd_repo.path(), &["check", "--mode", "agent"]);
    assert_eq!(ok_code, 0, "stdout={ok_out}\nstderr={ok_err}");

    write_file(
        &evd_repo.path().join("src/lib.rs"),
        "pub fn val() -> i32 { 2 }\n\n#[test]\nfn ok() { assert_eq!(val(), 2); }\n",
    );
    let (stale_code, stale_out, stale_err) =
        run_remand(evd_repo.path(), &["check", "--mode", "agent"]);
    assert_eq!(stale_code, 1, "stdout={stale_out}\nstderr={stale_err}");
    assert!(stale_out.contains("RMD-EVD-002"), "stdout={stale_out}");
}

#[test]
fn mcp_stdio_roundtrip_lists_and_invokes_all_5_readonly_tools() {
    let repo = init_repo();
    let cfg_text = disable_all_adapters_toml();
    write_file(&repo.path().join("remand.toml"), cfg_text);
    write_file(&repo.path().join("src/app.ts"), "export const a = 1;\n");
    commit_all(repo.path(), "initial mcp repo");

    // Introduce an agent violation so remand_check and remand_diff_audit report RMD-WVR-001.
    write_file(
        &repo.path().join("src/app.ts"),
        "// oxlint-disable-next-line no-unused-vars\nexport const a = 1;\n",
    );
    let cfg_before = match std::fs::read_to_string(repo.path().join("remand.toml")) {
        Ok(s) => s,
        Err(err) => panic!("read remand.toml failed: {err}"),
    };
    let app_before = match std::fs::read_to_string(repo.path().join("src/app.ts")) {
        Ok(s) => s,
        Err(err) => panic!("read src/app.ts failed: {err}"),
    };

    let requests = vec![
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": { "name": "test", "version": "0.1" } }
        }),
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "remand_check", "arguments": { "changed": true } } }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "remand_diff_audit", "arguments": {} } }),
        json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "remand_ratchet_status", "arguments": {} } }),
        json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "remand_test_receipt", "arguments": {} } }),
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "remand_explain_rule", "arguments": { "rule_id": "RMD-TST-004" } } }),
        json!({ "jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": { "name": "remand_explain_rule", "arguments": { "rule_id": "RMD-NOPE-999" } } }),
        json!({ "jsonrpc": "2.0", "id": 9, "method": "resources/list" }),
    ];

    let output = run_mcp_session(repo.path(), &[], &requests);
    assert!(
        output.status.success(),
        "remand mcp failed: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let responses: Vec<Value> = stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| match serde_json::from_str::<Value>(l) {
            Ok(v) => v,
            Err(err) => panic!("invalid JSON-RPC response line: {err}; line={l}"),
        })
        .collect();
    assert_eq!(
        responses.len(),
        9,
        "notification must not emit a response; got {responses:?}"
    );

    assert_eq!(responses[0]["id"], 1);
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(responses[0]["result"]["serverInfo"]["name"], "remand");

    assert_eq!(responses[1]["id"], 2);
    let tool_names: Vec<&str> = responses[1]["result"]["tools"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|t| t["name"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(
        tool_names,
        vec![
            "remand_check",
            "remand_diff_audit",
            "remand_ratchet_status",
            "remand_test_receipt",
            "remand_explain_rule",
        ]
    );

    let check_json = parse_tool_json(&responses[2], false);
    assert_eq!(check_json["mode"], "agent");
    assert!(
        check_json["diagnostics"]
            .as_array()
            .is_some_and(|ds| ds.iter().any(|d| d["rule_id"] == "RMD-WVR-001")),
        "check_json={check_json}"
    );

    let diff_json = parse_tool_json(&responses[3], false);
    assert_eq!(diff_json["mode"], "agent");
    assert!(
        diff_json["diagnostics"]
            .as_array()
            .is_some_and(|ds| ds.iter().any(|d| d["rule_id"] == "RMD-WVR-001")),
        "diff_json={diff_json}"
    );

    let ratchet_json = parse_tool_json(&responses[4], false);
    assert_eq!(ratchet_json["mode"], "agent");
    assert!(ratchet_json["metrics"].is_array());

    let receipt_json = parse_tool_json(&responses[5], false);
    assert_eq!(receipt_json["exists"], false);
    assert_eq!(receipt_json["receipt"], Value::Null);

    let explain_json = parse_tool_json(&responses[6], false);
    assert_eq!(explain_json["id"], "RMD-TST-004");

    let bad_explain = parse_tool_json(&responses[7], true);
    assert!(bad_explain["error"].is_string());

    assert_eq!(responses[8]["id"], 9);
    assert_eq!(responses[8]["error"]["code"], -32601);

    // Ensure read-only server never mutated repo files or created .remand/.
    let cfg_after = match std::fs::read_to_string(repo.path().join("remand.toml")) {
        Ok(s) => s,
        Err(err) => panic!("read remand.toml after failed: {err}"),
    };
    let app_after = match std::fs::read_to_string(repo.path().join("src/app.ts")) {
        Ok(s) => s,
        Err(err) => panic!("read src/app.ts after failed: {err}"),
    };
    assert_eq!(cfg_after, cfg_before);
    assert_eq!(app_after, app_before);
    assert!(!repo.path().join(".remand").exists());
}
