use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use remand_adapters::{
    AdapterRunOptions, DetectedStack, detect_stacks, run_adapters_fmt_with_progress,
};
use remand_core::config::{OutputFormat, RemandConfig, load_config};
use remand_core::diagnostic::{Diagnostic, Verdict};
use remand_core::diff::{DiffOptions, collect_diff, compute_tree_hash_with_progress};
use remand_core::progress::{NoopProgress, ProgressEvent, ProgressReporter};
use remand_core::render::render_verdict;

use crate::progress::CliProgress;
use crate::runner::{CliError, load_staged_config, normalize_posix, resolve_mode};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FmtOptions {
    pub check: bool,
    pub changed: bool,
    pub staged: bool,
    pub format: OutputFormat,
    pub offline: bool,
}

pub fn execute_fmt(repo_root: &Path, opts: &FmtOptions) -> Result<Verdict, CliError> {
    let progress: Arc<dyn ProgressReporter> = Arc::new(NoopProgress);
    let (verdict, _) =
        execute_fmt_inner(repo_root, opts, Arc::clone(&progress), move |s, c, k, o| {
            run_adapters_fmt_with_progress(s, c, k, o, Arc::clone(&progress))
        })?;
    Ok(verdict)
}

#[cfg(test)]
pub(crate) fn execute_fmt_with<F>(
    repo_root: &Path,
    opts: &FmtOptions,
    run_fmt: F,
) -> Result<Verdict, CliError>
where
    F: FnOnce(&[DetectedStack], &RemandConfig, bool, &AdapterRunOptions<'_>) -> Vec<Diagnostic>,
{
    let progress: Arc<dyn ProgressReporter> = Arc::new(NoopProgress);
    let (verdict, _) = execute_fmt_inner(repo_root, opts, progress, run_fmt)?;
    Ok(verdict)
}

fn execute_fmt_inner<F>(
    repo_root: &Path,
    opts: &FmtOptions,
    progress: Arc<dyn ProgressReporter>,
    run_fmt: F,
) -> Result<(Verdict, usize), CliError>
where
    F: FnOnce(&[DetectedStack], &RemandConfig, bool, &AdapterRunOptions<'_>) -> Vec<Diagnostic>,
{
    let started = Instant::now();
    let config = if opts.staged {
        load_staged_config(repo_root)?
    } else {
        load_config(repo_root)?
    };
    let max_issues = config.gate.max_issues;
    let mode = resolve_mode(None, config.gate.default_mode);

    let changed_paths: Option<Vec<PathBuf>> = if opts.changed || opts.staged {
        progress.emit(ProgressEvent::TaskStart {
            id: "diff".to_owned(),
            label: "collect git diff".to_owned(),
        });
        let diff = collect_diff(
            repo_root,
            &DiffOptions {
                base: config.diff.base.clone(),
                staged_only: opts.staged,
            },
        )?;
        let count = diff.files.len();
        progress.emit(ProgressEvent::TaskFinish {
            id: "diff".to_owned(),
            summary: if count == 1 {
                "1 file".to_owned()
            } else {
                format!("{count} files")
            },
        });
        Some(
            diff.files
                .iter()
                .map(|f| PathBuf::from(normalize_posix(&f.path)))
                .collect(),
        )
    } else {
        None
    };

    progress.emit(ProgressEvent::TaskStart {
        id: "stacks".to_owned(),
        label: "detect language stacks".to_owned(),
    });
    let stacks = detect_stacks(repo_root, &config);
    progress.emit(ProgressEvent::TaskFinish {
        id: "stacks".to_owned(),
        summary: if stacks.len() == 1 {
            "1 stack".to_owned()
        } else {
            format!("{} stacks", stacks.len())
        },
    });

    let adapter_opts = AdapterRunOptions {
        repo_root,
        changed_files: changed_paths.as_deref(),
        fix: !opts.check,
        include_fmt: true,
        offline: opts.offline,
    };
    let diagnostics = run_fmt(&stacks, &config, opts.check, &adapter_opts);
    // WHY: Hash after formatting (only when JSON output requires `tree_hash`) so verdict matches final state.
    let tree_hash = if opts.format == OutputFormat::Json {
        progress.emit(ProgressEvent::TaskStart {
            id: "tree_hash".to_owned(),
            label: "hash workspace tree".to_owned(),
        });
        let hash = compute_tree_hash_with_progress(
            repo_root,
            &config.ignore.paths,
            false,
            progress.as_ref(),
        )?;
        progress.emit(ProgressEvent::TaskFinish {
            id: "tree_hash".to_owned(),
            summary: "ok".to_owned(),
        });
        hash
    } else {
        String::new()
    };

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut verdict = Verdict {
        mode,
        elapsed_ms,
        tree_hash,
        diagnostics,
        ratchet_summary: None,
    };
    verdict.sort_and_dedup();
    Ok((verdict, max_issues))
}

pub fn run_fmt_with_progress(
    repo_root: &Path,
    opts: &FmtOptions,
    progress: &Arc<CliProgress>,
) -> Result<i32, CliError> {
    let adapter_progress: Arc<dyn ProgressReporter> = progress.clone();
    let outer_progress: Arc<dyn ProgressReporter> = progress.clone();
    let (verdict, max_issues) =
        execute_fmt_inner(repo_root, opts, outer_progress, move |s, c, k, o| {
            run_adapters_fmt_with_progress(s, c, k, o, Arc::clone(&adapter_progress))
        })?;
    progress.finish();
    println!(
        "{}",
        render_verdict(&verdict, opts.format, Some(max_issues))
    );
    Ok(verdict.exit_code())
}

#[cfg(test)]
mod tests {
    use remand_core::diff::compute_tree_hash;

    use super::*;

    #[test]
    fn execute_fmt_computes_tree_hash_after_formatting_writes() {
        let dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let file = dir.path().join("src/main.rs");
        if let Some(parent) = file.parent()
            && let Err(err) = std::fs::create_dir_all(parent)
        {
            panic!("mkdir failed: {err}");
        }
        if let Err(err) = std::fs::write(&file, "pub fn ok(){}\n") {
            panic!("write initial file failed: {err}");
        }
        let cfg = RemandConfig::default();
        let pre_hash = match compute_tree_hash(dir.path(), &cfg.ignore.paths, false) {
            Ok(h) => h,
            Err(err) => panic!("pre tree hash failed: {err}"),
        };

        let verdict = match execute_fmt_with(
            dir.path(),
            &FmtOptions {
                check: false,
                format: OutputFormat::Json,
                ..FmtOptions::default()
            },
            |_, _, check_only, _| {
                assert!(!check_only);
                if let Err(err) = std::fs::write(&file, "pub fn ok() {}\n") {
                    panic!("write formatted file failed: {err}");
                }
                Vec::new()
            },
        ) {
            Ok(v) => v,
            Err(err) => panic!("execute_fmt_with failed: {err}"),
        };

        let post_hash = match compute_tree_hash(dir.path(), &cfg.ignore.paths, false) {
            Ok(h) => h,
            Err(err) => panic!("post tree hash failed: {err}"),
        };
        assert_ne!(pre_hash, post_hash);
        assert_eq!(verdict.tree_hash, post_hash);

        let compact_verdict = match execute_fmt_with(
            dir.path(),
            &FmtOptions {
                check: true,
                format: OutputFormat::Compact,
                ..FmtOptions::default()
            },
            |_, _, _, _| Vec::new(),
        ) {
            Ok(v) => v,
            Err(err) => panic!("compact execute_fmt_with failed: {err}"),
        };
        assert!(compact_verdict.tree_hash.is_empty());
    }
}
