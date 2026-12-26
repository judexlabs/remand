//! Embedded Tree-sitter cross-language anti-cheating guards.

mod ast_util;
mod comments;
mod errors;
mod errors_py_go;
pub mod language;
mod parser;
mod tests_guard;
mod tests_guard_go;
mod tests_guard_js;
mod tests_guard_js_expr;
mod tests_guard_py;
mod tests_guard_rust;
mod tests_guard_rust_tokens;
mod waivers;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use rayon::prelude::*;
use remand_core::config::{CommentScope, Mode, RemandConfig};
use remand_core::diagnostic::Diagnostic;
use remand_core::diff::{DiffSnapshot, FileChangeKind};
use remand_core::progress::{NoopProgress, ProgressEvent, ProgressReporter};

pub use language::GuardLang;
use language::{is_generated_file, normalize_rel_path};

const ALWAYS_PRUNED_DIRS: &[&str] = &[".git", ".remand", "node_modules", ".venv", "__pycache__"];
const PROGRESS_STEP: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardRunOptions {
    pub mode: Mode,
    pub suppress_ts_rules: HashSet<String>,
    pub fast_diff_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GuardOutput {
    pub diagnostics: Vec<Diagnostic>,
    pub ratchet_counts: BTreeMap<String, BTreeMap<String, usize>>,
}

#[derive(Debug, thiserror::Error)]
pub enum GuardError {
    #[error("invalid ignore glob `{pattern}`: {source}")]
    InvalidGlob {
        pattern: String,
        #[source]
        source: globset::Error,
    },
    #[error("failed to walk workspace {path}: {source}")]
    Walk {
        path: PathBuf,
        #[source]
        source: ignore::Error,
    },
    #[error("failed to read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to initialize tree-sitter grammar for {lang:?}: {source}")]
    LanguageInit {
        lang: GuardLang,
        #[source]
        source: tree_sitter::LanguageError,
    },
    #[error("tree-sitter failed to parse `{file}` as {lang:?}")]
    ParseFailed { file: String, lang: GuardLang },
}

enum FileSource {
    InMemory(String),
    OnDisk(PathBuf),
}

struct FileJob {
    path: String,
    lang: GuardLang,
    source: FileSource,
    in_diff: bool,
    added_lines: BTreeSet<usize>,
}

struct FileResult {
    path: String,
    diagnostics: Vec<Diagnostic>,
    rust_unwrap_count: usize,
    ts_any_count: usize,
}

pub fn run_guards(
    repo_root: &Path,
    config: &RemandConfig,
    diff: &DiffSnapshot,
    opts: &GuardRunOptions,
) -> Result<GuardOutput, GuardError> {
    run_guards_with_progress(repo_root, config, diff, opts, &NoopProgress)
}

pub fn run_guards_with_progress(
    repo_root: &Path,
    config: &RemandConfig,
    diff: &DiffSnapshot,
    opts: &GuardRunOptions,
    progress: &dyn ProgressReporter,
) -> Result<GuardOutput, GuardError> {
    let exclude_set = build_exclude_globset(&config.ignore.paths)?;
    let mut jobs_by_path: BTreeMap<String, FileJob> = BTreeMap::new();

    for changed in &diff.files {
        if changed.kind == FileChangeKind::Deleted {
            continue;
        }
        let rel_norm = normalize_rel_path(&changed.path);
        if exclude_set.is_match(&rel_norm) {
            continue;
        }
        let Some(lang) = GuardLang::from_path(Path::new(&rel_norm)) else {
            continue;
        };
        let Some(content) = changed.current_content.clone() else {
            continue;
        };
        jobs_by_path.insert(
            rel_norm.clone(),
            FileJob {
                path: rel_norm,
                lang,
                source: FileSource::InMemory(content),
                in_diff: true,
                added_lines: changed.added_lines.clone(),
            },
        );
    }

    if !opts.fast_diff_only {
        collect_workspace_jobs(repo_root, &exclude_set, &mut jobs_by_path)?;
    }

    let jobs: Vec<FileJob> = jobs_by_path.into_values().collect();
    let total = jobs.len();
    let done = AtomicUsize::new(0);
    if total > 0 {
        progress.emit(ProgressEvent::TaskUpdate {
            id: "guards".to_owned(),
            detail: format!("0/{total} files"),
        });
    }

    let results: Result<Vec<Option<FileResult>>, GuardError> = jobs
        .par_iter()
        .map(|job| {
            let res = run_file_guards(job, config, opts);
            let current = done.fetch_add(1, Ordering::Relaxed) + 1;
            if total >= PROGRESS_STEP && (current.is_multiple_of(PROGRESS_STEP) || current == total)
            {
                progress.emit(ProgressEvent::TaskUpdate {
                    id: "guards".to_owned(),
                    detail: format!("{current}/{total} files"),
                });
            }
            res
        })
        .collect();
    let results = results?;

    let mut output = GuardOutput::default();
    let mut rust_unwrap = BTreeMap::new();
    let mut ts_any = BTreeMap::new();

    for res in results.into_iter().flatten() {
        output.diagnostics.extend(res.diagnostics);
        if res.rust_unwrap_count > 0 {
            rust_unwrap.insert(res.path.clone(), res.rust_unwrap_count);
        }
        if res.ts_any_count > 0 {
            ts_any.insert(res.path, res.ts_any_count);
        }
    }

    output
        .diagnostics
        .extend(tests_guard::check_assertion_erosion(
            diff,
            &exclude_set,
            opts.mode,
            progress,
        )?);

    // WHY: Always emit rust_unwrap and ts_any on full scans so removing the last occurrence yields 0 for RMD-RAT-002.
    if !opts.fast_diff_only || !rust_unwrap.is_empty() {
        output
            .ratchet_counts
            .insert("rust_unwrap".to_owned(), rust_unwrap);
    }
    if !opts.fast_diff_only || !ts_any.is_empty() {
        output.ratchet_counts.insert("ts_any".to_owned(), ts_any);
    }

    output.diagnostics.sort_by(|a, b| {
        (
            a.file.as_str(),
            a.line,
            a.col,
            a.rule_id.as_str(),
            a.summary.as_str(),
        )
            .cmp(&(
                b.file.as_str(),
                b.line,
                b.col,
                b.rule_id.as_str(),
                b.summary.as_str(),
            ))
    });

    Ok(output)
}

fn run_file_guards(
    job: &FileJob,
    config: &RemandConfig,
    opts: &GuardRunOptions,
) -> Result<Option<FileResult>, GuardError> {
    let owned_content;
    let content = match &job.source {
        FileSource::InMemory(text) => text.as_str(),
        FileSource::OnDisk(path) => {
            let bytes = std::fs::read(path).map_err(|source| GuardError::Io {
                path: path.clone(),
                source,
            })?;
            if bytes.contains(&0) {
                return Ok(None);
            }
            let Ok(text) = String::from_utf8(bytes) else {
                return Ok(None);
            };
            owned_content = text;
            owned_content.as_str()
        }
    };

    let tree = parser::parse_source(job.lang, content, &job.path)?;
    let root = tree.root_node();
    let is_test = GuardLang::is_test_path(&job.path, job.lang);
    let is_generated = is_generated_file(&job.path, content);
    let mut diagnostics = Vec::new();
    let mut rust_unwrap_count = 0usize;
    let mut ts_any_count = 0usize;

    if job.in_diff {
        diagnostics.extend(waivers::check_waivers(
            root,
            content,
            &job.path,
            job.lang,
            &job.added_lines,
            opts.mode,
        ));
    }

    if !is_test && !is_generated {
        let err_out = errors::check_errors_and_ratchets(
            root,
            &errors::ErrorCheckContext {
                source: content,
                file: &job.path,
                lang: job.lang,
                in_diff: job.in_diff,
                added_lines: &job.added_lines,
                suppress_ts_rules: &opts.suppress_ts_rules,
            },
        );
        diagnostics.extend(err_out.diagnostics);
        rust_unwrap_count = err_out.rust_unwrap_count;
        ts_any_count = err_out.ts_any_count;
    }

    if !is_generated && (is_test || job.lang == GuardLang::Rust) {
        diagnostics.extend(tests_guard::check_file_tests(
            root,
            &tests_guard::TestCheckContext {
                source: content,
                file: &job.path,
                lang: job.lang,
                is_test_file: is_test,
                in_diff: job.in_diff,
                added_lines: &job.added_lines,
                suppress_ts_rules: &opts.suppress_ts_rules,
            },
        ));
    }

    let check_cmt = match config.guards.contract_comments {
        CommentScope::Off => false,
        CommentScope::Diff => job.in_diff,
        CommentScope::All => true,
    };
    if check_cmt && !is_generated {
        diagnostics.extend(comments::check_comments(
            root,
            &comments::CommentCheckContext {
                source: content,
                file: &job.path,
                lang: job.lang,
                scope: config.guards.contract_comments,
                added_lines: &job.added_lines,
                allowed_prefixes: &config.guards.allowed_comment_prefixes,
                suppress_ts_rules: &opts.suppress_ts_rules,
            },
        ));
    }

    Ok(Some(FileResult {
        path: job.path.clone(),
        diagnostics,
        rust_unwrap_count,
        ts_any_count,
    }))
}

fn collect_workspace_jobs(
    repo_root: &Path,
    exclude_set: &GlobSet,
    jobs_by_path: &mut BTreeMap<String, FileJob>,
) -> Result<(), GuardError> {
    let mut walker = WalkBuilder::new(repo_root);
    walker
        .hidden(false)
        .parents(false)
        .ignore(true)
        .git_ignore(true)
        .git_exclude(true)
        .git_global(false)
        .require_git(false);

    let root_owned = repo_root.to_path_buf();
    let dir_exclude = exclude_set.clone();
    walker.filter_entry(move |entry| {
        if entry.depth() == 0 {
            return true;
        }
        let Ok(rel) = entry.path().strip_prefix(&root_owned) else {
            return true;
        };
        let rel_norm = path_to_posix(rel);
        if entry.file_type().is_some_and(|ft| ft.is_dir()) {
            return !is_prunable_dir(&rel_norm, &dir_exclude);
        }
        true
    });

    for result in walker.build() {
        let entry = result.map_err(|source| GuardError::Walk {
            path: repo_root.to_path_buf(),
            source,
        })?;
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(repo_root) else {
            continue;
        };
        let rel_norm = path_to_posix(rel);
        if jobs_by_path.contains_key(&rel_norm) || exclude_set.is_match(&rel_norm) {
            continue;
        }
        let Some(lang) = GuardLang::from_path(Path::new(&rel_norm)) else {
            continue;
        };
        jobs_by_path.insert(
            rel_norm.clone(),
            FileJob {
                path: rel_norm,
                lang,
                source: FileSource::OnDisk(entry.into_path()),
                in_diff: false,
                added_lines: BTreeSet::new(),
            },
        );
    }
    Ok(())
}

fn is_prunable_dir(rel_norm: &str, exclude_set: &GlobSet) -> bool {
    if ALWAYS_PRUNED_DIRS
        .iter()
        .any(|dir| rel_norm == *dir || rel_norm.ends_with(&format!("/{dir}")))
    {
        return true;
    }
    // WHY: Probe two nested synthetic segments so `dir/**` and `**/vendor/**` prune without over-pruning `dir/*.ts`.
    exclude_set.is_match(format!(
        "{rel_norm}/__remand_prune_a/__remand_prune_b.remand_probe"
    ))
}

fn build_exclude_globset(ignore_globs: &[String]) -> Result<GlobSet, GuardError> {
    let mut builder = GlobSetBuilder::new();
    for pattern in [".git", ".git/**", ".remand", ".remand/**"] {
        let glob = Glob::new(pattern).map_err(|source| GuardError::InvalidGlob {
            pattern: pattern.to_owned(),
            source,
        })?;
        builder.add(glob);
    }
    for raw in ignore_globs {
        let pattern = normalize_rel_path(raw);
        let glob = Glob::new(&pattern).map_err(|source| GuardError::InvalidGlob {
            pattern: raw.clone(),
            source,
        })?;
        builder.add(glob);
    }
    builder.build().map_err(|source| GuardError::InvalidGlob {
        pattern: ignore_globs.join(", "),
        source,
    })
}

fn path_to_posix(path: &Path) -> String {
    let mut parts = Vec::new();
    for component in path.components() {
        if let Component::Normal(segment) = component {
            parts.push(segment.to_string_lossy().into_owned());
        }
    }
    parts.join("/")
}
