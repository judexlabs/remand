use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use remand_adapters::{AdapterCheckOutput, DetectedStack, detect_stacks, run_adapters_check};
use remand_core::catalog::RuleCatalog;
use remand_core::config::{Mode, OutputFormat, RemandConfig, load_config};
use remand_core::diagnostic::{Diagnostic, Verdict};
use remand_core::diff::{
    DiffOptions, DiffSnapshot, FileChangeKind, collect_diff, compute_tree_hash,
};
use remand_core::evidence::verify_evidence;
use remand_core::governance::check_config_lock;
use remand_core::ratchet::{RatchetReport, evaluate_entropy_and_ratchets};
use remand_core::render::render_verdict;
use remand_guards::{GuardRunOptions, run_guards};
use serde::Serialize;

use crate::runner::{
    CliError, base_governance_config, load_staged_config, normalize_posix, resolve_mode,
};

#[cfg(test)]
#[path = "cmd_check_tests.rs"]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckOptions {
    pub mode: Option<Mode>,
    pub format: OutputFormat,
    pub changed: bool,
    pub staged: bool,
    pub fast: bool,
    pub base: Option<String>,
    pub require_evidence: bool,
    pub max_issues: Option<usize>,
    pub all: bool,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            mode: None,
            format: OutputFormat::Compact,
            changed: false,
            staged: false,
            fast: false,
            base: None,
            require_evidence: false,
            max_issues: None,
            all: false,
        }
    }
}

pub fn execute_check(repo_root: &Path, opts: &CheckOptions) -> Result<Verdict, CliError> {
    execute_check_with(repo_root, opts, run_adapters_check)
}

pub(crate) fn execute_check_with<F>(
    repo_root: &Path,
    opts: &CheckOptions,
    run_adapters: F,
) -> Result<Verdict, CliError>
where
    F: FnOnce(&[DetectedStack], &RemandConfig, Option<&[PathBuf]>) -> AdapterCheckOutput,
{
    let started = Instant::now();
    let mut config = if opts.staged {
        load_staged_config(repo_root)?
    } else {
        load_config(repo_root)?
    };
    if opts.require_evidence {
        config.evidence.require_receipt = true;
    }
    let mode = resolve_mode(opts.mode, config.gate.default_mode);

    let base = opts
        .base
        .clone()
        .unwrap_or_else(|| config.diff.base.clone());
    let diff = collect_diff(
        repo_root,
        &DiffOptions {
            base,
            staged_only: opts.staged,
        },
    )?;
    let tree_hash = compute_tree_hash(repo_root, &config.ignore.paths, false)?;
    let stacks = detect_stacks(repo_root, &config);

    let mut diagnostics = Vec::new();

    let gov_config = base_governance_config(&config, mode, &diff);
    diagnostics.extend(check_config_lock(&gov_config, mode, &diff));

    let changed_scopes = collect_changed_scopes(&diff, &stacks);
    let scopes_with_tests: HashSet<(String, String)> = stacks
        .iter()
        .filter(|s| s.has_tests)
        .map(|s| (s.language.clone(), s.scope.clone()))
        .collect();
    let evidence_diags = verify_evidence(
        repo_root,
        &config,
        &diff,
        &changed_scopes,
        &scopes_with_tests,
    )?;
    let evidence_summary = if config.evidence.require_receipt {
        Some(serde_json::json!({
            "required": true,
            "receipt_path": config.evidence.receipt_path,
            "issue_count": evidence_diags.len(),
            "ok": evidence_diags.is_empty(),
        }))
    } else {
        None
    };
    diagnostics.extend(evidence_diags);

    let adapter_changed_paths: Vec<PathBuf> = diff
        .files
        .iter()
        .map(|f| PathBuf::from(normalize_posix(&f.path)))
        .collect();
    let adapter_scope = if !opts.all && (opts.changed || opts.staged) {
        Some(adapter_changed_paths.as_slice())
    } else {
        None
    };

    // WHY: Run adapters before guards in non-fast mode so per-stack suppression reflects live lint runs.
    let (adapter_diags, suppressed_by_scope) = if opts.fast {
        (Vec::new(), BTreeMap::new())
    } else {
        let adapter_out = run_adapters(&stacks, &config, adapter_scope);
        (
            adapter_out.diagnostics,
            adapter_out.suppressed_ts_rules_by_scope,
        )
    };
    diagnostics.extend(adapter_diags);

    let guard_out = run_guards(
        repo_root,
        &config,
        &diff,
        &GuardRunOptions {
            mode,
            suppress_ts_rules: HashSet::new(),
            fast_diff_only: opts.fast,
        },
    )?;
    diagnostics.extend(filter_suppressed_ts_guard_diagnostics(
        guard_out.diagnostics,
        &stacks,
        &suppressed_by_scope,
    ));

    // WHY: Skipping ratchets under --fast avoids false RMD-RAT-002 drops for unscanned files.
    let ratchet_summary = if opts.fast {
        None
    } else {
        let report = evaluate_entropy_and_ratchets(repo_root, &config, &guard_out.ratchet_counts)?;
        let summary = summarize_ratchet(&report);
        diagnostics.extend(report.diagnostics);
        Some(summary)
    };

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut verdict = Verdict {
        mode,
        elapsed_ms,
        tree_hash,
        diagnostics,
        ratchet_summary,
        evidence_summary,
    };
    verdict.sort_and_dedup();
    Ok(verdict)
}

pub fn run_check(repo_root: &Path, opts: &CheckOptions) -> Result<i32, CliError> {
    let verdict = execute_check(repo_root, opts)?;
    let max_issues = if opts.all {
        None
    } else if let Some(n) = opts.max_issues {
        Some(n)
    } else if opts.staged {
        Some(load_staged_config(repo_root)?.gate.max_issues)
    } else {
        Some(load_config(repo_root)?.gate.max_issues)
    };
    println!("{}", render_verdict(&verdict, opts.format, max_issues));
    Ok(verdict.exit_code())
}

fn summarize_ratchet(report: &RatchetReport) -> serde_json::Value {
    let tracked = report
        .metrics
        .iter()
        .filter(|m| m.baseline.is_some())
        .count();
    let exceeded = report
        .diagnostics
        .iter()
        .filter(|d| d.rule_id != "RMD-RAT-002")
        .count();
    let lowerable = report
        .diagnostics
        .iter()
        .filter(|d| d.rule_id == "RMD-RAT-002")
        .count();
    serde_json::json!({
        "total_metrics": report.metrics.len(),
        "tracked_baselines": tracked,
        "exceeded": exceeded,
        "lowerable": lowerable,
    })
}

fn collect_changed_scopes(diff: &DiffSnapshot, stacks: &[DetectedStack]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for file in &diff.files {
        let mut paths = vec![normalize_posix(&file.path)];
        if let FileChangeKind::Renamed { from } = &file.kind {
            paths.push(normalize_posix(from));
        }

        for path in paths {
            for stack in stacks {
                if stack_matches_file(&path, stack) {
                    let key = (stack.language.clone(), stack.scope.clone());
                    if seen.insert(key.clone()) {
                        out.push(key);
                    }
                }
            }
        }
    }
    out
}

fn stack_matches_file(norm_path: &str, stack: &DetectedStack) -> bool {
    let in_scope = if stack.scope == "." {
        true
    } else {
        norm_path == stack.scope || norm_path.starts_with(&format!("{}/", stack.scope))
    };
    if !in_scope {
        return false;
    }

    let file_name = norm_path.rsplit('/').next().unwrap_or(norm_path);
    match stack.language.as_str() {
        "ts" => {
            has_any_ext(
                file_name,
                &[".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"],
            ) || matches!(
                file_name,
                "package.json"
                    | "package-lock.json"
                    | "pnpm-lock.yaml"
                    | "yarn.lock"
                    | "bun.lock"
                    | "bun.lockb"
            ) || file_name.starts_with("tsconfig")
                || file_name.starts_with("vite.config.")
                || file_name.starts_with("vitest.config.")
                || file_name.starts_with(".oxlintrc")
                || file_name.starts_with("eslint.config.")
        }
        "rust" => {
            file_name.ends_with(".rs")
                || matches!(
                    file_name,
                    "Cargo.toml"
                        | "Cargo.lock"
                        | "clippy.toml"
                        | ".clippy.toml"
                        | "rustfmt.toml"
                        | ".rustfmt.toml"
                )
                || file_name.starts_with("rust-toolchain")
        }
        "python" => {
            has_any_ext(file_name, &[".py", ".pyi"])
                || matches!(
                    file_name,
                    "pyproject.toml"
                        | "ruff.toml"
                        | ".ruff.toml"
                        | "setup.py"
                        | "setup.cfg"
                        | "uv.lock"
                        | "poetry.lock"
                        | "pytest.ini"
                        | "conftest.py"
                )
                || (file_name.starts_with("requirements") && file_name.ends_with(".txt"))
        }
        "go" => {
            file_name.ends_with(".go")
                || matches!(
                    file_name,
                    "go.mod" | "go.sum" | ".golangci.yml" | ".golangci.yaml"
                )
        }
        _ => false,
    }
}

fn filter_suppressed_ts_guard_diagnostics(
    guard_diags: Vec<Diagnostic>,
    stacks: &[DetectedStack],
    suppressed_by_scope: &BTreeMap<String, HashSet<String>>,
) -> Vec<Diagnostic> {
    if suppressed_by_scope.is_empty() {
        return guard_diags;
    }
    let catalog_superseded = RuleCatalog::builtin().superseded_by_active_lint();
    guard_diags
        .into_iter()
        .filter(|diag| {
            if diag.rule_id == "RMD-WVR-001"
                || !catalog_superseded.contains(diag.rule_id.as_str())
                || !is_js_ts_path(&diag.file)
            {
                return true;
            }
            let norm_file = normalize_posix(&diag.file);
            let Some(scope) = matching_ts_stack_scope(&norm_file, stacks) else {
                return true;
            };
            let Some(rules) = suppressed_by_scope.get(scope) else {
                return true;
            };
            !rules.contains(&diag.rule_id)
        })
        .collect()
}

fn matching_ts_stack_scope<'a>(norm_file: &str, stacks: &'a [DetectedStack]) -> Option<&'a str> {
    stacks
        .iter()
        .filter(|s| {
            s.language == "ts"
                && (s.scope == "."
                    || norm_file == s.scope
                    || norm_file.starts_with(&format!("{}/", s.scope)))
        })
        .max_by_key(|s| if s.scope == "." { 0 } else { s.scope.len() })
        .map(|s| s.scope.as_str())
}

fn is_js_ts_path(path: &str) -> bool {
    let file_name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    has_any_ext(
        &file_name,
        &[".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"],
    )
}

fn has_any_ext(name: &str, exts: &[&str]) -> bool {
    exts.iter().any(|ext| name.ends_with(ext))
}
