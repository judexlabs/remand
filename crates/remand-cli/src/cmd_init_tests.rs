use std::path::Path;

use crate::cli::{HarnessArg, PresetArg};

use super::run_init;

#[test]
fn init_generates_remand_toml_gitignore_and_merges_claude_hooks_idempotently() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = dir.path();
    if let Err(err) = std::fs::write(root.join(".gitignore"), "target/\n") {
        panic!("write .gitignore failed: {err}");
    }
    if let Err(err) = std::fs::create_dir_all(root.join(".claude")) {
        panic!("mkdir .claude failed: {err}");
    }
    let existing_settings = serde_json::json!({
        "permissions": { "allow": ["Bash(ls:*)"] },
        "hooks": {
            "PreToolUse": [
                {
                    "matcher": "Bash",
                    "hooks": [{ "type": "command", "command": "echo existing" }]
                }
            ]
        }
    });
    let settings_text = match serde_json::to_string_pretty(&existing_settings) {
        Ok(s) => s,
        Err(err) => panic!("serialize existing settings failed: {err}"),
    };
    if let Err(err) = std::fs::write(root.join(".claude/settings.json"), settings_text) {
        panic!("write settings.json failed: {err}");
    }

    let harnesses = [
        HarnessArg::Claude,
        HarnessArg::Cursor,
        HarnessArg::Codex,
        HarnessArg::Antigravity,
        HarnessArg::Git,
    ];
    if let Err(err) = run_init(root, &harnesses, PresetArg::Standard, false) {
        panic!("first init failed: {err}");
    }
    let first_toml = match std::fs::read_to_string(root.join("remand.toml")) {
        Ok(s) => s,
        Err(err) => panic!("read remand.toml failed: {err}"),
    };
    assert!(first_toml.contains("version = 2"));
    assert!(first_toml.contains("default_mode = \"agent\""));
    assert!(first_toml.contains("[tools]"));
    assert!(first_toml.contains("[languages.ts]"));
    assert!(remand_core::config::parse_config(&first_toml, Path::new("remand.toml")).is_ok());

    if let Err(err) = run_init(root, &harnesses, PresetArg::Strict, false) {
        panic!("second init failed: {err}");
    }
    let second_toml = match std::fs::read_to_string(root.join("remand.toml")) {
        Ok(s) => s,
        Err(err) => panic!("read remand.toml failed: {err}"),
    };
    assert_eq!(
        first_toml, second_toml,
        "existing remand.toml must not be overwritten"
    );

    let gitignore = match std::fs::read_to_string(root.join(".gitignore")) {
        Ok(s) => s,
        Err(err) => panic!("read .gitignore failed: {err}"),
    };
    assert_eq!(
        gitignore.lines().filter(|l| l.trim() == ".remand/").count(),
        1
    );

    let settings_raw = match std::fs::read_to_string(root.join(".claude/settings.json")) {
        Ok(s) => s,
        Err(err) => panic!("read settings.json failed: {err}"),
    };
    let settings: serde_json::Value = match serde_json::from_str(&settings_raw) {
        Ok(v) => v,
        Err(err) => panic!("parse settings.json failed: {err}"),
    };
    assert_eq!(settings["permissions"]["allow"][0], "Bash(ls:*)");
    let pre = settings["hooks"]["PreToolUse"].as_array();
    let post = settings["hooks"]["PostToolUse"].as_array();
    let stop = settings["hooks"]["Stop"].as_array();
    assert_eq!(
        pre.map(Vec::len),
        Some(1),
        "existing PreToolUse hook preserved without adding remand PreToolUse hook"
    );
    assert_eq!(post.map(Vec::len), Some(1));
    assert_eq!(stop.map(Vec::len), Some(1));
    assert!(settings_raw.contains("echo existing"));
    assert!(settings_raw.contains("remand check --changed --fast --mode agent"));
    assert!(settings_raw.contains("\"remand check --mode agent\""));
    assert!(!settings_raw.contains("--require-evidence"));

    let hook_sh = match std::fs::read_to_string(root.join(".githooks/pre-commit")) {
        Ok(s) => s,
        Err(err) => panic!("read pre-commit failed: {err}"),
    };
    assert!(hook_sh.contains("remand check --staged --mode human"));
    assert!(root.join(".cursor/rules/remand.mdc").is_file());
    assert!(root.join("AGENTS.md").is_file());
    assert!(root.join(".agents/rules/remand.md").is_file());
}
