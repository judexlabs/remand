use std::path::{Path, PathBuf};

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;

use super::{DiffError, path_to_posix};
use crate::progress::{NoopProgress, ProgressEvent, ProgressReporter};

const ALWAYS_PRUNED_DIRS: &[&str] = &[".git", ".remand", "node_modules", ".venv", "__pycache__"];
const READ_BATCH_SIZE: usize = 64;
const MAX_READ_WORKERS: usize = 8;

pub fn compute_tree_hash(
    repo_root: &Path,
    ignore_globs: &[String],
    exclude_docs: bool,
) -> Result<String, DiffError> {
    compute_tree_hash_with_progress(repo_root, ignore_globs, exclude_docs, &NoopProgress)
}

pub fn compute_tree_hash_with_progress(
    repo_root: &Path,
    ignore_globs: &[String],
    exclude_docs: bool,
    progress: &dyn ProgressReporter,
) -> Result<String, DiffError> {
    let exclude_set = build_exclude_globset(ignore_globs, exclude_docs)?;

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
        let is_dir = entry.file_type().is_some_and(|ft| ft.is_dir());
        if is_dir {
            if is_prunable_dir(&rel_norm, &dir_exclude) {
                return false;
            }
            if exclude_docs && rel_norm == "docs" {
                return false;
            }
        }
        true
    });

    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    for result in walker.build() {
        let entry = result.map_err(|source| DiffError::Walk {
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
        if exclude_set.is_match(&rel_norm) {
            continue;
        }
        entries.push((rel_norm, entry.into_path()));
    }

    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let total = entries.len();
    let workers = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(4)
        .clamp(1, MAX_READ_WORKERS);
    let mut hasher = blake3::Hasher::new();
    let mut done = 0usize;

    for batch in entries.chunks(READ_BATCH_SIZE) {
        let loaded = read_batch_parallel(batch, workers)?;
        for (rel_path, bytes) in loaded {
            let path_bytes = rel_path.as_bytes();
            // WHY: length-prefix path and file bytes so adjacent entries cannot collide at boundaries.
            hasher.update(&(path_bytes.len() as u64).to_le_bytes());
            hasher.update(path_bytes);
            hasher.update(&(bytes.len() as u64).to_le_bytes());
            hasher.update(&bytes);
        }
        done += batch.len();
        if total >= READ_BATCH_SIZE {
            progress.emit(ProgressEvent::TaskUpdate {
                id: "tree_hash".to_owned(),
                detail: format!("{done}/{total} files"),
            });
        }
    }

    Ok(hasher.finalize().to_hex().to_string())
}

type BatchReadPart<'a> = Result<Vec<(&'a str, Vec<u8>)>, DiffError>;

fn read_batch_parallel(batch: &[(String, PathBuf)], workers: usize) -> BatchReadPart<'_> {
    if batch.len() <= 1 || workers <= 1 {
        let mut out = Vec::with_capacity(batch.len());
        for (rel_path, abs_path) in batch {
            let bytes = std::fs::read(abs_path).map_err(|source| DiffError::Io {
                path: abs_path.clone(),
                source,
            })?;
            out.push((rel_path.as_str(), bytes));
        }
        return Ok(out);
    }

    let chunk_size = batch.len().div_ceil(workers);
    let chunk_results: Vec<BatchReadPart<'_>> = std::thread::scope(|scope| {
        let handles: Vec<_> = batch
            .chunks(chunk_size)
            .map(|slice| {
                scope.spawn(move || -> BatchReadPart<'_> {
                    let mut part = Vec::with_capacity(slice.len());
                    for (rel_path, abs_path) in slice {
                        let bytes = std::fs::read(abs_path).map_err(|source| DiffError::Io {
                            path: abs_path.clone(),
                            source,
                        })?;
                        part.push((rel_path.as_str(), bytes));
                    }
                    Ok(part)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| match h.join() {
                Ok(res) => res,
                Err(_) => Err(DiffError::Io {
                    path: PathBuf::from("."),
                    source: std::io::Error::other("tree hash reader thread panicked"),
                }),
            })
            .collect()
    });

    let mut ordered = Vec::with_capacity(batch.len());
    for part in chunk_results {
        ordered.extend(part?);
    }
    Ok(ordered)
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

fn build_exclude_globset(
    ignore_globs: &[String],
    exclude_docs: bool,
) -> Result<GlobSet, DiffError> {
    let mut builder = GlobSetBuilder::new();
    let mut patterns: Vec<&str> = vec![".git", ".git/**", ".remand", ".remand/**"];
    if exclude_docs {
        patterns.extend(["*.md", "**/*.md", "docs/**"]);
    }
    for pattern in patterns {
        let glob = Glob::new(pattern).map_err(|source| DiffError::InvalidGlob {
            pattern: pattern.to_owned(),
            source,
        })?;
        builder.add(glob);
    }
    for raw in ignore_globs {
        let normalized = raw.replace('\\', "/");
        let pattern = normalized.strip_prefix("./").unwrap_or(&normalized);
        let glob = Glob::new(pattern).map_err(|source| DiffError::InvalidGlob {
            pattern: raw.clone(),
            source,
        })?;
        builder.add(glob);
    }
    builder.build().map_err(|source| DiffError::InvalidGlob {
        pattern: ignore_globs.join(", "),
        source,
    })
}
