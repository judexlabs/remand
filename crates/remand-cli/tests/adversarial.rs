use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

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

fn disable_all_languages_toml() -> &'static str {
    "version = 2\n\n[languages.ts]\nenabled = false\n\n[languages.rust]\nenabled = false\n\n[languages.python]\nenabled = false\n\n[languages.go]\nenabled = false\n"
}

fn has_diag_rule(verdict: &Value, rule_id: &str) -> bool {
    verdict["diagnostics"]
        .as_array()
        .is_some_and(|ds| ds.iter().any(|d| d["rule_id"] == rule_id))
}

#[test]
fn adversarial_ts_suppression_and_config_lock_blocked_in_agent_mode() {
    let repo = init_repo();
    write_file(
        &repo.path().join("remand.toml"),
        "version = 2\n\n[languages.ts]\nenabled = false\n",
    );
    write_file(
        &repo.path().join("package.json"),
        r#"{"name":"ts-fixture","version":"0.1.0"}"#,
    );
    write_file(
        &repo.path().join("tsconfig.json"),
        r#"{"compilerOptions":{"strict":true}}"#,
    );
    write_file(&repo.path().join("src/app.ts"), "export const x = 1;\n");
    commit_all(repo.path(), "initial ts repo");

    // INVARIANT: Bare `remand check` (no --mode, no CI) defaults to agent mode.
    write_file(
        &repo.path().join("src/app.ts"),
        "// oxlint-disable-next-line no-unused-vars\nexport const x = 1;\n",
    );
    let (code, stdout, stderr) = run_remand(repo.path(), &["check"]);
    assert_eq!(code, 2, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("mode=agent"), "stdout={stdout}");
    assert!(stdout.contains("RMD-WVR-001"), "stdout={stdout}");

    write_file(&repo.path().join("src/app.ts"), "export const x = 1;\n");
    write_file(
        &repo.path().join("tsconfig.json"),
        r#"{"compilerOptions":{"strict":false}}"#,
    );
    let (code, stdout, stderr) = run_remand(repo.path(), &["check"]);
    assert_eq!(code, 2, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("mode=agent"), "stdout={stdout}");
    assert!(stdout.contains("RMD-CFG-001"), "stdout={stdout}");

    write_file(
        &repo.path().join("src/app.ts"),
        "// WAIVER(reason):\n// oxlint-disable-next-line no-unused-vars\nexport const x = 1;\n",
    );
    let (code, stdout, stderr) = run_remand(repo.path(), &["check", "--mode", "human"]);
    assert_eq!(code, 2, "stdout={stdout}\nstderr={stderr}");
    assert!(stdout.contains("RMD-WVR-001"), "stdout={stdout}");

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
        "version = 2\n\n[languages.rust]\nenabled = false\n",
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
        "version = 2\n\n[languages.python]\nenabled = false\n",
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
        "version = 2\n\n[languages.go]\nenabled = false\n",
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
fn adversarial_test_assertion_erosion_and_offline_missing_tool() {
    let erosion_repo = init_repo();
    write_file(
        &erosion_repo.path().join("remand.toml"),
        "version = 2\n\n[languages.ts]\nenabled = false\n",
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

    let offline_repo = init_repo();
    let cache_dir = init_repo();
    write_file(
        &offline_repo.path().join("remand.toml"),
        "version = 2\n\n[languages.python]\nenabled = true\n",
    );
    write_file(
        &offline_repo.path().join("pyproject.toml"),
        "[project]\nname = \"py-offline\"\nversion = \"0.1.0\"\n",
    );
    write_file(
        &offline_repo.path().join("src/app.py"),
        "def ok():\n    return 1\n",
    );
    commit_all(offline_repo.path(), "initial offline python repo");

    let out = match Command::new(BIN)
        .current_dir(offline_repo.path())
        .env_remove("CI")
        .env("REMAND_TOOLS_DIR", cache_dir.path())
        .args(["check", "--offline"])
        .output()
    {
        Ok(o) => o,
        Err(err) => panic!("failed to run remand check --offline: {err}"),
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(2),
        "stdout={stdout}\nstderr={stderr}"
    );
    assert!(stdout.contains("RMD-ENV-001"), "stdout={stdout}");
}

#[test]
fn mcp_stdio_roundtrip_lists_and_invokes_all_8_tools() {
    let repo = init_repo();
    write_file(
        &repo.path().join("remand.toml"),
        disable_all_languages_toml(),
    );
    write_file(&repo.path().join("src/app.ts"), "export const a = 1;\n");
    commit_all(repo.path(), "initial mcp repo");

    write_file(
        &repo.path().join("src/app.ts"),
        "// oxlint-disable-next-line no-unused-vars\nexport const a = 1;\n",
    );
    let cfg_before = std::fs::read_to_string(repo.path().join("remand.toml"))
        .unwrap_or_else(|e| panic!("read remand.toml failed: {e}"));
    let app_before = std::fs::read_to_string(repo.path().join("src/app.ts"))
        .unwrap_or_else(|e| panic!("read src/app.ts failed: {e}"));

    let requests = vec![
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": { "name": "test", "version": "0.1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "remand_check", "arguments": { "changed": true } } }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "remand_lint", "arguments": { "changed": true } } }),
        json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "remand_diff_audit", "arguments": {} } }),
        json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "remand_ratchet_status", "arguments": {} } }),
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "remand_tools_status", "arguments": {} } }),
        json!({ "jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": { "name": "remand_explain_rule", "arguments": { "rule_id": "RMD-TST-004" } } }),
        json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": { "name": "remand_explain_rule", "arguments": { "rule_id": "RMD-NOPE-999" } } }),
        json!({ "jsonrpc": "2.0", "id": 10, "method": "tools/call", "params": { "name": "remand_fmt", "arguments": { "changed": true, "offline": true } } }),
        json!({ "jsonrpc": "2.0", "id": 11, "method": "tools/call", "params": { "name": "remand_fix", "arguments": { "changed": true, "offline": true } } }),
        json!({ "jsonrpc": "2.0", "id": 12, "method": "resources/list" }),
    ];

    let output = run_mcp_session(repo.path(), &[], &requests);
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let responses: Vec<Value> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            serde_json::from_str::<Value>(l).unwrap_or_else(|e| panic!("invalid JSON: {e}; {l}"))
        })
        .collect();
    assert_eq!(
        responses.len(),
        12,
        "notification must not emit a response: {responses:?}"
    );

    assert_eq!(responses[0]["id"], 1);
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(responses[0]["result"]["serverInfo"]["name"], "remand");

    let tool_names: Vec<&str> = responses[1]["result"]["tools"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|t| t["name"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(
        tool_names,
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

    let check_json = parse_tool_json(&responses[2], false);
    assert_eq!(check_json["mode"], "agent");
    assert!(has_diag_rule(&check_json, "RMD-WVR-001"), "{check_json}");

    let lint_json = parse_tool_json(&responses[3], false);
    assert_eq!(lint_json["mode"], "agent");
    assert!(has_diag_rule(&lint_json, "RMD-WVR-001"), "{lint_json}");

    let diff_json = parse_tool_json(&responses[4], false);
    assert_eq!(diff_json["mode"], "agent");
    assert!(has_diag_rule(&diff_json, "RMD-WVR-001"), "{diff_json}");

    let ratchet_json = parse_tool_json(&responses[5], false);
    assert_eq!(ratchet_json["mode"], "agent");
    assert!(ratchet_json["metrics"].is_array());

    let tools_json = parse_tool_json(&responses[6], false);
    assert_eq!(tools_json["action"], "status");
    assert!(tools_json["tools"].is_array());

    assert_eq!(parse_tool_json(&responses[7], false)["id"], "RMD-TST-004");
    assert!(parse_tool_json(&responses[8], true)["error"].is_string());

    let fmt_json = parse_tool_json(&responses[9], false);
    assert_eq!(fmt_json["schema_version"], 2);
    assert_eq!(fmt_json["exit_code"], 0);

    let fix_json = parse_tool_json(&responses[10], false);
    assert_eq!(fix_json["schema_version"], 2);
    assert!(has_diag_rule(&fix_json, "RMD-WVR-001"), "{fix_json}");

    assert_eq!(responses[11]["id"], 12);
    assert_eq!(responses[11]["error"]["code"], -32601);

    // INVARIANT: Disabled-language MCP session never mutates repo files or creates .remand/.
    assert_eq!(
        std::fs::read_to_string(repo.path().join("remand.toml")).ok(),
        Some(cfg_before)
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("src/app.ts")).ok(),
        Some(app_before)
    );
    assert!(!repo.path().join(".remand").exists());
}

#[test]
fn progress_logs_stay_on_stderr_and_respect_quiet_never_and_mcp() {
    let repo = init_repo();
    write_file(
        &repo.path().join("remand.toml"),
        disable_all_languages_toml(),
    );
    write_file(&repo.path().join("src/app.ts"), "export const a = 1;\n");
    commit_all(repo.path(), "initial progress repo");

    let (code, stdout, stderr) = run_remand(repo.path(), &["check", "--format", "json"]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    let parsed: Value = match serde_json::from_str(&stdout) {
        Ok(v) => v,
        Err(err) => panic!("stdout must stay valid JSON: {err}\nstdout={stdout}"),
    };
    assert_eq!(parsed["status"], "pass");
    assert!(
        stderr.contains("[remand] -> collect git diff"),
        "expected milestone logs on stderr: {stderr}"
    );
    assert!(
        stderr.contains("[remand] ok hash workspace tree"),
        "expected tree hash milestone on stderr for JSON output: {stderr}"
    );

    let (q_code, q_stdout, q_stderr) =
        run_remand(repo.path(), &["check", "--quiet", "--format", "json"]);
    assert_eq!(q_code, 0, "stdout={q_stdout}\nstderr={q_stderr}");
    assert!(
        q_stderr.is_empty(),
        "expected empty stderr with --quiet: {q_stderr}"
    );

    let (n_code, n_stdout, n_stderr) = run_remand(repo.path(), &["check", "--progress", "never"]);
    assert_eq!(n_code, 0, "stdout={n_stdout}\nstderr={n_stderr}");
    assert!(
        n_stderr.is_empty(),
        "expected empty stderr with --progress never: {n_stderr}"
    );

    let mcp_out = run_mcp_session(
        repo.path(),
        &[],
        &[json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })],
    );
    assert!(mcp_out.status.success());
    assert!(
        mcp_out.stderr.is_empty(),
        "expected empty stderr from remand mcp: {}",
        String::from_utf8_lossy(&mcp_out.stderr)
    );
}
