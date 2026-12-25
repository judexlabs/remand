mod common;

use std::path::{Path, PathBuf};

use common::{FakeRunner, FakeToolProvisioner, ok_out, write_file};
use remand_adapters::tools::{ToolError, ToolId};
use remand_adapters::{
    AdapterRunOptions, CommandOutput, DetectedStack, GoAdapter, LanguageAdapter, PythonAdapter,
    RustAdapter, TsAdapter, detect_stacks, parse_clippy_json, parse_golangci_lint_json,
    parse_oxlint_json, parse_ruff_json, required_tools_for_stacks,
};
use remand_core::catalog::{AgentAction, Domain};
use remand_core::config::{RemandConfig, Toggle};

fn opts(repo_root: &Path) -> AdapterRunOptions<'_> {
    AdapterRunOptions {
        repo_root,
        changed_files: None,
        fix: false,
        include_fmt: true,
        offline: false,
    }
}

#[test]
fn detect_stacks_uses_manifests_and_ignores_fixtures_and_stray_py() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    write_file(root, "package.json", r#"{"name":"demo"}"#);
    write_file(root, "Cargo.toml", "[package]\nname = \"demo\"\n");
    write_file(
        root,
        "tests/adversarial/fake/go.mod",
        "module example.com/fake\n",
    );
    write_file(
        root,
        "fixtures/sample/pyproject.toml",
        "[project]\nname='x'\n",
    );
    write_file(root, "scripts/helper.py", "print('hello')\n");

    let stacks = detect_stacks(root, &RemandConfig::default());
    let mut langs: Vec<&str> = stacks.iter().map(|s| s.language.as_str()).collect();
    langs.sort_unstable();
    assert_eq!(langs, vec!["rust", "ts"]);
}

#[test]
fn ts_adapter_uses_managed_oxlint_ephemeral_config_fix_and_type_flags() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let repo_root = tmp.path();
    let cache_root = repo_root.join(".fake-tools");
    write_file(repo_root, "apps/web/package.json", r#"{"name":"web"}"#);
    write_file(repo_root, "apps/web/tsconfig.json", "{}");
    write_file(repo_root, "apps/web/src/app.ts", "export const x = 1;\n");

    let oxlint_json = r#"{
        "diagnostics": [
            {
                "message": "Avoid fixed wall-clock sleep in tests",
                "code": "remand-lint/no-fixed-sleep",
                "severity": "error",
                "filename": "tests/app.test.ts",
                "labels": [{ "span": { "line": 12, "column": 5 } }]
            },
            {
                "message": "Unexpected unused variable",
                "code": "eslint(no-unused-vars)",
                "severity": "error",
                "filename": "src/main.ts",
                "labels": [{ "span": { "line": 3, "column": 7 } }]
            }
        ]
    }"#;
    let parsed = match parse_oxlint_json(oxlint_json, &repo_root.join("apps/web"), "apps/web") {
        Ok(list) => list,
        Err(err) => panic!("expected valid oxlint json: {err}"),
    };
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].rule_id, "RMD-TS-002");
    assert_eq!(parsed[0].domain, Domain::Stability);
    assert_eq!(parsed[0].action, AgentAction::Fix);
    assert_eq!(parsed[0].file, "apps/web/tests/app.test.ts");
    assert_eq!(parsed[1].rule_id, "eslint(no-unused-vars)");

    let stack = DetectedStack {
        language: "ts".to_owned(),
        root: repo_root.join("apps/web"),
        scope: "apps/web".to_owned(),
    };
    let expected_oxlint = cache_root
        .join("npm")
        .join("oxc")
        .join("slot")
        .join("node_modules")
        .join(".bin")
        .join("oxlint");

    // Without node_modules in auto mode, --type-aware and --type-check must be omitted.
    let no_nm = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![ok_out(oxlint_json)]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let out_no_nm = no_nm.lint(&stack, &RemandConfig::default(), &opts(repo_root));
    assert_eq!(out_no_nm.diagnostics.len(), 2);
    let calls_no_nm = no_nm.runner().recorded_calls();
    assert_eq!(calls_no_nm.len(), 1);
    assert_eq!(calls_no_nm[0].program, expected_oxlint);
    assert_eq!(calls_no_nm[0].args[0], "--config");
    assert!(calls_no_nm[0].args[1].contains(".remand/cache"));
    assert!(calls_no_nm[0].args[1].ends_with("-oxlint.json"));
    assert!(calls_no_nm[0].args.contains(&"--format".to_owned()));
    assert!(calls_no_nm[0].args.contains(&"json".to_owned()));
    assert!(!calls_no_nm[0].args.contains(&"--fix".to_owned()));
    assert!(!calls_no_nm[0].args.contains(&"--type-aware".to_owned()));
    assert!(!calls_no_nm[0].args.contains(&"--type-check".to_owned()));
    assert_eq!(
        no_nm.tools().recorded_requests(),
        vec![(ToolId::Oxc { type_aware: false }, false)]
    );
    assert!(
        out_no_nm
            .suppressed_ts_rules_by_scope
            .get("apps/web")
            .is_some_and(|set| set.contains("RMD-TST-004"))
    );

    // With ancestor node_modules at repo root + fix = true, add --fix, --type-aware, --type-check.
    if let Err(err) = std::fs::create_dir_all(repo_root.join("node_modules")) {
        panic!("mkdir node_modules failed: {err}");
    }
    let with_nm = TsAdapter::with_runner_and_tools(
        FakeRunner::new(
            &[],
            vec![Ok(CommandOutput {
                status: 0,
                stdout: r#"{"diagnostics":[]}"#.to_owned(),
                stderr: String::new(),
            })],
        ),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let mut fix_opts = opts(repo_root);
    fix_opts.fix = true;
    let out_nm = with_nm.lint(&stack, &RemandConfig::default(), &fix_opts);
    assert!(out_nm.diagnostics.is_empty());
    let calls_nm = with_nm.runner().recorded_calls();
    assert_eq!(calls_nm.len(), 1);
    assert_eq!(
        with_nm.tools().recorded_requests(),
        vec![(ToolId::Oxc { type_aware: true }, false)]
    );
    assert!(calls_nm[0].args.contains(&"--fix".to_owned()));
    assert!(calls_nm[0].args.contains(&"--type-aware".to_owned()));
    assert!(calls_nm[0].args.contains(&"--type-check".to_owned()));

    // Independent type_aware = true, type_check = false override.
    let mut split_cfg = RemandConfig::default();
    split_cfg.languages.ts.type_aware = Toggle::Enabled;
    split_cfg.languages.ts.type_check = Toggle::Disabled;
    let split = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![ok_out(r#"{"diagnostics":[]}"#)]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let _ = split.lint(&stack, &split_cfg, &opts(repo_root));
    let split_args = &split.runner().recorded_calls()[0].args;
    assert!(split_args.contains(&"--type-aware".to_owned()));
    assert!(!split_args.contains(&"--type-check".to_owned()));
}

#[test]
fn ts_adapter_oxfmt_targets_js_ts_only_unless_fmt_web_assets_and_respects_fmt_false() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(root, "package.json", r#"{"name":"web"}"#);
    write_file(root, "src/app.ts", "export const a = 1\n");
    write_file(root, "src/style.css", "body { color: red }\n");
    write_file(root, "README.md", "# demo\n");
    write_file(root, "fixtures/ignored.ts", "export const bad=1\n");

    let stack = DetectedStack {
        language: "ts".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let expected_oxfmt = cache_root
        .join("npm")
        .join("oxc")
        .join("slot")
        .join("node_modules")
        .join(".bin")
        .join("oxfmt");

    // Default fmt_web_assets = false: JS/TS only, ignoring fixtures/**.
    let js_only = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![ok_out("")]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let diags = js_only.fmt(&stack, &RemandConfig::default(), true, &opts(root));
    assert!(diags.is_empty());
    let calls = js_only.runner().recorded_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].program, expected_oxfmt);
    assert_eq!(calls[0].args[0], "--config");
    assert!(calls[0].args[1].ends_with("-oxfmt.json"));
    assert!(
        calls[0]
            .args
            .contains(&"--disable-nested-config".to_owned())
    );
    assert!(calls[0].args.contains(&"--check".to_owned()));
    assert!(calls[0].args.contains(&"src/app.ts".to_owned()));
    assert!(!calls[0].args.contains(&"src/style.css".to_owned()));
    assert!(!calls[0].args.contains(&"README.md".to_owned()));
    assert!(!calls[0].args.contains(&"fixtures/ignored.ts".to_owned()));

    // fmt_web_assets = true in write mode includes CSS/MD/JSON but still skips fixtures/**.
    let mut web_cfg = RemandConfig::default();
    web_cfg.languages.ts.fmt_web_assets = true;
    let with_web = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![ok_out("")]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let _ = with_web.fmt(&stack, &web_cfg, false, &opts(root));
    let web_args = &with_web.runner().recorded_calls()[0].args;
    assert!(web_args.contains(&"--write".to_owned()));
    assert!(web_args.contains(&"src/app.ts".to_owned()));
    assert!(web_args.contains(&"src/style.css".to_owned()));
    assert!(web_args.contains(&"README.md".to_owned()));
    assert!(web_args.contains(&"package.json".to_owned()));
    assert!(!web_args.contains(&"fixtures/ignored.ts".to_owned()));

    // languages.ts.fmt = false skips oxfmt completely.
    let mut no_fmt_cfg = RemandConfig::default();
    no_fmt_cfg.languages.ts.fmt = false;
    let skipped = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    assert!(
        skipped
            .fmt(&stack, &no_fmt_cfg, true, &opts(root))
            .is_empty()
    );
    assert!(skipped.runner().recorded_calls().is_empty());
    assert!(skipped.tools().recorded_requests().is_empty());
}

#[test]
fn python_adapter_parses_ruff_json_and_uses_ephemeral_config() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(root, "pyproject.toml", "[project]\nname = \"svc\"\n");
    write_file(root, "ruff.toml", "line-length = 120\n");

    let ruff_json = r#"[
        {
            "code": "S101",
            "message": "Use of `assert` detected",
            "filename": "src/svc/main.py",
            "location": { "row": 5, "column": 1 },
            "end_location": { "row": 5, "column": 15 },
            "fix": { "message": "Replace assert with explicit check" }
        }
    ]"#;
    let diags = match parse_ruff_json(ruff_json, root, ".") {
        Ok(list) => list,
        Err(err) => panic!("expected valid ruff json: {err}"),
    };
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].rule_id, "S101");
    assert_eq!(diags[0].file, "src/svc/main.py");
    assert_eq!(diags[0].end_line, Some(5));
    assert_eq!(diags[0].end_col, Some(15));

    let stack = DetectedStack {
        language: "python".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let expected_ruff = cache_root
        .join("binary")
        .join("ruff")
        .join("slot")
        .join("ruff");

    let adapter = PythonAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![ok_out("[]"), ok_out("")]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let mut fix_opts = opts(root);
    fix_opts.fix = true;
    let out = adapter.lint(&stack, &RemandConfig::default(), &fix_opts);
    assert!(out.diagnostics.is_empty());
    let fmt_diags = adapter.fmt(&stack, &RemandConfig::default(), true, &opts(root));
    assert!(fmt_diags.is_empty());

    let calls = adapter.runner().recorded_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].program, expected_ruff);
    assert_eq!(calls[0].args[0], "check");
    assert_eq!(calls[0].args[1], "--config");
    assert!(calls[0].args[2].ends_with("-ruff.toml"));
    assert!(calls[0].args.contains(&"--isolated".to_owned()));
    assert!(calls[0].args.contains(&"--fix".to_owned()));
    assert_eq!(calls[1].args[0], "format");
    assert_eq!(calls[1].args[1], "--config");
    assert!(calls[1].args.contains(&"--isolated".to_owned()));
    assert!(calls[1].args.contains(&"--check".to_owned()));

    let mut no_fmt_cfg = RemandConfig::default();
    no_fmt_cfg.languages.python.fmt = false;
    let no_fmt = PythonAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    assert!(
        no_fmt
            .fmt(&stack, &no_fmt_cfg, false, &opts(root))
            .is_empty()
    );
    assert!(no_fmt.runner().recorded_calls().is_empty());
}

#[test]
fn rust_adapter_clippy_never_passes_fix_and_fmt_falls_back_to_rustfmt_on_ignored_files() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/old\"]\n\n[package]\nname = \"demo\"\nedition = \"2024\"\n",
    );
    write_file(root, "src/lib.rs", "pub fn ok() {}\n");
    write_file(
        root,
        "crates/old/Cargo.toml",
        "[package]\nname = \"old\"\nedition = \"2021\"\n",
    );
    write_file(root, "crates/old/src/lib.rs", "pub fn old() {}\n");

    let ndjson = concat!(
        r#"{"reason":"compiler-artifact","package_id":"demo"}"#,
        "\n",
        r#"{"reason":"compiler-message","message":{"message":"used `unwrap()` on a `Result` value","code":{"code":"clippy::unwrap_used"},"level":"error","spans":[{"file_name":"src/lib.rs","is_primary":true,"line_start":14,"column_start":9,"line_end":14,"column_end":20,"suggested_replacement":null}],"children":[{"level":"help","message":"use `?` to propagate the error","spans":[]}]}}"#,
        "\n"
    );
    let parsed = match parse_clippy_json(ndjson, root, ".") {
        Ok(list) => list,
        Err(err) => panic!("expected valid clippy ndjson: {err}"),
    };
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].rule_id, "clippy::unwrap_used");

    let stack = DetectedStack {
        language: "rust".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };

    // clippy must NEVER receive --fix even when opts.fix is true.
    let clippy_adapter = RustAdapter::with_runner_and_tools(
        FakeRunner::new(&["cargo", "rustfmt"], vec![ok_out(""), ok_out("")]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let mut fix_opts = opts(root);
    fix_opts.fix = true;
    let _ = clippy_adapter.lint(&stack, &RemandConfig::default(), &fix_opts);
    // No ignored .rs files yet -> cargo fmt --all.
    let _ = clippy_adapter.fmt(&stack, &RemandConfig::default(), false, &opts(root));
    let calls = clippy_adapter.runner().recorded_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].args[0], "clippy");
    assert!(!calls[0].args.contains(&"--fix".to_owned()));
    assert_eq!(calls[1].program, PathBuf::from("cargo"));
    assert_eq!(calls[1].args, vec!["fmt", "--all"]);

    // Adding an ignored .rs file switches write-mode fmt to rustfmt --edition <ed> on non-ignored files only.
    write_file(root, "fixtures/bad.rs", "fn bad(){}\n");
    let fmt_adapter = RustAdapter::with_runner_and_tools(
        FakeRunner::new(&["cargo", "rustfmt"], vec![ok_out(""), ok_out("")]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let _ = fmt_adapter.fmt(&stack, &RemandConfig::default(), false, &opts(root));
    let fmt_calls = fmt_adapter.runner().recorded_calls();
    assert_eq!(fmt_calls.len(), 2);
    for call in &fmt_calls {
        assert_eq!(call.program, PathBuf::from("rustfmt"));
        assert_eq!(call.args[0], "--edition");
        assert!(!call.args.iter().any(|a| a.contains("fixtures/bad.rs")));
    }
    assert!(
        fmt_calls
            .iter()
            .any(|c| c.args[1] == "2021" && c.args.contains(&"crates/old/src/lib.rs".to_owned()))
    );
    assert!(
        fmt_calls
            .iter()
            .any(|c| c.args[1] == "2024" && c.args.contains(&"src/lib.rs".to_owned()))
    );

    let mut no_fmt_cfg = RemandConfig::default();
    no_fmt_cfg.languages.rust.fmt = false;
    let skipped = RustAdapter::with_runner_and_tools(
        FakeRunner::new(&["cargo", "rustfmt"], vec![]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    assert!(
        skipped
            .fmt(&stack, &no_fmt_cfg, false, &opts(root))
            .is_empty()
    );
    assert!(skipped.runner().recorded_calls().is_empty());
}

#[test]
fn go_adapter_uses_managed_golangci_v2_no_config_fix_and_chunked_ignore_safe_gofmt() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(root, "go.mod", "module example.com/app\n");
    write_file(root, "pkg/a.go", "package pkg\n");
    write_file(root, "pkg/b.go", "package pkg\n");
    write_file(root, "fixtures/skip.go", "package fixtures\n");

    let v2_json = r#"{
        "issues": [
            {
                "from_linter": "govet",
                "text": "unreachable code",
                "pos": { "filename": "pkg/a.go", "line": 8, "column": 2 }
            }
        ]
    }"#;
    let parsed = match parse_golangci_lint_json(v2_json, root, ".") {
        Ok(list) => list,
        Err(err) => panic!("expected valid golangci v2 json: {err}"),
    };
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].rule_id, "govet");

    let stack = DetectedStack {
        language: "go".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let expected_golangci = cache_root
        .join("binary")
        .join("golangci-lint")
        .join("slot")
        .join("golangci-lint");
    let adapter = GoAdapter::with_runner_and_tools(
        FakeRunner::new(
            &["gofmt"],
            vec![ok_out(r#"{"issues":[]}"#), ok_out(""), ok_out("")],
        ),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let mut fix_opts = opts(root);
    fix_opts.fix = true;
    let _ = adapter.lint(&stack, &RemandConfig::default(), &fix_opts);
    let _ = adapter.fmt(&stack, &RemandConfig::default(), true, &opts(root));
    let _ = adapter.fmt(&stack, &RemandConfig::default(), false, &opts(root));

    let calls = adapter.runner().recorded_calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0].program, expected_golangci);
    assert_eq!(
        calls[0].args,
        vec!["run", "--no-config", "--output.json.path=stdout", "--fix"]
    );
    assert_eq!(calls[1].program, PathBuf::from("gofmt"));
    assert_eq!(calls[1].args, vec!["-l", "pkg/a.go", "pkg/b.go"]);
    assert_eq!(calls[2].program, PathBuf::from("gofmt"));
    assert_eq!(calls[2].args, vec!["-w", "pkg/a.go", "pkg/b.go"]);
}

#[test]
fn tool_errors_map_offline_and_missing_runtime_to_rmd_env_001_and_integrity_fail_closed() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(root, "package.json", r#"{"name":"app"}"#);
    write_file(root, "src/index.ts", "export const x = 1;\n");

    let stack = DetectedStack {
        language: "ts".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };

    let offline_adapter = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![]),
        FakeToolProvisioner::with_defaults(&cache_root).with_override("oxc", || {
            Err(ToolError::OfflineOrDisabled {
                tool: "oxc".to_owned(),
                detail: "offline mode".to_owned(),
            })
        }),
    );
    let offline_out = offline_adapter.lint(&stack, &RemandConfig::default(), &opts(root));
    assert_eq!(offline_out.diagnostics.len(), 1);
    assert_eq!(offline_out.diagnostics[0].rule_id, "RMD-ENV-001");
    assert_eq!(
        offline_out.diagnostics[0].action,
        AgentAction::EscalateToHuman
    );
    assert_eq!(offline_out.diagnostics[0].domain, Domain::Integrity);

    let missing_rt_adapter = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![]),
        FakeToolProvisioner::with_defaults(&cache_root).with_override("oxc", || {
            Err(ToolError::MissingRuntime {
                tool: "oxc".to_owned(),
                runtime: "node >= 22.18.0".to_owned(),
                detail: "not found".to_owned(),
            })
        }),
    );
    let rt_out = missing_rt_adapter.lint(&stack, &RemandConfig::default(), &opts(root));
    assert_eq!(rt_out.diagnostics[0].rule_id, "RMD-ENV-001");
    assert_eq!(rt_out.diagnostics[0].action, AgentAction::EscalateToHuman);

    let mut quiet_cfg = RemandConfig::default();
    quiet_cfg.gate.fail_on_missing_tool = false;
    let checksum_adapter = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![]),
        FakeToolProvisioner::with_defaults(&cache_root).with_override("oxc", || {
            Err(ToolError::ChecksumMismatch {
                tool: "oxc".to_owned(),
                expected: "aaa".to_owned(),
                actual: "bbb".to_owned(),
            })
        }),
    );
    let checksum_out = checksum_adapter.lint(&stack, &quiet_cfg, &opts(root));
    assert_eq!(checksum_out.diagnostics.len(), 1);
    assert_eq!(checksum_out.diagnostics[0].domain, Domain::Integrity);
    assert_eq!(
        checksum_out.diagnostics[0].action,
        AgentAction::EscalateToHuman
    );

    let install_adapter = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![]),
        FakeToolProvisioner::with_defaults(&cache_root).with_override("oxc", || {
            Err(ToolError::InstallFailed {
                tool: "oxc".to_owned(),
                detail: "HTTP 503".to_owned(),
            })
        }),
    );
    let install_out = install_adapter.lint(&stack, &quiet_cfg, &opts(root));
    assert_eq!(install_out.diagnostics.len(), 1);
    assert_eq!(install_out.diagnostics[0].domain, Domain::Integrity);
    assert_eq!(
        install_out.diagnostics[0].action,
        AgentAction::EscalateToHuman
    );
}

#[test]
fn required_tools_for_stacks_deduplicates_and_tracks_type_aware_and_go_fmt() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    write_file(root, "apps/a/package.json", "{}");
    write_file(root, "apps/b/package.json", "{}");
    write_file(root, "apps/b/tsconfig.json", "{}");
    if let Err(err) = std::fs::create_dir_all(root.join("apps/b/node_modules")) {
        panic!("mkdir failed: {err}");
    }
    let stacks = vec![
        DetectedStack {
            language: "ts".to_owned(),
            root: root.join("apps/a"),
            scope: "apps/a".to_owned(),
        },
        DetectedStack {
            language: "ts".to_owned(),
            root: root.join("apps/b"),
            scope: "apps/b".to_owned(),
        },
        DetectedStack {
            language: "rust".to_owned(),
            root: root.to_path_buf(),
            scope: ".".to_owned(),
        },
        DetectedStack {
            language: "python".to_owned(),
            root: root.to_path_buf(),
            scope: ".".to_owned(),
        },
        DetectedStack {
            language: "go".to_owned(),
            root: root.to_path_buf(),
            scope: ".".to_owned(),
        },
    ];
    let tools = required_tools_for_stacks(&stacks, &RemandConfig::default(), root);
    assert_eq!(
        tools,
        vec![
            ToolId::Oxc { type_aware: true },
            ToolId::Cargo,
            ToolId::Ruff,
            ToolId::GolangciLint,
            ToolId::Gofmt,
        ]
    );

    let mut no_go_fmt = RemandConfig::default();
    no_go_fmt.languages.go.fmt = false;
    let tools_no_gofmt = required_tools_for_stacks(&stacks, &no_go_fmt, root);
    assert!(!tools_no_gofmt.contains(&ToolId::Gofmt));
}

#[test]
fn non_json_tool_crash_emits_blocking_diagnostic_never_silently_passes() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    let stack = DetectedStack {
        language: "rust".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let runner = FakeRunner::new(
        &["cargo"],
        vec![Ok(CommandOutput {
            status: 101,
            stdout: "panic: corrupted metadata".to_owned(),
            stderr: "fatal: failed to load manifest".to_owned(),
        })],
    );
    let adapter =
        RustAdapter::with_runner_and_tools(runner, FakeToolProvisioner::with_defaults(&cache_root));
    let out = adapter.lint(&stack, &RemandConfig::default(), &opts(root));
    assert!(!out.diagnostics.is_empty());
    assert!(out.diagnostics.iter().all(|d| d.action == AgentAction::Fix));
    assert!(
        out.diagnostics
            .iter()
            .any(|d| d.summary.contains("101") && d.summary.contains("cargo"))
    );
}
