use std::path::PathBuf;

use remand_adapters::tools::{ToolError, ToolId};
use remand_adapters::{
    CommandOutput, DetectedStack, LanguageAdapter, RustAdapter, TsAdapter, parse_clippy_json,
    required_tools_for_stacks,
};
use remand_core::catalog::{AgentAction, Domain};
use remand_core::config::RemandConfig;

use super::common::{FakeRunner, FakeToolProvisioner, ok_out, write_file};
use super::opts;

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

    // INVARIANT: clippy must never receive --fix even when opts.fix is true.
    let clippy_adapter = RustAdapter::with_runner_and_tools(
        FakeRunner::new(&["cargo", "rustfmt"], vec![ok_out(""), ok_out("")]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let mut fix_opts = opts(root);
    fix_opts.fix = true;
    let _ = clippy_adapter.lint(&stack, &RemandConfig::default(), &fix_opts);
    // WHY: without ignored .rs files, write-mode fmt delegates to cargo fmt --all.
    let _ = clippy_adapter.fmt(&stack, &RemandConfig::default(), false, &opts(root));
    let calls = clippy_adapter.runner().recorded_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].args[0], "clippy");
    assert!(!calls[0].args.contains(&"--fix".to_owned()));
    assert_eq!(calls[1].program, PathBuf::from("cargo"));
    assert_eq!(calls[1].args, vec!["fmt", "--all"]);

    // INVARIANT: adding an ignored .rs file switches write-mode fmt to rustfmt --edition <ed> on non-ignored files only.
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
fn required_tools_for_stacks_deduplicates_and_tracks_type_aware() {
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
    ];
    let tools = required_tools_for_stacks(&stacks, &RemandConfig::default(), root);
    assert_eq!(tools, vec![ToolId::Oxc { type_aware: true }, ToolId::Cargo]);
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

#[test]
fn rust_dedupe_keeps_suppression_on_denied_clippy_but_not_on_compile_error() {
    let tmp = match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(
        root,
        "Cargo.toml",
        concat!(
            "[package]\nname = \"demo\"\nedition = \"2024\"\n\n",
            "[lints.clippy]\n",
            "unwrap_used = \"deny\"\n",
            "expect_used = \"deny\"\n",
            "todo = \"deny\"\n",
            "unimplemented = \"deny\"\n",
            "dbg_macro = \"deny\"\n",
        ),
    );
    let stack = DetectedStack {
        language: "rust".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };

    let denied_ndjson = concat!(
        r#"{"reason":"compiler-message","message":{"message":"used `unwrap()`","code":{"code":"clippy::unwrap_used"},"level":"error","spans":[{"file_name":"src/lib.rs","is_primary":true,"line_start":1,"column_start":1,"line_end":1,"column_end":5,"suggested_replacement":null}],"children":[]}}"#,
        "\n",
    );
    let denied_adapter = RustAdapter::with_runner_and_tools(
        FakeRunner::new(
            &["cargo"],
            vec![Ok(CommandOutput {
                status: 101,
                stdout: denied_ndjson.to_owned(),
                stderr: String::new(),
            })],
        ),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let denied_out = denied_adapter.lint(&stack, &RemandConfig::default(), &opts(root));
    assert!(
        denied_out
            .suppressed_guard_rules_by_stack
            .get(&("rust".to_owned(), ".".to_owned()))
            .is_some_and(|s| s.contains("RMD-INT-002")),
        "denied clippy lint exiting 101 should keep RMD-INT-002 suppressed"
    );

    let compile_err_ndjson = concat!(
        r#"{"reason":"compiler-message","message":{"message":"cannot find value `x` in this scope","code":{"code":"E0425"},"level":"error","spans":[{"file_name":"src/lib.rs","is_primary":true,"line_start":1,"column_start":1,"line_end":1,"column_end":2,"suggested_replacement":null}],"children":[]}}"#,
        "\n",
    );
    let err_adapter = RustAdapter::with_runner_and_tools(
        FakeRunner::new(
            &["cargo"],
            vec![Ok(CommandOutput {
                status: 101,
                stdout: compile_err_ndjson.to_owned(),
                stderr: String::new(),
            })],
        ),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let err_out = err_adapter.lint(&stack, &RemandConfig::default(), &opts(root));
    assert!(
        err_out.suppressed_guard_rules_by_stack.is_empty(),
        "rustc E0425 compile error must not suppress RMD-INT-002"
    );
}
