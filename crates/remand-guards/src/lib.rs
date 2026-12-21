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

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use rayon::prelude::*;
use remand_core::config::{CommentScope, Mode, RemandConfig};
use remand_core::diagnostic::Diagnostic;
use remand_core::diff::{DiffSnapshot, FileChangeKind};

pub use language::GuardLang;
use language::{is_generated_file, normalize_rel_path};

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

struct FileJob {
    path: String,
    lang: GuardLang,
    content: String,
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
                content,
                in_diff: true,
                added_lines: changed.added_lines.clone(),
            },
        );
    }

    if !opts.fast_diff_only {
        collect_workspace_jobs(repo_root, &exclude_set, &mut jobs_by_path)?;
    }

    let jobs: Vec<FileJob> = jobs_by_path.into_values().collect();
    let results: Result<Vec<FileResult>, GuardError> = jobs
        .par_iter()
        .map(|job| run_file_guards(job, config, opts))
        .collect();
    let results = results?;

    let mut output = GuardOutput::default();
    let mut rust_unwrap = BTreeMap::new();
    let mut ts_any = BTreeMap::new();

    for res in results {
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
        )?);

    // WHY: Always emit `rust_unwrap` and `ts_any` on full workspace scans so removing the last
    // occurrence in a repo still yields an observed 0 and triggers RMD-RAT-002 cleanup.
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
) -> Result<FileResult, GuardError> {
    let tree = parser::parse_source(job.lang, &job.content, &job.path)?;
    let root = tree.root_node();
    let is_test = GuardLang::is_test_path(&job.path, job.lang);
    let is_generated = is_generated_file(&job.path, &job.content);
    let mut diagnostics = Vec::new();
    let mut rust_unwrap_count = 0usize;
    let mut ts_any_count = 0usize;

    if job.in_diff {
        diagnostics.extend(waivers::check_waivers(
            root,
            &job.content,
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
                source: &job.content,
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
                source: &job.content,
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
                source: &job.content,
                file: &job.path,
                lang: job.lang,
                scope: config.guards.contract_comments,
                added_lines: &job.added_lines,
                allowed_prefixes: &config.guards.allowed_comment_prefixes,
                suppress_ts_rules: &opts.suppress_ts_rules,
            },
        ));
    }

    Ok(FileResult {
        path: job.path.clone(),
        diagnostics,
        rust_unwrap_count,
        ts_any_count,
    })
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
    walker.filter_entry(move |entry| {
        if entry.depth() == 0 {
            return true;
        }
        let Ok(rel) = entry.path().strip_prefix(&root_owned) else {
            return true;
        };
        let rel_norm = path_to_posix(rel);
        rel_norm != ".git"
            && !rel_norm.starts_with(".git/")
            && rel_norm != ".remand"
            && !rel_norm.starts_with(".remand/")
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
        let bytes = std::fs::read(entry.path()).map_err(|source| GuardError::Io {
            path: entry.path().to_path_buf(),
            source,
        })?;
        if bytes.contains(&0) {
            continue;
        }
        let Ok(content) = String::from_utf8(bytes) else {
            continue;
        };
        jobs_by_path.insert(
            rel_norm.clone(),
            FileJob {
                path: rel_norm,
                lang,
                content,
                in_diff: false,
                added_lines: BTreeSet::new(),
            },
        );
    }
    Ok(())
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
