use std::collections::BTreeMap;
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

const GO_EXTENSIONS: &[&str] = &[".go"];

pub struct GoAdapter<R: CommandRunner = SystemCommandRunner> {
    runner: R,
}

impl Default for GoAdapter<SystemCommandRunner> {
    fn default() -> Self {
        Self::new()
    }
}

impl GoAdapter<SystemCommandRunner> {
    pub fn new() -> Self {
        Self {
            runner: SystemCommandRunner,
        }
    }
}

impl<R: CommandRunner> GoAdapter<R> {
    pub fn with_runner(runner: R) -> Self {
        Self { runner }
    }

    pub fn runner(&self) -> &R {
        &self.runner
    }

    fn is_golangci_v2(&self, cwd: &Path) -> bool {
        let Ok(out) = run_spec(
            &self.runner,
            PathBuf::from("golangci-lint"),
            vec!["version".to_owned()],
            cwd,
        ) else {
            return false;
        };
        let combined = format!("{} {}", out.stdout, out.stderr);
        combined.contains("version 2.")
            || combined.contains("version v2.")
            || combined
                .split_whitespace()
                .any(|tok| tok.starts_with("v2.") || tok.starts_with("2."))
    }

    fn run_gofmt(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
        targets: &[String],
    ) -> Vec<Diagnostic> {
        if !self.runner.exists(Path::new("gofmt"), &stack.root) {
            return missing_tool_diagnostic("go", "gofmt", &stack.scope, config)
                .into_iter()
                .collect();
        }
        let mut args = vec![if check_only { "-l" } else { "-w" }.to_owned()];
        if targets.is_empty() {
            args.push(".".to_owned());
        } else {
            args.extend(targets.iter().cloned());
        }

        match run_spec(&self.runner, PathBuf::from("gofmt"), args, &stack.root) {
            Ok(out) if out.status != 0 => vec![tool_crash_diagnostic(
                "gofmt",
                &stack.scope,
                out.status,
                &out.stdout,
                &out.stderr,
                "gofmt exited non-zero",
            )],
            Ok(out) if check_only => out
                .stdout
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(|file| {
                    let norm = normalize_diag_path(file, &stack.root, &stack.scope);
                    format_diagnostic("gofmt", &norm, 1, "gofmt -w .")
                })
                .collect(),
            Ok(_) => Vec::new(),
            Err(err) => vec![tool_crash_diagnostic(
                "gofmt",
                &stack.scope,
                -1,
                "",
                &err.to_string(),
                "failed to launch gofmt",
            )],
        }
    }

    fn run_go_vet(&self, stack: &DetectedStack) -> Vec<Diagnostic> {
        match run_spec(
            &self.runner,
            PathBuf::from("go"),
            vec!["vet".to_owned(), "./...".to_owned()],
            &stack.root,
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

impl<R: CommandRunner> LanguageAdapter for GoAdapter<R> {
    fn language(&self) -> &'static str {
        "go"
    }

    fn check(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        changed_files: Option<&[PathBuf]>,
    ) -> AdapterCheckOutput {
        let targets = match changed_scope_for_stack(stack, changed_files, GO_EXTENSIONS) {
            ChangedScope::Skip => return AdapterCheckOutput::default(),
            ChangedScope::Full => Vec::new(),
            ChangedScope::Files(list) => list,
        };

        let mut diagnostics = if self.runner.exists(Path::new("golangci-lint"), &stack.root) {
            let mut args = vec!["run".to_owned()];
            if self.is_golangci_v2(&stack.root) {
                args.push("--output.json.path=stdout".to_owned());
            } else {
                args.push("--out-format=json".to_owned());
            }
            match run_spec(
                &self.runner,
                PathBuf::from("golangci-lint"),
                args,
                &stack.root,
            ) {
                Ok(out) => match parse_golangci_lint_json(&out.stdout, &stack.root, &stack.scope) {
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
                },
                Err(err) => vec![tool_crash_diagnostic(
                    "golangci-lint",
                    &stack.scope,
                    -1,
                    "",
                    &err.to_string(),
                    "failed to launch golangci-lint",
                )],
            }
        } else if config.adapters.go.allow_go_vet_fallback
            && self.runner.exists(Path::new("go"), &stack.root)
        {
            self.run_go_vet(stack)
        } else {
            return AdapterCheckOutput {
                diagnostics: missing_tool_diagnostic("go", "golangci-lint", &stack.scope, config)
                    .into_iter()
                    .collect(),
                ..AdapterCheckOutput::default()
            };
        };

        diagnostics.extend(self.run_gofmt(stack, config, true, &targets));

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
        self.run_gofmt(stack, config, check_only, &[])
    }

    fn test(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        extra_args: &[String],
    ) -> Result<ScopeReceipt, AdapterError> {
        if !self.runner.exists(Path::new("go"), &stack.root) {
            return Err(AdapterError::MissingTool {
                language: "go".to_owned(),
                tool: "go".to_owned(),
                detail: "go binary was not found on PATH".to_owned(),
            });
        }

        let mut args = vec!["test".to_owned(), "-json".to_owned(), "./...".to_owned()];
        args.extend(extra_args.iter().cloned());

        let out =
            run_spec(&self.runner, PathBuf::from("go"), args, &stack.root).map_err(|err| {
                AdapterError::ToolFailed {
                    tool: "go test".to_owned(),
                    exit_code: -1,
                    detail: err.to_string(),
                }
            })?;

        let (passed, failed, skipped) =
            parse_go_test_json(&out.stdout).map_err(|message| AdapterError::Parse {
                tool: "go test".to_owned(),
                message,
            })?;

        let scope_hash =
            compute_tree_hash(&stack.root, &config.ignore.paths, true).map_err(|err| {
                AdapterError::ToolFailed {
                    tool: "go test".to_owned(),
                    exit_code: out.status,
                    detail: err.to_string(),
                }
            })?;

        Ok(ScopeReceipt {
            language: "go".to_owned(),
            scope: stack.scope.clone(),
            runner: "go test".to_owned(),
            passed,
            failed,
            skipped,
            exit_code: out.status,
            scope_hash,
        })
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

#[derive(Deserialize)]
struct GoTestEvent {
    #[serde(rename = "Action")]
    action: String,
    #[serde(rename = "Package")]
    package: Option<String>,
    #[serde(rename = "Test")]
    test: Option<String>,
}

pub fn parse_go_test_json(stdout: &str) -> Result<(usize, usize, usize), String> {
    let mut saw_event = false;
    let mut outcomes: BTreeMap<(String, String), String> = BTreeMap::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let event: GoTestEvent = serde_json::from_str(trimmed)
            .map_err(|err| format!("invalid go test JSON event: {err}"))?;
        saw_event = true;
        // WHY: Ignore package-level events without `Test` so counts reflect individual tests only.
        if let Some(test_name) = event.test.filter(|name| !name.is_empty())
            && matches!(event.action.as_str(), "pass" | "fail" | "skip")
        {
            let pkg = event.package.unwrap_or_default();
            outcomes.insert((pkg, test_name), event.action);
        }
    }

    if !saw_event {
        return Err("no go test JSON events produced".to_owned());
    }

    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;
    for outcome in outcomes.values() {
        match outcome.as_str() {
            "pass" => passed += 1,
            "fail" => failed += 1,
            "skip" => skipped += 1,
            _ => {}
        }
    }
    Ok((passed, failed, skipped))
}
