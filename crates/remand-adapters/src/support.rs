use std::path::Path;

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::{Match, WalkBuilder};
use remand_core::catalog::{AgentAction, Domain};
use remand_core::config::RemandConfig;
use remand_core::diagnostic::{Diagnostic, compute_fingerprint};

use crate::DetectedStack;
use crate::process::path_to_posix;
use crate::tools::ToolError;

// WHY: `oxfmt.cmd` on Windows runs through `cmd.exe`, which enforces an 8,191-character limit.
pub(crate) const MAX_ARGV_BYTES: usize = if cfg!(windows) { 6_000 } else { 16_384 };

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
    let ancestor_ignores = build_ancestor_gitignores(&stack.root, repo_root);
    let ancestor_ignores_filter = ancestor_ignores.clone();
    walker.filter_entry(move |entry| {
        if entry.depth() == 0 {
            return true;
        }
        let is_dir = entry.file_type().is_some_and(|ft| ft.is_dir());
        if is_ancestor_gitignored(&ancestor_ignores_filter, entry.path(), is_dir) {
            return false;
        }
        if !is_dir {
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

fn build_ancestor_gitignores(stack_root: &Path, repo_root: &Path) -> Vec<Gitignore> {
    if stack_root == repo_root || !stack_root.starts_with(repo_root) {
        return Vec::new();
    }
    let mut matchers = Vec::new();
    // WHY: Follow gitignore(5) precedence: repo `.git/info/exclude` first, then `.gitignore`
    // files from `repo_root` down to `stack_root` so deeper rules (including `!` negations) win.
    let exclude_path = repo_root.join(".git").join("info").join("exclude");
    if let Some(gi) = load_gitignore_at(repo_root, &exclude_path) {
        matchers.push(gi);
    }

    let mut dirs = Vec::new();
    let mut current = Some(stack_root);
    while let Some(dir) = current {
        dirs.push(dir);
        if dir == repo_root {
            break;
        }
        current = dir.parent();
    }
    dirs.reverse();
    for dir in dirs {
        if let Some(gi) = load_gitignore_at(dir, &dir.join(".gitignore")) {
            matchers.push(gi);
        }
    }
    matchers
}

fn load_gitignore_at(base_dir: &Path, file_path: &Path) -> Option<Gitignore> {
    if !file_path.is_file() {
        return None;
    }
    let mut builder = GitignoreBuilder::new(base_dir);
    drop(builder.add(file_path));
    builder.build().ok()
}

fn is_ancestor_gitignored(matchers: &[Gitignore], path: &Path, is_dir: bool) -> bool {
    let mut ignored = false;
    for matcher in matchers {
        match matcher.matched_path_or_any_parents(path, is_dir) {
            Match::Ignore(_) => ignored = true,
            Match::Whitelist(_) => ignored = false,
            Match::None => {}
        }
    }
    ignored
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_fixture(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        if let Some(parent) = path.parent()
            && let Err(err) = std::fs::create_dir_all(parent)
        {
            panic!("mkdir failed for {}: {err}", parent.display());
        }
        if let Err(err) = std::fs::write(&path, content) {
            panic!("write failed for {}: {err}", path.display());
        }
    }

    #[test]
    fn walk_stack_files_respects_monorepo_root_and_intermediate_gitignores_and_exclude() {
        let tmp = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let repo_root = tmp.path();
        write_fixture(
            repo_root,
            ".gitignore",
            "generated/\n*.gen.ts\napps/web/root-only.ts\n",
        );
        write_fixture(repo_root, ".git/info/exclude", "scratch.ts\n");
        write_fixture(repo_root, "apps/.gitignore", "mid-ignored/\n");
        write_fixture(repo_root, "apps/web/.gitignore", "!keep.gen.ts\n");
        write_fixture(repo_root, "apps/web/src/app.ts", "export const a = 1;\n");
        write_fixture(repo_root, "apps/web/keep.gen.ts", "export const k = 1;\n");
        write_fixture(repo_root, "apps/web/drop.gen.ts", "export const d = 1;\n");
        write_fixture(repo_root, "apps/web/root-only.ts", "export const r = 1;\n");
        write_fixture(repo_root, "apps/web/scratch.ts", "export const s = 1;\n");
        write_fixture(
            repo_root,
            "apps/web/generated/out.ts",
            "export const o = 1;\n",
        );
        write_fixture(
            repo_root,
            "apps/web/mid-ignored/tmp.ts",
            "export const m = 1;\n",
        );

        let stack = DetectedStack {
            language: "ts".to_owned(),
            root: repo_root.join("apps/web"),
            scope: "apps/web".to_owned(),
        };
        let walked = walk_stack_files(
            &stack,
            repo_root,
            &RemandConfig::default(),
            &[".ts"],
            true,
            true,
        );
        assert_eq!(walked.files, vec!["keep.gen.ts", "src/app.ts"]);
        assert!(!walked.saw_ignored);
    }
}
