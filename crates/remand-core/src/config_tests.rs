use super::*;

#[test]
fn default_config_matches_spec_v2_values() {
    let cfg = RemandConfig::default();
    assert_eq!(cfg.version, 2);
    assert_eq!(cfg.gate.default_mode, Mode::Agent);
    assert_eq!(cfg.gate.max_issues, 10);
    assert!(cfg.gate.fail_on_missing_tool);
    assert!(cfg.tools.auto_install);
    assert_eq!(cfg.tools.cache_dir, "");
    assert_eq!(cfg.tools.npm_client, NpmClient::Auto);
    assert!(cfg.tools.versions.is_empty());
    assert_eq!(
        cfg.ignore.paths,
        vec!["tests/adversarial/**", "fixtures/**"]
    );
    assert_eq!(cfg.diff.base, "HEAD");
    assert_eq!(
        cfg.diff.lock_configs,
        vec![
            "remand.toml",
            "tsconfig*.json",
            "Cargo.toml",
            ".github/workflows/*",
        ]
    );
    assert!(cfg.diff.allow_ratchet_shrink_in_agent_mode);
    assert_eq!(cfg.guards.contract_comments, CommentScope::Diff);
    assert_eq!(
        cfg.guards.allowed_comment_prefixes,
        vec!["WHY", "INVARIANT", "SAFETY", "WARNING", "WAIVER"]
    );
    assert_eq!(cfg.guards.max_file_lines, 500);
    assert_eq!(cfg.guards.max_files_per_dir, 20);
    assert_eq!(cfg.languages.ts.enabled, Toggle::Auto);
    assert_eq!(cfg.languages.ts.source, TsSource::Auto);
    assert_eq!(cfg.languages.ts.lint_command, None);
    assert_eq!(cfg.languages.ts.fmt_command, None);
    assert_eq!(cfg.languages.ts.preset, TsPreset::Strict);
    assert_eq!(cfg.languages.ts.type_aware, Toggle::Auto);
    assert_eq!(cfg.languages.ts.type_check, Toggle::Auto);
    assert!(cfg.languages.ts.fmt);
    assert!(!cfg.languages.ts.fmt_web_assets);
    assert!(cfg.languages.ts.fmt_options.single_quote);
    assert!(cfg.languages.ts.fmt_options.semi);
    assert_eq!(cfg.languages.ts.fmt_options.print_width, 100);
    assert_eq!(cfg.languages.ts.fmt_options.tab_width, 2);
    assert_eq!(cfg.languages.ts.fmt_options.trailing_comma, "all");
    assert!(cfg.languages.ts.fmt_options.sort_package_json);
    assert!(cfg.languages.ts.rules.is_empty());
    assert!(cfg.languages.ts.overrides.is_empty());
    assert_eq!(cfg.languages.rust.enabled, Toggle::Auto);
    assert!(cfg.languages.rust.fmt);
    assert!(cfg.languages.custom.is_empty());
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
fn rejects_v1_with_migration_error_and_unsupported_version() {
    let v1_err = parse_config("version = 1\n", Path::new("remand.toml"));
    match v1_err {
        Err(ConfigError::MigrationRequired { found: 1 }) => {
            let msg = ConfigError::MigrationRequired { found: 1 }.to_string();
            assert!(msg.contains("[evidence]"), "got: {msg}");
            assert!(msg.contains("[languages.*]"), "got: {msg}");
        }
        other => panic!("expected MigrationRequired {{ found: 1 }}, got {other:?}"),
    }

    let v1_with_sections =
        "version = 1\n[evidence]\nrequire_receipt = true\n[adapters.ts]\nrunner = \"oxlint\"\n";
    assert!(matches!(
        parse_config(v1_with_sections, Path::new("remand.toml")),
        Err(ConfigError::MigrationRequired { found: 1 })
    ));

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
fn parses_full_v2_config_with_tools_ts_overrides_and_custom_language() {
    let raw = r#"
version = 2

[tools]
auto_install = false
cache_dir = ".custom-tools"
npm_client = "pnpm"

[tools.versions]
oxlint = "1.98.0"

[languages.ts]
enabled = true
preset = "all"
type_aware = true
type_check = false
fmt = false
fmt_web_assets = true

[languages.ts.fmt_options]
single_quote = false
semi = false
print_width = 120
tab_width = 4
trailing_comma = "none"
sort_package_json = false

[languages.ts.rules]
"no-console" = "error"

[[languages.ts.overrides]]
files = ["packages/remand-lint/src/index.ts"]
rules = { "remand-lint/max-exports-per-module" = ["error", { max = 7 }] }

[languages.rust]
enabled = "auto"
fmt = false

[languages.sql]
enabled = "auto"
extensions = [".sql"]
manifests = []
entropy = true
expand_files = true

[languages.sql.tool]
provider = "system"
bin = "sqlfluff"

[languages.sql.lint]
command = ["{bin}", "lint", "--format", "json", "{files}"]
fix_command = ["{bin}", "fix", "{files}"]
format = "regex"
regex = "(?P<file>[^:]+):(?P<line>\\d+):(?P<col>\\d+):\\s*(?P<message>.+)"
why = "Keep SQL style consistent."
fix = "Run sqlfluff fix."
do_not = "Disable sqlfluff rules inline."

[languages.sql.fmt]
command = ["{bin}", "format", "{files}"]
check_command = ["{bin}", "format", "--check", "{files}"]
check_format = "list_files"

[ratchet.max_file_lines]
"src/legacy/parser.ts" = 640

[ratchet.max_files_per_dir]
"src/legacy" = 24

[ratchet.ts_any]
"src/legacy/types.ts" = 3
"#;
    let cfg = match parse_config(raw, Path::new("remand.toml")) {
        Ok(c) => c,
        Err(err) => panic!("expected valid v2 config: {err}"),
    };
    assert!(!cfg.tools.auto_install);
    assert_eq!(cfg.tools.cache_dir, ".custom-tools");
    assert_eq!(cfg.tools.npm_client, NpmClient::Pnpm);
    assert_eq!(
        cfg.tools.versions.get("oxlint").map(String::as_str),
        Some("1.98.0")
    );
    assert_eq!(cfg.languages.ts.enabled, Toggle::Enabled);
    assert_eq!(cfg.languages.ts.preset, TsPreset::All);
    assert_eq!(cfg.languages.ts.type_aware, Toggle::Enabled);
    assert_eq!(cfg.languages.ts.type_check, Toggle::Disabled);
    assert!(!cfg.languages.ts.fmt);
    assert!(cfg.languages.ts.fmt_web_assets);
    assert_eq!(cfg.languages.ts.fmt_options.print_width, 120);
    assert_eq!(cfg.languages.ts.overrides.len(), 1);
    assert_eq!(
        cfg.languages.ts.overrides[0].files,
        vec!["packages/remand-lint/src/index.ts"]
    );
    assert!(
        cfg.languages.ts.overrides[0]
            .rules
            .get("remand-lint/max-exports-per-module")
            .and_then(toml::Value::as_array)
            .is_some_and(|arr| arr.len() == 2)
    );
    assert_eq!(cfg.languages.rust.enabled, Toggle::Auto);
    assert!(!cfg.languages.rust.fmt);

    let sql = match cfg.languages.custom.get("sql") {
        Some(lang) => lang,
        None => panic!("expected custom sql language"),
    };
    assert!(sql.entropy);
    assert!(sql.expand_files);
    assert_eq!(sql.extensions, vec![".sql"]);
    assert_eq!(
        sql.tool.as_ref().map(|t| t.provider),
        Some(CustomToolProvider::System)
    );
    assert_eq!(
        sql.lint.as_ref().map(|l| l.format),
        Some(CustomLintFormat::Regex)
    );
    assert_eq!(
        sql.fmt.as_ref().map(|f| f.check_format),
        Some(CustomFmtCheckFormat::ListFiles)
    );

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
}

#[test]
fn validates_custom_languages_and_tools() {
    let cases = [
        (
            "binary tool missing sha256",
            r#"
version = 2
[languages.sql]
extensions = [".sql"]
[languages.sql.tool]
provider = "binary"
version = "1.0.0"
url = "https://example.com/tool.tar.gz"
archive = "tar.gz"
bin = "sqlfluff"
"#,
        ),
        (
            "binary tool short sha256",
            r#"
version = 2
[languages.sql]
extensions = [".sql"]
[languages.sql.tool]
provider = "binary"
version = "1.0.0"
url = "https://example.com/tool.tar.gz"
sha256 = "deadbeef"
archive = "tar.gz"
bin = "sqlfluff"
"#,
        ),
        (
            "npm tool with caret range",
            r#"
version = 2
[languages.css]
extensions = [".css"]
[languages.css.tool]
provider = "npm"
version = "^1.0.0"
packages = { "stylelint" = "16.0.0" }
bin = "stylelint"
"#,
        ),
        (
            "npm package with caret range",
            r#"
version = 2
[languages.css]
extensions = [".css"]
[languages.css.tool]
provider = "npm"
version = "16.0.0"
packages = { "stylelint" = "^16.0.0" }
bin = "stylelint"
"#,
        ),
        (
            "empty extensions and manifests",
            r#"
version = 2
[languages.sql]
extensions = []
manifests = []
"#,
        ),
        (
            "regex lint missing file capture",
            r#"
version = 2
[languages.sql]
extensions = [".sql"]
[languages.sql.lint]
command = ["sqlfluff", "lint", "{files}"]
format = "regex"
regex = "(?P<message>.+)"
"#,
        ),
        (
            "regex lint missing message capture",
            r#"
version = 2
[languages.sql]
extensions = [".sql"]
[languages.sql.lint]
command = ["sqlfluff", "lint", "{files}"]
format = "regex"
regex = "(?P<file>[^:]+):\\d+"
"#,
        ),
        (
            "regex lint invalid syntax",
            r#"
version = 2
[languages.sql]
extensions = [".sql"]
[languages.sql.lint]
command = ["sqlfluff", "lint", "{files}"]
format = "regex"
regex = "(?P<file>[unclosed)(?P<message>.+)"
"#,
        ),
        (
            "tools.versions with range",
            r#"
version = 2
[tools.versions]
oxlint = "~1.98.0"
"#,
        ),
    ];

    for (label, raw) in cases {
        assert!(
            matches!(
                parse_config(raw, Path::new("remand.toml")),
                Err(ConfigError::Validation { .. })
            ),
            "expected Validation error for `{label}`, got {:?}",
            parse_config(raw, Path::new("remand.toml"))
        );
    }

    let valid_binary = r#"
version = 2
[languages.sql]
extensions = [".sql"]
[languages.sql.tool]
provider = "binary"
version = "1.0.0"
url = "https://example.com/tool.tar.gz"
sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789ABCDEF"
archive = "tar.gz"
bin = "sqlfluff"
"#;
    assert!(parse_config(valid_binary, Path::new("remand.toml")).is_ok());

    for valid in [
        "0.14.0",
        "1.0.0-alpha.1",
        "1.0.0-alpha-1.0+build.001",
        "1.0.0+20130313144700",
    ] {
        let raw = format!("version = 2\n[tools.versions]\noxlint = \"{valid}\"\n");
        assert!(
            parse_config(&raw, Path::new("remand.toml")).is_ok(),
            "expected valid exact semver `{valid}`"
        );
    }

    for invalid in [
        "01.02.03",
        "1.0.0-",
        "1.0.0+",
        "1.0.0-alpha..1",
        "1.0.0-01",
        "1.0.0-a+b+c",
        "1.0.0-foo@bar",
        "1.0.0-../evil",
        "1.0.0-a;b",
        "1.0.0+build..1",
        "1.0.0+bad@meta",
    ] {
        let raw = format!("version = 2\n[tools.versions]\noxlint = \"{invalid}\"\n");
        assert!(
            matches!(
                parse_config(&raw, Path::new("remand.toml")),
                Err(ConfigError::Validation { .. })
            ),
            "expected Validation error for invalid semver `{invalid}`"
        );
    }
}

#[test]
fn rejects_unknown_sections_fields_and_ratchet_tables() {
    let cases = [
        "[gards]\nmax_file_lines = 800\n",
        "[evidence]\nrequire_receipt = true\n",
        "[languages.rust]\nenabled = \"maybe\"\n",
        "[ratchet.skipped_tests]\n\"crates/app\" = 1\n",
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

#[test]
fn rejects_legacy_python_and_go_tables_but_allows_custom_packs() {
    for raw in [
        "version = 2\n[languages.python]\nenabled = false\n",
        "version = 2\n[languages.python]\nfmt = true\nselect = [\"E\"]\n",
        "version = 2\n[languages.python]\nline_length = 88\n",
        "version = 2\n[languages.go]\nallow_go_vet_fallback = true\n",
        "version = 2\n[languages.go]\nfmt = false\n",
    ] {
        let err = parse_config(raw, Path::new("remand.toml"));
        assert!(
            matches!(err, Err(ConfigError::Validation { ref message }) if message.contains("removed in remand 0.4")),
            "expected legacy Validation error for:\n{raw}\ngot: {err:?}"
        );
    }

    let custom_python = r#"
version = 2

[languages.python]
enabled = "auto"
extensions = [".py"]

[languages.python.lint]
command = ["ruff", "check", "{files}"]
format = "exit_code"
"#;
    assert!(
        parse_config(custom_python, Path::new("remand.toml")).is_ok(),
        "custom pack named python with [languages.python.lint] must be allowed"
    );
}
