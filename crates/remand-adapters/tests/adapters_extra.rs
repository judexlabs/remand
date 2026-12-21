mod common;

use std::path::PathBuf;

use common::{FakeRunner, write_file};
use remand_adapters::{
    CommandOutput, DetectedStack, GoAdapter, LanguageAdapter, PythonAdapter, RustAdapter,
    TsAdapter, detect_remand_lint_active, detect_stacks, has_ruff_config,
};
use remand_core::catalog::AgentAction;
use remand_core::config::{RemandConfig, Toggle};

#[test]
fn remand_lint_active_detected_across_all_supported_config_files() {
    for (file, content) in [
        (
            ".oxlintrc.json",
            r#"{"extends":["@judexlabs/remand-lint/oxlint/strict"]}"#,
        ),
        (
            "eslint.config.js",
            "import { configs } from '@judexlabs/remand-lint/eslint'; export default [configs.strict];",
        ),
        (
            "vite.config.ts",
            "import remandLintAll from '@judexlabs/remand-lint/oxlint/all' with { type: 'json' }; export default { lint: { extends: [remandLintAll] } };",
        ),
    ] {
        let tmp = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        write_file(tmp.path(), file, content);
        assert!(
            detect_remand_lint_active(tmp.path()),
            "expected remand_lint_active for {file}"
        );
    }
}

#[test]
fn ts_adapter_fallbacks_go_vet_toggle_and_zero_exit_malformed_json_guard() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    write_file(root, "package.json", r#"{"name":"plain"}"#);
    write_file(root, "src/index.ts", "export const x = 1;\n");

    let stack = DetectedStack {
        language: "ts".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
        has_tests: false,
        suppressed_ts_rules: std::collections::HashSet::new(),
    };

    let bad_ts_runner = FakeRunner::new(
        &["oxlint"],
        vec![Ok(CommandOutput {
            status: 0,
            stdout: "not-json output".to_owned(),
            stderr: String::new(),
        })],
    );
    let ts_adapter = TsAdapter::with_runner(bad_ts_runner);
    let bad_out = ts_adapter.check(&stack, &RemandConfig::default(), None);
    assert_eq!(bad_out.diagnostics.len(), 1);
    assert_eq!(bad_out.diagnostics[0].action, AgentAction::Fix);

    let go_stack = DetectedStack {
        language: "go".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
        has_tests: false,
        suppressed_ts_rules: std::collections::HashSet::new(),
    };
    let mut cfg = RemandConfig::default();
    cfg.adapters.go.allow_go_vet_fallback = true;
    let go_runner = FakeRunner::new(
        &["go", "gofmt"],
        vec![
            Ok(CommandOutput {
                status: 1,
                stdout: String::new(),
                stderr: "# example.com/app\nmain.go:10:2: printf format mismatch\n".to_owned(),
            }),
            Ok(CommandOutput {
                status: 0,
                stdout: String::new(),
                stderr: String::new(),
            }),
        ],
    );
    let go_adapter = GoAdapter::with_runner(go_runner);
    let go_out = go_adapter.check(&go_stack, &cfg, None);
    assert_eq!(go_out.diagnostics.len(), 1);
    assert_eq!(go_out.diagnostics[0].rule_id, "go-vet");
    assert_eq!(go_out.diagnostics[0].file, "main.go");
    assert_eq!(go_out.diagnostics[0].line, 10);

    let mut quiet_cfg = RemandConfig::default();
    quiet_cfg.gate.fail_on_missing_tool = false;
    let missing_go = GoAdapter::with_runner(FakeRunner::new(&[], vec![]));
    assert!(
        missing_go
            .check(&go_stack, &quiet_cfg, None)
            .diagnostics
            .is_empty()
    );

    let mut toggle_cfg = RemandConfig::default();
    toggle_cfg.adapters.ts.enabled = Toggle::Disabled;
    toggle_cfg.adapters.go.enabled = Toggle::Enabled;
    let toggled = detect_stacks(root, &toggle_cfg);
    assert_eq!(toggled.len(), 1);
    assert_eq!(toggled[0].language, "go");
}

#[test]
fn golangci_lint_v2_flag_selected_when_version_reports_v2() {
    let stack = DetectedStack {
        language: "go".to_owned(),
        root: PathBuf::from("/repo"),
        scope: ".".to_owned(),
        has_tests: false,
        suppressed_ts_rules: std::collections::HashSet::new(),
    };
    let runner = FakeRunner::new(
        &["golangci-lint", "gofmt"],
        vec![
            Ok(CommandOutput {
                status: 0,
                stdout: "golangci-lint has version 2.1.0 built with go1.24\n".to_owned(),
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
    );
    let adapter = GoAdapter::with_runner(runner);
    let out = adapter.check(&stack, &RemandConfig::default(), None);
    assert!(out.diagnostics.is_empty());
    let calls = adapter.runner().recorded_calls();
    assert_eq!(calls[1].args, vec!["run", "--output.json.path=stdout"]);
}

#[test]
fn python_adapter_respects_existing_ruff_config_without_injecting_select() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    write_file(
        root,
        "pyproject.toml",
        "[project]\nname = \"svc\"\n\n[tool.ruff]\nline-length = 88\n",
    );
    assert!(has_ruff_config(root));
    let stack = DetectedStack {
        language: "python".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
        has_tests: false,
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
    let out = adapter.check(&stack, &RemandConfig::default(), None);
    assert!(out.diagnostics.is_empty());
    let calls = adapter.runner().recorded_calls();
    assert!(!calls[0].args.contains(&"--select".to_owned()));
}

#[test]
fn deleted_only_source_file_triggers_full_stack_check_for_ts_and_rust() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    write_file(root, "package.json", r#"{"name":"app"}"#);
    write_file(root, "Cargo.toml", "[package]\nname = \"app\"\n");

    let ts_stack = DetectedStack {
        language: "ts".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
        has_tests: false,
        suppressed_ts_rules: std::collections::HashSet::new(),
    };
    let ts_runner = FakeRunner::new(
        &["oxlint"],
        vec![Ok(CommandOutput {
            status: 0,
            stdout: r#"{"diagnostics":[]}"#.to_owned(),
            stderr: String::new(),
        })],
    );
    let ts_adapter = TsAdapter::with_runner(ts_runner);
    let deleted_ts = [PathBuf::from("src/deleted.ts")];
    let ts_out = ts_adapter.check(&ts_stack, &RemandConfig::default(), Some(&deleted_ts));
    assert!(ts_out.diagnostics.is_empty());
    let ts_calls = ts_adapter.runner().recorded_calls();
    assert_eq!(ts_calls.len(), 1);
    assert_eq!(ts_calls[0].args, vec!["--format", "json", "."]);

    let rust_stack = DetectedStack {
        language: "rust".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
        has_tests: false,
        suppressed_ts_rules: std::collections::HashSet::new(),
    };
    let rust_runner = FakeRunner::new(
        &["cargo"],
        vec![
            Ok(CommandOutput {
                status: 0,
                stdout: String::new(),
                stderr: String::new(),
            }),
            Ok(CommandOutput {
                status: 0,
                stdout: String::new(),
                stderr: String::new(),
            }),
        ],
    );
    let rust_adapter = RustAdapter::with_runner(rust_runner);
    let deleted_rs = [PathBuf::from("src/old.rs")];
    let rust_out = rust_adapter.check(&rust_stack, &RemandConfig::default(), Some(&deleted_rs));
    assert!(rust_out.diagnostics.is_empty());
    let rust_calls = rust_adapter.runner().recorded_calls();
    assert_eq!(rust_calls.len(), 2);
    assert_eq!(rust_calls[0].args[0], "clippy");
}

#[test]
fn detect_stacks_polyglot_root_ignores_non_js_files_in_tests_for_ts_has_tests() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    write_file(root, "package.json", r#"{"name":"polyglot"}"#);
    write_file(root, "Cargo.toml", "[package]\nname = \"polyglot\"\n");
    write_file(root, "tests/integration.rs", "#[test]\nfn ok() {}\n");
    write_file(root, "tests/README.md", "# tests\n");

    let stacks = detect_stacks(root, &RemandConfig::default());
    let ts_stack = stacks.iter().find(|s| s.language == "ts");
    let rust_stack = stacks.iter().find(|s| s.language == "rust");
    assert_eq!(ts_stack.map(|s| s.has_tests), Some(false));
    assert_eq!(rust_stack.map(|s| s.has_tests), Some(true));
}

#[test]
fn ts_adapter_falls_back_to_eslint_when_vp_and_oxlint_missing() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    write_file(root, "package.json", r#"{"name":"eslint-app"}"#);
    let stack = DetectedStack {
        language: "ts".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
        has_tests: false,
        suppressed_ts_rules: std::collections::HashSet::new(),
    };
    let eslint_json = r#"[
        {
            "filePath": "src/app.ts",
            "messages": [
                {
                    "ruleId": "remand-lint/no-fixed-sleep",
                    "severity": 2,
                    "message": "Fixed sleep detected",
                    "line": 4,
                    "column": 3
                }
            ]
        }
    ]"#;
    let runner = FakeRunner::new(
        &["eslint"],
        vec![Ok(CommandOutput {
            status: 1,
            stdout: eslint_json.to_owned(),
            stderr: String::new(),
        })],
    );
    let adapter = TsAdapter::with_runner(runner);
    let out = adapter.check(&stack, &RemandConfig::default(), None);
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].rule_id, "RMD-TS-002");
    assert_eq!(out.diagnostics[0].file, "src/app.ts");
    let calls = adapter.runner().recorded_calls();
    assert_eq!(
        calls[0].program,
        root.join("node_modules").join(".bin").join("eslint")
    );
    assert_eq!(calls[0].args, vec!["--format", "json", "."]);
}

struct OutputFileRunner {
    calls: std::sync::Mutex<Vec<remand_adapters::CommandSpec>>,
    json_payload: Option<String>,
    stdout: String,
}

impl remand_adapters::CommandRunner for OutputFileRunner {
    fn exists(&self, program: &std::path::Path, _cwd: &std::path::Path) -> bool {
        program.file_name().and_then(|n| n.to_str()) == Some("vp")
    }

    fn run(
        &self,
        spec: &remand_adapters::CommandSpec,
    ) -> Result<CommandOutput, remand_adapters::ProcessError> {
        if let Ok(mut guard) = self.calls.lock() {
            guard.push(spec.clone());
        }
        if let Some(payload) = &self.json_payload
            && let Some(path) = spec
                .args
                .iter()
                .find_map(|arg| arg.strip_prefix("--outputFile="))
        {
            std::fs::write(path, payload).map_err(|source| {
                remand_adapters::ProcessError::Spawn {
                    program: spec.program.display().to_string(),
                    source,
                }
            })?;
        }
        Ok(CommandOutput {
            status: 0,
            stdout: self.stdout.clone(),
            stderr: String::new(),
        })
    }
}

#[test]
fn ts_adapter_test_reads_output_file_when_vp_emits_banner_stdout() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    write_file(
        root,
        "package.json",
        r#"{"name":"vp-app","devDependencies":{"vite-plus":"1.0.0"}}"#,
    );
    let stack = DetectedStack {
        language: "ts".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
        has_tests: true,
        suppressed_ts_rules: std::collections::HashSet::new(),
    };

    let json = r#"{"numPassedTests":35,"numFailedTests":0,"numPendingTests":1,"numTodoTests":2}"#;
    let runner = OutputFileRunner {
        calls: std::sync::Mutex::new(Vec::new()),
        json_payload: Some(json.to_owned()),
        stdout: "JSON report written to /tmp/report.json\n".to_owned(),
    };
    let adapter = TsAdapter::with_runner(runner);
    let receipt = match adapter.test(&stack, &RemandConfig::default(), &[]) {
        Ok(r) => r,
        Err(err) => panic!("expected vp test receipt from --outputFile: {err}"),
    };
    assert_eq!(receipt.passed, 35);
    assert_eq!(receipt.failed, 0);
    assert_eq!(receipt.skipped, 3);
    let recorded = match adapter.runner().calls.lock() {
        Ok(g) => g.clone(),
        Err(err) => panic!("mutex poisoned: {err}"),
    };
    assert!(
        recorded[0]
            .args
            .iter()
            .any(|arg| arg.starts_with("--outputFile="))
    );

    let fallback_runner = OutputFileRunner {
        calls: std::sync::Mutex::new(Vec::new()),
        json_payload: None,
        stdout: json.to_owned(),
    };
    let fallback_adapter = TsAdapter::with_runner(fallback_runner);
    let fallback_receipt = match fallback_adapter.test(&stack, &RemandConfig::default(), &[]) {
        Ok(r) => r,
        Err(err) => panic!("expected stdout JSON fallback receipt: {err}"),
    };
    assert_eq!(fallback_receipt.passed, 35);
    assert_eq!(fallback_receipt.skipped, 3);
}
