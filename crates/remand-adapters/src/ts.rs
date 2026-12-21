use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use remand_core::config::RemandConfig;
use remand_core::diagnostic::Diagnostic;
use remand_core::diff::compute_tree_hash;
use remand_core::evidence::ScopeReceipt;
use tempfile::NamedTempFile;

use crate::detect::detect_vp_project;
use crate::detect_lint::detect_remand_lint_suppressed_rules;
use crate::process::{
    ChangedScope, CommandRunner, SystemCommandRunner, changed_scope_for_stack,
    missing_tool_diagnostic, run_spec, tool_crash_diagnostic,
};
pub use crate::ts_parse::{parse_eslint_json, parse_oxlint_json};
use crate::ts_parse::{parse_fmt_check_output, parse_tap_summary, parse_vitest_json};
use crate::{AdapterCheckOutput, AdapterError, DetectedStack, LanguageAdapter};

pub(crate) const TS_EXTENSIONS: &[&str] =
    &[".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TsRunner {
    Vp,
    Oxlint,
    Eslint,
}

pub struct TsAdapter<R: CommandRunner = SystemCommandRunner> {
    runner: R,
}

impl Default for TsAdapter<SystemCommandRunner> {
    fn default() -> Self {
        Self::new()
    }
}

impl TsAdapter<SystemCommandRunner> {
    pub fn new() -> Self {
        Self {
            runner: SystemCommandRunner,
        }
    }
}

impl<R: CommandRunner> TsAdapter<R> {
    pub fn with_runner(runner: R) -> Self {
        Self { runner }
    }

    pub fn runner(&self) -> &R {
        &self.runner
    }

    fn resolve_linter(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
    ) -> Option<(TsRunner, PathBuf)> {
        match config.adapters.ts.runner.as_str() {
            "vp" => self.find_bin("vp", &stack.root).map(|p| (TsRunner::Vp, p)),
            "oxlint" => self
                .find_bin("oxlint", &stack.root)
                .map(|p| (TsRunner::Oxlint, p)),
            "eslint" => self
                .find_bin("eslint", &stack.root)
                .map(|p| (TsRunner::Eslint, p)),
            _ => {
                if detect_vp_project(&stack.root)
                    && let Some(path) = self.find_bin("vp", &stack.root)
                {
                    return Some((TsRunner::Vp, path));
                }
                if let Some(path) = self.find_bin("oxlint", &stack.root) {
                    return Some((TsRunner::Oxlint, path));
                }
                self.find_bin("eslint", &stack.root)
                    .map(|p| (TsRunner::Eslint, p))
            }
        }
    }

    fn find_bin(&self, name: &str, root: &Path) -> Option<PathBuf> {
        let local = root.join("node_modules").join(".bin").join(name);
        if self.runner.exists(&local, root) {
            return Some(local);
        }
        let global = PathBuf::from(name);
        if self.runner.exists(&global, root) {
            return Some(global);
        }
        None
    }

    fn run_fmt_command(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
        targets: &[String],
    ) -> Vec<Diagnostic> {
        let tool = if (detect_vp_project(&stack.root) || config.adapters.ts.runner == "vp")
            && let Some(path) = self.find_bin("vp", &stack.root)
        {
            ("vp", path)
        } else if let Some(path) = self.find_bin("oxfmt", &stack.root) {
            ("oxfmt", path)
        } else {
            return missing_tool_diagnostic("ts", "vp/oxfmt", &stack.scope, config)
                .into_iter()
                .collect();
        };

        let mut args = if tool.0 == "vp" {
            vec!["fmt".to_owned()]
        } else {
            Vec::new()
        };
        if check_only {
            args.push("--check".to_owned());
        }
        args.extend(targets.iter().cloned());

        match run_spec(&self.runner, tool.1, args, &stack.root) {
            Ok(out) if out.status == 0 => Vec::new(),
            Ok(out) if check_only => parse_fmt_check_output(
                tool.0,
                &out.stdout,
                &out.stderr,
                out.status,
                &stack.root,
                &stack.scope,
            ),
            Ok(out) => vec![tool_crash_diagnostic(
                tool.0,
                &stack.scope,
                out.status,
                &out.stdout,
                &out.stderr,
                "formatter command exited non-zero",
            )],
            Err(err) => vec![tool_crash_diagnostic(
                tool.0,
                &stack.scope,
                -1,
                "",
                &err.to_string(),
                "failed to launch formatter",
            )],
        }
    }
}

impl<R: CommandRunner> LanguageAdapter for TsAdapter<R> {
    fn language(&self) -> &'static str {
        "ts"
    }

    fn check(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        changed_files: Option<&[PathBuf]>,
    ) -> AdapterCheckOutput {
        let active_rules = if !stack.suppressed_ts_rules.is_empty() {
            stack.suppressed_ts_rules.clone()
        } else {
            detect_remand_lint_suppressed_rules(&stack.root)
        };
        let targets = match changed_scope_for_stack(stack, changed_files, TS_EXTENSIONS) {
            ChangedScope::Skip => return AdapterCheckOutput::default(),
            ChangedScope::Full => Vec::new(),
            ChangedScope::Files(list) => list,
        };

        let Some((runner_kind, program)) = self.resolve_linter(stack, config) else {
            let expected = if config.adapters.ts.runner != "auto" {
                config.adapters.ts.runner.as_str()
            } else if detect_vp_project(&stack.root) {
                "vp"
            } else {
                "oxlint"
            };
            return AdapterCheckOutput {
                diagnostics: missing_tool_diagnostic("ts", expected, &stack.scope, config)
                    .into_iter()
                    .collect(),
                suppressed_ts_rules_by_scope: BTreeMap::new(),
            };
        };

        let (tool_label, args) = build_lint_args(runner_kind, &stack.root, &targets);
        let mut lint_ran_cleanly = false;
        let mut diagnostics = match run_spec(&self.runner, program, args, &stack.root) {
            Ok(out) => {
                let parsed = match runner_kind {
                    TsRunner::Vp | TsRunner::Oxlint => {
                        parse_oxlint_json(&out.stdout, &stack.root, &stack.scope)
                    }
                    TsRunner::Eslint => parse_eslint_json(&out.stdout, &stack.root, &stack.scope),
                };
                match parsed {
                    Ok(list) if !list.is_empty() || out.status == 0 => {
                        lint_ran_cleanly = true;
                        list
                    }
                    Ok(_) => vec![tool_crash_diagnostic(
                        tool_label,
                        &stack.scope,
                        out.status,
                        &out.stdout,
                        &out.stderr,
                        "linter exited non-zero without emitting diagnostics",
                    )],
                    Err(reason) => vec![tool_crash_diagnostic(
                        tool_label,
                        &stack.scope,
                        out.status,
                        &out.stdout,
                        &out.stderr,
                        &reason,
                    )],
                }
            }
            Err(err) => vec![tool_crash_diagnostic(
                tool_label,
                &stack.scope,
                -1,
                "",
                &err.to_string(),
                "failed to launch linter",
            )],
        };

        if runner_kind == TsRunner::Vp || self.find_bin("oxfmt", &stack.root).is_some() {
            diagnostics.extend(self.run_fmt_command(stack, config, true, &targets));
        }

        let mut suppressed_ts_rules_by_scope = BTreeMap::new();
        if lint_ran_cleanly && !active_rules.is_empty() {
            suppressed_ts_rules_by_scope.insert(stack.scope.clone(), active_rules);
        }

        AdapterCheckOutput {
            diagnostics,
            suppressed_ts_rules_by_scope,
        }
    }

    fn fmt(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
    ) -> Vec<Diagnostic> {
        self.run_fmt_command(stack, config, check_only, &[])
    }

    fn test(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        extra_args: &[String],
    ) -> Result<ScopeReceipt, AdapterError> {
        let (runner_name, program, mut args, use_tap) = if detect_vp_project(&stack.root)
            && let Some(path) = self.find_bin("vp", &stack.root)
        {
            (
                "vp test",
                path,
                vec!["test".to_owned(), "--reporter=json".to_owned()],
                false,
            )
        } else if let Some(path) = self.find_bin("vitest", &stack.root) {
            (
                "vitest",
                path,
                vec!["run".to_owned(), "--reporter=json".to_owned()],
                false,
            )
        } else if self.runner.exists(Path::new("node"), &stack.root) {
            (
                "node --test",
                PathBuf::from("node"),
                vec!["--test".to_owned(), "--test-reporter=tap".to_owned()],
                true,
            )
        } else {
            return Err(AdapterError::MissingTool {
                language: "ts".to_owned(),
                tool: "vp/vitest/node".to_owned(),
                detail: "no JS/TS test runner found".to_owned(),
            });
        };
        let report_file = if use_tap {
            None
        } else {
            Some(NamedTempFile::new().map_err(|source| AdapterError::Io {
                path: stack.root.join("vitest-report.json"),
                source,
            })?)
        };
        if let Some(tmp) = &report_file {
            args.push(format!("--outputFile={}", tmp.path().display()));
        }
        args.extend(extra_args.iter().cloned());

        let out = run_spec(&self.runner, program, args, &stack.root).map_err(|err| {
            AdapterError::ToolFailed {
                tool: runner_name.to_owned(),
                exit_code: -1,
                detail: err.to_string(),
            }
        })?;

        let (passed, failed, skipped) = if use_tap {
            parse_tap_summary(&out.stdout)
        } else {
            // WHY: Vitest 5 / `vp test --reporter=json` writes JSON to disk and prints a banner; `--outputFile` avoids polluting the workspace tree hash.
            let from_file = report_file
                .as_ref()
                .and_then(|tmp| std::fs::read_to_string(tmp.path()).ok())
                .filter(|raw| !raw.trim().is_empty());
            let payload = from_file.as_deref().unwrap_or(&out.stdout);
            parse_vitest_json(payload)
        }
        .map_err(|message| AdapterError::Parse {
            tool: runner_name.to_owned(),
            message,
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
            language: "ts".to_owned(),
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

fn build_lint_args(kind: TsRunner, root: &Path, targets: &[String]) -> (&'static str, Vec<String>) {
    match kind {
        TsRunner::Vp => {
            // WHY: `vp check` does not support `--format json`; always invoke `vp lint --format json`.
            let mut args = vec!["lint".to_owned(), "--format".to_owned(), "json".to_owned()];
            if root.join("tsconfig.json").is_file() && !vite_config_has_type_check(root) {
                args.push("--type-check".to_owned());
            }
            args.extend(targets.iter().cloned());
            ("vp", args)
        }
        TsRunner::Oxlint => {
            let mut args = vec!["--format".to_owned(), "json".to_owned()];
            if targets.is_empty() {
                args.push(".".to_owned());
            } else {
                args.extend(targets.iter().cloned());
            }
            ("oxlint", args)
        }
        TsRunner::Eslint => {
            let mut args = vec!["--format".to_owned(), "json".to_owned()];
            if targets.is_empty() {
                args.push(".".to_owned());
            } else {
                args.extend(targets.iter().cloned());
            }
            ("eslint", args)
        }
    }
}

fn vite_config_has_type_check(root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(root) else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with("vite.config."))
            && std::fs::read_to_string(entry.path()).is_ok_and(|src| src.contains("typeCheck"))
    })
}
