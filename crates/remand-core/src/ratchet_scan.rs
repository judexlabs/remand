use std::collections::BTreeMap;
use std::path::{Component, Path};

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;

use super::{RatchetError, TABLE_MAX_FILE_LINES, TABLE_MAX_FILES_PER_DIR};

pub(super) fn scan_entropy_counts(
    repo_root: &Path,
    ignore_globs: &[String],
    extra_extensions: &[String],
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

    let mut file_lines = BTreeMap::new();
    let mut dir_files: BTreeMap<String, usize> = BTreeMap::new();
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
        let bytes = std::fs::read(entry.path()).map_err(|source| RatchetError::Io {
            path: entry.path().to_path_buf(),
            source,
        })?;
        if bytes.contains(&0) {
            continue;
        }
        let Ok(content) = String::from_utf8(bytes) else {
            continue;
        };
        if is_generated_file(&rel_norm, &content) {
            continue;
        }
        file_lines.insert(rel_norm.clone(), content.lines().count());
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
