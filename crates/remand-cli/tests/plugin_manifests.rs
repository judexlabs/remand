use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const EXPECTED_VERSION: &str = env!("CARGO_PKG_VERSION");
const EXPECTED_NAME: &str = "remand";
const EXPECTED_LICENSE: &str = "MIT";
const EXPECTED_REPO: &str = "https://github.com/judexlabs/remand";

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

fn read_json(path: &Path) -> Value {
    let raw = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) => panic!("failed to read {}: {err}", path.display()),
    };
    match serde_json::from_str(&raw) {
        Ok(val) => val,
        Err(err) => panic!("failed to parse JSON in {}: {err}", path.display()),
    }
}

fn assert_common_metadata(label: &str, value: &Value) {
    assert_eq!(
        value.get("name").and_then(Value::as_str),
        Some(EXPECTED_NAME),
        "{label} must have name = \"{EXPECTED_NAME}\""
    );
    assert_eq!(
        value.get("version").and_then(Value::as_str),
        Some(EXPECTED_VERSION),
        "{label} must have version = \"{EXPECTED_VERSION}\""
    );
    assert_eq!(
        value.get("license").and_then(Value::as_str),
        Some(EXPECTED_LICENSE),
        "{label} must have license = \"{EXPECTED_LICENSE}\""
    );
    assert_eq!(
        value.get("repository").and_then(Value::as_str),
        Some(EXPECTED_REPO),
        "{label} must have repository = \"{EXPECTED_REPO}\""
    );
    assert_eq!(
        value.get("homepage").and_then(Value::as_str),
        Some(EXPECTED_REPO),
        "{label} must have homepage = \"{EXPECTED_REPO}\""
    );
}

#[test]
fn plugin_and_marketplace_manifests_match_contract() {
    let root = repo_root();

    let plugin_manifests = [
        "plugins/remand/.antigravity-plugin/plugin.json",
        "plugins/remand/.claude-plugin/plugin.json",
        "plugins/remand/.codex-plugin/plugin.json",
    ];
    for rel in plugin_manifests {
        let json = read_json(&root.join(rel));
        assert_common_metadata(rel, &json);
    }

    let marketplaces = [
        ".agents/plugins/marketplace.json",
        ".claude-plugin/marketplace.json",
    ];
    for rel in marketplaces {
        let json = read_json(&root.join(rel));
        assert_common_metadata(rel, &json);
        let plugins = match json.get("plugins").and_then(Value::as_array) {
            Some(list) if !list.is_empty() => list,
            _ => panic!("{rel} must declare at least one plugin entry"),
        };
        assert_eq!(
            plugins[0].get("name").and_then(Value::as_str),
            Some(EXPECTED_NAME),
            "{rel} plugins[0].name mismatch"
        );
        assert_eq!(
            plugins[0].get("version").and_then(Value::as_str),
            Some(EXPECTED_VERSION),
            "{rel} plugins[0].version mismatch"
        );
    }

    let mcp_configs = ["plugins/remand/.mcp.json", "plugins/remand/mcp_config.json"];
    for rel in mcp_configs {
        let json = read_json(&root.join(rel));
        let server = match json
            .get("mcpServers")
            .and_then(|v| v.get(EXPECTED_NAME))
            .and_then(Value::as_object)
        {
            Some(obj) => obj,
            None => panic!("{rel} must define mcpServers.{EXPECTED_NAME}"),
        };
        assert_eq!(
            server.get("command").and_then(Value::as_str),
            Some("remand"),
            "{rel} mcp command mismatch"
        );
        let args: Vec<&str> = match server.get("args").and_then(Value::as_array) {
            Some(list) => list.iter().filter_map(Value::as_str).collect(),
            None => panic!("{rel} mcp args must be an array"),
        };
        assert_eq!(args, vec!["mcp"], "{rel} mcp args mismatch");
    }

    let rules_path = root.join("plugins/remand/rules/AGENTS.md");
    let rules_text = match std::fs::read_to_string(&rules_path) {
        Ok(content) => content,
        Err(err) => panic!("failed to read {}: {err}", rules_path.display()),
    };
    let line_count = rules_text.lines().count();
    assert!(
        line_count <= 12,
        "plugins/remand/rules/AGENTS.md must be <= 12 lines, found {line_count}"
    );
    assert!(rules_text.contains("ESCALATE_TO_HUMAN"));

    let skill_path = root.join("plugins/remand/skills/remand/SKILL.md");
    let skill_text = match std::fs::read_to_string(&skill_path) {
        Ok(content) => content,
        Err(err) => panic!("failed to read {}: {err}", skill_path.display()),
    };
    for required in [
        "remand check",
        "remand lint",
        "remand fmt",
        "remand tools",
        "remand ratchet sync",
        "remand explain",
        "ESCALATE_TO_HUMAN",
    ] {
        assert!(
            skill_text.contains(required),
            "SKILL.md must mention `{required}`"
        );
    }
    for forbidden in ["remand test", "--require-evidence", "remand_test_receipt"] {
        assert!(
            !skill_text.contains(forbidden),
            "SKILL.md must not mention removed `{forbidden}`"
        );
        assert!(
            !rules_text.contains(forbidden),
            "plugins/remand/rules/AGENTS.md must not mention removed `{forbidden}`"
        );
    }
}

#[test]
fn catalog_copy_matches_canonical_rules_json() {
    let root = repo_root();
    let canonical = match std::fs::read(root.join("catalog/rules.json")) {
        Ok(bytes) => bytes,
        Err(err) => panic!("failed to read catalog/rules.json: {err}"),
    };
    let mirror = match std::fs::read(root.join("crates/remand-core/catalog/rules.json")) {
        Ok(bytes) => bytes,
        Err(err) => panic!("failed to read crates/remand-core/catalog/rules.json: {err}"),
    };
    assert_eq!(
        canonical, mirror,
        "crates/remand-core/catalog/rules.json must be byte-identical to catalog/rules.json"
    );
}

#[test]
fn tracked_files_contain_no_local_paths_or_sibling_dependencies() {
    let root = repo_root();
    let output = match Command::new("git")
        .current_dir(&root)
        .args(["ls-files", "-z"])
        .output()
    {
        Ok(out) => out,
        Err(err) => panic!("failed to run git ls-files: {err}"),
    };
    assert!(
        output.status.success(),
        "git ls-files exited non-zero: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    // WHY: Assemble needles dynamically so this test file does not match its own scan.
    let forbidden_needles = [
        concat!("/", "Users", "/"),
        concat!("/", "home", "/"),
        concat!("file:", "..", "/"),
    ];

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut violations = Vec::new();
    for rel in stdout.split('\0').filter(|s| !s.is_empty()) {
        let full = root.join(rel);
        let Ok(bytes) = std::fs::read(&full) else {
            continue;
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        for needle in forbidden_needles {
            if text.contains(needle) {
                violations.push(format!("{rel} contains forbidden substring `{needle}`"));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "public hygiene violations detected:\n{}",
        violations.join("\n")
    );
}
