use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;

use super::{RatchetError, TABLE_MAX_FILE_LINES, TABLE_MAX_FILES_PER_DIR};
use crate::progress::{ProgressEvent, ProgressReporter};

const ALWAYS_PRUNED_DIRS: &[&str] = &[".git", ".remand", "node_modules", ".venv", "__pycache__"];
const MAX_SCAN_WORKERS: usize = 8;
const PROGRESS_STEP: usize = 64;

pub(super) fn scan_entropy_counts(
    repo_root: &Path,
    ignore_globs: &[String],
    extra_extensions: &[String],
    progress: &dyn ProgressReporter,
) -> Result<BTreeMap<String, BTreeMap<String, usize>>, RatchetError> {
    let exclude_set = build_exclude_globset(ignore_globs)?;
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

    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    for result in walker.build() {
        let entry = result.map_err(|source| RatchetError::Walk {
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
        if exclude_set.is_match(&rel_norm)
            || !is_source_file(&rel_norm, extra_extensions)
            || is_test_file(&rel_norm)
        {
            continue;
        }
        candidates.push((rel_norm, entry.into_path()));
    }

    let total = candidates.len();
    let workers = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(4)
        .clamp(1, MAX_SCAN_WORKERS);
    let done = AtomicUsize::new(0);
    let counted = count_candidates_parallel(&candidates, workers, total, &done, progress)?;

    let mut file_lines = BTreeMap::new();
    let mut dir_files: BTreeMap<String, usize> = BTreeMap::new();
    for (rel_norm, line_count) in counted {
        file_lines.insert(rel_norm.clone(), line_count);
        let dir_key = match rel_norm.rsplit_once('/') {
            Some((parent, _)) => parent.to_owned(),
            None => ".".to_owned(),
        };
        *dir_files.entry(dir_key).or_insert(0) += 1;
    }

    let mut out = BTreeMap::new();
    out.insert(TABLE_MAX_FILE_LINES.to_owned(), file_lines);
    out.insert(TABLE_MAX_FILES_PER_DIR.to_owned(), dir_files);
    Ok(out)
}

fn count_candidates_parallel(
    candidates: &[(String, PathBuf)],
    workers: usize,
    total: usize,
    done: &AtomicUsize,
    progress: &dyn ProgressReporter,
) -> Result<Vec<(String, usize)>, RatchetError> {
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let chunk_size = candidates.len().div_ceil(workers);
    let parts: Vec<Result<Vec<(String, usize)>, RatchetError>> = std::thread::scope(|scope| {
        let handles: Vec<_> = candidates
            .chunks(chunk_size)
            .map(|slice| {
                scope.spawn(move || -> Result<Vec<(String, usize)>, RatchetError> {
                    let mut out = Vec::with_capacity(slice.len());
                    for (rel_norm, abs_path) in slice {
                        let bytes = std::fs::read(abs_path).map_err(|source| RatchetError::Io {
                            path: abs_path.clone(),
                            source,
                        })?;
                        if !bytes.contains(&0)
                            && let Ok(content) = String::from_utf8(bytes)
                            && !is_generated_file(rel_norm, &content)
                        {
                            out.push((rel_norm.clone(), content.lines().count()));
                        }
                        let current = done.fetch_add(1, Ordering::Relaxed) + 1;
                        if total >= PROGRESS_STEP
                            && (current.is_multiple_of(PROGRESS_STEP) || current == total)
                        {
                            progress.emit(ProgressEvent::TaskUpdate {
                                id: "ratchet".to_owned(),
                                detail: format!("{current}/{total} files"),
                            });
                        }
                    }
                    Ok(out)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| match h.join() {
                Ok(res) => res,
                Err(_) => Err(RatchetError::Io {
                    path: PathBuf::from("."),
                    source: std::io::Error::other("ratchet scan worker thread panicked"),
                }),
            })
            .collect()
    });

    let mut combined = Vec::with_capacity(candidates.len());
    for part in parts {
        combined.extend(part?);
    }
    Ok(combined)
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

fn build_exclude_globset(ignore_globs: &[String]) -> Result<GlobSet, RatchetError> {
    let mut builder = GlobSetBuilder::new();
    for pattern in [".git", ".git/**", ".remand", ".remand/**"] {
        let glob = Glob::new(pattern).map_err(|source| RatchetError::InvalidGlob {
            pattern: pattern.to_owned(),
            source,
        })?;
        builder.add(glob);
    }
    for raw in ignore_globs {
        let pattern = normalize_path(raw);
        let glob = Glob::new(&pattern).map_err(|source| RatchetError::InvalidGlob {
            pattern: raw.clone(),
            source,
        })?;
        builder.add(glob);
    }
    builder.build().map_err(|source| RatchetError::InvalidGlob {
        pattern: ignore_globs.join(", "),
        source,
    })
}

fn is_source_file(rel_path: &str, extra_extensions: &[String]) -> bool {
    let file_name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    let Some((_, ext)) = file_name.rsplit_once('.') else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" | "rs" | "py" | "pyi" | "go"
    ) || extra_extensions.iter().any(|e| e == &lower)
}

fn is_test_file(rel_path: &str) -> bool {
    let mut segments = rel_path.split('/').peekable();
    let mut file_name = rel_path;
    while let Some(seg) = segments.next() {
        if segments.peek().is_none() {
            file_name = seg;
        } else if seg == "tests" || seg == "__tests__" {
            return true;
        }
    }
    file_name.contains(".test.")
        || file_name.contains(".spec.")
        || file_name.ends_with("_test.go")
        || (file_name.starts_with("test_") && file_name.ends_with(".py"))
        || file_name.ends_with("_test.py")
}

fn is_generated_file(rel_path: &str, content: &str) -> bool {
    let name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    if name.contains(".gen.")
        || name.contains(".generated.")
        || name.ends_with(".pb.go")
        || name.ends_with("_pb2.py")
        || name.ends_with("_pb2_grpc.py")
        || name.ends_with(".min.js")
        || name.ends_with(".min.mjs")
        || name.ends_with(".min.cjs")
        || name.ends_with(".bundle.js")
    {
        return true;
    }

    for line in content.lines().take(5) {
        let trimmed = line.trim();
        let is_comment = trimmed.starts_with("//")
            || trimmed.starts_with("/*")
            || trimmed.starts_with('*')
            || trimmed.starts_with('#');
        if !is_comment {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("@generated")
            || (lower.contains("do not edit")
                && (lower.contains("code generated")
                    || lower.contains("auto-generated")
                    || lower.contains("autogenerated")
                    || lower.contains("automatically generated")
                    || lower.contains("generated by")))
        {
            return true;
        }
    }
    false
}

pub(super) fn normalize_path(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    replaced.strip_prefix("./").unwrap_or(&replaced).to_owned()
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
