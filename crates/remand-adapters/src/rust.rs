use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use remand_core::config::RemandConfig;
use remand_core::diagnostic::Diagnostic;
use remand_core::progress::{NoopProgress, ProgressReporter};

use crate::process::{
    ChangedScope, CommandRunner, CommandSpec, SystemCommandRunner, changed_scope_for_stack,
    chunk_paths_for_argv, missing_tool_diagnostic, tool_crash_diagnostic,
};
use crate::rust_lints::clippy_denies_panic_escapes;
pub use crate::rust_parse::parse_clippy_json;
use crate::rust_parse::{parse_cargo_fmt_check, resolve_rust_edition};
use crate::stream::run_spec_logged;
use crate::tools::{SystemToolProvisioner, ToolId, ToolProvisioner};
use crate::{
    AdapterCheckOutput, AdapterRunOptions, DetectedStack, LanguageAdapter, MAX_ARGV_BYTES,
    build_ignore_set, filter_non_ignored_targets, tool_error_diagnostics, walk_stack_files,
};

const RUST_TRIGGER_SUFFIXES: &[&str] = &[".rs", "Cargo.toml", "Cargo.lock"];

pub struct RustAdapter<
    R: CommandRunner = SystemCommandRunner,
    P: ToolProvisioner = SystemToolProvisioner,
> {
    runner: R,
    tools: P,
    progress: Arc<dyn ProgressReporter>,
}

impl Default for RustAdapter<SystemCommandRunner, SystemToolProvisioner> {
    fn default() -> Self {
        Self::new()
    }
}

impl RustAdapter<SystemCommandRunner, SystemToolProvisioner> {
    pub fn new() -> Self {
        Self {
            runner: SystemCommandRunner,
            tools: SystemToolProvisioner::new(),
            progress: Arc::new(NoopProgress),
        }
    }
}

impl<R: CommandRunner, P: ToolProvisioner> RustAdapter<R, P> {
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

    fn run_cargo_fmt(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
        offline: bool,
    ) -> Vec<Diagnostic> {
        let cargo_tool = match self.tools.resolve(&ToolId::Cargo, config, offline) {
            Ok(tool) => tool,
            Err(err) => return tool_error_diagnostics("rust", &stack.scope, config, &err),
        };
        let mut args = vec!["fmt".to_owned(), "--all".to_owned()];
        if check_only {
            args.push("--".to_owned());
            args.push("--check".to_owned());
        }
        let task_id = format!("rust:{}:fmt", stack.scope);
        let spec = CommandSpec {
            program: cargo_tool.bin_path,
            args,
            cwd: stack.root.clone(),
            env: Vec::new(),
        };
        match run_spec_logged(
            &self.runner,
            self.progress.as_ref(),
            &task_id,
            "cargo fmt",
            &spec,
        ) {
            Ok(out) if out.status == 0 => Vec::new(),
            Ok(out) if check_only => parse_cargo_fmt_check(
                &out.stdout,
                &out.stderr,
                out.status,
                &stack.root,
                &stack.scope,
                "cargo fmt --all",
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

    fn run_rustfmt_on_files(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
        files: &[String],
    ) -> Vec<Diagnostic> {
        if !self.runner.exists(Path::new("rustfmt"), &stack.root) {
            return missing_tool_diagnostic("rust", "rustfmt", &stack.scope, config)
                .into_iter()
                .collect();
        }
        let mut by_edition: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for rel in files {
            let edition = resolve_rust_edition(&stack.root.join(rel), &stack.root);
            by_edition.entry(edition).or_default().push(rel.clone());
        }

        let mut diagnostics = Vec::new();
        for (edition, edition_files) in by_edition {
            for chunk in chunk_paths_for_argv(&edition_files, MAX_ARGV_BYTES) {
                let mut args = vec!["--edition".to_owned(), edition.clone()];
                if check_only {
                    args.push("--check".to_owned());
                }
                args.extend(chunk);

                let task_id = format!("rust:{}:fmt", stack.scope);
                let spec = CommandSpec {
                    program: PathBuf::from("rustfmt"),
                    args,
                    cwd: stack.root.clone(),
                    env: Vec::new(),
                };
                match run_spec_logged(
                    &self.runner,
                    self.progress.as_ref(),
                    &task_id,
                    "rustfmt",
                    &spec,
                ) {
                    Ok(out) if out.status == 0 => {}
                    Ok(out) if check_only => diagnostics.extend(parse_cargo_fmt_check(
                        &out.stdout,
                        &out.stderr,
                        out.status,
                        &stack.root,
                        &stack.scope,
                        "rustfmt",
                    )),
                    Ok(out) => diagnostics.push(tool_crash_diagnostic(
                        "rustfmt",
                        &stack.scope,
                        out.status,
                        &out.stdout,
                        &out.stderr,
                        "rustfmt exited non-zero",
                    )),
                    Err(err) => diagnostics.push(tool_crash_diagnostic(
                        "rustfmt",
                        &stack.scope,
                        -1,
                        "",
                        &err.to_string(),
                        "failed to launch rustfmt",
                    )),
                }
            }
        }
        diagnostics
    }
}

impl<R: CommandRunner, P: ToolProvisioner> LanguageAdapter for RustAdapter<R, P> {
    fn language(&self) -> &str {
        "rust"
    }

    fn lint(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        opts: &AdapterRunOptions<'_>,
    ) -> AdapterCheckOutput {
        if matches!(
            changed_scope_for_stack(stack, opts.changed_files, RUST_TRIGGER_SUFFIXES),
            ChangedScope::Skip
        ) {
            return AdapterCheckOutput::default();
        }
        let cargo_tool = match self.tools.resolve(&ToolId::Cargo, config, opts.offline) {
            Ok(tool) => tool,
            Err(err) => {
                return AdapterCheckOutput {
                    diagnostics: tool_error_diagnostics("rust", &stack.scope, config, &err),
                    ..AdapterCheckOutput::default()
                };
            }
        };

        // WHY: Never pass `--fix` to `cargo clippy`; it can leave partial edits and rebuild churn.
        let mut args = vec!["clippy".to_owned()];
        if is_cargo_workspace(&stack.root) {
            args.push("--workspace".to_owned());
        }
        args.extend([
            "--all-targets".to_owned(),
            "--message-format=json".to_owned(),
        ]);

        let task_id = format!("rust:{}:lint", stack.scope);
        let spec = CommandSpec {
            program: cargo_tool.bin_path,
            args,
            cwd: stack.root.clone(),
            env: Vec::new(),
        };
        let mut all_clean = false;
        let diagnostics = match run_spec_logged(
            &self.runner,
            self.progress.as_ref(),
            &task_id,
            "cargo clippy",
            &spec,
        ) {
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
                        Ok(list) if !list.is_empty() || out.status == 0 => {
                            all_clean = out.status == 0
                                || !list.iter().any(|d| is_rustc_compile_error(&d.rule_id));
                            list
                        }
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

        let mut suppressed_guard_rules_by_stack = BTreeMap::new();
        if all_clean && clippy_denies_panic_escapes(&stack.root) {
            suppressed_guard_rules_by_stack.insert(
                ("rust".to_owned(), stack.scope.clone()),
                HashSet::from(["RMD-INT-002".to_owned()]),
            );
        }

        AdapterCheckOutput {
            diagnostics,
            suppressed_guard_rules_by_stack,
        }
    }

    fn fmt(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
        opts: &AdapterRunOptions<'_>,
    ) -> Vec<Diagnostic> {
        if !config.languages.rust.fmt {
            return Vec::new();
        }
        match changed_scope_for_stack(stack, opts.changed_files, RUST_TRIGGER_SUFFIXES) {
            ChangedScope::Skip => Vec::new(),
            ChangedScope::Files(list) => {
                let ignore_set = build_ignore_set(&config.ignore.paths);
                let rs_files: Vec<String> =
                    filter_non_ignored_targets(list, stack, opts.repo_root, &ignore_set)
                        .into_iter()
                        .filter(|p| p.ends_with(".rs"))
                        .collect();
                if rs_files.is_empty() {
                    return Vec::new();
                }
                self.run_rustfmt_on_files(stack, config, check_only, &rs_files)
            }
            ChangedScope::Full => {
                let walked = walk_stack_files(stack, opts.repo_root, config, &[".rs"], true, false);
                if walked.saw_ignored {
                    if walked.files.is_empty() {
                        return Vec::new();
                    }
                    self.run_rustfmt_on_files(stack, config, check_only, &walked.files)
                } else {
                    self.run_cargo_fmt(stack, config, check_only, opts.offline)
                }
            }
        }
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

fn is_rustc_compile_error(rule_id: &str) -> bool {
    rule_id == "rustc"
        || (rule_id.len() == 5
            && rule_id.starts_with('E')
            && rule_id[1..].bytes().all(|b| b.is_ascii_digit()))
}
