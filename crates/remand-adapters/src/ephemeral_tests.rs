use remand_core::config::{CommentScope, TsPreset, parse_config};
use serde_json::{Value, json};

use super::*;

fn fake_oxc_tool(root_dir: &Path) -> ToolResolution {
    ToolResolution {
        bin_path: root_dir.join("node_modules/.bin/oxlint"),
        root_dir: root_dir.to_path_buf(),
        version: "1.98.0".to_owned(),
        provider: "npm",
    }
}

fn read_json(path: &Path) -> Value {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(err) => panic!("failed to read {}: {err}", path.display()),
    };
    match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(err) => panic!("failed to parse JSON {}: {err}", path.display()),
    }
}

#[test]
fn write_ts_ephemeral_configs_disables_contract_comments_when_guards_scope_is_diff_or_custom_prefixes()
 {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let tool = fake_oxc_tool(Path::new("/cache/npm/oxc/abc"));

    let mut diff_cfg = RemandConfig::default();
    diff_cfg.languages.ts.preset = TsPreset::Strict;
    diff_cfg.guards.contract_comments = CommentScope::Diff;
    let diff_out = match write_ts_ephemeral_configs(tmp.path(), ".", &diff_cfg, &tool) {
        Ok(out) => out,
        Err(err) => panic!("write_ts_ephemeral_configs failed: {err}"),
    };
    let diff_json = read_json(&diff_out.oxlint_config_path);
    assert_eq!(diff_json["rules"]["remand-lint/contract-comments"], "off");
    assert!(!diff_out.suppressed_guard_rules.contains("RMD-CMT-001"));
    for expected in [
        "RMD-TST-004",
        "RMD-TST-005",
        "RMD-INT-001",
        "RMD-INT-002",
        "RMD-INT-003",
    ] {
        assert!(
            diff_out.suppressed_guard_rules.contains(expected),
            "expected {expected} to be suppressed"
        );
    }

    let mut custom_prefix_cfg = RemandConfig::default();
    custom_prefix_cfg.languages.ts.preset = TsPreset::Strict;
    custom_prefix_cfg.guards.contract_comments = CommentScope::All;
    custom_prefix_cfg.guards.allowed_comment_prefixes = vec!["WHY".to_owned(), "NOTE".to_owned()];
    let prefix_out =
        match write_ts_ephemeral_configs(tmp.path(), "apps/a", &custom_prefix_cfg, &tool) {
            Ok(out) => out,
            Err(err) => panic!("write_ts_ephemeral_configs failed: {err}"),
        };
    let prefix_json = read_json(&prefix_out.oxlint_config_path);
    assert_eq!(prefix_json["rules"]["remand-lint/contract-comments"], "off");
    assert!(!prefix_out.suppressed_guard_rules.contains("RMD-CMT-001"));

    let mut off_cfg = RemandConfig::default();
    off_cfg.languages.ts.preset = TsPreset::Strict;
    off_cfg.guards.contract_comments = CommentScope::Off;
    let off_out = match write_ts_ephemeral_configs(tmp.path(), "apps/off", &off_cfg, &tool) {
        Ok(out) => out,
        Err(err) => panic!("write_ts_ephemeral_configs failed: {err}"),
    };
    let off_json = read_json(&off_out.oxlint_config_path);
    assert_eq!(off_json["rules"]["remand-lint/contract-comments"], "off");
    assert!(!off_out.suppressed_guard_rules.contains("RMD-CMT-001"));

    let mut all_cfg = RemandConfig::default();
    all_cfg.languages.ts.preset = TsPreset::Strict;
    all_cfg.guards.contract_comments = CommentScope::All;
    let all_out = match write_ts_ephemeral_configs(tmp.path(), "apps/b", &all_cfg, &tool) {
        Ok(out) => out,
        Err(err) => panic!("write_ts_ephemeral_configs failed: {err}"),
    };
    let all_json = read_json(&all_out.oxlint_config_path);
    assert_eq!(all_json["rules"]["remand-lint/contract-comments"], "error");
    assert!(all_out.suppressed_guard_rules.contains("RMD-CMT-001"));
    assert_ne!(prefix_out.oxlint_config_path, all_out.oxlint_config_path);
    assert_ne!(prefix_out.oxfmt_config_path, all_out.oxfmt_config_path);
}

#[test]
fn write_ts_ephemeral_configs_includes_rules_overrides_and_managed_plugin_path() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let tool_root = Path::new("/cache/npm/oxc/slot123");
    let tool = fake_oxc_tool(tool_root);
    let expected_plugin = tool_root
        .join("node_modules")
        .join("@judexlabs")
        .join("remand-lint")
        .join("dist")
        .join("index.js");

    let mut cfg = match parse_config(
        r#"
version = 2

[languages.ts]
preset = "all"

[languages.ts.rules]
"no-console" = "error"
"remand-lint/no-unsafe-type-escape" = "off"

[[languages.ts.overrides]]
files = ["src/index.ts", "*.test.ts", "**/*.spec.ts"]
rules = { "remand-lint/max-exports-per-module" = ["error", { max = 8 }] }
"#,
        Path::new("remand.toml"),
    ) {
        Ok(cfg) => cfg,
        Err(err) => panic!("parse_config failed: {err}"),
    };
    cfg.languages.ts.fmt_options.single_quote = false;
    cfg.languages.ts.fmt_options.print_width = 88;

    let out = match write_ts_ephemeral_configs(tmp.path(), "apps/web", &cfg, &tool) {
        Ok(out) => out,
        Err(err) => panic!("write_ts_ephemeral_configs failed: {err}"),
    };
    let oxlint_json = read_json(&out.oxlint_config_path);
    assert_eq!(oxlint_json["jsPlugins"][0]["name"], "remand-lint");
    assert_eq!(
        oxlint_json["jsPlugins"][0]["specifier"],
        expected_plugin.to_string_lossy().as_ref()
    );
    assert_eq!(oxlint_json["rules"]["no-console"], "error");
    assert_eq!(oxlint_json["rules"]["remand-lint/package-exports"], "error");
    assert_eq!(
        oxlint_json["rules"]["remand-lint/no-unsafe-type-escape"],
        "off"
    );
    assert!(
        !out.suppressed_guard_rules.contains("RMD-INT-002"),
        "RMD-INT-002 must stay active when no-unsafe-type-escape is off"
    );
    let expected_anchored = format!("{}/src/index.ts", canonical_posix_root(tmp.path()));
    assert_eq!(
        oxlint_json["overrides"],
        json!([
            {
                "files": [expected_anchored, "*.test.ts", "**/*.spec.ts"],
                "rules": {
                    "remand-lint/max-exports-per-module": ["error", { "max": 8 }]
                }
            }
        ])
    );
    assert_eq!(oxlint_json["ignorePatterns"], json!(cfg.ignore.paths));

    let oxfmt_json = read_json(&out.oxfmt_config_path);
    assert_eq!(oxfmt_json["singleQuote"], false);
    assert_eq!(oxfmt_json["semi"], true);
    assert_eq!(oxfmt_json["printWidth"], 88);
    assert_eq!(oxfmt_json["tabWidth"], 2);
    assert_eq!(oxfmt_json["trailingComma"], "all");
    assert_eq!(oxfmt_json["sortPackageJson"], true);
    assert_eq!(oxfmt_json["ignorePatterns"], json!(cfg.ignore.paths));
}

#[test]
fn write_ts_ephemeral_configs_recommended_preset_and_distinct_monorepo_slugs() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let tool = fake_oxc_tool(Path::new("/cache/npm/oxc/abc"));
    let mut cfg = RemandConfig::default();
    cfg.languages.ts.preset = TsPreset::Recommended;
    cfg.guards.contract_comments = CommentScope::All;

    let out_a = match write_ts_ephemeral_configs(tmp.path(), "apps/a-b", &cfg, &tool) {
        Ok(out) => out,
        Err(err) => panic!("write_ts_ephemeral_configs failed: {err}"),
    };
    let out_b = match write_ts_ephemeral_configs(tmp.path(), "apps/a_b", &cfg, &tool) {
        Ok(out) => out,
        Err(err) => panic!("write_ts_ephemeral_configs failed: {err}"),
    };
    assert_ne!(out_a.oxlint_config_path, out_b.oxlint_config_path);

    let json_a = read_json(&out_a.oxlint_config_path);
    assert!(
        json_a["rules"]
            .get("remand-lint/no-double-type-assertion")
            .is_none()
    );
    assert!(
        json_a["rules"]
            .get("remand-lint/max-exports-per-module")
            .is_none()
    );
    assert!(!out_a.suppressed_guard_rules.contains("RMD-INT-002"));
    assert!(!out_a.suppressed_guard_rules.contains("RMD-CMT-001"));
}

#[test]
fn write_python_ephemeral_config_emits_select_ignore_line_length_and_exclude() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let mut cfg = RemandConfig::default();
    cfg.languages.python.select = vec!["E".to_owned(), "F".to_owned(), "S".to_owned()];
    cfg.languages.python.ignore = vec!["E501".to_owned()];
    cfg.languages.python.line_length = Some(100);
    cfg.ignore.paths = vec!["fixtures/**".to_owned(), "gen\\out/**".to_owned()];

    let path = match write_python_ephemeral_config(tmp.path(), "services/api", &cfg) {
        Ok(p) => p,
        Err(err) => panic!("write_python_ephemeral_config failed: {err}"),
    };
    assert!(path.starts_with(tmp.path().join(".remand").join("cache")));
    let content = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(err) => panic!("failed to read ruff config: {err}"),
    };
    assert!(content.contains("line-length = 100"));
    assert!(content.contains("exclude = [\"fixtures/**\", \"gen\\\\out/**\"]"));
    assert!(content.contains("[lint]"));
    assert!(content.contains("select = [\"E\", \"F\", \"S\"]"));
    assert!(content.contains("ignore = [\"E501\"]"));

    cfg.languages.python.line_length = None;
    let path_no_len = match write_python_ephemeral_config(tmp.path(), ".", &cfg) {
        Ok(p) => p,
        Err(err) => panic!("write_python_ephemeral_config failed: {err}"),
    };
    let content_no_len = match std::fs::read_to_string(&path_no_len) {
        Ok(s) => s,
        Err(err) => panic!("failed to read ruff config: {err}"),
    };
    assert!(!content_no_len.contains("line-length"));
}
