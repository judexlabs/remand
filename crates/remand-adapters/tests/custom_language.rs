mod common;

use std::path::{Path, PathBuf};

use common::{FakeRunner, FakeToolProvisioner, ok_out, write_file};
use remand_adapters::custom::{
    CustomDiagDefaults, CustomLanguageAdapter, parse_generic_json_diagnostics,
    parse_regex_diagnostics, parse_sarif_diagnostics,
};
use remand_adapters::tools::{ToolError, ToolId, ToolResolution};
use remand_adapters::{
    AdapterRunOptions, CommandOutput, DetectedStack, LanguageAdapter, required_tools_for_stacks,
    run_adapters_check, run_adapters_fmt,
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

fn sql_stack(root: &Path) -> DetectedStack {
    DetectedStack {
        language: "sql".to_owned(),
        root: root.to_path_buf(),
        scope: ".".to_owned(),
    }
}

fn config_with_custom(id: &str, custom: CustomLanguageConfig) -> RemandConfig {
    let mut cfg = RemandConfig::default();
    cfg.languages.custom.insert(id.to_owned(), custom);
    cfg
}

fn sql_lint_cfg(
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
            command: command.iter().map(|s| (*s).to_owned()).collect(),
            fix_command: fix_command.map(|c| c.iter().map(|s| (*s).to_owned()).collect()),
            format,
            regex: regex.map(str::to_owned),
            why: defaults.map(|d| d.why.clone()),
            fix: defaults.map(|d| d.fix.clone()),
            do_not: defaults.map(|d| d.do_not.clone()),
        }),
        ..CustomLanguageConfig::default()
    }
}

fn sql_fmt_cfg(
    command: &[&str],
    check_command: &[&str],
    check_format: CustomFmtCheckFormat,
) -> CustomFmtConfig {
    CustomFmtConfig {
        command: command.iter().map(|s| (*s).to_owned()).collect(),
        check_command: Some(check_command.iter().map(|s| (*s).to_owned()).collect()),
        check_format,
    }
}

fn tempdir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir failed: {err}"),
    }
}

#[test]
fn custom_lint_parses_sarif_json_regex_and_exit_code_formats() {
    let tmp = tempdir();
    let root = tmp.path();
    let defaults = CustomDiagDefaults {
        why: "SQL must remain deterministic.".to_owned(),
        fix: "Fix the reported SQL issue.".to_owned(),
        do_not: "Suppress SQL lint warnings inline.".to_owned(),
    };

    let sarif = serde_json::json!({
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": { "name": "sqlfluff" } },
            "results": [{
                "ruleId": "LT01",
                "level": "error",
                "message": { "text": "Unnecessary trailing whitespace" },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": format!("file://{}/db/schema.sql", root.display()) },
                        "region": { "startLine": 4, "startColumn": 12, "endLine": 4, "endColumn": 14 }
                    }
                }]
            }]
        }]
    })
    .to_string();
    let sarif_diags = match parse_sarif_diagnostics(&sarif, root, "apps/api", "sql", &defaults) {
        Ok(list) => list,
        Err(err) => panic!("expected SARIF diagnostics: {err}"),
    };
    assert_eq!(sarif_diags.len(), 1);
    assert_eq!(sarif_diags[0].rule_id, "LT01");
    assert_eq!(sarif_diags[0].file, "apps/api/db/schema.sql");
    assert_eq!(
        (
            sarif_diags[0].line,
            sarif_diags[0].col,
            sarif_diags[0].end_line,
            sarif_diags[0].end_col
        ),
        (4, 12, Some(4), Some(14))
    );
    assert_eq!(sarif_diags[0].summary, "Unnecessary trailing whitespace");
    assert_eq!(sarif_diags[0].why, defaults.why);
    assert_eq!(sarif_diags[0].fix, defaults.fix);
    assert_eq!(sarif_diags[0].do_not, defaults.do_not);
    assert_eq!(sarif_diags[0].engine, "sqlfluff");

    let json = serde_json::json!({
        "diagnostics": [{
            "file": "./migrations/001.sql",
            "line": 7,
            "column": 3,
            "rule": "CP01",
            "message": "Keywords must be uppercase"
        }]
    })
    .to_string();
    let json_diags = match parse_generic_json_diagnostics(&json, root, ".", "sql", &defaults) {
        Ok(list) => list,
        Err(err) => panic!("expected generic JSON diagnostics: {err}"),
    };
    assert_eq!(json_diags.len(), 1);
    assert_eq!(json_diags[0].rule_id, "CP01");
    assert_eq!(json_diags[0].file, "migrations/001.sql");
    assert_eq!((json_diags[0].line, json_diags[0].col), (7, 3));
    assert_eq!(json_diags[0].why, defaults.why);
    assert_eq!(json_diags[0].fix, defaults.fix);
    assert_eq!(json_diags[0].do_not, defaults.do_not);

    let regex_output = "migrations/002.sql:9:2:AL01: Missing alias\nignored summary line\n";
    let pattern =
        r"^(?P<file>[^:]+):(?P<line>\d+):(?P<col>\d+):(?P<rule>[A-Z0-9]+):\s*(?P<message>.+)$";
    let regex_diags =
        match parse_regex_diagnostics(regex_output, pattern, root, "svc", "sql", &defaults) {
            Ok(list) => list,
            Err(err) => panic!("expected regex diagnostics: {err}"),
        };
    assert_eq!(regex_diags.len(), 1);
    assert_eq!(regex_diags[0].rule_id, "AL01");
    assert_eq!(regex_diags[0].file, "svc/migrations/002.sql");
    assert_eq!((regex_diags[0].line, regex_diags[0].col), (9, 2));
    assert_eq!(regex_diags[0].summary, "Missing alias");
    assert_eq!(regex_diags[0].why, defaults.why);
    assert_eq!(regex_diags[0].fix, defaults.fix);
    assert_eq!(regex_diags[0].do_not, defaults.do_not);

    let cfg = config_with_custom(
        "sql",
        sql_lint_cfg(
            &["sql-check", "{files}"],
            None,
            CustomLintFormat::ExitCode,
            None,
            Some(&defaults),
        ),
    );
    let runner = FakeRunner::new(
        &["sql-check"],
        vec![Ok(CommandOutput {
            status: 1,
            stdout: String::new(),
            stderr: "syntax error near SELECT".to_owned(),
        })],
    );
    let adapter = CustomLanguageAdapter::with_runner_and_tools(
        "sql",
        runner,
        FakeToolProvisioner::with_defaults(root),
    );
    let out = adapter.lint(&sql_stack(root), &cfg, &opts(root, None));
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].domain, Domain::Correctness);
    assert_eq!(out.diagnostics[0].action, AgentAction::Fix);
    assert_eq!(out.diagnostics[0].file, ".");
    assert!(
        out.diagnostics[0]
            .summary
            .contains("syntax error near SELECT")
    );
    assert_eq!(out.diagnostics[0].why, defaults.why);
    assert_eq!(out.diagnostics[0].fix, defaults.fix);
    assert_eq!(out.diagnostics[0].do_not, defaults.do_not);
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
        let cfg = config_with_custom(
            "sql",
            sql_lint_cfg(&["sql-lint", "{files}"], None, format, regex, None),
        );
        let runner = FakeRunner::new(
            &["sql-lint"],
            vec![Ok(CommandOutput {
                status: 2,
                stdout: stdout.to_owned(),
                stderr: "boom".to_owned(),
            })],
        );
        let adapter = CustomLanguageAdapter::with_runner_and_tools(
            "sql",
            runner,
            FakeToolProvisioner::with_defaults(root),
        );
        let out = adapter.lint(&sql_stack(root), &cfg, &opts(root, None));
        assert_eq!(out.diagnostics.len(), 1, "format={format:?}");
        assert_eq!(out.diagnostics[0].rule_id, "adapter/sql/crash");
        assert_eq!(out.diagnostics[0].domain, Domain::Integrity);
    }
}

#[test]
fn custom_fmt_check_handles_list_files_and_exit_code_and_runs_write_command() {
    let tmp = tempdir();
    let root = tmp.path();
    let mut list_custom = sql_lint_cfg(&["x"], None, CustomLintFormat::ExitCode, None, None);
    list_custom.lint = None;
    list_custom.fmt = Some(sql_fmt_cfg(
        &["sqlfmt", "{files}"],
        &["sqlfmt", "--check", "{files}"],
        CustomFmtCheckFormat::ListFiles,
    ));
    let list_cfg = config_with_custom("sql", list_custom);
    let runner_list = FakeRunner::new(
        &["sqlfmt"],
        vec![
            Ok(CommandOutput {
                status: 1,
                stdout: "db/a.sql\ndb/b.sql\n".to_owned(),
                stderr: String::new(),
            }),
            ok_out(""),
        ],
    );
    let adapter_list = CustomLanguageAdapter::with_runner_and_tools(
        "sql",
        runner_list,
        FakeToolProvisioner::with_defaults(root),
    );
    let list_diags = adapter_list.fmt(&sql_stack(root), &list_cfg, true, &opts(root, None));
    assert_eq!(list_diags.len(), 2);
    assert_eq!(list_diags[0].rule_id, "sql/format");
    assert_eq!(list_diags[0].file, "db/a.sql");
    assert_eq!(list_diags[1].file, "db/b.sql");
    assert_eq!(list_diags[0].domain, Domain::Entropy);

    let write_diags = adapter_list.fmt(&sql_stack(root), &list_cfg, false, &opts(root, None));
    assert!(write_diags.is_empty());
    let calls = adapter_list.runner().recorded_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].args, vec!["--check", "."]);
    assert_eq!(calls[1].args, vec!["."]);

    let mut exit_custom = sql_lint_cfg(&["x"], None, CustomLintFormat::ExitCode, None, None);
    exit_custom.lint = None;
    exit_custom.fmt = Some(sql_fmt_cfg(
        &["sqlfmt", "{files}"],
        &["sqlfmt", "--diff", "{files}"],
        CustomFmtCheckFormat::ExitCode,
    ));
    let exit_cfg = config_with_custom("sql", exit_custom);
    let runner_exit = FakeRunner::new(
        &["sqlfmt"],
        vec![Ok(CommandOutput {
            status: 1,
            stdout: String::new(),
            stderr: "would reformat".to_owned(),
        })],
    );
    let adapter_exit = CustomLanguageAdapter::with_runner_and_tools(
        "sql",
        runner_exit,
        FakeToolProvisioner::with_defaults(root),
    );
    let exit_diags = adapter_exit.fmt(&sql_stack(root), &exit_cfg, true, &opts(root, None));
    assert_eq!(exit_diags.len(), 1);
    assert_eq!(exit_diags[0].rule_id, "sql/format");
    assert_eq!(exit_diags[0].file, ".");
}

#[test]
fn custom_command_substitutes_files_with_spaces_and_shell_metacharacters_safely() {
    let tmp = tempdir();
    let root = tmp.path();
    let tricky = "src/my file$(whoami).sql";
    write_file(root, tricky, "SELECT 1;\n");

    let cfg = config_with_custom(
        "sql",
        sql_lint_cfg(
            &[
                "sql-lint", "--root", "{root}", "--config", "{config}", "{files}",
            ],
            Some(&["sql-lint", "--fix", "{files}"]),
            CustomLintFormat::ExitCode,
            None,
            None,
        ),
    );
    let runner = FakeRunner::new(&["sql-lint"], vec![ok_out(""), ok_out("")]);
    let adapter = CustomLanguageAdapter::with_runner_and_tools(
        "sql",
        runner,
        FakeToolProvisioner::with_defaults(root),
    );
    let changed = vec![PathBuf::from(tricky)];
    assert!(
        adapter
            .lint(&sql_stack(root), &cfg, &opts(root, Some(&changed)))
            .diagnostics
            .is_empty()
    );

    let mut fix_opts = opts(root, Some(&changed));
    fix_opts.fix = true;
    assert!(
        adapter
            .lint(&sql_stack(root), &cfg, &fix_opts)
            .diagnostics
            .is_empty()
    );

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
            tricky.to_owned(),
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
        let rel = format!("migrations/batch_{idx:03}_{}.sql", "long_segment".repeat(6));
        write_file(root, &rel, "SELECT 1;\n");
        if idx < 10 {
            responses.push(ok_out(""));
        }
    }

    let mut custom = sql_lint_cfg(
        &["sql-lint", "{files}"],
        None,
        CustomLintFormat::ExitCode,
        None,
        None,
    );
    custom.expand_files = true;
    let cfg = config_with_custom("sql", custom);
    let runner = FakeRunner::new(&["sql-lint"], responses);
    let adapter = CustomLanguageAdapter::with_runner_and_tools(
        "sql",
        runner,
        FakeToolProvisioner::with_defaults(root),
    );
    let out = adapter.lint(&sql_stack(root), &cfg, &opts(root, None));
    assert!(out.diagnostics.is_empty());

    let calls = adapter.runner().recorded_calls();
    assert!(
        calls.len() >= 2,
        "expected multiple chunked calls, got {}",
        calls.len()
    );
    let max_bytes = if cfg!(windows) { 6_000 } else { 16_384 };
    let mut total_files = 0usize;
    for call in &calls {
        let arg_bytes: usize = call.args.iter().map(|a| a.len().saturating_add(1)).sum();
        assert!(
            arg_bytes <= max_bytes,
            "chunk arg bytes {arg_bytes} exceeded budget {max_bytes}"
        );
        total_files += call.args.len();
    }
    assert_eq!(total_files, count);
}

#[test]
fn custom_language_with_managed_binary_tool_resolves_bin_template() {
    let tmp = tempdir();
    let root = tmp.path();
    let managed_bin = root.join("cache/binary/sql/1.0.0/sqlfluff");
    let mut custom = sql_lint_cfg(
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
    custom.fmt = Some(sql_fmt_cfg(
        &["{bin}", "format", "{files}"],
        &["{bin}", "format", "--check", "{files}"],
        CustomFmtCheckFormat::ExitCode,
    ));
    let cfg = config_with_custom("sql", custom);

    let stacks = vec![sql_stack(root)];
    assert_eq!(
        required_tools_for_stacks(&stacks, &cfg, root),
        vec![ToolId::Custom("sql".to_owned())]
    );

    let managed_bin_clone = managed_bin.clone();
    let tools = FakeToolProvisioner::with_defaults(root).with_override("sql", move || {
        Ok(ToolResolution {
            bin_path: managed_bin_clone.clone(),
            root_dir: managed_bin_clone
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
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].program, managed_bin);
    assert_eq!(calls[0].args, vec!["lint", "."]);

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
    let missing_out = missing_adapter.lint(&stacks[0], &cfg, &run_opts);
    assert_eq!(missing_out.diagnostics.len(), 1);
    assert_eq!(missing_out.diagnostics[0].rule_id, "RMD-ENV-001");

    // Verify top-level adapter dispatch wires custom languages for both check and fmt.
    let dispatched_check = run_adapters_check(&stacks, &cfg, &run_opts);
    assert_eq!(dispatched_check.diagnostics.len(), 1);
    assert_eq!(dispatched_check.diagnostics[0].rule_id, "RMD-ENV-001");
    let dispatched_fmt = run_adapters_fmt(&stacks, &cfg, true, &run_opts);
    assert_eq!(dispatched_fmt.len(), 1);
    assert_eq!(dispatched_fmt[0].rule_id, "RMD-ENV-001");
}
