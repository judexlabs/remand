mod common;

use std::path::{Path, PathBuf};

use common::{FakeRunner, FakeToolProvisioner, ok_out, write_file};
use remand_adapters::tools::{ToolError, ToolId};
use remand_adapters::{
    AdapterRunOptions, CommandOutput, DetectedStack, GoAdapter, LanguageAdapter, RustAdapter,
    TsAdapter, detect_stacks, run_adapters_check,
};
use remand_core::catalog::AgentAction;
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
fn go_vet_fallback_quiet_missing_tool_and_zero_exit_malformed_json_guard() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(root, "package.json", r#"{"name":"plain"}"#);
    write_file(root, "src/index.ts", "export const x = 1;\n");
    write_file(root, "main.go", "package main\n");

    let ts_stack = DetectedStack {
        language: "ts".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let bad_ts = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![ok_out("not-json output")]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let bad_out = bad_ts.lint(&ts_stack, &RemandConfig::default(), &opts(root));
    assert_eq!(bad_out.diagnostics.len(), 1);
    assert_eq!(bad_out.diagnostics[0].action, AgentAction::Fix);

    let go_stack = DetectedStack {
        language: "go".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let mut cfg = RemandConfig::default();
    cfg.languages.go.allow_go_vet_fallback = true;
    let go_adapter = GoAdapter::with_runner_and_tools(
        FakeRunner::new(
            &["go"],
            vec![Ok(CommandOutput {
                status: 1,
                stdout: String::new(),
                stderr: "# example.com/app\nmain.go:10:2: printf format mismatch\n".to_owned(),
            })],
        ),
        FakeToolProvisioner::with_defaults(&cache_root).with_override("golangci-lint", || {
            Err(ToolError::OfflineOrDisabled {
                tool: "golangci-lint".to_owned(),
                detail: "offline".to_owned(),
            })
        }),
    );
    let go_out = go_adapter.lint(&go_stack, &cfg, &opts(root));
    assert_eq!(
        go_adapter.tools().recorded_requests(),
        vec![(ToolId::GolangciLint, false)]
    );
    assert_eq!(go_out.diagnostics.len(), 1);
    assert_eq!(go_out.diagnostics[0].rule_id, "go-vet");
    assert_eq!(go_out.diagnostics[0].file, "main.go");
    assert_eq!(go_out.diagnostics[0].line, 10);

    // Checksum failure must NOT fall back to go vet even when allow_go_vet_fallback = true.
    let tampered_go = GoAdapter::with_runner_and_tools(
        FakeRunner::new(&["go"], vec![]),
        FakeToolProvisioner::with_defaults(&cache_root).with_override("golangci-lint", || {
            Err(ToolError::ChecksumMismatch {
                tool: "golangci-lint".to_owned(),
                expected: "aaa".to_owned(),
                actual: "bbb".to_owned(),
            })
        }),
    );
    let tampered_out = tampered_go.lint(&go_stack, &cfg, &opts(root));
    assert_eq!(tampered_out.diagnostics.len(), 1);
    assert_ne!(tampered_out.diagnostics[0].rule_id, "go-vet");
    assert_eq!(
        tampered_out.diagnostics[0].action,
        AgentAction::EscalateToHuman
    );

    let mut quiet_cfg = RemandConfig::default();
    quiet_cfg.gate.fail_on_missing_tool = false;
    let missing_go = GoAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![]),
        FakeToolProvisioner::with_defaults(&cache_root).with_override("golangci-lint", || {
            Err(ToolError::OfflineOrDisabled {
                tool: "golangci-lint".to_owned(),
                detail: "offline".to_owned(),
            })
        }),
    );
    assert!(
        missing_go
            .lint(&go_stack, &quiet_cfg, &opts(root))
            .diagnostics
            .is_empty()
    );

    let mut toggle_cfg = RemandConfig::default();
    toggle_cfg.languages.ts.enabled = Toggle::Disabled;
    toggle_cfg.languages.go.enabled = Toggle::Enabled;
    let toggled = detect_stacks(root, &toggle_cfg);
    assert_eq!(toggled.len(), 1);
    assert_eq!(toggled[0].language, "go");
}

#[test]
fn deleted_only_source_file_triggers_full_stack_check_for_ts_and_rust() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(root, "package.json", r#"{"name":"app"}"#);
    write_file(root, "Cargo.toml", "[package]\nname = \"app\"\n");

    let ts_stack = DetectedStack {
        language: "ts".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let ts_adapter = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![ok_out(r#"{"diagnostics":[]}"#)]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let deleted_ts = [PathBuf::from("src/deleted.ts")];
    let mut ts_opts = opts(root);
    ts_opts.changed_files = Some(&deleted_ts);
    let ts_out = ts_adapter.lint(&ts_stack, &RemandConfig::default(), &ts_opts);
    assert!(ts_out.diagnostics.is_empty());
    let ts_calls = ts_adapter.runner().recorded_calls();
    assert_eq!(ts_calls.len(), 1);
    assert_eq!(ts_calls[0].args.last().map(String::as_str), Some("."));

    let rust_stack = DetectedStack {
        language: "rust".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let rust_adapter = RustAdapter::with_runner_and_tools(
        FakeRunner::new(&["cargo"], vec![ok_out("")]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let deleted_rs = [PathBuf::from("src/old.rs")];
    let mut rust_opts = opts(root);
    rust_opts.changed_files = Some(&deleted_rs);
    let rust_out = rust_adapter.lint(&rust_stack, &RemandConfig::default(), &rust_opts);
    assert!(rust_out.diagnostics.is_empty());
    let rust_calls = rust_adapter.runner().recorded_calls();
    assert_eq!(rust_calls.len(), 1);
    assert_eq!(rust_calls[0].args[0], "clippy");
}

#[test]
fn detect_stacks_polyglot_root_finds_both_ts_and_rust() {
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
    assert!(stacks.iter().any(|s| s.language == "ts"));
    assert!(stacks.iter().any(|s| s.language == "rust"));
}

#[test]
fn run_adapters_check_honors_include_fmt_flag() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let stacks = vec![DetectedStack {
        language: "unknown".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    }];
    let out = run_adapters_check(&stacks, &RemandConfig::default(), &opts(root));
    assert!(out.diagnostics.is_empty());
}
