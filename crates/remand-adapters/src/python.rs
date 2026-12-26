use std::path::Path;
use std::sync::Arc;

use remand_core::catalog::Domain;
use remand_core::config::RemandConfig;
use remand_core::diagnostic::Diagnostic;
use remand_core::progress::{NoopProgress, ProgressReporter};
use serde::Deserialize;

use crate::ephemeral::write_python_ephemeral_config;
use crate::process::{
    AdapterDiagnosticInput, ChangedScope, CommandRunner, CommandSpec, SystemCommandRunner,
    adapter_diagnostic, changed_scope_for_stack, chunk_paths_for_argv, format_diagnostic,
    normalize_diag_path, tool_crash_diagnostic,
};
use crate::stream::run_spec_logged;
use crate::tools::{SystemToolProvisioner, ToolId, ToolProvisioner};
use crate::{
    AdapterCheckOutput, AdapterRunOptions, DetectedStack, LanguageAdapter, MAX_ARGV_BYTES,
    build_ignore_set, filter_non_ignored_targets, tool_error_diagnostics,
};

const PY_EXTENSIONS: &[&str] = &[".py", ".pyi"];

pub struct PythonAdapter<
    R: CommandRunner = SystemCommandRunner,
    P: ToolProvisioner = SystemToolProvisioner,
> {
    runner: R,
    tools: P,
    progress: Arc<dyn ProgressReporter>,
}

impl Default for PythonAdapter<SystemCommandRunner, SystemToolProvisioner> {
    fn default() -> Self {
        Self::new()
    }
}

impl PythonAdapter<SystemCommandRunner, SystemToolProvisioner> {
    pub fn new() -> Self {
        Self {
            runner: SystemCommandRunner,
            tools: SystemToolProvisioner::new(),
            progress: Arc::new(NoopProgress),
        }
    }
}

impl<R: CommandRunner, P: ToolProvisioner> PythonAdapter<R, P> {
    pub fn with_runner_and_tools(runner: R, tools: P) -> Self {
        Self {
            runner,
            tools,
            progress: Arc::new(NoopProgress),
        }
    }

    pub fn with_progress(mut self, progress: Arc<dyn ProgressReporter>) -> Self {
        self.progress = progress;
        self
    }

    pub fn runner(&self) -> &R {
        &self.runner
    }

    pub fn tools(&self) -> &P {
        &self.tools
    }
}

impl<R: CommandRunner, P: ToolProvisioner> LanguageAdapter for PythonAdapter<R, P> {
    fn language(&self) -> &str {
        "python"
    }

    fn lint(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        opts: &AdapterRunOptions<'_>,
    ) -> AdapterCheckOutput {
        let targets = match changed_scope_for_stack(stack, opts.changed_files, PY_EXTENSIONS) {
            ChangedScope::Skip => return AdapterCheckOutput::default(),
            ChangedScope::Full => Vec::new(),
            ChangedScope::Files(list) => {
                let ignore_set = build_ignore_set(&config.ignore.paths);
                let filtered = filter_non_ignored_targets(list, stack, opts.repo_root, &ignore_set);
                if filtered.is_empty() {
                    return AdapterCheckOutput::default();
                }
                filtered
            }
        };

        let ruff_tool = match self.tools.resolve(&ToolId::Ruff, config, opts.offline) {
            Ok(tool) => tool,
            Err(err) => {
                return AdapterCheckOutput {
                    diagnostics: tool_error_diagnostics("python", &stack.scope, config, &err),
                    ..AdapterCheckOutput::default()
                };
            }
        };
        let ruff_cfg = match write_python_ephemeral_config(opts.repo_root, &stack.scope, config) {
            Ok(path) => path,
            Err(err) => {
                return AdapterCheckOutput {
                    diagnostics: vec![tool_crash_diagnostic(
                        "ruff",
                        &stack.scope,
                        -1,
                        "",
                        &err.to_string(),
                        "failed to write ephemeral ruff config",
                    )],
                    ..AdapterCheckOutput::default()
                };
            }
        };

        let chunks = if targets.is_empty() {
            vec![vec![".".to_owned()]]
        } else {
            chunk_paths_for_argv(&targets, MAX_ARGV_BYTES)
        };
        let config_arg = ruff_cfg.to_string_lossy().into_owned();
        let task_id = format!("python:{}:lint", stack.scope);
        let mut diagnostics = Vec::new();
        for chunk in chunks {
            let mut args = vec![
                "check".to_owned(),
                "--config".to_owned(),
                config_arg.clone(),
                "--isolated".to_owned(),
                "--output-format".to_owned(),
                "json".to_owned(),
            ];
            if opts.fix {
                args.push("--fix".to_owned());
            }
            args.extend(chunk);

            let spec = CommandSpec {
                program: ruff_tool.bin_path.clone(),
                args,
                cwd: stack.root.clone(),
                env: Vec::new(),
            };
            match run_spec_logged(
                &self.runner,
                self.progress.as_ref(),
                &task_id,
                "ruff",
                &spec,
            ) {
                Ok(out) => {
                    if out.stdout.trim().is_empty() && out.status == 0 {
                        continue;
                    }
                    match parse_ruff_json(&out.stdout, &stack.root, &stack.scope) {
                        Ok(list) if !list.is_empty() || out.status == 0 => {
                            diagnostics.extend(list);
                        }
                        Ok(_) => diagnostics.push(tool_crash_diagnostic(
                            "ruff",
                            &stack.scope,
                            out.status,
                            &out.stdout,
                            &out.stderr,
                            "ruff exited non-zero without emitting diagnostics",
                        )),
                        Err(reason) => diagnostics.push(tool_crash_diagnostic(
                            "ruff",
                            &stack.scope,
                            out.status,
                            &out.stdout,
                            &out.stderr,
                            &reason,
                        )),
                    }
                }
                Err(err) => diagnostics.push(tool_crash_diagnostic(
                    "ruff",
                    &stack.scope,
                    -1,
                    "",
                    &err.to_string(),
                    "failed to launch ruff",
                )),
            }
        }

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
        opts: &AdapterRunOptions<'_>,
    ) -> Vec<Diagnostic> {
        if !config.languages.python.fmt {
            return Vec::new();
        }
        let targets = match changed_scope_for_stack(stack, opts.changed_files, PY_EXTENSIONS) {
            ChangedScope::Skip => return Vec::new(),
            ChangedScope::Full => Vec::new(),
            ChangedScope::Files(list) => {
                let ignore_set = build_ignore_set(&config.ignore.paths);
                let filtered = filter_non_ignored_targets(list, stack, opts.repo_root, &ignore_set);
                if filtered.is_empty() {
                    return Vec::new();
                }
                filtered
            }
        };

        let ruff_tool = match self.tools.resolve(&ToolId::Ruff, config, opts.offline) {
            Ok(tool) => tool,
            Err(err) => return tool_error_diagnostics("python", &stack.scope, config, &err),
        };
        let ruff_cfg = match write_python_ephemeral_config(opts.repo_root, &stack.scope, config) {
            Ok(path) => path,
            Err(err) => {
                return vec![tool_crash_diagnostic(
                    "ruff format",
                    &stack.scope,
                    -1,
                    "",
                    &err.to_string(),
                    "failed to write ephemeral ruff config",
                )];
            }
        };

        let chunks = if targets.is_empty() {
            vec![vec![".".to_owned()]]
        } else {
            chunk_paths_for_argv(&targets, MAX_ARGV_BYTES)
        };
        let config_arg = ruff_cfg.to_string_lossy().into_owned();
        let task_id = format!("python:{}:fmt", stack.scope);
        let mut diagnostics = Vec::new();
        for chunk in chunks {
            let mut args = vec![
                "format".to_owned(),
                "--config".to_owned(),
                config_arg.clone(),
                "--isolated".to_owned(),
            ];
            if check_only {
                args.push("--check".to_owned());
            }
            args.extend(chunk);

            let spec = CommandSpec {
                program: ruff_tool.bin_path.clone(),
                args,
                cwd: stack.root.clone(),
                env: Vec::new(),
            };
            match run_spec_logged(
                &self.runner,
                self.progress.as_ref(),
                &task_id,
                "ruff format",
                &spec,
            ) {
                Ok(out) if out.status == 0 => {}
                Ok(out) if check_only => diagnostics.extend(parse_ruff_fmt_check(
                    &out.stdout,
                    &out.stderr,
                    out.status,
                    &stack.root,
                    &stack.scope,
                )),
                Ok(out) => diagnostics.push(tool_crash_diagnostic(
                    "ruff format",
                    &stack.scope,
                    out.status,
                    &out.stdout,
                    &out.stderr,
                    "ruff format exited non-zero",
                )),
                Err(err) => diagnostics.push(tool_crash_diagnostic(
                    "ruff format",
                    &stack.scope,
                    -1,
                    "",
                    &err.to_string(),
                    "failed to launch ruff format",
                )),
            }
        }
        diagnostics
    }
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
