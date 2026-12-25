mod common;

use std::path::{Path, PathBuf};

use common::{FakeRunner, FakeToolProvisioner, ok_out, write_file};
use remand_adapters::tools::{ToolError, ToolId};
use remand_adapters::{
    AdapterRunOptions, CommandOutput, DetectedStack, GoAdapter, LanguageAdapter, PythonAdapter,
    TsAdapter,
};
use remand_core::catalog::AgentAction;
use remand_core::config::RemandConfig;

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
fn ts_adapter_does_not_suppress_on_skip_missing_tool_or_crash() {
    let tmp = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let repo_root = tmp.path();
    let cache_root = repo_root.join(".fake-tools");
    let stack = DetectedStack {
        language: "ts".to_owned(),
        root: repo_root.join("apps/web"),
        scope: "apps/web".to_owned(),
    };

    let skip_adapter = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let docs = [PathBuf::from("docs/readme.md")];
    let mut skip_opts = opts(repo_root);
    skip_opts.changed_files = Some(&docs);
    let skip_out = skip_adapter.lint(&stack, &RemandConfig::default(), &skip_opts);
    assert!(skip_out.suppressed_ts_rules_by_scope.is_empty());
    assert!(skip_adapter.tools().recorded_requests().is_empty());

    let missing_adapter = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![]),
        FakeToolProvisioner::with_defaults(&cache_root).with_override("oxc", || {
            Err(ToolError::OfflineOrDisabled {
                tool: "oxc".to_owned(),
                detail: "offline".to_owned(),
            })
        }),
    );
    let missing_out = missing_adapter.lint(&stack, &RemandConfig::default(), &opts(repo_root));
    assert!(
        missing_out
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-ENV-001")
    );
    assert!(missing_out.suppressed_ts_rules_by_scope.is_empty());

    let crash_adapter = TsAdapter::with_runner_and_tools(
        FakeRunner::new(
            &[],
            vec![Ok(CommandOutput {
                status: 2,
                stdout: String::new(),
                stderr: "config error".to_owned(),
            })],
        ),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let crash_out = crash_adapter.lint(&stack, &RemandConfig::default(), &opts(repo_root));
    assert!(crash_out.suppressed_ts_rules_by_scope.is_empty());
}

#[test]
fn go_adapter_emits_rmd_env_001_when_gofmt_is_missing() {
    let tmp = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(root, "main.go", "package main\n");

    let stack = DetectedStack {
        language: "go".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let adapter = GoAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![]),
        FakeToolProvisioner::with_defaults(&cache_root).with_override("gofmt", || {
            Err(ToolError::MissingRuntime {
                tool: "gofmt".to_owned(),
                runtime: "gofmt".to_owned(),
                detail: "not found on PATH".to_owned(),
            })
        }),
    );
    let diags = adapter.fmt(&stack, &RemandConfig::default(), true, &opts(root));
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].rule_id, "RMD-ENV-001");
    assert_eq!(diags[0].action, AgentAction::EscalateToHuman);
    assert!(diags[0].summary.contains("gofmt"));
}

#[test]
fn config_only_changes_trigger_full_check_in_ts_python_and_go_adapters() {
    let tmp = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(root, "package.json", r#"{"name":"app"}"#);
    write_file(root, "tsconfig.build.json", "{}");
    write_file(root, "pyproject.toml", "[project]\nname='app'\n");
    write_file(root, "go.mod", "module example.com/app\n");
    write_file(root, "main.go", "package main\n");

    let ts_stack = DetectedStack {
        language: "ts".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    for changed in ["package.json", "tsconfig.build.json"] {
        let ts_adapter = TsAdapter::with_runner_and_tools(
            FakeRunner::new(&[], vec![ok_out(r#"{"diagnostics":[]}"#)]),
            FakeToolProvisioner::with_defaults(&cache_root),
        );
        let list = [PathBuf::from(changed)];
        let mut ts_opts = opts(root);
        ts_opts.changed_files = Some(&list);
        let _ = ts_adapter.lint(&ts_stack, &RemandConfig::default(), &ts_opts);
        let calls = ts_adapter.runner().recorded_calls();
        assert_eq!(calls.len(), 1, "expected full check for {changed}");
        assert_eq!(calls[0].args.last().map(String::as_str), Some("."));
    }

    let py_stack = DetectedStack {
        language: "python".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let py_adapter = PythonAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![ok_out("[]")]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let py_changed = [PathBuf::from("pyproject.toml")];
    let mut py_opts = opts(root);
    py_opts.changed_files = Some(&py_changed);
    let _ = py_adapter.lint(&py_stack, &RemandConfig::default(), &py_opts);
    let py_calls = py_adapter.runner().recorded_calls();
    assert_eq!(py_calls.len(), 1);
    assert_eq!(py_calls[0].args.last().map(String::as_str), Some("."));

    let go_stack = DetectedStack {
        language: "go".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let go_adapter = GoAdapter::with_runner_and_tools(
        FakeRunner::new(&["gofmt"], vec![ok_out(r#"{"issues":[]}"#), ok_out("")]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let go_changed = [PathBuf::from("go.mod")];
    let mut go_opts = opts(root);
    go_opts.changed_files = Some(&go_changed);
    let _ = go_adapter.lint(&go_stack, &RemandConfig::default(), &go_opts);
    let _ = go_adapter.fmt(&go_stack, &RemandConfig::default(), true, &go_opts);
    let go_calls = go_adapter.runner().recorded_calls();
    assert_eq!(go_calls.len(), 2);
    assert_eq!(go_calls[1].args, vec!["-l", "main.go"]);
    assert_eq!(
        go_adapter.tools().recorded_requests(),
        vec![(ToolId::GolangciLint, false), (ToolId::Gofmt, false)]
    );
}
