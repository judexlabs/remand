mod common;

use std::path::{Path, PathBuf};

use common::{FakeRunner, FakeToolProvisioner, ok_out, write_file};
use remand_adapters::tools::ToolError;
use remand_adapters::{
    AdapterRunOptions, CommandOutput, DetectedStack, LanguageAdapter, TsAdapter,
};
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
    assert!(skip_out.suppressed_guard_rules_by_stack.is_empty());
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
    assert!(missing_out.suppressed_guard_rules_by_stack.is_empty());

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
    assert!(crash_out.suppressed_guard_rules_by_stack.is_empty());
}

#[test]
fn config_only_changes_trigger_full_check_in_ts_adapter() {
    let tmp = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(root, "package.json", r#"{"name":"app"}"#);
    write_file(root, "tsconfig.build.json", "{}");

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
}
