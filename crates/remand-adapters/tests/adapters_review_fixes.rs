mod common;

use std::collections::HashSet;
use std::path::PathBuf;

use common::{FakeRunner, write_file};
use remand_adapters::{
    CommandOutput, DetectedStack, GoAdapter, LanguageAdapter, PythonAdapter, TsAdapter,
    detect_remand_lint_suppressed_rules,
};
use remand_core::catalog::AgentAction;
use remand_core::config::RemandConfig;

#[test]
fn package_json_comments_and_bare_plugin_do_not_suppress_guards() {
    let pkg_only = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    write_file(
        pkg_only.path(),
        "package.json",
        r#"{"devDependencies":{"@judexlabs/remand-lint":"0.1.0"}}"#,
    );
    assert!(detect_remand_lint_suppressed_rules(pkg_only.path()).is_empty());

    let comment_only = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    write_file(
        comment_only.path(),
        "vite.config.ts",
        "// import strict from '@judexlabs/remand-lint/oxlint/strict';\n/* @judexlabs/remand-lint/oxlint/all */\nexport default {};\n",
    );
    assert!(detect_remand_lint_suppressed_rules(comment_only.path()).is_empty());

    let bare_plugin = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    write_file(
        bare_plugin.path(),
        ".oxlintrc.json",
        r#"{"jsPlugins":["@judexlabs/remand-lint"]}"#,
    );
    assert!(detect_remand_lint_suppressed_rules(bare_plugin.path()).is_empty());
}

#[test]
fn recommended_preset_does_not_suppress_int_002_or_cmt_001() {
    for (file, content) in [
        (
            ".oxlintrc.json",
            r#"{"extends":["@judexlabs/remand-lint/oxlint/recommended"]}"#,
        ),
        (
            "eslint.config.js",
            "import { configs } from '@judexlabs/remand-lint/eslint';\n/* configs.strict */\nexport default [configs.recommended];\n",
        ),
        (
            "vite.config.ts",
            "import rec from '@judexlabs/remand-lint/oxlint/recommended' with { type: 'json' };\nexport default { lint: { extends: [rec] } };\n",
        ),
    ] {
        let tmp = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        write_file(tmp.path(), file, content);
        let rules = detect_remand_lint_suppressed_rules(tmp.path());
        for expected in ["RMD-TST-004", "RMD-TST-005", "RMD-INT-001", "RMD-INT-003"] {
            assert!(rules.contains(expected), "{file}: missing {expected}");
        }
        assert!(
            !rules.contains("RMD-INT-002"),
            "{file}: recommended must not suppress RMD-INT-002"
        );
        assert!(
            !rules.contains("RMD-CMT-001"),
            "{file}: recommended must not suppress RMD-CMT-001"
        );
    }
}

#[test]
fn ts_adapter_does_not_suppress_on_skip_missing_tool_or_crash() {
    let tmp = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    write_file(
        tmp.path(),
        "vite.config.ts",
        "import strict from '@judexlabs/remand-lint/oxlint/strict' with { type: 'json' };\nexport default { lint: { extends: [strict] } };\n",
    );
    let stack = DetectedStack {
        language: "ts".to_owned(),
        root: tmp.path().to_path_buf(),
        scope: "apps/web".to_owned(),
        has_tests: true,
        suppressed_ts_rules: HashSet::from(["RMD-TST-004".to_owned(), "RMD-CMT-001".to_owned()]),
    };

    let skip_adapter = TsAdapter::with_runner(FakeRunner::new(&["oxlint"], vec![]));
    let skip_out = skip_adapter.check(
        &stack,
        &RemandConfig::default(),
        Some(&[PathBuf::from("docs/readme.md")]),
    );
    assert!(skip_out.suppressed_ts_rules_by_scope.is_empty());

    let missing_adapter = TsAdapter::with_runner(FakeRunner::new(&[], vec![]));
    let missing_out = missing_adapter.check(&stack, &RemandConfig::default(), None);
    assert!(
        missing_out
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-ENV-001")
    );
    assert!(missing_out.suppressed_ts_rules_by_scope.is_empty());

    let crash_adapter = TsAdapter::with_runner(FakeRunner::new(
        &["oxlint"],
        vec![Ok(CommandOutput {
            status: 2,
            stdout: String::new(),
            stderr: "config error".to_owned(),
        })],
    ));
    let crash_out = crash_adapter.check(&stack, &RemandConfig::default(), None);
    assert!(crash_out.suppressed_ts_rules_by_scope.is_empty());
}

#[test]
fn go_adapter_emits_rmd_env_001_when_gofmt_is_missing() {
    let stack = DetectedStack {
        language: "go".to_owned(),
        root: PathBuf::from("/repo"),
        scope: ".".to_owned(),
        has_tests: false,
        suppressed_ts_rules: HashSet::new(),
    };
    let runner = FakeRunner::new(
        &["golangci-lint"],
        vec![
            Ok(CommandOutput {
                status: 0,
                stdout: "golangci-lint has version 2.1.0\n".to_owned(),
                stderr: String::new(),
            }),
            Ok(CommandOutput {
                status: 0,
                stdout: r#"{"issues":[]}"#.to_owned(),
                stderr: String::new(),
            }),
        ],
    );
    let adapter = GoAdapter::with_runner(runner);
    let out = adapter.check(&stack, &RemandConfig::default(), None);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].rule_id, "RMD-ENV-001");
    assert_eq!(out.diagnostics[0].action, AgentAction::EscalateToHuman);
    assert!(out.diagnostics[0].summary.contains("gofmt"));
}

#[test]
fn config_only_changes_trigger_full_check_in_ts_python_and_go_adapters() {
    let tmp = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    write_file(tmp.path(), "package.json", r#"{"name":"app"}"#);
    write_file(tmp.path(), "tsconfig.build.json", "{}");
    write_file(tmp.path(), "pyproject.toml", "[project]\nname='app'\n");
    write_file(tmp.path(), "go.mod", "module example.com/app\n");

    let ts_stack = DetectedStack {
        language: "ts".to_owned(),
        root: tmp.path().to_path_buf(),
        scope: ".".to_owned(),
        has_tests: false,
        suppressed_ts_rules: HashSet::new(),
    };
    for changed in ["package.json", "tsconfig.build.json", ".oxlintrc.json"] {
        let ts_adapter = TsAdapter::with_runner(FakeRunner::new(
            &["oxlint"],
            vec![Ok(CommandOutput {
                status: 0,
                stdout: r#"{"diagnostics":[]}"#.to_owned(),
                stderr: String::new(),
            })],
        ));
        let _ = ts_adapter.check(
            &ts_stack,
            &RemandConfig::default(),
            Some(&[PathBuf::from(changed)]),
        );
        let calls = ts_adapter.runner().recorded_calls();
        assert_eq!(calls.len(), 1, "expected full check for {changed}");
        assert_eq!(calls[0].args, vec!["--format", "json", "."]);
    }

    let py_stack = DetectedStack {
        language: "python".to_owned(),
        root: tmp.path().to_path_buf(),
        scope: ".".to_owned(),
        has_tests: false,
        suppressed_ts_rules: HashSet::new(),
    };
    let py_adapter = PythonAdapter::with_runner(FakeRunner::new(
        &["ruff"],
        vec![
            Ok(CommandOutput {
                status: 0,
                stdout: "[]".to_owned(),
                stderr: String::new(),
            }),
            Ok(CommandOutput {
                status: 0,
                stdout: String::new(),
                stderr: String::new(),
            }),
        ],
    ));
    let _ = py_adapter.check(
        &py_stack,
        &RemandConfig::default(),
        Some(&[PathBuf::from("pyproject.toml")]),
    );
    let py_calls = py_adapter.runner().recorded_calls();
    assert_eq!(py_calls.len(), 2);
    assert_eq!(py_calls[0].args.last().map(String::as_str), Some("."));

    let go_stack = DetectedStack {
        language: "go".to_owned(),
        root: tmp.path().to_path_buf(),
        scope: ".".to_owned(),
        has_tests: false,
        suppressed_ts_rules: HashSet::new(),
    };
    let go_adapter = GoAdapter::with_runner(FakeRunner::new(
        &["golangci-lint", "gofmt"],
        vec![
            Ok(CommandOutput {
                status: 0,
                stdout: "golangci-lint has version 2.1.0\n".to_owned(),
                stderr: String::new(),
            }),
            Ok(CommandOutput {
                status: 0,
                stdout: r#"{"issues":[]}"#.to_owned(),
                stderr: String::new(),
            }),
            Ok(CommandOutput {
                status: 0,
                stdout: String::new(),
                stderr: String::new(),
            }),
        ],
    ));
    let _ = go_adapter.check(
        &go_stack,
        &RemandConfig::default(),
        Some(&[PathBuf::from("go.mod")]),
    );
    let go_calls = go_adapter.runner().recorded_calls();
    assert_eq!(go_calls.len(), 3);
    assert_eq!(go_calls[2].args, vec!["-l", "."]);
}
