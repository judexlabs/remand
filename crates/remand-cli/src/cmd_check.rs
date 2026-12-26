use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use remand_adapters::{
    AdapterCheckOutput, AdapterRunOptions, DetectedStack, detect_stacks,
    run_adapters_check_with_progress,
};
use remand_core::config::{Mode, OutputFormat, RemandConfig, load_config};
use remand_core::diagnostic::{Diagnostic, Verdict};
use remand_core::diff::{DiffOptions, collect_diff, compute_tree_hash_with_progress};
use remand_core::governance::check_config_lock;
use remand_core::progress::{NoopProgress, ProgressEvent, ProgressReporter};
use remand_core::ratchet::{RatchetReport, evaluate_entropy_and_ratchets_with_progress};
use remand_core::render::render_verdict;
use remand_guards::{GuardRunOptions, run_guards_with_progress};
use serde::Serialize;

use crate::progress::CliProgress;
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
    let progress: Arc<dyn ProgressReporter> = Arc::new(NoopProgress);
    let (verdict, _) =
        execute_check_inner(repo_root, opts, Arc::clone(&progress), move |s, c, o| {
            run_adapters_check_with_progress(s, c, o, Arc::clone(&progress))
        })?;
    Ok(verdict)
}

#[cfg(test)]
pub(crate) fn execute_check_with<F>(
    repo_root: &Path,
    opts: &CheckOptions,
    run_adapters: F,
) -> Result<Verdict, CliError>
where
    F: Fn(&[DetectedStack], &RemandConfig, &AdapterRunOptions<'_>) -> AdapterCheckOutput + Sync,
{
    let progress: Arc<dyn ProgressReporter> = Arc::new(NoopProgress);
    let (verdict, _) = execute_check_inner(repo_root, opts, progress, run_adapters)?;
    Ok(verdict)
}

fn execute_check_inner<F>(
    repo_root: &Path,
    opts: &CheckOptions,
    progress: Arc<dyn ProgressReporter>,
    run_adapters: F,
) -> Result<(Verdict, usize), CliError>
where
    F: Fn(&[DetectedStack], &RemandConfig, &AdapterRunOptions<'_>) -> AdapterCheckOutput + Sync,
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
    let default_max_issues = config.gate.max_issues;
    let mode = resolve_mode(opts.mode, config.gate.default_mode);
    let base = opts
        .base
        .clone()
        .unwrap_or_else(|| config.diff.base.clone());

    progress.emit(ProgressEvent::TaskStart {
        id: "diff".to_owned(),
        label: "collect git diff".to_owned(),
    });
    let mut diff = collect_diff(
        repo_root,
        &DiffOptions {
            base: base.clone(),
            staged_only: opts.staged,
        },
    )?;
    progress.emit(ProgressEvent::TaskFinish {
        id: "diff".to_owned(),
        summary: format_count(diff.files.len(), "file", "files"),
    });

    progress.emit(ProgressEvent::TaskStart {
        id: "stacks".to_owned(),
        label: "detect language stacks".to_owned(),
    });
    let stacks = detect_stacks(repo_root, &config);
    progress.emit(ProgressEvent::TaskFinish {
        id: "stacks".to_owned(),
        summary: format_count(stacks.len(), "stack", "stacks"),
    });

    let gov_config = base_governance_config(&config, mode, &diff);
    let pre_fix_lock_diags = check_config_lock(&gov_config, mode, &diff);
    let mut diagnostics = pre_fix_lock_diags.clone();

    let mut adapter_changed_paths: Vec<PathBuf> = diff
        .files
        .iter()
        .map(|f| PathBuf::from(normalize_posix(&f.path)))
        .collect();

    if opts.fix && pre_fix_lock_diags.is_empty() {
        // WHY: Skip mutating auto-fixes when any config-lock violation exists in agent mode (including renamed remand.toml).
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
        progress.emit(ProgressEvent::TaskStart {
            id: "fix".to_owned(),
            label: "apply auto-fixes".to_owned(),
        });
        drop(run_adapters(&stacks, &config, &fix_opts));
        progress.emit(ProgressEvent::TaskFinish {
            id: "fix".to_owned(),
            summary: "done".to_owned(),
        });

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

    let adapter_scope = if !opts.all && (opts.changed || opts.staged) {
        Some(adapter_changed_paths.as_slice())
    } else {
        None
    };
    let need_tree_hash = opts.format == OutputFormat::Json;
    let cfg_ref = &config;
    let ignore_paths = cfg_ref.ignore.paths.as_slice();
    let diff_ref = &diff;

    // WHY: Run tree hashing, tree-sitter guards/ratchets, and read-only native adapters concurrently.
    let (tree_hash_res, guards_ratchet_res, (adapter_diags, suppressed_by_stack)) =
        std::thread::scope(|scope| {
            let hash_progress = Arc::clone(&progress);
            let hash_handle = need_tree_hash.then(|| {
                scope.spawn(move || {
                    hash_progress.emit(ProgressEvent::TaskStart {
                        id: "tree_hash".to_owned(),
                        label: "hash workspace tree".to_owned(),
                    });
                    let res = compute_tree_hash_with_progress(
                        repo_root,
                        ignore_paths,
                        false,
                        hash_progress.as_ref(),
                    );
                    hash_progress.emit(ProgressEvent::TaskFinish {
                        id: "tree_hash".to_owned(),
                        summary: if res.is_ok() { "ok" } else { "failed" }.to_owned(),
                    });
                    res
                })
            });

            let guard_progress = Arc::clone(&progress);
            let guard_handle = scope.spawn(move || -> Result<_, CliError> {
                guard_progress.emit(ProgressEvent::TaskStart {
                    id: "guards".to_owned(),
                    label: "run tree-sitter guards".to_owned(),
                });
                let guard_out = run_guards_with_progress(
                    repo_root,
                    cfg_ref,
                    diff_ref,
                    &GuardRunOptions {
                        mode,
                        suppress_ts_rules: HashSet::new(),
                        fast_diff_only: opts.fast,
                    },
                    guard_progress.as_ref(),
                )?;
                guard_progress.emit(ProgressEvent::TaskFinish {
                    id: "guards".to_owned(),
                    summary: format_count(guard_out.diagnostics.len(), "issue", "issues"),
                });

                // WHY: Skipping ratchets under --fast avoids false RMD-RAT-002 drops for unscanned files.
                let ratchet = if opts.fast {
                    None
                } else {
                    guard_progress.emit(ProgressEvent::TaskStart {
                        id: "ratchet".to_owned(),
                        label: "evaluate entropy ratchets".to_owned(),
                    });
                    let report = evaluate_entropy_and_ratchets_with_progress(
                        repo_root,
                        cfg_ref,
                        &guard_out.ratchet_counts,
                        guard_progress.as_ref(),
                    )?;
                    let summary = summarize_ratchet(&report);
                    guard_progress.emit(ProgressEvent::TaskFinish {
                        id: "ratchet".to_owned(),
                        summary: format_count(report.diagnostics.len(), "issue", "issues"),
                    });
                    Some((summary, report.diagnostics))
                };
                Ok((guard_out.diagnostics, ratchet))
            });

            let adapter_result = if opts.fast {
                (Vec::new(), BTreeMap::new())
            } else {
                let verify_opts = AdapterRunOptions {
                    repo_root,
                    changed_files: adapter_scope,
                    fix: false,
                    include_fmt: opts.include_fmt,
                    offline: opts.offline,
                };
                let adapter_out = run_adapters(&stacks, cfg_ref, &verify_opts);
                (
                    adapter_out.diagnostics,
                    adapter_out.suppressed_guard_rules_by_stack,
                )
            };

            let hash_res = match hash_handle {
                Some(h) => h
                    .join()
                    .unwrap_or_else(|_| {
                        Err(remand_core::diff::DiffError::Io {
                            path: repo_root.to_path_buf(),
                            source: std::io::Error::other("tree hash thread panicked"),
                        })
                    })
                    .map_err(CliError::from),
                None => Ok(String::new()),
            };
            let gr_res = guard_handle
                .join()
                .unwrap_or_else(|_| Err(CliError::Message("guards thread panicked".to_owned())));
            (hash_res, gr_res, adapter_result)
        });

    let tree_hash = tree_hash_res?;
    let (guard_diags, ratchet_out) = guards_ratchet_res?;

    diagnostics.extend(adapter_diags);
    diagnostics.extend(filter_suppressed_guard_diagnostics(
        guard_diags,
        &stacks,
        &suppressed_by_stack,
    ));

    let ratchet_summary = match ratchet_out {
        Some((summary, ratchet_diags)) => {
            diagnostics.extend(ratchet_diags);
            Some(summary)
        }
        None => None,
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
    Ok((verdict, default_max_issues))
}

pub fn run_check_with_progress(
    repo_root: &Path,
    opts: &CheckOptions,
    progress: &Arc<CliProgress>,
) -> Result<i32, CliError> {
    let adapter_progress: Arc<dyn ProgressReporter> = progress.clone();
    let outer_progress: Arc<dyn ProgressReporter> = progress.clone();
    let (verdict, default_max_issues) =
        execute_check_inner(repo_root, opts, outer_progress, move |s, c, o| {
            run_adapters_check_with_progress(s, c, o, Arc::clone(&adapter_progress))
        })?;
    let max_issues = if opts.all {
        None
    } else if let Some(n) = opts.max_issues {
        Some(n)
    } else {
        Some(default_max_issues)
    };
    progress.finish();
    println!("{}", render_verdict(&verdict, opts.format, max_issues));
    Ok(verdict.exit_code())
}

fn format_count(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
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

fn filter_suppressed_guard_diagnostics(
    guard_diags: Vec<Diagnostic>,
    stacks: &[DetectedStack],
    suppressed_by_stack: &BTreeMap<(String, String), HashSet<String>>,
) -> Vec<Diagnostic> {
    if suppressed_by_stack.is_empty() {
        return guard_diags;
    }
    guard_diags
        .into_iter()
        .filter(|diag| {
            if diag.rule_id == "RMD-WVR-001" {
                return true;
            }
            let Some(lang) = guard_file_language(&diag.file) else {
                return true;
            };
            let norm_file = normalize_posix(&diag.file);
            let Some(scope) = matching_stack_scope(&norm_file, stacks, lang) else {
                return true;
            };
            let Some(rules) = suppressed_by_stack.get(&(lang.to_owned(), scope.to_owned())) else {
                return true;
            };
            !rules.contains(&diag.rule_id)
        })
        .collect()
}

fn guard_file_language(path: &str) -> Option<&'static str> {
    let file_name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    if is_js_ts_path(&file_name) {
        Some("ts")
    } else if file_name.ends_with(".rs") {
        Some("rust")
    } else {
        None
    }
}

fn matching_stack_scope<'a>(
    norm_file: &str,
    stacks: &'a [DetectedStack],
    lang: &str,
) -> Option<&'a str> {
    stacks
        .iter()
        .filter(|s| {
            s.language == lang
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
