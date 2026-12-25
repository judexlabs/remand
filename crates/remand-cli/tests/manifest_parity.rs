use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const BIN: &str = env!("CARGO_BIN_EXE_remand");

const EXPECTED_SUBCOMMANDS: &[&str] = &[
    "check", "lint", "fmt", "tools", "init", "ratchet", "explain", "mcp",
];

const EXPECTED_MCP_TOOLS: &[&str] = &[
    "remand_check",
    "remand_lint",
    "remand_diff_audit",
    "remand_ratchet_status",
    "remand_tools_status",
    "remand_explain_rule",
    "remand_fmt",
    "remand_fix",
];

fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    match manifest.parent().and_then(Path::parent) {
        Some(root) => root.to_path_buf(),
        None => panic!(
            "failed to resolve workspace root from {}",
            manifest.display()
        ),
    }
}

fn parse_help_subcommands(stdout: &str) -> Vec<String> {
    let mut in_commands = false;
    let mut found = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed == "Commands:" {
            in_commands = true;
            continue;
        }
        if !in_commands {
            continue;
        }
        if trimmed.is_empty() {
            break;
        }
        if !line.starts_with(' ') && !line.starts_with('\t') {
            break;
        }
        if let Some(name) = trimmed.split_whitespace().next()
            && name != "help"
        {
            found.push(name.to_owned());
        }
    }

    found
}

#[test]
fn help_lists_expected_eight_subcommands() {
    let out = match Command::new(BIN).arg("--help").output() {
        Ok(output) => output,
        Err(err) => panic!("failed to run remand --help: {err}"),
    };
    assert!(
        out.status.success(),
        "remand --help failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let stdout = String::from_utf8_lossy(&out.stdout);
    let subcommands = parse_help_subcommands(&stdout);
    let expected: Vec<String> = EXPECTED_SUBCOMMANDS
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    assert_eq!(
        subcommands, expected,
        "remand --help subcommands drifted:\n{stdout}"
    );
}

#[test]
fn mcp_tools_list_matches_expected_eight_tools() {
    let root = repo_root();
    let mut child = match Command::new(BIN)
        .args(["mcp", "--root"])
        .arg(&root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(proc) => proc,
        Err(err) => panic!("failed to spawn remand mcp: {err}"),
    };

    let request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/list",
    });
    let mut stdin = match child.stdin.take() {
        Some(pipe) => pipe,
        None => panic!("missing stdin pipe for remand mcp"),
    };
    if let Err(err) = writeln!(stdin, "{request}") {
        panic!("failed to write tools/list request: {err}");
    }
    drop(stdin);

    let output = match child.wait_with_output() {
        Ok(out) => out,
        Err(err) => panic!("failed waiting for remand mcp: {err}"),
    };
    assert!(
        output.status.success(),
        "remand mcp failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = match stdout.lines().find(|l| !l.trim().is_empty()) {
        Some(text) => text,
        None => panic!("remand mcp returned empty stdout"),
    };
    let response: Value = match serde_json::from_str(line) {
        Ok(val) => val,
        Err(err) => panic!("invalid JSON-RPC response `{line}`: {err}"),
    };
    let tools = match response
        .get("result")
        .and_then(|v| v.get("tools"))
        .and_then(Value::as_array)
    {
        Some(list) => list,
        None => panic!("missing result.tools array in `{response}`"),
    };

    let mut names = Vec::with_capacity(tools.len());
    for tool in tools {
        let name = match tool.get("name").and_then(Value::as_str) {
            Some(s) if !s.trim().is_empty() => s,
            _ => panic!("tool missing non-empty name: {tool}"),
        };
        let description = match tool.get("description").and_then(Value::as_str) {
            Some(s) if !s.trim().is_empty() => s,
            _ => panic!("tool `{name}` missing non-empty description"),
        };
        assert!(!description.trim().is_empty());
        names.push(name);
    }

    assert_eq!(names, EXPECTED_MCP_TOOLS, "MCP tool list drifted");
}

#[test]
fn catalog_rules_have_31_unique_ids_and_match_mirror() {
    let root = repo_root();
    let canonical_bytes = match std::fs::read(root.join("catalog/rules.json")) {
        Ok(bytes) => bytes,
        Err(err) => panic!("failed to read catalog/rules.json: {err}"),
    };
    let mirror_bytes = match std::fs::read(root.join("crates/remand-core/catalog/rules.json")) {
        Ok(bytes) => bytes,
        Err(err) => panic!("failed to read crates/remand-core/catalog/rules.json: {err}"),
    };
    assert_eq!(
        canonical_bytes, mirror_bytes,
        "crates/remand-core/catalog/rules.json must match catalog/rules.json"
    );

    let rules: Vec<Value> = match serde_json::from_slice(&canonical_bytes) {
        Ok(parsed) => parsed,
        Err(err) => panic!("failed to parse catalog/rules.json: {err}"),
    };
    assert_eq!(rules.len(), 31, "expected 31 rules in catalog/rules.json");

    let mut seen_ids = HashSet::with_capacity(rules.len());
    for rule in &rules {
        let id = match rule.get("id").and_then(Value::as_str) {
            Some(s) if !s.trim().is_empty() => s,
            _ => panic!("rule missing non-empty string id: {rule}"),
        };
        assert!(seen_ids.insert(id.to_owned()), "duplicate rule id `{id}`");
    }
    assert_eq!(seen_ids.len(), 31);
}
