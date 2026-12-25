use std::path::{Path, PathBuf};

use remand_core::catalog::Domain;
use remand_core::config::RemandConfig;
use remand_core::diagnostic::Diagnostic;
use serde::Deserialize;

use crate::process::{
    AdapterDiagnosticInput, ChangedScope, CommandRunner, SystemCommandRunner, adapter_diagnostic,
    changed_scope_for_stack, format_diagnostic, missing_tool_diagnostic, normalize_diag_path,
    run_spec, tool_crash_diagnostic,
};
use crate::{AdapterCheckOutput, DetectedStack, LanguageAdapter};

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
