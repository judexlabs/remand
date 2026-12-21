//! Native toolchain adapters for TypeScript/JavaScript, Rust, Python, and Go.

mod detect;
mod detect_lint;
mod go;
mod process;
mod python;
mod rust;
mod ts;
mod ts_parse;

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use remand_core::config::RemandConfig;
use remand_core::diagnostic::Diagnostic;
use remand_core::evidence::ScopeReceipt;

pub use detect::{detect_remand_lint_active, detect_stacks, detect_vp_project};
pub use detect_lint::detect_remand_lint_suppressed_rules;
pub use go::{GoAdapter, parse_go_test_json, parse_golangci_lint_json};
pub use process::{
    CommandOutput, CommandRunner, CommandSpec, ProcessError, SystemCommandRunner,
    tool_crash_diagnostic,
};
pub use python::{PythonAdapter, has_ruff_config, parse_junit_xml, parse_ruff_json};
pub use rust::{RustAdapter, parse_cargo_test_summary, parse_clippy_json, parse_nextest_summary};
pub use ts::{TsAdapter, parse_eslint_json, parse_oxlint_json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedStack {
    pub language: String,
    pub root: PathBuf,
    pub scope: String,
    pub has_tests: bool,
    pub suppressed_ts_rules: HashSet<String>,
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
    fn language(&self) -> &'static str;
    fn check(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        changed_files: Option<&[PathBuf]>,
    ) -> AdapterCheckOutput;
    fn fmt(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        check_only: bool,
    ) -> Vec<Diagnostic>;
    fn test(
        &self,
        stack: &DetectedStack,
        config: &RemandConfig,
        extra_args: &[String],
    ) -> Result<ScopeReceipt, AdapterError>;
}

pub fn run_adapters_check(
    stacks: &[DetectedStack],
    config: &RemandConfig,
    changed_files: Option<&[PathBuf]>,
) -> AdapterCheckOutput {
    let mut combined = AdapterCheckOutput::default();
    let results: Vec<AdapterCheckOutput> = std::thread::scope(|scope| {
        let handles: Vec<_> = stacks
            .iter()
            .map(|stack| {
                let lang = stack.language.clone();
                let stack_scope = stack.scope.clone();
                let handle = scope.spawn(move || match adapter_for_language(&stack.language) {
                    Some(adapter) => adapter.check(stack, config, changed_files),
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
) -> Vec<Diagnostic> {
    let mut diagnostics: Vec<Diagnostic> = std::thread::scope(|scope| {
        let handles: Vec<_> = stacks
            .iter()
            .map(|stack| {
                let lang = stack.language.clone();
                let stack_scope = stack.scope.clone();
                let handle = scope.spawn(move || match adapter_for_language(&stack.language) {
                    Some(adapter) => adapter.fmt(stack, config, check_only),
                    None => Vec::new(),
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

pub fn run_adapters_test(
    stacks: &[DetectedStack],
    config: &RemandConfig,
    extra_args: &[String],
) -> Result<Vec<ScopeReceipt>, AdapterError> {
    let mut receipts = Vec::with_capacity(stacks.len());
    for stack in stacks {
        let Some(adapter) = adapter_for_language(&stack.language) else {
            return Err(AdapterError::UnsupportedLanguage {
                language: stack.language.clone(),
            });
        };
        receipts.push(adapter.test(stack, config, extra_args)?);
    }
    Ok(receipts)
}

fn adapter_for_language(language: &str) -> Option<Box<dyn LanguageAdapter>> {
    match language {
        "ts" => Some(Box::new(TsAdapter::new())),
        "rust" => Some(Box::new(RustAdapter::new())),
        "python" => Some(Box::new(PythonAdapter::new())),
        "go" => Some(Box::new(GoAdapter::new())),
        _ => None,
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
