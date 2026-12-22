use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use remand_core::catalog::Domain;
use remand_core::config::RemandConfig;
use remand_core::diagnostic::Diagnostic;
use remand_core::diff::compute_tree_hash;
use remand_core::evidence::ScopeReceipt;
use serde::Deserialize;

use crate::process::{
    AdapterDiagnosticInput, ChangedScope, CommandRunner, SystemCommandRunner, adapter_diagnostic,
    changed_scope_for_stack, format_diagnostic, missing_tool_diagnostic, normalize_diag_path,
    run_spec, tool_crash_diagnostic,
};
use crate::{AdapterCheckOutput, AdapterError, DetectedStack, LanguageAdapter};

const RUST_TRIGGER_SUFFIXES: &[&str] = &[".rs", "Cargo.toml", "Cargo.lock"];

pub struct RustAdapter<R: CommandRunner = SystemCommandRunner> {
    runner: R,
}

impl Default for RustAdapter<SystemCommandRunner> {
    fn default() -> Self {
        Self::new()
    }
}

impl RustAdapter<SystemCommandRunner> {
    pub fn new() -> Self {
        Self {
            runner: SystemCommandRunner,
        }
    }
}

impl<R: CommandRunner> RustAdapter<R> {
    pub fn with_runner(runner: R) -> Self {
        Self { runner }
    }

    pub fn runner(&self) -> &R {
        &self.runner
    }

    fn run_fmt(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
    ) -> Vec<Diagnostic> {
        if !self.runner.exists(Path::new("cargo"), &stack.root) {
            return missing_tool_diagnostic("rust", "cargo", &stack.scope, config)
                .into_iter()
                .collect();
        }
        let mut args = vec!["fmt".to_owned(), "--all".to_owned()];
        if check_only {
            args.push("--".to_owned());
            args.push("--check".to_owned());
        }
        match run_spec(&self.runner, PathBuf::from("cargo"), args, &stack.root) {
            Ok(out) if out.status == 0 => Vec::new(),
            Ok(out) if check_only => parse_cargo_fmt_check(
                &out.stdout,
                &out.stderr,
                out.status,
                &stack.root,
                &stack.scope,
            ),
            Ok(out) => vec![tool_crash_diagnostic(
                "cargo fmt",
                &stack.scope,
                out.status,
                &out.stdout,
                &out.stderr,
                "cargo fmt exited non-zero",
            )],
            Err(err) => vec![tool_crash_diagnostic(
                "cargo fmt",
                &stack.scope,
                -1,
                "",
                &err.to_string(),
                "failed to launch cargo fmt",
            )],
        }
    }
}

impl<R: CommandRunner> LanguageAdapter for RustAdapter<R> {
    fn language(&self) -> &'static str {
        "rust"
    }

    fn check(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        changed_files: Option<&[PathBuf]>,
    ) -> AdapterCheckOutput {
        if matches!(
            changed_scope_for_stack(stack, changed_files, RUST_TRIGGER_SUFFIXES),
            ChangedScope::Skip
        ) {
            return AdapterCheckOutput::default();
        }
        if !self.runner.exists(Path::new("cargo"), &stack.root) {
            return AdapterCheckOutput {
                diagnostics: missing_tool_diagnostic("rust", "cargo", &stack.scope, config)
                    .into_iter()
                    .collect(),
                ..AdapterCheckOutput::default()
            };
        }

        let mut args = vec!["clippy".to_owned()];
        if is_cargo_workspace(&stack.root) {
            args.push("--workspace".to_owned());
        }
        args.extend([
            "--all-targets".to_owned(),
            "--message-format=json".to_owned(),
        ]);

        let mut diagnostics =
            match run_spec(&self.runner, PathBuf::from("cargo"), args, &stack.root) {
                Ok(out) => {
                    if out.stdout.trim().is_empty() && out.status != 0 {
                        vec![tool_crash_diagnostic(
                            "cargo clippy",
                            &stack.scope,
                            out.status,
                            &out.stdout,
                            &out.stderr,
                            "clippy exited non-zero with empty stdout",
                        )]
                    } else {
                        match parse_clippy_json(&out.stdout, &stack.root, &stack.scope) {
                            Ok(list) if !list.is_empty() || out.status == 0 => list,
                            Ok(_) => vec![tool_crash_diagnostic(
                                "cargo clippy",
                                &stack.scope,
                                out.status,
                                &out.stdout,
                                &out.stderr,
                                "clippy exited non-zero without emitting diagnostics",
                            )],
                            Err(reason) => vec![tool_crash_diagnostic(
                                "cargo clippy",
                                &stack.scope,
                                out.status,
                                &out.stdout,
                                &out.stderr,
                                &reason,
                            )],
                        }
                    }
                }
                Err(err) => vec![tool_crash_diagnostic(
                    "cargo clippy",
                    &stack.scope,
                    -1,
                    "",
                    &err.to_string(),
                    "failed to launch cargo clippy",
                )],
            };

        diagnostics.extend(self.run_fmt(stack, config, true));
        AdapterCheckOutput {
            diagnostics,
            ..AdapterCheckOutput::default()
        }
    }

    fn fmt(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
    ) -> Vec<Diagnostic> {
        self.run_fmt(stack, config, check_only)
    }

    fn test(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        extra_args: &[String],
    ) -> Result<ScopeReceipt, AdapterError> {
        if !self.runner.exists(Path::new("cargo"), &stack.root) {
            return Err(AdapterError::MissingTool {
                language: "rust".to_owned(),
                tool: "cargo".to_owned(),
                detail: "cargo binary was not found on PATH".to_owned(),
            });
        }

        let use_nextest = self.runner.exists(Path::new("cargo-nextest"), &stack.root);
        let (runner_name, mut args) = if use_nextest {
            (
                "cargo nextest",
                vec!["nextest".to_owned(), "run".to_owned()],
            )
        } else {
            ("cargo test", vec!["test".to_owned()])
        };
        args.extend(extra_args.iter().cloned());

        let out =
            run_spec(&self.runner, PathBuf::from("cargo"), args, &stack.root).map_err(|err| {
                AdapterError::ToolFailed {
                    tool: runner_name.to_owned(),
                    exit_code: -1,
                    detail: err.to_string(),
                }
            })?;

        let combined = format!("{}\n{}", out.stdout, out.stderr);
        let parsed = if use_nextest {
            parse_nextest_summary(&combined).or_else(|_| parse_cargo_test_summary(&combined))
        } else {
            parse_cargo_test_summary(&combined)
        };
        let (passed, failed, skipped) = parsed.map_err(|message| AdapterError::ToolFailed {
            tool: runner_name.to_owned(),
            exit_code: out.status,
            detail: message,
        })?;

        let scope_hash =
            compute_tree_hash(&stack.root, &config.ignore.paths, true).map_err(|err| {
                AdapterError::ToolFailed {
                    tool: runner_name.to_owned(),
                    exit_code: out.status,
                    detail: err.to_string(),
                }
            })?;

        Ok(ScopeReceipt {
            language: "rust".to_owned(),
            scope: stack.scope.clone(),
            runner: runner_name.to_owned(),
            passed,
            failed,
            skipped,
            exit_code: out.status,
            scope_hash,
        })
    }
}

fn is_cargo_workspace(root: &Path) -> bool {
    std::fs::read_to_string(root.join("Cargo.toml")).is_ok_and(|content| {
        content.lines().any(|line| {
            let trimmed = line.trim();
            trimmed == "[workspace]" || trimmed.starts_with("[workspace.")
        })
    })
}

#[derive(Deserialize)]
struct CargoMessage {
    reason: String,
    message: Option<CompilerMessage>,
}

#[derive(Deserialize)]
struct CompilerMessage {
    message: String,
    code: Option<CompilerCode>,
    level: String,
    #[serde(default)]
    spans: Vec<CompilerSpan>,
    #[serde(default)]
    children: Vec<CompilerChild>,
}

#[derive(Deserialize)]
struct CompilerCode {
    code: String,
}

#[derive(Deserialize)]
struct CompilerSpan {
    file_name: String,
    is_primary: bool,
    line_start: usize,
    column_start: usize,
    line_end: Option<usize>,
    column_end: Option<usize>,
    suggested_replacement: Option<String>,
}

#[derive(Deserialize)]
struct CompilerChild {
    level: String,
    message: String,
}

pub fn parse_clippy_json(
    stdout: &str,
    stack_root: &Path,
    scope: &str,
) -> Result<Vec<Diagnostic>, String> {
    let mut diags = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let record: CargoMessage = serde_json::from_str(trimmed)
            .map_err(|err| format!("invalid cargo clippy JSON line: {err}"))?;
        if record.reason != "compiler-message" {
            continue;
        }
        let Some(msg) = record.message else {
            continue;
        };
        if !matches!(msg.level.as_str(), "error" | "warning") {
            continue;
        }
        if msg.code.is_none()
            && msg.spans.is_empty()
            && (msg.message.starts_with("aborting due to ") || msg.message.contains("emitted"))
        {
            continue;
        }

        let primary = msg
            .spans
            .iter()
            .find(|s| s.is_primary)
            .or_else(|| msg.spans.first());
        let (file, line_no, col_no, end_line, end_col) = match primary {
            Some(span) => (
                normalize_diag_path(&span.file_name, stack_root, scope),
                span.line_start.max(1),
                span.column_start.max(1),
                span.line_end,
                span.column_end,
            ),
            None => (scope.to_owned(), 1, 1, None, None),
        };
        let rule_id = msg
            .code
            .as_ref()
            .map_or("rustc", |c| c.code.as_str())
            .to_owned();
        let fix = primary
            .and_then(|s| s.suggested_replacement.as_ref())
            .filter(|s| !s.trim().is_empty())
            .map(|r| format!("Suggested replacement: `{}`", r.trim()))
            .or_else(|| {
                msg.children
                    .iter()
                    .find(|child| child.level == "help")
                    .map(|child| child.message.clone())
            })
            .unwrap_or_else(|| "Fix the reported Rust compiler or clippy diagnostic.".to_owned());

        let mut diag = adapter_diagnostic(AdapterDiagnosticInput {
            rule_id,
            domain: Domain::Correctness,
            file,
            line: line_no,
            col: col_no,
            summary: msg.message,
            why: "Rust compiler and clippy diagnostics enforce correctness and safety guarantees."
                .to_owned(),
            fix,
            do_not: "Add `#[allow(...)]` attributes to silence the diagnostic.".to_owned(),
            engine: "cargo clippy".to_owned(),
        });
        diag.end_line = end_line;
        diag.end_col = end_col;
        diags.push(diag);
    }
    Ok(diags)
}

fn parse_cargo_fmt_check(
    stdout: &str,
    stderr: &str,
    status: i32,
    stack_root: &Path,
    scope: &str,
) -> Vec<Diagnostic> {
    let mut seen = BTreeSet::new();
    let mut diags = Vec::new();
    for line in stdout.lines().chain(stderr.lines()) {
        if let Some(rest) = line.trim().strip_prefix("Diff in ")
            && let Some((file_part, rest_line)) = rest.split_once(':')
        {
            let line_no = rest_line
                .trim_end_matches(':')
                .parse::<usize>()
                .unwrap_or(1)
                .max(1);
            let norm = normalize_diag_path(file_part.trim(), stack_root, scope);
            if seen.insert(norm.clone()) {
                diags.push(format_diagnostic(
                    "rustfmt",
                    &norm,
                    line_no,
                    "cargo fmt --all",
                ));
            }
        }
    }
    if diags.is_empty() {
        diags.push(tool_crash_diagnostic(
            "cargo fmt",
            scope,
            status,
            stdout,
            stderr,
            "cargo fmt --all -- --check failed",
        ));
    }
    diags
}

pub fn parse_cargo_test_summary(output: &str) -> Result<(usize, usize, usize), String> {
    let mut found = false;
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;

    for line in output.lines() {
        let Some(idx) = line.find("test result:") else {
            continue;
        };
        found = true;
        let tail = &line[idx..];
        passed = passed.saturating_add(extract_preceding_count(tail, "passed"));
        failed = failed.saturating_add(extract_preceding_count(tail, "failed"));
        skipped = skipped.saturating_add(extract_preceding_count(tail, "ignored"));
    }

    if found {
        Ok((passed, failed, skipped))
    } else {
        Err("no `test result:` summary found in cargo test output".to_owned())
    }
}

pub fn parse_nextest_summary(output: &str) -> Result<(usize, usize, usize), String> {
    for line in output.lines().rev() {
        let trimmed = line.trim();
        if !trimmed.starts_with("Summary ") {
            continue;
        }
        let passed = extract_preceding_count(trimmed, "passed");
        let failed = extract_preceding_count(trimmed, "failed");
        let skipped = extract_preceding_count(trimmed, "skipped");
        if passed > 0 || failed > 0 || skipped > 0 || trimmed.contains("0 tests run") {
            return Ok((passed, failed, skipped));
        }
    }
    Err("no nextest Summary line found".to_owned())
}

fn extract_preceding_count(text: &str, keyword: &str) -> usize {
    let tokens: Vec<&str> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    for pair in tokens.windows(2) {
        if pair[1] == keyword
            && let Ok(count) = pair[0].parse::<usize>()
        {
            return count;
        }
    }
    0
}
