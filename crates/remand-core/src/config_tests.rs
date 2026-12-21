use super::*;

#[test]
fn default_config_matches_spec_v1_values() {
    let cfg = RemandConfig::default();
    assert_eq!(cfg.version, 1);
    assert_eq!(cfg.gate.default_mode, Mode::Human);
    assert_eq!(cfg.gate.max_issues, 10);
    assert!(cfg.gate.fail_on_missing_tool);
    assert_eq!(
        cfg.ignore.paths,
        vec!["tests/adversarial/**", "fixtures/**"]
    );
    assert_eq!(cfg.diff.base, "HEAD");
    assert_eq!(
        cfg.diff.lock_configs,
        vec![
            "remand.toml",
            ".oxlintrc*",
            "eslint.config.*",
            "vite.config.*",
            "vitest.config.*",
            "tsconfig*.json",
            "Cargo.toml",
            "pyproject.toml",
            "ruff.toml",
            ".golangci.yml",
            ".github/workflows/*",
        ]
    );
    assert!(cfg.diff.allow_ratchet_shrink_in_agent_mode);
    assert!(!cfg.evidence.require_receipt);
    assert_eq!(cfg.evidence.receipt_path, ".remand/receipt.json");
    assert_eq!(cfg.evidence.max_skipped_tests, 0);
    assert_eq!(cfg.guards.contract_comments, CommentScope::Diff);
    assert_eq!(
        cfg.guards.allowed_comment_prefixes,
        vec!["WHY", "INVARIANT", "SAFETY", "WARNING", "WAIVER"]
    );
    assert_eq!(cfg.guards.max_file_lines, 500);
    assert_eq!(cfg.guards.max_files_per_dir, 20);
    assert_eq!(cfg.adapters.ts.enabled, Toggle::Auto);
    assert_eq!(cfg.adapters.ts.runner, "auto");
    assert_eq!(cfg.adapters.rust.enabled, Toggle::Auto);
    assert_eq!(cfg.adapters.python.enabled, Toggle::Auto);
    assert_eq!(cfg.adapters.go.enabled, Toggle::Auto);
    assert!(!cfg.adapters.go.allow_go_vet_fallback);
}

#[test]
fn mode_resolution_honors_explicit_then_ci_then_config() {
    assert_eq!(
        Mode::resolve(Some(Mode::Agent), Mode::Human, true),
        Mode::Agent
    );
    assert_eq!(
        Mode::resolve(Some(Mode::Human), Mode::Agent, true),
        Mode::Human
    );
    assert_eq!(Mode::resolve(None, Mode::Human, true), Mode::Ci);
    assert_eq!(Mode::resolve(None, Mode::Agent, true), Mode::Ci);
    assert_eq!(Mode::resolve(None, Mode::Agent, false), Mode::Agent);
    assert_eq!(Mode::resolve(None, Mode::Human, false), Mode::Human);
}

#[test]
fn rejects_unsupported_config_version() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("failed to create tempdir: {err}"),
    };
    if let Err(err) = std::fs::write(dir.path().join("remand.toml"), "version = 99\n") {
        panic!("failed to write remand.toml: {err}");
    }
    let err = load_config(dir.path());
    assert!(matches!(
        err,
        Err(ConfigError::UnsupportedVersion { found: 99 })
    ));
}

#[test]
fn missing_config_file_returns_defaults() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("failed to create tempdir: {err}"),
    };
    let cfg = match load_config(dir.path()) {
        Ok(c) => c,
        Err(err) => panic!("expected defaults for missing config: {err}"),
    };
    assert_eq!(cfg, RemandConfig::default());
}

#[test]
fn parses_toggle_variants_ratchets_and_rejects_invalid_values() {
    let raw = r#"
version = 1

[adapters.ts]
enabled = true
runner = "oxlint"

[adapters.rust]
enabled = "auto"

[adapters.python]
enabled = false

[adapters.go]
enabled = true
allow_go_vet_fallback = true

[ratchet.max_file_lines]
"src/legacy/parser.ts" = 640

[ratchet.max_files_per_dir]
"src/legacy" = 24

[ratchet.ts_any]
"src/legacy/types.ts" = 3
"#;
    let cfg = match parse_config(raw, Path::new("remand.toml")) {
        Ok(c) => c,
        Err(err) => panic!("expected valid config: {err}"),
    };
    assert_eq!(cfg.adapters.ts.enabled, Toggle::Enabled);
    assert_eq!(cfg.adapters.ts.runner, "oxlint");
    assert_eq!(cfg.adapters.rust.enabled, Toggle::Auto);
    assert_eq!(cfg.adapters.python.enabled, Toggle::Disabled);
    assert_eq!(cfg.adapters.go.enabled, Toggle::Enabled);
    assert!(cfg.adapters.go.allow_go_vet_fallback);
    assert_eq!(
        cfg.ratchet.max_file_lines.get("src/legacy/parser.ts"),
        Some(&640)
    );
    assert_eq!(cfg.ratchet.max_files_per_dir.get("src/legacy"), Some(&24));
    assert_eq!(cfg.ratchet.ts_any.get("src/legacy/types.ts"), Some(&3));

    let round_trip = match toml::to_string(&cfg) {
        Ok(s) => s,
        Err(err) => panic!("failed to serialize config: {err}"),
    };
    let reparsed = match parse_config(&round_trip, Path::new("remand.toml")) {
        Ok(c) => c,
        Err(err) => panic!("failed to reparse serialized config: {err}"),
    };
    assert_eq!(reparsed, cfg);

    let bad_toggle = "[adapters.rust]\nenabled = \"maybe\"\n";
    assert!(matches!(
        parse_config(bad_toggle, Path::new("remand.toml")),
        Err(ConfigError::Parse { .. })
    ));

    let bad_runner = "[adapters.ts]\nrunner = \"biome\"\n";
    assert!(matches!(
        parse_config(bad_runner, Path::new("remand.toml")),
        Err(ConfigError::InvalidTsRunner { found }) if found == "biome"
    ));
}

#[test]
fn rejects_unknown_sections_fields_and_ratchet_tables() {
    let cases = [
        "[gards]\nmax_file_lines = 800\n",
        "[evidence]\nrequire_reciept = true\n",
        "[adapters.go]\nallow_go_vet_fallbak = true\n",
        "[ratchet.unknown_table]\n\"src/a.ts\" = 1\n",
    ];
    for raw in cases {
        assert!(
            matches!(
                parse_config(raw, Path::new("remand.toml")),
                Err(ConfigError::Parse { .. })
            ),
            "expected Parse error for:\n{raw}"
        );
    }
}
