use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use remand_adapters::{
    AdapterCheckOutput, AdapterRunOptions, DetectedStack, detect_stacks, run_adapters_check,
};
use remand_core::catalog::RuleCatalog;
use remand_core::config::{CONFIG_FILE_NAME, Mode, OutputFormat, RemandConfig, load_config};
use remand_core::diagnostic::{Diagnostic, Verdict};
use remand_core::diff::{DiffOptions, collect_diff, compute_tree_hash};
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
    pub max_issues: Option<usize>,
    pub all: bool,
    pub include_fmt: bool,
    pub fix: bool,
    pub offline: bool,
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
            max_issues: None,
            all: false,
            include_fmt: true,
            fix: false,
            offline: false,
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
    F: Fn(&[DetectedStack], &RemandConfig, &AdapterRunOptions<'_>) -> AdapterCheckOutput,
{
    if opts.fix && (opts.staged || opts.fast) {
        return Err(CliError::Message(
            "cannot combine --fix with --staged or --fast".to_owned(),
        ));
    }

    let started = Instant::now();
    let config = if opts.staged {
        load_staged_config(repo_root)?
    } else {
        load_config(repo_root)?
    };
    let mode = resolve_mode(opts.mode, config.gate.default_mode);
    let base = opts
        .base
        .clone()
        .unwrap_or_else(|| config.diff.base.clone());
    let mut diff = collect_diff(
        repo_root,
        &DiffOptions {
            base: base.clone(),
            staged_only: opts.staged,
        },
    )?;
    let stacks = detect_stacks(repo_root, &config);

    let gov_config = base_governance_config(&config, mode, &diff);
    let pre_fix_lock_diags = check_config_lock(&gov_config, mode, &diff);
    let mut diagnostics = pre_fix_lock_diags.clone();

    let mut adapter_changed_paths: Vec<PathBuf> = diff
        .files
        .iter()
        .map(|f| PathBuf::from(normalize_posix(&f.path)))
        .collect();

    if opts.fix {
        // WHY: Skip mutating auto-fixes when remand.toml itself violates config-lock in agent mode.
        let config_tampered = pre_fix_lock_diags
            .iter()
            .any(|d| normalize_posix(&d.file) == CONFIG_FILE_NAME);
        if !config_tampered {
            let fix_scope = if !opts.all && opts.changed {
                Some(adapter_changed_paths.as_slice())
            } else {
                None
            };
            let fix_opts = AdapterRunOptions {
                repo_root,
                changed_files: fix_scope,
                fix: true,
                include_fmt: opts.include_fmt,
                offline: opts.offline,
            };
            drop(run_adapters(&stacks, &config, &fix_opts));

            diff = collect_diff(
                repo_root,
                &DiffOptions {
                    base,
                    staged_only: false,
                },
            )?;
            let post_gov_config = base_governance_config(&config, mode, &diff);
            diagnostics.extend(check_config_lock(&post_gov_config, mode, &diff));
            adapter_changed_paths = diff
                .files
                .iter()
                .map(|f| PathBuf::from(normalize_posix(&f.path)))
                .collect();
        }
    }

    let tree_hash = compute_tree_hash(repo_root, &config.ignore.paths, false)?;
    let adapter_scope = if !opts.all && (opts.changed || opts.staged) {
        Some(adapter_changed_paths.as_slice())
    } else {
        None
    };

    // WHY: Run adapters before guards in non-fast mode so per-stack suppression reflects live lint runs.
    let (adapter_diags, suppressed_by_scope) = if opts.fast {
        (Vec::new(), BTreeMap::new())
    } else {
        let verify_opts = AdapterRunOptions {
            repo_root,
            changed_files: adapter_scope,
            fix: false,
            include_fmt: opts.include_fmt,
            offline: opts.offline,
        };
        let adapter_out = run_adapters(&stacks, &config, &verify_opts);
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
