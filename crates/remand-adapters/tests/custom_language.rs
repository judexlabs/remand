mod common;

use std::path::{Path, PathBuf};

use common::{FakeRunner, FakeToolProvisioner, ok_out, write_file};
use remand_adapters::custom::{CustomDiagDefaults, CustomLanguageAdapter};
use remand_adapters::tools::{ToolError, ToolId, ToolResolution};
use remand_adapters::{
    AdapterRunOptions, CommandOutput, DetectedStack, LanguageAdapter, ProcessError,
    required_tools_for_stacks, run_adapters_check, run_adapters_fmt,
};
use remand_core::catalog::{AgentAction, Domain};
use remand_core::config::{
    CustomArchiveKind, CustomFmtCheckFormat, CustomFmtConfig, CustomLanguageConfig,
    CustomLintConfig, CustomLintFormat, CustomToolConfig, CustomToolProvider, RemandConfig, Toggle,
};

fn opts<'a>(repo_root: &'a Path, changed_files: Option<&'a [PathBuf]>) -> AdapterRunOptions<'a> {
    AdapterRunOptions {
        repo_root,
        changed_files,
        fix: false,
        include_fmt: false,
        offline: false,
    }
}

fn stack(language: &str, root: &Path, scope: &str) -> DetectedStack {
    DetectedStack {
        language: language.to_owned(),
        root: root.to_path_buf(),
        scope: scope.to_owned(),
    }
}

fn cfg_for(id: &str, custom: CustomLanguageConfig) -> RemandConfig {
    let mut cfg = RemandConfig::default();
    cfg.languages.custom.insert(id.to_owned(), custom);
    cfg
}

fn to_owned_vec(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn lint_cfg(
    command: &[&str],
    fix_command: Option<&[&str]>,
    format: CustomLintFormat,
    regex: Option<&str>,
    defaults: Option<&CustomDiagDefaults>,
) -> CustomLanguageConfig {
    CustomLanguageConfig {
        enabled: Toggle::Enabled,
        extensions: vec![".sql".to_owned()],
        lint: Some(CustomLintConfig {
            command: to_owned_vec(command),
            fix_command: fix_command.map(to_owned_vec),
            format,
            regex: regex.map(str::to_owned),
            why: defaults.map(|d| d.why.clone()),
            fix: defaults.map(|d| d.fix.clone()),
            do_not: defaults.map(|d| d.do_not.clone()),
        }),
        ..CustomLanguageConfig::default()
    }
}

fn fmt_cfg(cmd: &[&str], check: &[&str], format: CustomFmtCheckFormat) -> CustomFmtConfig {
    CustomFmtConfig {
        command: to_owned_vec(cmd),
        check_command: Some(to_owned_vec(check)),
        check_format: format,
    }
}

fn make_adapter(
    id: &str,
    root: &Path,
    existing: &[&str],
    responses: Vec<Result<CommandOutput, ProcessError>>,
) -> CustomLanguageAdapter<FakeRunner, FakeToolProvisioner> {
    CustomLanguageAdapter::with_runner_and_tools(
        id,
        FakeRunner::new(existing, responses),
        FakeToolProvisioner::with_defaults(root),
    )
}

fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    }
}

#[test]
fn custom_lint_exit_code_emits_scope_diagnostic_with_guidance() {
    let tmp = tempdir();
    let root = tmp.path();
    let d = CustomDiagDefaults {
        why: "SQL must remain deterministic.".to_owned(),
        fix: "Fix the reported SQL issue.".to_owned(),
        do_not: "Suppress SQL lint warnings inline.".to_owned(),
    };
    let cfg = cfg_for(
        "sql",
        lint_cfg(
            &["sql-check", "{files}"],
            None,
            CustomLintFormat::ExitCode,
            None,
            Some(&d),
        ),
    );
    let err_out = CommandOutput {
        status: 1,
        stdout: String::new(),
        stderr: "syntax error near SELECT".to_owned(),
    };
    let adapter = make_adapter("sql", root, &["sql-check"], vec![Ok(err_out)]);
    let out = adapter.lint(&stack("sql", root, "."), &cfg, &opts(root, None));
    assert_eq!(out.diagnostics.len(), 1);
    let diag = &out.diagnostics[0];
    assert_eq!(
        (diag.domain, diag.action),
        (Domain::Correctness, AgentAction::Fix)
    );
    assert_eq!(diag.file, ".");
    assert!(diag.summary.contains("syntax error near SELECT"));
    assert_eq!(
        (diag.why.as_str(), diag.fix.as_str(), diag.do_not.as_str()),
        (d.why.as_str(), d.fix.as_str(), d.do_not.as_str())
    );
}

#[test]
fn custom_lint_nonzero_with_zero_parsed_findings_emits_crash_diagnostic() {
    let tmp = tempdir();
    let root = tmp.path();
    let cases = [
        (
            CustomLintFormat::Sarif,
            None,
            r#"{"version":"2.1.0","runs":[{"results":[]}]}"#,
        ),
        (CustomLintFormat::Json, None, r#"{"diagnostics":[]}"#),
        (
            CustomLintFormat::Regex,
            Some(r"^(?P<file>[^:]+):(?P<message>.+)$"),
            "fatal config broken",
        ),
    ];
    for (format, regex, stdout) in cases {
        let cfg = cfg_for(
            "sql",
            lint_cfg(&["sql-lint", "{files}"], None, format, regex, None),
        );
        let fail = CommandOutput {
            status: 2,
            stdout: stdout.to_owned(),
            stderr: "boom".to_owned(),
        };
        let adapter = make_adapter("sql", root, &["sql-lint"], vec![Ok(fail)]);
        let out = adapter.lint(&stack("sql", root, "."), &cfg, &opts(root, None));
        assert_eq!(out.diagnostics.len(), 1, "format={format:?}");
        assert_eq!(out.diagnostics[0].rule_id, "adapter/sql/crash");
        assert_eq!(out.diagnostics[0].domain, Domain::Integrity);
    }
}

#[test]
fn custom_fmt_check_handles_list_files_and_exit_code_and_runs_write_command() {
    let tmp = tempdir();
    let root = tmp.path();
    let mut list_custom = lint_cfg(&["x"], None, CustomLintFormat::ExitCode, None, None);
    list_custom.lint = None;
    list_custom.fmt = Some(fmt_cfg(
        &["sqlfmt", "{files}"],
        &["sqlfmt", "--check", "{files}"],
        CustomFmtCheckFormat::ListFiles,
    ));
    let list_cfg = cfg_for("sql", list_custom);
    let listed = CommandOutput {
        status: 1,
        stdout: "db/a.sql\ndb/b.sql\n".to_owned(),
        stderr: String::new(),
    };
    let adapter_list = make_adapter("sql", root, &["sqlfmt"], vec![Ok(listed), ok_out("")]);
    let sql = stack("sql", root, ".");
    let list_diags = adapter_list.fmt(&sql, &list_cfg, true, &opts(root, None));
    assert_eq!(list_diags.len(), 2);
    assert_eq!(
        (
            list_diags[0].rule_id.as_str(),
            list_diags[0].file.as_str(),
            list_diags[1].file.as_str()
        ),
        ("sql/format", "db/a.sql", "db/b.sql")
    );
    assert_eq!(list_diags[0].domain, Domain::Entropy);
    assert!(
        adapter_list
            .fmt(&sql, &list_cfg, false, &opts(root, None))
            .is_empty()
    );
    let calls = adapter_list.runner().recorded_calls();
    assert_eq!(
        (calls[0].args.as_slice(), calls[1].args.as_slice()),
        (
            &["--check".to_owned(), ".".to_owned()][..],
            &[".".to_owned()][..]
        )
    );

    let mut exit_custom = lint_cfg(&["x"], None, CustomLintFormat::ExitCode, None, None);
    exit_custom.lint = None;
    exit_custom.fmt = Some(fmt_cfg(
        &["sqlfmt", "{files}"],
        &["sqlfmt", "--diff", "{files}"],
        CustomFmtCheckFormat::ExitCode,
    ));
    let diff = CommandOutput {
        status: 1,
        stdout: String::new(),
        stderr: "would reformat".to_owned(),
    };
    let adapter_exit = make_adapter("sql", root, &["sqlfmt"], vec![Ok(diff)]);
    let exit_diags = adapter_exit.fmt(&sql, &cfg_for("sql", exit_custom), true, &opts(root, None));
    assert_eq!(exit_diags.len(), 1);
    assert_eq!(
        (exit_diags[0].rule_id.as_str(), exit_diags[0].file.as_str()),
        ("sql/format", ".")
    );
}

#[test]
fn custom_command_substitutes_files_with_spaces_and_shell_metacharacters_safely() {
    let tmp = tempdir();
    let root = tmp.path();
    let tricky = "src/my file$(whoami).sql";
    write_file(root, tricky, "SELECT 1;\n");
    let cfg = cfg_for(
        "sql",
        lint_cfg(
            &[
                "sql-lint", "--root", "{root}", "--config", "{config}", "{files}",
            ],
            Some(&["sql-lint", "--fix", "{files}"]),
            CustomLintFormat::ExitCode,
            None,
            None,
        ),
    );
    let adapter = make_adapter("sql", root, &["sql-lint"], vec![ok_out(""), ok_out("")]);
    let changed = vec![PathBuf::from(tricky)];
    let sql = stack("sql", root, ".");
    assert!(
        adapter
            .lint(&sql, &cfg, &opts(root, Some(&changed)))
            .diagnostics
            .is_empty()
    );
    let mut fix_opts = opts(root, Some(&changed));
    fix_opts.fix = true;
    assert!(adapter.lint(&sql, &cfg, &fix_opts).diagnostics.is_empty());
    let calls = adapter.runner().recorded_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].program, PathBuf::from("sql-lint"));
    assert_eq!(
        calls[0].args,
        vec![
            "--root".to_owned(),
            root.to_string_lossy().into_owned(),
            "--config".to_owned(),
            root.join("remand.toml").to_string_lossy().into_owned(),
            tricky.to_owned()
        ]
    );
    assert_eq!(calls[1].args, vec!["--fix", tricky]);
}

#[test]
fn custom_expand_files_chunks_large_file_lists_within_argv_budget() {
    let tmp = tempdir();
    let root = tmp.path();
    let count = 350usize;
    let mut responses = Vec::new();
    for idx in 0..count {
        write_file(
            root,
            &format!("migrations/batch_{idx:03}_{}.sql", "long_segment".repeat(6)),
            "SELECT 1;\n",
        );
        if idx < 10 {
            responses.push(ok_out(""));
        }
    }
    let mut custom = lint_cfg(
        &["sql-lint", "{files}"],
        None,
        CustomLintFormat::ExitCode,
        None,
        None,
    );
    custom.expand_files = true;
    let adapter = make_adapter("sql", root, &["sql-lint"], responses);
    assert!(
        adapter
            .lint(
                &stack("sql", root, "."),
                &cfg_for("sql", custom),
                &opts(root, None)
            )
            .diagnostics
            .is_empty()
    );
    let calls = adapter.runner().recorded_calls();
    assert!(
        calls.len() >= 2,
        "expected chunked calls, got {}",
        calls.len()
    );
    let max_bytes = if cfg!(windows) { 6_000 } else { 16_384 };
    let total_files: usize = calls
        .iter()
        .map(|call| {
            let arg_bytes: usize = call.args.iter().map(|a| a.len().saturating_add(1)).sum();
            assert!(arg_bytes <= max_bytes, "chunk {arg_bytes} > {max_bytes}");
            call.args.len()
        })
        .sum();
    assert_eq!(total_files, count);
}

#[test]
fn custom_manifest_only_language_runs_on_manifest_change_and_expand_files() {
    let tmp = tempdir();
    let root = tmp.path();
    let proto_root = root.join("proto");
    write_file(&proto_root, "buf.yaml", "version: v2\n");
    let mut custom = lint_cfg(
        &["buf", "lint", "{files}"],
        None,
        CustomLintFormat::ExitCode,
        None,
        None,
    );
    custom.extensions.clear();
    custom.manifests = vec!["buf.yaml".to_owned()];
    custom.expand_files = true;
    let cfg = cfg_for("proto", custom);
    let proto = stack("proto", &proto_root, "proto");
    let adapter = make_adapter("proto", root, &["buf"], vec![ok_out(""), ok_out("")]);

    let unrelated = vec![PathBuf::from("proto/README.md")];
    let other_pkg = vec![PathBuf::from("other/buf.yaml")];
    assert!(
        adapter
            .lint(&proto, &cfg, &opts(root, Some(&unrelated)))
            .diagnostics
            .is_empty()
    );
    assert!(
        adapter
            .lint(&proto, &cfg, &opts(root, Some(&other_pkg)))
            .diagnostics
            .is_empty()
    );
    assert!(adapter.runner().recorded_calls().is_empty());

    let manifest_changed = vec![PathBuf::from("proto/buf.yaml")];
    assert!(
        adapter
            .lint(&proto, &cfg, &opts(root, Some(&manifest_changed)))
            .diagnostics
            .is_empty()
    );
    assert!(
        adapter
            .lint(&proto, &cfg, &opts(root, None))
            .diagnostics
            .is_empty()
    );
    let calls = adapter.runner().recorded_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].args, vec!["lint", "."]);
    assert_eq!(calls[1].args, vec!["lint", "."]);
}

#[test]
fn custom_language_with_managed_binary_tool_resolves_bin_template() {
    let tmp = tempdir();
    let root = tmp.path();
    let managed_bin = root.join("cache/binary/sql/1.0.0/sqlfluff");
    let mut custom = lint_cfg(
        &["{bin}", "lint", "{files}"],
        None,
        CustomLintFormat::Json,
        None,
        None,
    );
    custom.tool = Some(CustomToolConfig {
        provider: CustomToolProvider::Binary,
        bin: "sqlfluff".to_owned(),
        version: Some("1.0.0".to_owned()),
        url: Some("https://example.com/sqlfluff.tar.gz".to_owned()),
        sha256: Some("a".repeat(64)),
        archive: Some(CustomArchiveKind::TarGz),
        packages: Default::default(),
    });
    custom.fmt = Some(fmt_cfg(
        &["{bin}", "format", "{files}"],
        &["{bin}", "format", "--check", "{files}"],
        CustomFmtCheckFormat::ExitCode,
    ));
    let cfg = cfg_for("sql", custom);
    let stacks = vec![stack("sql", root, ".")];
    assert_eq!(
        required_tools_for_stacks(&stacks, &cfg, root),
        vec![ToolId::Custom("sql".to_owned())]
    );

    let bin_clone = managed_bin.clone();
    let tools = FakeToolProvisioner::with_defaults(root).with_override("sql", move || {
        Ok(ToolResolution {
            bin_path: bin_clone.clone(),
            root_dir: bin_clone
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default(),
            version: "1.0.0".to_owned(),
            provider: "binary",
        })
    });
    let adapter = CustomLanguageAdapter::with_runner_and_tools(
        "sql",
        FakeRunner::new(&[], vec![ok_out(r#"{"diagnostics":[]}"#)]),
        tools,
    );
    let mut run_opts = opts(root, None);
    run_opts.offline = true;
    assert!(
        adapter
            .lint(&stacks[0], &cfg, &run_opts)
            .diagnostics
            .is_empty()
    );
    assert_eq!(
        adapter.tools().recorded_requests(),
        vec![(ToolId::Custom("sql".to_owned()), true)]
    );
    let calls = adapter.runner().recorded_calls();
    assert_eq!(
        (calls.len(), &calls[0].program, calls[0].args.as_slice()),
        (1, &managed_bin, &["lint".to_owned(), ".".to_owned()][..])
    );

    let missing_tools = FakeToolProvisioner::with_defaults(root).with_override("sql", || {
        Err(ToolError::OfflineOrDisabled {
            tool: "sql".to_owned(),
            detail: "not cached".to_owned(),
        })
    });
    let missing_adapter = CustomLanguageAdapter::with_runner_and_tools(
        "sql",
        FakeRunner::new(&[], Vec::new()),
        missing_tools,
    );
    assert_eq!(
        missing_adapter
            .lint(&stacks[0], &cfg, &run_opts)
            .diagnostics[0]
            .rule_id,
        "RMD-ENV-001"
    );
    assert_eq!(
        run_adapters_check(&stacks, &cfg, &run_opts).diagnostics[0].rule_id,
        "RMD-ENV-001"
    );
    assert_eq!(
        run_adapters_fmt(&stacks, &cfg, true, &run_opts)[0].rule_id,
        "RMD-ENV-001"
    );
}
