//! Native static lint and format adapters for TypeScript/JavaScript, Rust, Python, and Go.

pub mod custom;
mod custom_parse;
pub mod detect;
pub mod ephemeral;
mod go;
pub mod process;
mod python;
mod rust;
mod rust_parse;
mod stream;
mod support;
pub mod tools;
mod ts;
mod ts_parse;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use remand_core::config::RemandConfig;
use remand_core::diagnostic::Diagnostic;
use remand_core::progress::{NoopProgress, ProgressEvent, ProgressReporter};

pub use custom::{CustomDiagDefaults, CustomLanguageAdapter};
pub use detect::{DetectedStack, detect_stacks, has_ancestor_node_modules};
pub use ephemeral::{
    GeneratedTsConfigs, write_python_ephemeral_config, write_ts_ephemeral_configs,
};
pub use go::{GoAdapter, parse_golangci_lint_json};
pub use process::{
    CommandOutput, CommandRunner, CommandSpec, ProcessError, SystemCommandRunner,
    chunk_paths_for_argv, path_to_posix, tool_crash_diagnostic,
};
pub use python::{PythonAdapter, parse_ruff_json};
pub use rust::RustAdapter;
pub use rust_parse::parse_clippy_json;
pub(crate) use support::{
    MAX_ARGV_BYTES, build_ignore_set, filter_non_ignored_targets, tool_error_diagnostics,
    walk_stack_files,
};
use tools::ToolId;
pub use ts::{TsAdapter, parse_oxlint_json};

#[derive(Debug, Clone, Copy)]
pub struct AdapterRunOptions<'a> {
    pub repo_root: &'a Path,
    pub changed_files: Option<&'a [PathBuf]>,
    pub fix: bool,
    pub include_fmt: bool,
    pub offline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AdapterCheckOutput {
    pub diagnostics: Vec<Diagnostic>,
    pub suppressed_ts_rules_by_scope: BTreeMap<String, HashSet<String>>,
}

#[derive(Debug, thiserror::Error)]
pub enum AdapterError {
    #[error("missing required tool `{tool}` for language `{language}`: {detail}")]
    MissingTool {
        language: String,
        tool: String,
        detail: String,
    },
    #[error("failed to parse output from `{tool}`: {message}")]
    Parse { tool: String, message: String },
    #[error("tool `{tool}` failed (exit {exit_code}): {detail}")]
    ToolFailed {
        tool: String,
        exit_code: i32,
        detail: String,
    },
    #[error("adapter I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("unsupported language adapter `{language}`")]
    UnsupportedLanguage { language: String },
}

pub trait LanguageAdapter: Send + Sync {
    fn language(&self) -> &str;
    fn lint(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        opts: &AdapterRunOptions<'_>,
    ) -> AdapterCheckOutput;
    fn fmt(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
        opts: &AdapterRunOptions<'_>,
    ) -> Vec<Diagnostic>;
}

pub fn run_adapters_check(
    stacks: &[DetectedStack],
    config: &RemandConfig,
    opts: &AdapterRunOptions<'_>,
) -> AdapterCheckOutput {
    run_adapters_check_with_progress(stacks, config, opts, Arc::new(NoopProgress))
}

pub fn run_adapters_check_with_progress(
    stacks: &[DetectedStack],
    config: &RemandConfig,
    opts: &AdapterRunOptions<'_>,
    progress: Arc<dyn ProgressReporter>,
) -> AdapterCheckOutput {
    let factory_progress = Arc::clone(&progress);
    run_adapters_check_with(stacks, config, opts, progress.as_ref(), move |lang| {
        adapter_for_language(lang, config, Arc::clone(&factory_progress))
    })
}

fn run_adapters_check_with<F>(
    stacks: &[DetectedStack],
    config: &RemandConfig,
    opts: &AdapterRunOptions<'_>,
    progress: &dyn ProgressReporter,
    factory: F,
) -> AdapterCheckOutput
where
    F: Fn(&str) -> Option<Box<dyn LanguageAdapter>> + Sync,
{
    let mut combined = AdapterCheckOutput::default();
    let results: Vec<AdapterCheckOutput> = std::thread::scope(|scope| {
        let handles: Vec<_> = stacks
            .iter()
            .map(|stack| {
                let lang = stack.language.clone();
                let stack_scope = stack.scope.clone();
                let factory_ref = &factory;
                let handle = scope.spawn(move || match factory_ref(&stack.language) {
                    Some(adapter) => {
                        let adapter_ref = adapter.as_ref();
                        if opts.include_fmt && !opts.fix {
                            // WHY: Read-only lint and fmt checks do not mutate files, so run them concurrently.
                            std::thread::scope(|inner| {
                                let lint_handle = inner.spawn(|| {
                                    run_lint_tracked(adapter_ref, stack, config, opts, progress)
                                });
                                let fmt_handle = inner.spawn(|| {
                                    run_fmt_tracked(
                                        adapter_ref,
                                        stack,
                                        config,
                                        true,
                                        opts,
                                        progress,
                                    )
                                });
                                let mut out =
                                    lint_handle.join().unwrap_or_else(|_| AdapterCheckOutput {
                                        diagnostics: vec![tool_crash_diagnostic(
                                            &stack.language,
                                            &stack.scope,
                                            -1,
                                            "",
                                            "lint worker thread panicked",
                                            "internal adapter panic",
                                        )],
                                        suppressed_ts_rules_by_scope: BTreeMap::new(),
                                    });
                                let fmt_diags = fmt_handle.join().unwrap_or_else(|_| {
                                    vec![tool_crash_diagnostic(
                                        &stack.language,
                                        &stack.scope,
                                        -1,
                                        "",
                                        "formatter worker thread panicked",
                                        "internal adapter panic",
                                    )]
                                });
                                out.diagnostics.extend(fmt_diags);
                                out
                            })
                        } else {
                            let mut out =
                                run_lint_tracked(adapter_ref, stack, config, opts, progress);
                            if opts.include_fmt {
                                let check_only = !opts.fix;
                                out.diagnostics.extend(run_fmt_tracked(
                                    adapter_ref,
                                    stack,
                                    config,
                                    check_only,
                                    opts,
                                    progress,
                                ));
                            }
                            out
                        }
                    }
                    None => AdapterCheckOutput::default(),
                });
                (lang, stack_scope, handle)
            })
            .collect();

        handles
            .into_iter()
            .map(|(lang, stack_scope, handle)| match handle.join() {
                Ok(out) => out,
                Err(_) => AdapterCheckOutput {
                    diagnostics: vec![tool_crash_diagnostic(
                        &lang,
                        &stack_scope,
                        -1,
                        "",
                        "adapter worker thread panicked",
                        "internal adapter panic",
                    )],
                    suppressed_ts_rules_by_scope: BTreeMap::new(),
                },
            })
            .collect()
    });

    for out in results {
        for (scope, rules) in out.suppressed_ts_rules_by_scope {
            if !rules.is_empty() {
                combined
                    .suppressed_ts_rules_by_scope
                    .entry(scope)
                    .or_default()
                    .extend(rules);
            }
        }
        combined.diagnostics.extend(out.diagnostics);
    }
    sort_diagnostics(&mut combined.diagnostics);
    combined
}

pub fn run_adapters_fmt(
    stacks: &[DetectedStack],
    config: &RemandConfig,
    check_only: bool,
    opts: &AdapterRunOptions<'_>,
) -> Vec<Diagnostic> {
    run_adapters_fmt_with_progress(stacks, config, check_only, opts, Arc::new(NoopProgress))
}

pub fn run_adapters_fmt_with_progress(
    stacks: &[DetectedStack],
    config: &RemandConfig,
    check_only: bool,
    opts: &AdapterRunOptions<'_>,
    progress: Arc<dyn ProgressReporter>,
) -> Vec<Diagnostic> {
    let mut diagnostics: Vec<Diagnostic> = std::thread::scope(|scope| {
        let handles: Vec<_> = stacks
            .iter()
            .map(|stack| {
                let lang = stack.language.clone();
                let stack_scope = stack.scope.clone();
                let stack_progress = Arc::clone(&progress);
                let handle = scope.spawn(move || {
                    match adapter_for_language(&stack.language, config, Arc::clone(&stack_progress))
                    {
                        Some(adapter) => run_fmt_tracked(
                            adapter.as_ref(),
                            stack,
                            config,
                            check_only,
                            opts,
                            stack_progress.as_ref(),
                        ),
                        None => Vec::new(),
                    }
                });
                (lang, stack_scope, handle)
            })
            .collect();

        handles
            .into_iter()
            .flat_map(|(lang, stack_scope, handle)| match handle.join() {
                Ok(list) => list,
                Err(_) => vec![tool_crash_diagnostic(
                    &lang,
                    &stack_scope,
                    -1,
                    "",
                    "formatter worker thread panicked",
                    "internal adapter panic",
                )],
            })
            .collect()
    });
    sort_diagnostics(&mut diagnostics);
    diagnostics
}

fn run_lint_tracked(
    adapter: &dyn LanguageAdapter,
    stack: &DetectedStack,
    config: &RemandConfig,
    opts: &AdapterRunOptions<'_>,
    progress: &dyn ProgressReporter,
) -> AdapterCheckOutput {
    let task_id = format!("{}:{}:lint", stack.language, stack.scope);
    let label = format!("{} ({}) lint", stack.language, stack.scope);
    progress.emit(ProgressEvent::TaskStart {
        id: task_id.clone(),
        label,
    });
    let out = adapter.lint(stack, config, opts);
    progress.emit(ProgressEvent::TaskFinish {
        id: task_id,
        summary: format_issue_count(out.diagnostics.len()),
    });
    out
}

fn run_fmt_tracked(
    adapter: &dyn LanguageAdapter,
    stack: &DetectedStack,
    config: &RemandConfig,
    check_only: bool,
    opts: &AdapterRunOptions<'_>,
    progress: &dyn ProgressReporter,
) -> Vec<Diagnostic> {
    let task_id = format!("{}:{}:fmt", stack.language, stack.scope);
    let label = if check_only {
        format!("{} ({}) fmt check", stack.language, stack.scope)
    } else {
        format!("{} ({}) fmt", stack.language, stack.scope)
    };
    progress.emit(ProgressEvent::TaskStart {
        id: task_id.clone(),
        label,
    });
    let diags = adapter.fmt(stack, config, check_only, opts);
    progress.emit(ProgressEvent::TaskFinish {
        id: task_id,
        summary: format_issue_count(diags.len()),
    });
    diags
}

fn format_issue_count(count: usize) -> String {
    if count == 1 {
        "1 issue".to_owned()
    } else {
        format!("{count} issues")
    }
}

pub fn required_tools_for_stacks(
    stacks: &[DetectedStack],
    config: &RemandConfig,
    repo_root: &Path,
) -> Vec<ToolId> {
    let mut tools: Vec<ToolId> = Vec::new();
    for stack in stacks {
        match stack.language.as_str() {
            "ts" => {
                let (type_aware, type_check) = ts::resolve_ts_type_flags(stack, config, repo_root);
                let needs_tsgolint = type_aware || type_check;
                if let Some(existing) = tools
                    .iter_mut()
                    .find(|tool| matches!(tool, ToolId::Oxc { .. }))
                {
                    if let ToolId::Oxc { type_aware } = existing {
                        *type_aware |= needs_tsgolint;
                    }
                } else {
                    tools.push(ToolId::Oxc {
                        type_aware: needs_tsgolint,
                    });
                }
            }
            "rust" => push_unique(&mut tools, ToolId::Cargo),
            "python" => push_unique(&mut tools, ToolId::Ruff),
            "go" => {
                push_unique(&mut tools, ToolId::GolangciLint);
                if config.languages.go.fmt {
                    push_unique(&mut tools, ToolId::Gofmt);
                }
            }
            other => {
                if config
                    .languages
                    .custom
                    .get(other)
                    .is_some_and(|cfg| cfg.tool.is_some())
                {
                    push_unique(&mut tools, ToolId::Custom(other.to_owned()));
                }
            }
        }
    }
    tools
}

fn push_unique(tools: &mut Vec<ToolId>, candidate: ToolId) {
    if !tools.iter().any(|existing| existing == &candidate) {
        tools.push(candidate);
    }
}

fn adapter_for_language(
    language: &str,
    config: &RemandConfig,
    progress: Arc<dyn ProgressReporter>,
) -> Option<Box<dyn LanguageAdapter>> {
    let tools = tools::SystemToolProvisioner::new().with_progress(Arc::clone(&progress));
    match language {
        "ts" => Some(Box::new(
            TsAdapter::with_runner_and_tools(SystemCommandRunner, tools).with_progress(progress),
        )),
        "rust" => Some(Box::new(
            RustAdapter::with_runner_and_tools(SystemCommandRunner, tools).with_progress(progress),
        )),
        "python" => Some(Box::new(
            PythonAdapter::with_runner_and_tools(SystemCommandRunner, tools)
                .with_progress(progress),
        )),
        "go" => Some(Box::new(
            GoAdapter::with_runner_and_tools(SystemCommandRunner, tools).with_progress(progress),
        )),
        other => config.languages.custom.contains_key(other).then(|| {
            Box::new(
                CustomLanguageAdapter::with_runner_and_tools(
                    other.to_owned(),
                    SystemCommandRunner,
                    tools,
                )
                .with_progress(progress),
            ) as Box<dyn LanguageAdapter>
        }),
    }
}

fn sort_diagnostics(diagnostics: &mut [Diagnostic]) {
    diagnostics.sort_by(|a, b| {
        (a.domain, a.file.as_str(), a.line, a.col, a.rule_id.as_str()).cmp(&(
            b.domain,
            b.file.as_str(),
            b.line,
            b.col,
            b.rule_id.as_str(),
        ))
    });
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
