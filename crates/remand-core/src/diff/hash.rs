use std::path::{Path, PathBuf};

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;

use super::{DiffError, path_to_posix};

pub fn compute_tree_hash(
    repo_root: &Path,
    ignore_globs: &[String],
    exclude_docs: bool,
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
    walker.filter_entry(move |entry| {
        if entry.depth() == 0 {
            return true;
        }
        let Ok(rel) = entry.path().strip_prefix(&root_owned) else {
            return true;
        };
        let rel_norm = path_to_posix(rel);
        if rel_norm == ".git"
            || rel_norm.starts_with(".git/")
            || rel_norm == ".remand"
            || rel_norm.starts_with(".remand/")
        {
            return false;
        }
        if exclude_docs && entry.file_type().is_some_and(|ft| ft.is_dir()) && rel_norm == "docs" {
            return false;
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

    let mut hasher = blake3::Hasher::new();
    for (rel_path, abs_path) in entries {
        let bytes = std::fs::read(&abs_path).map_err(|source| DiffError::Io {
            path: abs_path,
            source,
        })?;
        let path_bytes = rel_path.as_bytes();
        // WHY: length-prefix path and file bytes so adjacent entries cannot collide at boundaries.
        hasher.update(&(path_bytes.len() as u64).to_le_bytes());
        hasher.update(path_bytes);
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }

    Ok(hasher.finalize().to_hex().to_string())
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
