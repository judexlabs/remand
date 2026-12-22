use std::path::{Path, PathBuf};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use remand_core::catalog::Domain;
use remand_core::config::RemandConfig;
use remand_core::diagnostic::Diagnostic;
use remand_core::diff::compute_tree_hash;
use remand_core::evidence::ScopeReceipt;
use serde::Deserialize;
use tempfile::NamedTempFile;

use crate::process::{
    AdapterDiagnosticInput, ChangedScope, CommandRunner, SystemCommandRunner, adapter_diagnostic,
    changed_scope_for_stack, format_diagnostic, missing_tool_diagnostic, normalize_diag_path,
    run_spec, tool_crash_diagnostic,
};
use crate::{AdapterCheckOutput, AdapterError, DetectedStack, LanguageAdapter};

const STRICT_RUFF_SELECT: &str = "E,F,B,W,S,UP,SIM,PT,RUF";
const PY_EXTENSIONS: &[&str] = &[".py", ".pyi"];

pub struct PythonAdapter<R: CommandRunner = SystemCommandRunner> {
    runner: R,
}

impl Default for PythonAdapter<SystemCommandRunner> {
    fn default() -> Self {
        Self::new()
    }
}

impl PythonAdapter<SystemCommandRunner> {
    pub fn new() -> Self {
        Self {
            runner: SystemCommandRunner,
        }
    }
}

impl<R: CommandRunner> PythonAdapter<R> {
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
        targets: &[String],
    ) -> Vec<Diagnostic> {
        if !self.runner.exists(Path::new("ruff"), &stack.root) {
            return missing_tool_diagnostic("python", "ruff", &stack.scope, config)
                .into_iter()
                .collect();
        }
        let mut args = vec!["format".to_owned()];
        if check_only {
            args.push("--check".to_owned());
        }
        if targets.is_empty() {
            args.push(".".to_owned());
        } else {
            args.extend(targets.iter().cloned());
        }

        match run_spec(&self.runner, PathBuf::from("ruff"), args, &stack.root) {
            Ok(out) if out.status == 0 => Vec::new(),
            Ok(out) if check_only => parse_ruff_fmt_check(
                &out.stdout,
                &out.stderr,
                out.status,
                &stack.root,
                &stack.scope,
            ),
            Ok(out) => vec![tool_crash_diagnostic(
                "ruff format",
                &stack.scope,
                out.status,
                &out.stdout,
                &out.stderr,
                "ruff format exited non-zero",
            )],
            Err(err) => vec![tool_crash_diagnostic(
                "ruff format",
                &stack.scope,
                -1,
                "",
                &err.to_string(),
                "failed to launch ruff format",
            )],
        }
    }
}

impl<R: CommandRunner> LanguageAdapter for PythonAdapter<R> {
    fn language(&self) -> &'static str {
        "python"
    }

    fn check(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        changed_files: Option<&[PathBuf]>,
    ) -> AdapterCheckOutput {
        let targets = match changed_scope_for_stack(stack, changed_files, PY_EXTENSIONS) {
            ChangedScope::Skip => return AdapterCheckOutput::default(),
            ChangedScope::Full => Vec::new(),
            ChangedScope::Files(list) => list,
        };

        if !self.runner.exists(Path::new("ruff"), &stack.root) {
            return AdapterCheckOutput {
                diagnostics: missing_tool_diagnostic("python", "ruff", &stack.scope, config)
                    .into_iter()
                    .collect(),
                ..AdapterCheckOutput::default()
            };
        }

        let mut args = vec![
            "check".to_owned(),
            "--output-format".to_owned(),
            "json".to_owned(),
        ];
        if !has_ruff_config(&stack.root) {
            args.push("--select".to_owned());
            args.push(STRICT_RUFF_SELECT.to_owned());
        }
        if targets.is_empty() {
            args.push(".".to_owned());
        } else {
            args.extend(targets.iter().cloned());
        }

        let mut diagnostics = match run_spec(&self.runner, PathBuf::from("ruff"), args, &stack.root)
        {
            Ok(out) => {
                if out.stdout.trim().is_empty() && out.status == 0 {
                    Vec::new()
                } else {
                    match parse_ruff_json(&out.stdout, &stack.root, &stack.scope) {
                        Ok(list) if !list.is_empty() || out.status == 0 => list,
                        Ok(_) => vec![tool_crash_diagnostic(
                            "ruff",
                            &stack.scope,
                            out.status,
                            &out.stdout,
                            &out.stderr,
                            "ruff exited non-zero without emitting diagnostics",
                        )],
                        Err(reason) => vec![tool_crash_diagnostic(
                            "ruff",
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
                "ruff",
                &stack.scope,
                -1,
                "",
                &err.to_string(),
                "failed to launch ruff",
            )],
        };

        diagnostics.extend(self.run_fmt(stack, config, true, &targets));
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
        self.run_fmt(stack, config, check_only, &[])
    }

    fn test(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        extra_args: &[String],
    ) -> Result<ScopeReceipt, AdapterError> {
        if !self.runner.exists(Path::new("pytest"), &stack.root) {
            return Err(AdapterError::MissingTool {
                language: "python".to_owned(),
                tool: "pytest".to_owned(),
                detail: "pytest binary was not found on PATH".to_owned(),
            });
        }

        let xml_file = NamedTempFile::new().map_err(|source| AdapterError::Io {
            path: stack.root.clone(),
            source,
        })?;
        let mut args = vec![format!("--junitxml={}", xml_file.path().display())];
        args.extend(extra_args.iter().cloned());

        let out =
            run_spec(&self.runner, PathBuf::from("pytest"), args, &stack.root).map_err(|err| {
                AdapterError::ToolFailed {
                    tool: "pytest".to_owned(),
                    exit_code: -1,
                    detail: err.to_string(),
                }
            })?;

        let xml_raw =
            std::fs::read_to_string(xml_file.path()).map_err(|source| AdapterError::Io {
                path: xml_file.path().to_path_buf(),
                source,
            })?;
        let (passed, failed, skipped) =
            parse_junit_xml(&xml_raw).map_err(|message| AdapterError::Parse {
                tool: "pytest".to_owned(),
                message,
            })?;

        let scope_hash =
            compute_tree_hash(&stack.root, &config.ignore.paths, true).map_err(|err| {
                AdapterError::ToolFailed {
                    tool: "pytest".to_owned(),
                    exit_code: out.status,
                    detail: err.to_string(),
                }
            })?;

        Ok(ScopeReceipt {
            language: "python".to_owned(),
            scope: stack.scope.clone(),
            runner: "pytest".to_owned(),
            passed,
            failed,
            skipped,
            exit_code: out.status,
            scope_hash,
        })
    }
}

pub fn has_ruff_config(root: &Path) -> bool {
    if root.join("ruff.toml").is_file() || root.join(".ruff.toml").is_file() {
        return true;
    }
    let Ok(pyproject) = std::fs::read_to_string(root.join("pyproject.toml")) else {
        return false;
    };
    pyproject.lines().any(|line| {
        let trimmed = line.trim();
        trimmed == "[tool.ruff]" || trimmed.starts_with("[tool.ruff.")
    })
}

#[derive(Deserialize)]
struct RuffDiagnostic {
    code: Option<String>,
    message: String,
    filename: String,
    location: Option<RuffLocation>,
    end_location: Option<RuffLocation>,
    fix: Option<RuffFix>,
}

#[derive(Deserialize)]
struct RuffLocation {
    row: usize,
    column: usize,
}

#[derive(Deserialize)]
struct RuffFix {
    message: Option<String>,
}

pub fn parse_ruff_json(
    stdout: &str,
    stack_root: &Path,
    scope: &str,
) -> Result<Vec<Diagnostic>, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err("empty JSON output from ruff".to_owned());
    }
    let items: Vec<RuffDiagnostic> =
        serde_json::from_str(trimmed).map_err(|err| format!("invalid ruff JSON: {err}"))?;
    let mut diags = Vec::with_capacity(items.len());
    for item in items {
        let file = normalize_diag_path(&item.filename, stack_root, scope);
        let line = item.location.as_ref().map_or(1, |loc| loc.row.max(1));
        let col = item.location.as_ref().map_or(1, |loc| loc.column.max(1));
        let fix = item
            .fix
            .and_then(|f| f.message)
            .unwrap_or_else(|| "Fix the reported Ruff diagnostic.".to_owned());
        let mut diag = adapter_diagnostic(AdapterDiagnosticInput {
            rule_id: item.code.unwrap_or_else(|| "ruff".to_owned()),
            domain: Domain::Correctness,
            file,
            line,
            col,
            summary: item.message,
            why: "Ruff lint diagnostics enforce Python correctness, safety, and maintainability."
                .to_owned(),
            fix,
            do_not: "Add `# noqa` comments to silence the diagnostic.".to_owned(),
            engine: "ruff".to_owned(),
        });
        diag.end_line = item.end_location.as_ref().map(|loc| loc.row.max(1));
        diag.end_col = item.end_location.as_ref().map(|loc| loc.column.max(1));
        diags.push(diag);
    }
    Ok(diags)
}

fn parse_ruff_fmt_check(
    stdout: &str,
    stderr: &str,
    status: i32,
    stack_root: &Path,
    scope: &str,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for line in stdout.lines().chain(stderr.lines()) {
        if let Some(file) = line.trim().strip_prefix("Would reformat: ") {
            let norm = normalize_diag_path(file.trim(), stack_root, scope);
            diags.push(format_diagnostic("ruff", &norm, 1, "ruff format"));
        }
    }
    if diags.is_empty() {
        diags.push(tool_crash_diagnostic(
            "ruff format",
            scope,
            status,
            stdout,
            stderr,
            "ruff format --check failed",
        ));
    }
    diags
}

pub fn parse_junit_xml(xml: &str) -> Result<(usize, usize, usize), String> {
    let trimmed = xml.trim();
    if trimmed.is_empty() {
        return Err("empty JUnit XML report".to_owned());
    }
    let mut reader = Reader::from_str(trimmed);
    let mut suite_depth = 0usize;
    let mut saw_suite = false;
    let mut total_tests = 0usize;
    let mut total_failed = 0usize;
    let mut total_skipped = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref elem)) if elem.name().as_ref() == b"testsuite" => {
                if suite_depth == 0 {
                    saw_suite = true;
                    accumulate_suite_attrs(
                        elem,
                        &mut total_tests,
                        &mut total_failed,
                        &mut total_skipped,
                    )?;
                }
                suite_depth += 1;
            }
            Ok(Event::Empty(ref elem)) if elem.name().as_ref() == b"testsuite" => {
                if suite_depth == 0 {
                    saw_suite = true;
                    accumulate_suite_attrs(
                        elem,
                        &mut total_tests,
                        &mut total_failed,
                        &mut total_skipped,
                    )?;
                }
            }
            Ok(Event::End(ref elem)) if elem.name().as_ref() == b"testsuite" => {
                suite_depth = suite_depth.saturating_sub(1);
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(format!("invalid JUnit XML: {err}")),
            _ => {}
        }
    }

    if !saw_suite {
        return Err("JUnit XML did not contain any <testsuite> elements".to_owned());
    }
    let passed = total_tests
        .saturating_sub(total_failed)
        .saturating_sub(total_skipped);
    Ok((passed, total_failed, total_skipped))
}

fn accumulate_suite_attrs(
    elem: &BytesStart<'_>,
    total_tests: &mut usize,
    total_failed: &mut usize,
    total_skipped: &mut usize,
) -> Result<(), String> {
    let mut tests = 0usize;
    let mut failures = 0usize;
    let mut errors = 0usize;
    let mut skipped = 0usize;

    for attr in elem.attributes() {
        let attr = attr.map_err(|err| format!("invalid XML attribute: {err}"))?;
        let val = attr
            .unescape_value()
            .map_err(|err| format!("invalid XML attribute value: {err}"))?;
        let parsed = val.trim().parse::<usize>().unwrap_or(0);
        match attr.key.as_ref() {
            b"tests" => tests = parsed,
            b"failures" => failures = parsed,
            b"errors" => errors = parsed,
            b"skipped" => skipped = parsed,
            _ => {}
        }
    }

    *total_tests = total_tests.saturating_add(tests);
    *total_failed = total_failed.saturating_add(failures).saturating_add(errors);
    *total_skipped = total_skipped.saturating_add(skipped);
    Ok(())
}
