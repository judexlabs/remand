use std::path::Path;

use remand_adapters::tools::ToolId;
use remand_adapters::{DetectedStack, LanguageAdapter, TsAdapter, required_tools_for_stacks};
use remand_core::config::{RemandConfig, TsSource};

use super::common::{FakeRunner, FakeToolProvisioner, ok_out, write_file};
use super::opts;

#[test]
fn vite_plus_repo_runs_native_vp_lint_and_fmt_and_skips_managed_oxc() {
    let tmp = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(
        root,
        "package.json",
        r#"{"name":"vp-app","devDependencies":{"vite-plus":"^1.0.0"}}"#,
    );
    write_file(root, "vite.config.ts", "export default {};\n");
    write_file(root, "src/index.ts", "export const x = 1;\n");
    write_file(root, "node_modules/.bin/vp", "#!/bin/sh\n");

    let stack = DetectedStack {
        language: "ts".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let cfg = RemandConfig::default();

    let tools = required_tools_for_stacks(std::slice::from_ref(&stack), &cfg, root);
    assert!(
        !tools.iter().any(|t| matches!(t, ToolId::Oxc { .. })),
        "expected no managed oxc when vite-plus handles both lint and fmt: {tools:?}"
    );

    let print_config = r#"{
        "rules": {
            "remand-lint/no-fixed-sleep": "deny",
            "remand-lint/no-double-type-assertion": "deny",
            "remand-lint/no-unsafe-type-escape": "deny"
        },
        "overrides": [
            {
                "files": ["**/*.test.ts"],
                "rules": {
                    "remand-lint/no-double-type-assertion": "allow"
                }
            }
        ]
    }"#;
    let adapter = TsAdapter::with_runner_and_tools(
        FakeRunner::new(
            &[],
            vec![
                ok_out(r#"{"diagnostics":[]}"#),
                ok_out(print_config),
                ok_out(""),
            ],
        ),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let out = adapter.lint(&stack, &cfg, &opts(root));
    assert!(out.diagnostics.is_empty());
    let suppressed = out
        .suppressed_guard_rules_by_stack
        .get(&("ts".to_owned(), ".".to_owned()))
        .cloned()
        .unwrap_or_default();
    assert!(suppressed.contains("RMD-TST-004"));
    assert!(!suppressed.contains("RMD-INT-002"));

    let fmt_diags = adapter.fmt(&stack, &cfg, true, &opts(root));
    assert!(fmt_diags.is_empty());
    assert!(adapter.tools().recorded_requests().is_empty());

    let calls = adapter.runner().recorded_calls();
    assert_eq!(calls.len(), 3);
    assert!(calls[0].program.ends_with("node_modules/.bin/vp"));
    assert!(
        calls[0].args.starts_with(&[
            "lint".to_owned(),
            "--format".to_owned(),
            "json".to_owned(),
            "--no-error-on-unmatched-pattern".to_owned(),
        ]),
        "unexpected lint args: {:?}",
        calls[0].args
    );
    assert!(!calls[0].args.contains(&"--config".to_owned()));
    assert!(
        !calls[0]
            .args
            .contains(&"--disable-nested-config".to_owned())
    );
    assert!(!calls[0].args.contains(&"--type-aware".to_owned()));
    assert!(!calls[0].args.contains(&"--type-check".to_owned()));
    assert_eq!(calls[1].args, vec!["lint", "--print-config"]);
    assert!(calls[2].program.ends_with("node_modules/.bin/vp"));
    assert_eq!(
        calls[2].args,
        vec![
            "fmt",
            "--check",
            "--no-error-on-unmatched-pattern",
            "src/index.ts",
            "vite.config.ts",
        ]
    );
}

#[test]
fn oxlintrc_only_uses_native_lint_and_managed_fmt() {
    let tmp = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(root, "package.json", r#"{"name":"ox-app"}"#);
    write_file(root, ".oxlintrc.json", r#"{"rules":{}}"#);
    write_file(root, "src/index.ts", "export const x = 1;\n");

    let stack = DetectedStack {
        language: "ts".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let cfg = RemandConfig::default();

    let tools = required_tools_for_stacks(std::slice::from_ref(&stack), &cfg, root);
    assert_eq!(tools, vec![ToolId::Oxc { type_aware: false }]);

    let adapter = TsAdapter::with_runner_and_tools(
        FakeRunner::new(
            &["oxlint"],
            vec![ok_out(r#"{"diagnostics":[]}"#), ok_out("{}"), ok_out("")],
        ),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let _ = adapter.lint(&stack, &cfg, &opts(root));
    let _ = adapter.fmt(&stack, &cfg, true, &opts(root));

    let calls = adapter.runner().recorded_calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0].program, Path::new("oxlint"));
    assert!(!calls[0].args.contains(&"--config".to_owned()));
    assert_eq!(calls[1].args, vec!["--print-config"]);
    assert!(calls[2].program.ends_with("node_modules/.bin/oxfmt"));
    assert!(calls[2].args.contains(&"--config".to_owned()));
}

#[test]
fn managed_override_and_missing_native_config_behave_explicitly() {
    let tmp = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let root = tmp.path();
    let cache_root = root.join(".fake-tools");
    write_file(
        root,
        "package.json",
        r#"{"name":"vp-app","devDependencies":{"vite-plus":"^1.0.0"}}"#,
    );
    write_file(root, "vite.config.ts", "export default {};\n");
    write_file(root, "src/index.ts", "export const x = 1;\n");

    let stack = DetectedStack {
        language: "ts".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    };
    let mut managed_cfg = RemandConfig::default();
    managed_cfg.languages.ts.source = TsSource::Managed;
    let managed = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![ok_out(r#"{"diagnostics":[]}"#)]),
        FakeToolProvisioner::with_defaults(&cache_root),
    );
    let _ = managed.lint(&stack, &managed_cfg, &opts(root));
    let managed_calls = managed.runner().recorded_calls();
    assert_eq!(managed_calls.len(), 1);
    assert!(managed_calls[0].args.contains(&"--config".to_owned()));

    let bare = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    write_file(bare.path(), "package.json", r#"{"name":"bare"}"#);
    write_file(bare.path(), "src/index.ts", "export const x = 1;\n");
    let bare_stack = DetectedStack {
        language: "ts".to_owned(),
        root: bare.path().to_path_buf(),
        scope: ".".to_owned(),
    };
    let mut native_cfg = RemandConfig::default();
    native_cfg.languages.ts.source = TsSource::Native;
    let native = TsAdapter::with_runner_and_tools(
        FakeRunner::new(&[], vec![]),
        FakeToolProvisioner::with_defaults(&bare.path().join(".fake-tools")),
    );
    let out = native.lint(&bare_stack, &native_cfg, &opts(bare.path()));
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].rule_id, "RMD-ENV-001");
}
