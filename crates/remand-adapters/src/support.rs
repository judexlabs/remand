use std::path::Path;

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use remand_core::catalog::{AgentAction, Domain};
use remand_core::config::RemandConfig;
use remand_core::diagnostic::{Diagnostic, compute_fingerprint};

use crate::DetectedStack;
use crate::process::path_to_posix;
use crate::tools::ToolError;

pub(crate) const MAX_ARGV_BYTES: usize = 16_384;

const FMT_SKIPPED_DIRS: &[&str] = &[
    ".git",
    ".remand",
    "node_modules",
    "target",
    ".venv",
    "venv",
    "__pycache__",
];

const BUILD_DIRS: &[&str] = &["dist", "build"];

pub(crate) fn tool_error_diagnostics(
    language: &str,
    scope: &str,
    config: &RemandConfig,
    err: &ToolError,
) -> Vec<Diagnostic> {
    match err {
        ToolError::OfflineOrDisabled { tool, .. } | ToolError::MissingRuntime { tool, .. } => {
            if !config.gate.fail_on_missing_tool {
                return Vec::new();
            }
            Diagnostic::from_catalog(
                "RMD-ENV-001",
                scope,
                1,
                1,
                format!("{language} adapter requires `{tool}`: {err}"),
            )
            .into_iter()
            .collect()
        }
        ToolError::ChecksumMismatch { tool, .. } | ToolError::UnsafeArchivePath { tool, .. } => {
            vec![integrity_tool_diagnostic(
                format!("tool/{tool}/integrity"),
                scope,
                err.to_string(),
                "Managed tool archive verification failed; executing unverified or unsafe archives is prohibited.",
                "Inspect the pinned URL/checksum or clean the cache slot and re-run `remand tools sync`.",
                "Bypass SHA-256 verification or execute partially extracted binaries.",
            )]
        }
        ToolError::InstallFailed { tool, .. } => {
            vec![integrity_tool_diagnostic(
                format!("tool/{tool}/install"),
                scope,
                err.to_string(),
                "Managed tool provisioning failed, so the language stack cannot be verified safely.",
                "Resolve the installation error (or run `remand tools sync`) and re-run remand.",
                "Treat a failed tool install as a passing check or disable the language in agent mode.",
            )]
        }
        ToolError::Io { .. } => {
            vec![integrity_tool_diagnostic(
                "tool/cache/io".to_owned(),
                scope,
                err.to_string(),
                "Managed tool cache I/O failed, so the language stack cannot be verified safely.",
                "Check permissions and disk space for the Remand tool cache directory and retry.",
                "Ignore tool cache errors or skip checks for affected languages.",
            )]
        }
    }
}

fn integrity_tool_diagnostic(
    rule_id: String,
    scope: &str,
    summary: String,
    why: &str,
    fix: &str,
    do_not: &str,
) -> Diagnostic {
    let fingerprint = compute_fingerprint(&rule_id, scope, 1, &summary);
    Diagnostic {
        rule_id,
        domain: Domain::Integrity,
        action: AgentAction::EscalateToHuman,
        file: scope.to_owned(),
        line: 1,
        col: 1,
        end_line: None,
        end_col: None,
        summary,
        why: why.to_owned(),
        fix: fix.to_owned(),
        do_not: do_not.to_owned(),
        engine: "remand-adapters:tools".to_owned(),
        fingerprint,
    }
}

pub(crate) struct WalkedStackFiles {
    pub files: Vec<String>,
    pub saw_ignored: bool,
}

pub(crate) fn build_ignore_set(ignore_paths: &[String]) -> GlobSet {
    let mut builder = GlobSetBuilder::new();
    for raw in ignore_paths {
        let normalized = raw.replace('\\', "/");
        let pattern = normalized.strip_prefix("./").unwrap_or(&normalized);
        if let Ok(glob) = Glob::new(pattern) {
            builder.add(glob);
        }
    }
    builder.build().unwrap_or_else(|_| GlobSet::empty())
}

pub(crate) fn repo_relative_path(
    abs_path: &Path,
    stack: &DetectedStack,
    repo_root: &Path,
) -> String {
    if let Ok(rel) = abs_path.strip_prefix(repo_root) {
        return path_to_posix(rel);
    }
    if let Ok(rel) = abs_path.strip_prefix(&stack.root) {
        let norm = path_to_posix(rel);
        if stack.scope == "." || norm.is_empty() {
            return norm;
        }
        return format!("{}/{norm}", stack.scope);
    }
    path_to_posix(abs_path)
}

pub(crate) fn filter_non_ignored_targets(
    targets: Vec<String>,
    stack: &DetectedStack,
    repo_root: &Path,
    ignore_set: &GlobSet,
) -> Vec<String> {
    targets
        .into_iter()
        .filter(|rel| {
            let repo_rel = repo_relative_path(&stack.root.join(rel), stack, repo_root);
            !ignore_set.is_match(&repo_rel)
        })
        .collect()
}

pub(crate) fn walk_stack_files(
    stack: &DetectedStack,
    repo_root: &Path,
    config: &RemandConfig,
    extensions: &[&str],
    detect_ignored: bool,
    skip_build_dirs: bool,
) -> WalkedStackFiles {
    if !stack.root.is_dir() {
        return WalkedStackFiles {
            files: Vec::new(),
            saw_ignored: false,
        };
    }

    let ignore_set = build_ignore_set(&config.ignore.paths);
    let mut walker = WalkBuilder::new(&stack.root);
    walker
        .hidden(false)
        .parents(false)
        .ignore(true)
        .git_ignore(true)
        .git_exclude(true)
        .git_global(false)
        .require_git(false);

    let stack_for_filter = stack.clone();
    let repo_for_filter = repo_root.to_path_buf();
    let dir_ignore = ignore_set.clone();
    walker.filter_entry(move |entry| {
        if entry.depth() == 0 {
            return true;
        }
        if !entry.file_type().is_some_and(|ft| ft.is_dir()) {
            return true;
        }
        let dir_name = entry.file_name().to_str().unwrap_or("");
        if FMT_SKIPPED_DIRS.contains(&dir_name) {
            return false;
        }
        if skip_build_dirs && BUILD_DIRS.contains(&dir_name) {
            return false;
        }
        if !detect_ignored {
            let repo_rel = repo_relative_path(entry.path(), &stack_for_filter, &repo_for_filter);
            if dir_ignore.is_match(&repo_rel)
                || dir_ignore.is_match(format!("{repo_rel}/__probe__"))
            {
                return false;
            }
        }
        true
    });

    let mut files = Vec::new();
    let mut saw_ignored = false;
    for result in walker.build() {
        let Ok(entry) = result else {
            continue;
        };
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let Some(file_name) = entry.file_name().to_str() else {
            continue;
        };
        if !extensions.iter().any(|ext| file_name.ends_with(ext)) {
            continue;
        }
        let repo_rel = repo_relative_path(entry.path(), stack, repo_root);
        if ignore_set.is_match(&repo_rel) {
            saw_ignored = true;
            continue;
        }
        if let Ok(rel) = entry.path().strip_prefix(&stack.root) {
            let stack_rel = path_to_posix(rel);
            if !stack_rel.is_empty() {
                files.push(stack_rel);
            }
        }
    }
    files.sort();
    files.dedup();
    WalkedStackFiles { files, saw_ignored }
}
