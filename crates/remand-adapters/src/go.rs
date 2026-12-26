use std::path::{Path, PathBuf};
use std::sync::Arc;

use remand_core::catalog::Domain;
use remand_core::config::RemandConfig;
use remand_core::diagnostic::Diagnostic;
use remand_core::progress::{NoopProgress, ProgressReporter};

use crate::process::{
    AdapterDiagnosticInput, ChangedScope, CommandRunner, CommandSpec, SystemCommandRunner,
    adapter_diagnostic, changed_scope_for_stack, chunk_paths_for_argv, format_diagnostic,
    normalize_diag_path, tool_crash_diagnostic,
};
use crate::stream::run_spec_logged;
use crate::tools::{SystemToolProvisioner, ToolError, ToolId, ToolProvisioner};
use crate::{
    AdapterCheckOutput, AdapterRunOptions, DetectedStack, LanguageAdapter, MAX_ARGV_BYTES,
    build_ignore_set, filter_non_ignored_targets, tool_error_diagnostics, walk_stack_files,
};

const GO_EXTENSIONS: &[&str] = &[".go"];

pub struct GoAdapter<
    R: CommandRunner = SystemCommandRunner,
    P: ToolProvisioner = SystemToolProvisioner,
> {
    runner: R,
    tools: P,
    progress: Arc<dyn ProgressReporter>,
}

impl Default for GoAdapter<SystemCommandRunner, SystemToolProvisioner> {
    fn default() -> Self {
        Self::new()
    }
}

impl GoAdapter<SystemCommandRunner, SystemToolProvisioner> {
    pub fn new() -> Self {
        Self {
            runner: SystemCommandRunner,
            tools: SystemToolProvisioner::new(),
            progress: Arc::new(NoopProgress),
        }
    }
}

impl<R: CommandRunner, P: ToolProvisioner> GoAdapter<R, P> {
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

    fn run_go_vet(&self, stack: &DetectedStack) -> Vec<Diagnostic> {
        let task_id = format!("go:{}:lint", stack.scope);
        let spec = CommandSpec {
            program: PathBuf::from("go"),
            args: vec!["vet".to_owned(), "./...".to_owned()],
            cwd: stack.root.clone(),
            env: Vec::new(),
        };
        match run_spec_logged(
            &self.runner,
            self.progress.as_ref(),
            &task_id,
            "go vet",
            &spec,
        ) {
            Ok(out) if out.status == 0 => Vec::new(),
            Ok(out) => parse_go_vet_output(
                &out.stdout,
                &out.stderr,
                out.status,
                &stack.root,
                &stack.scope,
            ),
            Err(err) => vec![tool_crash_diagnostic(
                "go vet",
                &stack.scope,
                -1,
                "",
                &err.to_string(),
                "failed to launch go vet",
            )],
        }
    }
}

impl<R: CommandRunner, P: ToolProvisioner> LanguageAdapter for GoAdapter<R, P> {
    fn language(&self) -> &str {
        "go"
    }

    fn lint(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        opts: &AdapterRunOptions<'_>,
    ) -> AdapterCheckOutput {
        if matches!(
            changed_scope_for_stack(stack, opts.changed_files, GO_EXTENSIONS),
            ChangedScope::Skip
        ) {
            return AdapterCheckOutput::default();
        }

        let diagnostics = match self
            .tools
            .resolve(&ToolId::GolangciLint, config, opts.offline)
        {
            Ok(tool) => {
                let mut args = vec![
                    "run".to_owned(),
                    "--no-config".to_owned(),
                    "--output.json.path=stdout".to_owned(),
                ];
                if opts.fix {
                    args.push("--fix".to_owned());
                }
                let task_id = format!("go:{}:lint", stack.scope);
                let spec = CommandSpec {
                    program: tool.bin_path,
                    args,
                    cwd: stack.root.clone(),
                    env: Vec::new(),
                };
                match run_spec_logged(
                    &self.runner,
                    self.progress.as_ref(),
                    &task_id,
                    "golangci-lint",
                    &spec,
                ) {
                    Ok(out) => {
                        match parse_golangci_lint_json(&out.stdout, &stack.root, &stack.scope) {
                            Ok(list) if !list.is_empty() || out.status == 0 => list,
                            Ok(_) => vec![tool_crash_diagnostic(
                                "golangci-lint",
                                &stack.scope,
                                out.status,
                                &out.stdout,
                                &out.stderr,
                                "golangci-lint exited non-zero without emitting diagnostics",
                            )],
                            Err(reason) => vec![tool_crash_diagnostic(
                                "golangci-lint",
                                &stack.scope,
                                out.status,
                                &out.stdout,
                                &out.stderr,
                                &reason,
                            )],
                        }
                    }
                    Err(err) => vec![tool_crash_diagnostic(
                        "golangci-lint",
                        &stack.scope,
                        -1,
                        "",
                        &err.to_string(),
                        "failed to launch golangci-lint",
                    )],
                }
            }
            Err(err)
                if matches!(
                    err,
                    ToolError::OfflineOrDisabled { .. } | ToolError::MissingRuntime { .. }
                ) && config.languages.go.allow_go_vet_fallback
                    && self.runner.exists(Path::new("go"), &stack.root) =>
            {
                self.run_go_vet(stack)
            }
            Err(err) => tool_error_diagnostics("go", &stack.scope, config, &err),
        };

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
        if !config.languages.go.fmt {
            return Vec::new();
        }
        let targets = match changed_scope_for_stack(stack, opts.changed_files, GO_EXTENSIONS) {
            ChangedScope::Skip => return Vec::new(),
            ChangedScope::Full => {
                if stack.root.is_dir() {
                    walk_stack_files(stack, opts.repo_root, config, GO_EXTENSIONS, false, false)
                        .files
                } else {
                    vec![".".to_owned()]
                }
            }
            ChangedScope::Files(list) => {
                let ignore_set = build_ignore_set(&config.ignore.paths);
                filter_non_ignored_targets(list, stack, opts.repo_root, &ignore_set)
            }
        };
        if targets.is_empty() {
            return Vec::new();
        }

        let gofmt_tool = match self.tools.resolve(&ToolId::Gofmt, config, opts.offline) {
            Ok(tool) => tool,
            Err(err) => return tool_error_diagnostics("go", &stack.scope, config, &err),
        };

        let mode_flag = if check_only { "-l" } else { "-w" };
        let task_id = format!("go:{}:fmt", stack.scope);
        let mut diagnostics = Vec::new();
        for chunk in chunk_paths_for_argv(&targets, MAX_ARGV_BYTES) {
            let mut args = Vec::with_capacity(chunk.len().saturating_add(1));
            args.push(mode_flag.to_owned());
            args.extend(chunk);

            let spec = CommandSpec {
                program: gofmt_tool.bin_path.clone(),
                args,
                cwd: stack.root.clone(),
                env: Vec::new(),
            };
            match run_spec_logged(
                &self.runner,
                self.progress.as_ref(),
                &task_id,
                "gofmt",
                &spec,
            ) {
                Ok(out) if out.status != 0 => diagnostics.push(tool_crash_diagnostic(
                    "gofmt",
                    &stack.scope,
                    out.status,
                    &out.stdout,
                    &out.stderr,
                    "gofmt exited non-zero",
                )),
                Ok(out) if check_only => {
                    for line in out.stdout.lines() {
                        let trimmed = line.trim();
                        if !trimmed.is_empty() {
                            let norm = normalize_diag_path(trimmed, &stack.root, &stack.scope);
                            diagnostics.push(format_diagnostic("gofmt", &norm, 1, "gofmt -w"));
                        }
                    }
                }
                Ok(_) => {}
                Err(err) => diagnostics.push(tool_crash_diagnostic(
                    "gofmt",
                    &stack.scope,
                    -1,
                    "",
                    &err.to_string(),
                    "failed to launch gofmt",
                )),
            }
        }
        diagnostics
    }
}

pub fn parse_golangci_lint_json(
    stdout: &str,
    stack_root: &Path,
    scope: &str,
) -> Result<Vec<Diagnostic>, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err("empty JSON output from golangci-lint".to_owned());
    }
    let root: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|err| format!("invalid golangci-lint JSON: {err}"))?;
    let Some(obj) = root.as_object() else {
        return Err("golangci-lint JSON root must be an object".to_owned());
    };
    let raw_issues = if let Some(val) = obj.get("Issues") {
        val
    } else if let Some(val) = obj.get("issues") {
        val
    } else {
        return Err("golangci-lint JSON missing `Issues`/`issues` field".to_owned());
    };

    if raw_issues.is_null() {
        return Ok(Vec::new());
    }
    let Some(issues) = raw_issues.as_array() else {
        return Err("golangci-lint `Issues`/`issues` field must be an array or null".to_owned());
    };

    let mut diags = Vec::with_capacity(issues.len());
    for issue in issues {
        let rule_id = str_field(issue, &["FromLinter", "from_linter", "linter"])
            .unwrap_or("golangci-lint")
            .to_owned();
        let text = str_field(issue, &["Text", "text"])
            .unwrap_or("Go lint issue detected")
            .to_owned();
        let pos = issue.get("Pos").or_else(|| issue.get("pos"));
        let raw_file = pos
            .and_then(|p| str_field(p, &["Filename", "filename"]))
            .unwrap_or(scope);
        let line = pos
            .and_then(|p| usize_field(p, &["Line", "line"]))
            .unwrap_or(1)
            .max(1);
        let col = pos
            .and_then(|p| usize_field(p, &["Column", "column"]))
            .unwrap_or(1)
            .max(1);
        let file = normalize_diag_path(raw_file, stack_root, scope);

        diags.push(adapter_diagnostic(AdapterDiagnosticInput {
            rule_id,
            domain: Domain::Correctness,
            file,
            line,
            col,
            summary: text,
            why: "golangci-lint enforces Go correctness, error handling, and static checks."
                .to_owned(),
            fix: "Fix the reported Go lint diagnostic.".to_owned(),
            do_not: "Add `//nolint` directives to suppress the diagnostic.".to_owned(),
            engine: "golangci-lint".to_owned(),
        }));
    }
    Ok(diags)
}

fn str_field<'a>(value: &'a serde_json::Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| value.get(*k).and_then(|v| v.as_str()))
}

fn usize_field(value: &serde_json::Value, keys: &[&str]) -> Option<usize> {
    keys.iter()
        .find_map(|k| value.get(*k).and_then(|v| v.as_u64()))
        .and_then(|n| usize::try_from(n).ok())
}

fn parse_go_vet_output(
    stdout: &str,
    stderr: &str,
    status: i32,
    stack_root: &Path,
    scope: &str,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for line in stderr.lines().chain(stdout.lines()) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(4, ':');
        if let (Some(file), Some(line_str), Some(col_str), Some(msg)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
            && let (Ok(line_no), Ok(col_no)) = (line_str.parse::<usize>(), col_str.parse::<usize>())
        {
            let norm = normalize_diag_path(file, stack_root, scope);
            diags.push(adapter_diagnostic(AdapterDiagnosticInput {
                rule_id: "go-vet".to_owned(),
                domain: Domain::Correctness,
                file: norm,
                line: line_no.max(1),
                col: col_no.max(1),
                summary: msg.trim().to_owned(),
                why: "go vet flags suspicious constructs and correctness bugs in Go code."
                    .to_owned(),
                fix: "Fix the reported go vet issue.".to_owned(),
                do_not: "Ignore go vet findings.".to_owned(),
                engine: "go vet".to_owned(),
            }));
        }
    }
    if diags.is_empty() {
        diags.push(tool_crash_diagnostic(
            "go vet",
            scope,
            status,
            stdout,
            stderr,
            "go vet exited non-zero without parseable diagnostics",
        ));
    }
    diags
}
