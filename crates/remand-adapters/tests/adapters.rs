mod common;

use std::path::{Path, PathBuf};

use common::{FakeRunner, write_file};
use remand_adapters::{
    CommandOutput, DetectedStack, GoAdapter, LanguageAdapter, PythonAdapter, RustAdapter,
    TsAdapter, detect_stacks, has_ruff_config, parse_cargo_test_summary, parse_clippy_json,
    parse_eslint_json, parse_go_test_json, parse_golangci_lint_json, parse_junit_xml,
    parse_nextest_summary, parse_oxlint_json, parse_ruff_json,
};
use remand_core::catalog::{AgentAction, Domain};
use remand_core::config::RemandConfig;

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
fn ts_adapter_parses_oxlint_json_and_maps_remand_lint_rules_to_catalog_ids() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    write_file(
        root,
        "package.json",
        r#"{"name":"app","devDependencies":{"vite-plus":"0.1.0","@judexlabs/remand-lint":"0.1.0"}}"#,
    );
    write_file(
        root,
        "vite.config.ts",
        "import remandLintStrict from '@judexlabs/remand-lint/oxlint/strict' with { type: 'json' };\nexport default { lint: { extends: [remandLintStrict] } };\n",
    );
    write_file(root, "tsconfig.json", "{}");

    let stacks = detect_stacks(root, &RemandConfig::default());
    assert_eq!(stacks.len(), 1);
    assert!(stacks[0].suppressed_ts_rules.contains("RMD-TST-004"));
    assert!(stacks[0].suppressed_ts_rules.contains("RMD-INT-002"));
    assert!(stacks[0].suppressed_ts_rules.contains("RMD-CMT-001"));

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
    let diags = match parse_oxlint_json(oxlint_json, root, ".") {
        Ok(list) => list,
        Err(err) => panic!("expected valid oxlint json: {err}"),
    };
    assert_eq!(diags.len(), 2);
    assert_eq!(diags[0].rule_id, "RMD-TS-002");
    assert_eq!(diags[0].domain, Domain::Stability);
    assert_eq!(diags[0].action, AgentAction::Fix);
    assert_eq!(diags[0].file, "tests/app.test.ts");
    assert_eq!(diags[0].line, 12);
    assert_eq!(diags[0].col, 5);
    assert!(diags[0].why.contains("Wall-clock delays"));
    assert!(diags[0].fix.contains("completion signal"));
    assert!(diags[0].do_not.contains("helper module"));
    assert_eq!(diags[1].rule_id, "eslint(no-unused-vars)");

    let eslint_json = r#"[
        {
            "filePath": "tests/flow.test.ts",
            "messages": [
                {
                    "ruleId": "remand-lint/no-fixed-sleep",
                    "severity": 2,
                    "message": "Fixed sleep detected",
                    "line": 7,
                    "column": 3,
                    "endLine": 7,
                    "endColumn": 20
                }
            ]
        }
    ]"#;
    let eslint_diags = match parse_eslint_json(eslint_json, root, ".") {
        Ok(list) => list,
        Err(err) => panic!("expected valid eslint json: {err}"),
    };
    assert_eq!(eslint_diags.len(), 1);
    assert_eq!(eslint_diags[0].rule_id, "RMD-TS-002");
    assert_eq!(eslint_diags[0].end_line, Some(7));
    assert_eq!(eslint_diags[0].end_col, Some(20));

    let runner = FakeRunner::new(
        &["vp"],
        vec![
            Ok(CommandOutput {
                status: 1,
                stdout: oxlint_json.to_owned(),
                stderr: String::new(),
            }),
            Ok(CommandOutput {
                status: 0,
                stdout: String::new(),
                stderr: String::new(),
            }),
        ],
    );
    let adapter = TsAdapter::with_runner(runner);
    let out = adapter.check(&stacks[0], &RemandConfig::default(), None);
    let scoped = out.suppressed_ts_rules_by_scope.get(".");
    assert!(scoped.is_some_and(|s| s.contains("RMD-TST-004") && s.contains("RMD-CMT-001")));
    assert_eq!(out.diagnostics.len(), 2);

    let calls = adapter.runner().recorded_calls();
    assert_eq!(calls[0].args[0], "lint");
    assert!(calls[0].args.contains(&"--format".to_owned()));
    assert!(calls[0].args.contains(&"json".to_owned()));
    assert!(!calls[0].args.contains(&"check".to_owned()));
    assert_eq!(calls[1].args, vec!["fmt", "--check"]);
}

#[test]
fn rust_adapter_parses_clippy_json_spans_and_cargo_test_summary() {
    let root = Path::new("/repo");
    let ndjson = concat!(
        r#"{"reason":"compiler-artifact","package_id":"demo"}"#,
        "\n",
        r#"{"reason":"compiler-message","message":{"message":"used `unwrap()` on a `Result` value","code":{"code":"clippy::unwrap_used"},"level":"error","spans":[{"file_name":"src/lib.rs","is_primary":true,"line_start":14,"column_start":9,"line_end":14,"column_end":20,"suggested_replacement":null}],"children":[{"level":"help","message":"use `?` to propagate the error","spans":[]}]}}"#,
        "\n",
        r#"{"reason":"compiler-message","message":{"message":"aborting due to 1 previous error","code":null,"level":"error","spans":[],"children":[]}}"#,
        "\n"
    );
    let diags = match parse_clippy_json(ndjson, root, ".") {
        Ok(list) => list,
        Err(err) => panic!("expected valid clippy ndjson: {err}"),
    };
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].rule_id, "clippy::unwrap_used");
    assert_eq!(diags[0].file, "src/lib.rs");
    assert_eq!(diags[0].line, 14);
    assert_eq!(diags[0].col, 9);
    assert_eq!(diags[0].end_line, Some(14));
    assert_eq!(diags[0].end_col, Some(20));
    assert!(diags[0].fix.contains("propagate"));

    let test_out = "\
running 4 tests
test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s

running 2 tests
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
";
    assert_eq!(parse_cargo_test_summary(test_out), Ok((4, 1, 1)));

    let nextest_out = "     Summary [   0.123s] 8 tests run: 7 passed, 1 failed, 2 skipped\n";
    assert_eq!(parse_nextest_summary(nextest_out), Ok((7, 1, 2)));
}

#[test]
fn python_adapter_parses_ruff_json_and_pytest_junit_xml() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    write_file(root, "pyproject.toml", "[project]\nname = \"svc\"\n");
    assert!(!has_ruff_config(root));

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
    assert_eq!(diags[0].line, 5);
    assert_eq!(diags[0].col, 1);
    assert_eq!(diags[0].end_line, Some(5));
    assert_eq!(diags[0].end_col, Some(15));

    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<testsuites>
  <testsuite name="pytest" errors="1" failures="1" skipped="2" tests="9" time="0.25">
    <testcase classname="tests.test_app" name="test_ok" time="0.01"/>
  </testsuite>
</testsuites>"#;
    assert_eq!(parse_junit_xml(xml), Ok((5, 2, 2)));

    let stack = DetectedStack {
        language: "python".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
        has_tests: true,
        suppressed_ts_rules: std::collections::HashSet::new(),
    };
    let runner = FakeRunner::new(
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
    );
    let adapter = PythonAdapter::with_runner(runner);
    let _ = adapter.check(&stack, &RemandConfig::default(), None);
    let calls = adapter.runner().recorded_calls();
    assert!(calls[0].args.contains(&"--select".to_owned()));
    assert!(
        calls[0]
            .args
            .contains(&"E,F,B,W,S,UP,SIM,PT,RUF".to_owned())
    );

    write_file(root, "ruff.toml", "line-length = 100\n");
    assert!(has_ruff_config(root));
}

#[test]
fn go_adapter_parses_golangci_lint_json_v1_v2_and_go_test_json_events() {
    let root = Path::new("/repo");
    let v1_json = r#"{
        "Issues": [
            {
                "FromLinter": "errcheck",
                "Text": "Error return value of `f.Close` is not checked",
                "Pos": { "Filename": "cmd/app/main.go", "Line": 21, "Column": 9 }
            }
        ]
    }"#;
    let v1_diags = match parse_golangci_lint_json(v1_json, root, ".") {
        Ok(list) => list,
        Err(err) => panic!("expected valid golangci v1 json: {err}"),
    };
    assert_eq!(v1_diags.len(), 1);
    assert_eq!(v1_diags[0].rule_id, "errcheck");
    assert_eq!(v1_diags[0].file, "cmd/app/main.go");
    assert_eq!(v1_diags[0].line, 21);
    assert_eq!(v1_diags[0].col, 9);

    let v2_json = r#"{
        "issues": [
            {
                "from_linter": "govet",
                "text": "unreachable code",
                "pos": { "filename": "pkg/util.go", "line": 8, "column": 2 }
            }
        ]
    }"#;
    let v2_diags = match parse_golangci_lint_json(v2_json, root, ".") {
        Ok(list) => list,
        Err(err) => panic!("expected valid golangci v2 json: {err}"),
    };
    assert_eq!(v2_diags.len(), 1);
    assert_eq!(v2_diags[0].rule_id, "govet");
    assert_eq!(v2_diags[0].file, "pkg/util.go");

    let empty_v1 = r#"{ "Issues": null }"#;
    assert_eq!(parse_golangci_lint_json(empty_v1, root, "."), Ok(vec![]));

    let go_test_ndjson = concat!(
        r#"{"Action":"run","Package":"example.com/app","Test":"TestPass"}"#,
        "\n",
        r#"{"Action":"pass","Package":"example.com/app","Test":"TestPass"}"#,
        "\n",
        r#"{"Action":"fail","Package":"example.com/app","Test":"TestFail"}"#,
        "\n",
        r#"{"Action":"skip","Package":"example.com/app","Test":"TestSkip"}"#,
        "\n",
        r#"{"Action":"fail","Package":"example.com/app"}"#,
        "\n"
    );
    assert_eq!(parse_go_test_json(go_test_ndjson), Ok((1, 1, 1)));
}

#[test]
fn missing_required_tool_emits_rmd_env_001_escalate_to_human() {
    let stack = DetectedStack {
        language: "go".to_owned(),
        root: PathBuf::from("/repo"),
        scope: ".".to_owned(),
        has_tests: false,
        suppressed_ts_rules: std::collections::HashSet::new(),
    };
    let runner = FakeRunner::new(&["go"], vec![]);
    let adapter = GoAdapter::with_runner(runner);
    let config = RemandConfig::default();
    assert!(!config.adapters.go.allow_go_vet_fallback);
    assert!(config.gate.fail_on_missing_tool);

    let out = adapter.check(&stack, &config, None);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].rule_id, "RMD-ENV-001");
    assert_eq!(out.diagnostics[0].action, AgentAction::EscalateToHuman);
    assert_eq!(out.diagnostics[0].domain, Domain::Integrity);
}

#[test]
fn non_json_tool_crash_emits_blocking_diagnostic_never_silently_passes() {
    let stack = DetectedStack {
        language: "rust".to_owned(),
        root: PathBuf::from("/repo"),
        scope: ".".to_owned(),
        has_tests: false,
        suppressed_ts_rules: std::collections::HashSet::new(),
    };
    let runner = FakeRunner::new(
        &["cargo"],
        vec![
            Ok(CommandOutput {
                status: 101,
                stdout: "panic: corrupted metadata".to_owned(),
                stderr: "fatal: failed to load manifest".to_owned(),
            }),
            Ok(CommandOutput {
                status: 0,
                stdout: String::new(),
                stderr: String::new(),
            }),
        ],
    );
    let adapter = RustAdapter::with_runner(runner);
    let out = adapter.check(&stack, &RemandConfig::default(), None);
    assert!(!out.diagnostics.is_empty());
    assert!(out.diagnostics.iter().all(|d| d.action == AgentAction::Fix));
    assert!(
        out.diagnostics
            .iter()
            .any(|d| d.summary.contains("101") && d.summary.contains("cargo"))
    );
}
