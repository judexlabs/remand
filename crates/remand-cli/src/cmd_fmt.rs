use std::path::{Path, PathBuf};
use std::time::Instant;

use remand_adapters::{AdapterRunOptions, DetectedStack, detect_stacks, run_adapters_fmt};
use remand_core::config::{OutputFormat, RemandConfig, load_config};
use remand_core::diagnostic::{Diagnostic, Verdict};
use remand_core::diff::{DiffOptions, collect_diff, compute_tree_hash};
use remand_core::render::render_verdict;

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
    execute_fmt_with(repo_root, opts, run_adapters_fmt)
}

pub(crate) fn execute_fmt_with<F>(
    repo_root: &Path,
    opts: &FmtOptions,
    run_fmt: F,
) -> Result<Verdict, CliError>
where
    F: FnOnce(&[DetectedStack], &RemandConfig, bool, &AdapterRunOptions<'_>) -> Vec<Diagnostic>,
{
    let started = Instant::now();
    let config = if opts.staged {
        load_staged_config(repo_root)?
    } else {
        load_config(repo_root)?
    };
    let mode = resolve_mode(None, config.gate.default_mode);

    let changed_paths: Option<Vec<PathBuf>> = if opts.changed || opts.staged {
        let diff = collect_diff(
            repo_root,
            &DiffOptions {
                base: config.diff.base.clone(),
                staged_only: opts.staged,
            },
        )?;
        Some(
            diff.files
                .iter()
                .map(|f| PathBuf::from(normalize_posix(&f.path)))
                .collect(),
        )
    } else {
        None
    };

    let stacks = detect_stacks(repo_root, &config);
    let adapter_opts = AdapterRunOptions {
        repo_root,
        changed_files: changed_paths.as_deref(),
        fix: !opts.check,
        include_fmt: true,
        offline: opts.offline,
    };
    let diagnostics = run_fmt(&stacks, &config, opts.check, &adapter_opts);
    // WHY: Hash after formatting so the returned verdict reflects the final workspace state.
    let tree_hash = compute_tree_hash(repo_root, &config.ignore.paths, false)?;

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut verdict = Verdict {
        mode,
        elapsed_ms,
        tree_hash,
        diagnostics,
        ratchet_summary: None,
    };
    verdict.sort_and_dedup();
    Ok(verdict)
}

pub fn run_fmt(repo_root: &Path, opts: &FmtOptions) -> Result<i32, CliError> {
    let verdict = execute_fmt(repo_root, opts)?;
    let max_issues = if opts.staged {
        load_staged_config(repo_root)?.gate.max_issues
    } else {
        load_config(repo_root)?.gate.max_issues
    };
    println!(
        "{}",
        render_verdict(&verdict, opts.format, Some(max_issues))
    );
    Ok(verdict.exit_code())
}

#[cfg(test)]
mod tests {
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
    }
}
