use std::path::Path;
use std::time::Instant;

use remand_adapters::{detect_stacks, run_adapters_fmt};
use remand_core::config::{OutputFormat, load_config};
use remand_core::diagnostic::Verdict;
use remand_core::diff::compute_tree_hash;
use remand_core::render::render_verdict;

use crate::runner::{CliError, resolve_mode};

pub fn run_fmt(repo_root: &Path, check_only: bool) -> Result<i32, CliError> {
    let started = Instant::now();
    let config = load_config(repo_root)?;
    let mode = resolve_mode(None, config.gate.default_mode);
    let tree_hash = compute_tree_hash(repo_root, &config.ignore.paths, false)?;
    let stacks = detect_stacks(repo_root, &config);
    let diagnostics = run_adapters_fmt(&stacks, &config, check_only);

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut verdict = Verdict {
        mode,
        elapsed_ms,
        tree_hash,
        diagnostics,
        ratchet_summary: None,
        evidence_summary: None,
    };
    verdict.sort_and_dedup();
    println!(
        "{}",
        render_verdict(
            &verdict,
            OutputFormat::Compact,
            Some(config.gate.max_issues)
        )
    );
    Ok(verdict.exit_code())
}
