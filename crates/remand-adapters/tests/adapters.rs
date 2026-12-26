mod common;
#[path = "adapters_suite/rust_go_errors.rs"]
mod rust_go_errors;

use std::path::Path;

use common::{FakeRunner, FakeToolProvisioner, ok_out, write_file};
use remand_adapters::tools::ToolId;
use remand_adapters::{
    AdapterRunOptions, CommandOutput, DetectedStack, LanguageAdapter, PythonAdapter, TsAdapter,
    detect_stacks, parse_oxlint_json, parse_ruff_json,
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
    assert!(
        calls_no_nm[0]
            .args
            .contains(&"--disable-nested-config".to_owned())
    );
    assert!(calls_no_nm[0].args.contains(&"--format".to_owned()));
    assert!(calls_no_nm[0].args.contains(&"json".to_owned()));
    assert!(!calls_no_nm[0].args.contains(&"--fix".to_owned()));
    assert!(!calls_no_nm[0].args.contains(&"--type-aware".to_owned()));
    assert!(!calls_no_nm[0].args.contains(&"--type-check".to_owned()));
    assert!(
        !calls_no_nm[0]
            .env
            .iter()
            .any(|(k, _)| k == "OXLINT_TSGOLINT_PATH")
    );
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
    let expected_tsgolint_dir = cache_root
        .join("npm")
        .join("oxc")
        .join("slot")
        .join("node_modules")
        .join(".bin");
    assert_eq!(
        calls_nm[0].env,
        vec![(
            "OXLINT_TSGOLINT_PATH".to_owned(),
            expected_tsgolint_dir.to_string_lossy().into_owned(),
        )]
    );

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
    assert!(
        split.runner().recorded_calls()[0]
            .env
            .iter()
            .any(|(k, _)| k == "OXLINT_TSGOLINT_PATH")
    );
}

#[test]
fn ts_adapter_prefers_native_tsgolint_and_scopes_ignore_patterns() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let repo_root = tmp.path();
    let cache_root = repo_root.join(".fake-tools");
    let oxc_root = cache_root.join("npm").join("oxc").join("slot");

    let native_pkg = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => ("darwin-arm64", "tsgolint"),
        ("macos", "x86_64") => ("darwin-x64", "tsgolint"),
        ("linux", "aarch64") => ("linux-arm64", "tsgolint"),
        ("linux", "x86_64") => ("linux-x64", "tsgolint"),
        ("windows", "aarch64") => ("win32-arm64", "tsgolint.exe"),
        ("windows", "x86_64") => ("win32-x64", "tsgolint.exe"),
        other => panic!("unsupported test target: {other:?}"),
    };
    let native_rel = format!(
        "node_modules/@oxlint-tsgolint/{}/{}",
        native_pkg.0, native_pkg.1
    );
    write_file(&oxc_root, &native_rel, "binary");
    write_file(repo_root, "apps/web/package.json", r#"{"name":"web"}"#);

    let mut cfg = RemandConfig::default();
    cfg.languages.ts.type_aware = Toggle::Enabled;
    cfg.ignore.paths = vec![
        "tests/adversarial/**".to_owned(),
        "apps/web/fixtures/**".to_owned(),
        "**/generated/**".to_owned(),
        "*.snap.ts".to_owned(),
        "apps/other/**".to_owned(),
    ];

    let root_stack = DetectedStack {
        language: "ts".to_owned(),
        root: repo_root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let root_adapter = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![ok_out(r#"{"diagnostics":[]}"#)]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let _ = root_adapter.lint(&root_stack, &cfg, &opts(repo_root));
    let root_call = &root_adapter.runner().recorded_calls()[0];
    assert_eq!(
        root_call.env,
        vec![(
            "OXLINT_TSGOLINT_PATH".to_owned(),
            oxc_root.join(&native_rel).to_string_lossy().into_owned(),
        )]
    );
    let root_ignores: Vec<&str> = root_call
        .args
        .windows(2)
        .filter(|w| w[0] == "--ignore-pattern")
        .map(|w| w[1].as_str())
        .collect();
    assert_eq!(
        root_ignores,
        vec![
            "tests/adversarial/**",
            "apps/web/fixtures/**",
            "**/generated/**",
            "*.snap.ts",
            "apps/other/**",
        ]
    );

    let nested_stack = DetectedStack {
        language: "ts".to_owned(),
        root: repo_root.join("apps/web"),
        scope: "apps/web".to_owned(),
    };
    let nested_adapter = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![ok_out(r#"{"diagnostics":[]}"#)]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let _ = nested_adapter.lint(&nested_stack, &cfg, &opts(repo_root));
    let nested_calls = nested_adapter.runner().recorded_calls();
    let nested_ignores: Vec<&str> = nested_calls[0]
        .args
        .windows(2)
        .filter(|w| w[0] == "--ignore-pattern")
        .map(|w| w[1].as_str())
        .collect();
    assert_eq!(
        nested_ignores,
        vec!["fixtures/**", "**/generated/**", "*.snap.ts"]
    );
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
