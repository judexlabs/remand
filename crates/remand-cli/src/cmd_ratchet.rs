use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::Path;

use remand_core::config::{CONFIG_FILE_NAME, Mode, OutputFormat, RemandConfig, load_config};
use remand_core::diagnostic::{Diagnostic, Verdict};
use remand_core::diff::DiffSnapshot;
use remand_core::progress::{ProgressEvent, ProgressReporter};
use remand_core::ratchet::{
    RatchetReport, evaluate_entropy_and_ratchets_with_progress, snapshot_ratchet_baselines,
    sync_ratchet_downward,
};
use remand_core::render::render_verdict;
use remand_guards::{GuardRunOptions, run_guards_with_progress};

use crate::cli::RatchetAction;
use crate::runner::{CliError, EXIT_ESCALATE, EXIT_FAIL, EXIT_PASS, resolve_mode};

#[cfg(test)]
pub fn run_ratchet(
    repo_root: &Path,
    action: RatchetAction,
    explicit_mode: Option<Mode>,
) -> Result<(i32, String), CliError> {
    run_ratchet_with_progress(
        repo_root,
        action,
        explicit_mode,
        &remand_core::progress::NoopProgress,
    )
}

pub fn run_ratchet_with_progress(
    repo_root: &Path,
    action: RatchetAction,
    explicit_mode: Option<Mode>,
    progress: &dyn ProgressReporter,
) -> Result<(i32, String), CliError> {
    let config = load_config(repo_root)?;
    let mode = resolve_mode(explicit_mode, config.gate.default_mode);

    if action == RatchetAction::Snapshot && mode == Mode::Agent {
        let diag = Diagnostic::from_catalog(
            "RMD-CFG-001",
            CONFIG_FILE_NAME,
            1,
            1,
            "remand ratchet snapshot is forbidden in agent mode",
        );
        let verdict = Verdict {
            mode,
            elapsed_ms: 0,
            tree_hash: String::new(),
            diagnostics: diag.into_iter().collect(),
            ratchet_summary: None,
        };
        let rendered = render_verdict(
            &verdict,
            OutputFormat::Compact,
            Some(config.gate.max_issues),
        );
        return Ok((EXIT_ESCALATE, rendered));
    }

    let report = collect_ratchet_report(repo_root, &config, mode, progress)?;
    match action {
        RatchetAction::Status => Ok(format_status(&report, config.gate.max_issues, mode)),
        RatchetAction::Sync => apply_sync(repo_root, &report),
        RatchetAction::Snapshot => apply_snapshot(repo_root, &report),
    }
}

fn collect_ratchet_report(
    repo_root: &Path,
    config: &RemandConfig,
    mode: Mode,
    progress: &dyn ProgressReporter,
) -> Result<RatchetReport, CliError> {
    let empty_diff = DiffSnapshot {
        repo_root: repo_root.to_path_buf(),
        base_ref: None,
        has_head: false,
        files: Vec::new(),
    };
    progress.emit(ProgressEvent::TaskStart {
        id: "guards".to_owned(),
        label: "run tree-sitter guards".to_owned(),
    });
    let guard_out = run_guards_with_progress(
        repo_root,
        config,
        &empty_diff,
        &GuardRunOptions {
            mode,
            suppress_ts_rules: HashSet::new(),
            fast_diff_only: false,
        },
        progress,
    )?;
    progress.emit(ProgressEvent::TaskFinish {
        id: "guards".to_owned(),
        summary: if guard_out.diagnostics.len() == 1 {
            "1 issue".to_owned()
        } else {
            format!("{} issues", guard_out.diagnostics.len())
        },
    });
    progress.emit(ProgressEvent::TaskStart {
        id: "ratchet".to_owned(),
        label: "evaluate entropy ratchets".to_owned(),
    });
    let report = evaluate_entropy_and_ratchets_with_progress(
        repo_root,
        config,
        &guard_out.ratchet_counts,
        progress,
    )?;
    progress.emit(ProgressEvent::TaskFinish {
        id: "ratchet".to_owned(),
        summary: if report.diagnostics.len() == 1 {
            "1 issue".to_owned()
        } else {
            format!("{} issues", report.diagnostics.len())
        },
    });
    Ok(report)
}

fn format_status(report: &RatchetReport, max_issues: usize, mode: Mode) -> (i32, String) {
    let tracked: Vec<_> = report
        .metrics
        .iter()
        .filter(|m| m.baseline.is_some() || m.current > m.limit)
        .collect();

    if tracked.is_empty() && report.diagnostics.is_empty() {
        return (EXIT_PASS, "PASS (0 active ratchet baselines)".to_owned());
    }

    let mut lines = Vec::new();
    for metric in tracked {
        let base_str = metric
            .baseline
            .map_or_else(|| "-".to_owned(), |b| b.to_string());
        lines.push(format!(
            "{} {} current={} baseline={} limit={}",
            metric.table, metric.key, metric.current, base_str, metric.limit
        ));
    }

    if !report.diagnostics.is_empty() {
        let mut verdict = Verdict {
            mode,
            elapsed_ms: 0,
            tree_hash: String::new(),
            diagnostics: report.diagnostics.clone(),
            ratchet_summary: None,
        };
        verdict.sort_and_dedup();
        lines.push(render_verdict(
            &verdict,
            OutputFormat::Compact,
            Some(max_issues),
        ));
        return (EXIT_FAIL, lines.join("\n"));
    }

    (EXIT_PASS, lines.join("\n"))
}

fn apply_sync(repo_root: &Path, report: &RatchetReport) -> Result<(i32, String), CliError> {
    let path = repo_root.join(CONFIG_FILE_NAME);
    let raw = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Ok((
                EXIT_PASS,
                "No remand.toml found; nothing to sync.".to_owned(),
            ));
        }
        Err(source) => return Err(CliError::Io { path, source }),
    };

    let (updated, lowered) = sync_ratchet_downward(&raw, report)?;
    if lowered == 0 {
        return Ok((
            EXIT_PASS,
            "Ratchet baselines are already synced.".to_owned(),
        ));
    }

    std::fs::write(&path, updated).map_err(|source| CliError::Io { path, source })?;
    let noun = if lowered == 1 {
        "baseline"
    } else {
        "baselines"
    };
    Ok((
        EXIT_PASS,
        format!("Tightened {lowered} ratchet {noun} in {CONFIG_FILE_NAME}."),
    ))
}

fn apply_snapshot(repo_root: &Path, report: &RatchetReport) -> Result<(i32, String), CliError> {
    let path = repo_root.join(CONFIG_FILE_NAME);
    let raw = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            toml::to_string_pretty(&RemandConfig::default()).map_err(|source| {
                CliError::Message(format!("failed to serialize defaults: {source}"))
            })?
        }
        Err(source) => return Err(CliError::Io { path, source }),
    };

    let updated = snapshot_ratchet_baselines(&raw, report)?;
    std::fs::write(&path, updated).map_err(|source| CliError::Io { path, source })?;
    let exceeded = report
        .metrics
        .iter()
        .filter(|m| m.current > m.limit)
        .count();
    let noun = if exceeded == 1 {
        "baseline"
    } else {
        "baselines"
    };
    Ok((
        EXIT_PASS,
        format!("Snapshotted {exceeded} ratchet {noun} in {CONFIG_FILE_NAME}."),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratchet_snapshot_refuses_agent_mode_while_sync_succeeds() {
        let dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let root = dir.path();
        let initial_toml = "version = 2\n\n[guards]\nmax_file_lines = 10\n\n[ratchet.max_file_lines]\n\"src/a.rs\" = 20\n";
        if let Err(err) = std::fs::write(root.join("remand.toml"), initial_toml) {
            panic!("write remand.toml failed: {err}");
        }
        if let Err(err) = std::fs::create_dir_all(root.join("src")) {
            panic!("mkdir src failed: {err}");
        }
        let body = "pub fn x() {}\n".repeat(12);
        if let Err(err) = std::fs::write(root.join("src/a.rs"), body) {
            panic!("write src/a.rs failed: {err}");
        }

        let (snap_code, snap_out) =
            match run_ratchet(root, RatchetAction::Snapshot, Some(Mode::Agent)) {
                Ok(res) => res,
                Err(err) => panic!("snapshot returned CliError instead of exit 2: {err}"),
            };
        assert_eq!(snap_code, 2);
        assert!(snap_out.contains("RMD-CFG-001"));

        let after_snap = match std::fs::read_to_string(root.join("remand.toml")) {
            Ok(s) => s,
            Err(err) => panic!("read remand.toml failed: {err}"),
        };
        assert_eq!(
            after_snap, initial_toml,
            "refused snapshot must not edit remand.toml"
        );

        let (sync_code, _sync_out) = match run_ratchet(root, RatchetAction::Sync, Some(Mode::Agent))
        {
            Ok(res) => res,
            Err(err) => panic!("sync failed: {err}"),
        };
        assert_eq!(sync_code, 0);

        let after_sync = match std::fs::read_to_string(root.join("remand.toml")) {
            Ok(s) => s,
            Err(err) => panic!("read remand.toml failed: {err}"),
        };
        let parsed = match remand_core::config::parse_config(&after_sync, Path::new("remand.toml"))
        {
            Ok(c) => c,
            Err(err) => panic!("reparse remand.toml failed: {err}"),
        };
        assert_eq!(parsed.ratchet.max_file_lines.get("src/a.rs"), Some(&12));

        let (status_ok, status_out) =
            match run_ratchet(root, RatchetAction::Status, Some(Mode::Human)) {
                Ok(res) => res,
                Err(err) => panic!("status failed: {err}"),
            };
        assert_eq!(status_ok, 0);
        assert!(status_out.contains("src/a.rs"));

        let body_grown = "pub fn x() {}\n".repeat(15);
        if let Err(err) = std::fs::write(root.join("src/a.rs"), body_grown) {
            panic!("write grown src/a.rs failed: {err}");
        }
        let (status_fail, _) = match run_ratchet(root, RatchetAction::Status, Some(Mode::Human)) {
            Ok(res) => res,
            Err(err) => panic!("status failed: {err}"),
        };
        assert_eq!(status_fail, 1);

        let (human_snap_code, _) =
            match run_ratchet(root, RatchetAction::Snapshot, Some(Mode::Human)) {
                Ok(res) => res,
                Err(err) => panic!("human snapshot failed: {err}"),
            };
        assert_eq!(human_snap_code, 0);
        let after_human_snap = match std::fs::read_to_string(root.join("remand.toml")) {
            Ok(s) => s,
            Err(err) => panic!("read remand.toml failed: {err}"),
        };
        let reparsed =
            match remand_core::config::parse_config(&after_human_snap, Path::new("remand.toml")) {
                Ok(c) => c,
                Err(err) => panic!("reparse remand.toml failed: {err}"),
            };
        assert_eq!(reparsed.ratchet.max_file_lines.get("src/a.rs"), Some(&15));
    }

    #[test]
    fn ratchet_sync_preserves_unobserved_legacy_waivers() {
        let dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let root = dir.path();
        let initial_toml = "version = 2\n\n[ratchet.legacy_waivers]\n\"src/old.ts\" = 2\n";
        if let Err(err) = std::fs::write(root.join("remand.toml"), initial_toml) {
            panic!("write remand.toml failed: {err}");
        }
        if let Err(err) = std::fs::create_dir_all(root.join("src")) {
            panic!("mkdir src failed: {err}");
        }
        if let Err(err) = std::fs::write(root.join("src/ok.rs"), "pub fn ok() {}\n") {
            panic!("write src/ok.rs failed: {err}");
        }

        let (status_code, status_out) =
            match run_ratchet(root, RatchetAction::Status, Some(Mode::Human)) {
                Ok(res) => res,
                Err(err) => panic!("status failed: {err}"),
            };
        assert_eq!(status_code, 0, "unexpected status output: {status_out}");
        assert!(!status_out.contains("RMD-RAT-002"));

        let (sync_code, _sync_out) = match run_ratchet(root, RatchetAction::Sync, Some(Mode::Agent))
        {
            Ok(res) => res,
            Err(err) => panic!("sync failed: {err}"),
        };
        assert_eq!(sync_code, 0);
        let after_sync = match std::fs::read_to_string(root.join("remand.toml")) {
            Ok(s) => s,
            Err(err) => panic!("read remand.toml failed: {err}"),
        };
        assert_eq!(after_sync, initial_toml);
    }
}
