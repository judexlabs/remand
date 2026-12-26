mod batch;
mod hash;
mod parse;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};

pub use hash::{compute_tree_hash, compute_tree_hash_with_progress};
use parse::{parse_name_status_z, parse_porcelain_z, parse_unified_diff_hunks};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed { from: String },
    Untracked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    pub kind: FileChangeKind,
    pub added_lines: BTreeSet<usize>,
    pub removed_lines: BTreeSet<usize>,
    pub base_content: Option<String>,
    pub current_content: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffSnapshot {
    pub repo_root: PathBuf,
    pub base_ref: Option<String>,
    pub has_head: bool,
    pub files: Vec<ChangedFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffOptions {
    pub base: String,
    pub staged_only: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum DiffError {
    #[error("failed to execute git: {source}")]
    GitSpawn {
        #[source]
        source: std::io::Error,
    },
    #[error("git {args} failed (status {status}): {stderr}")]
    GitFailed {
        args: String,
        status: i32,
        stderr: String,
    },
    #[error("invalid base ref `{base}`")]
    InvalidBaseRef { base: String },
    #[error("git output contained non-UTF-8 path")]
    InvalidUtf8Path,
    #[error("invalid ignore glob `{pattern}`: {source}")]
    InvalidGlob {
        pattern: String,
        #[source]
        source: globset::Error,
    },
    #[error("failed to read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to walk workspace {path}: {source}")]
    Walk {
        path: PathBuf,
        #[source]
        source: ignore::Error,
    },
}

pub fn collect_diff(repo_root: &Path, opts: &DiffOptions) -> Result<DiffSnapshot, DiffError> {
    let toplevel = resolve_repo_toplevel(repo_root)?;
    let has_head = has_valid_ref(&toplevel, "HEAD")?;

    if !has_head {
        let files = collect_unborn_head_files(&toplevel, opts.staged_only)?;
        return Ok(DiffSnapshot {
            repo_root: repo_root.to_path_buf(),
            base_ref: None,
            has_head: false,
            files,
        });
    }

    if !has_valid_ref(&toplevel, &opts.base)? {
        return Err(DiffError::InvalidBaseRef {
            base: opts.base.clone(),
        });
    }

    let mut name_status_args = vec!["diff"];
    let mut patch_args = vec!["diff"];
    if opts.staged_only {
        name_status_args.push("--cached");
        patch_args.push("--cached");
    }
    name_status_args.extend([
        "--name-status",
        "-z",
        "-M",
        "--no-ext-diff",
        "--no-textconv",
        opts.base.as_str(),
        "--",
    ]);
    patch_args.extend([
        "--unified=0",
        "--inter-hunk-context=0",
        "--no-color",
        "-M",
        "--no-ext-diff",
        "--no-textconv",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        opts.base.as_str(),
        "--",
    ]);

    let name_status_bytes = run_git_stdout(&toplevel, &name_status_args)?;
    let entries = parse_name_status_z(&name_status_bytes)?;
    let known_paths: BTreeSet<String> = entries.iter().map(|(path, _)| path.clone()).collect();

    let patch_bytes = run_git_stdout(&toplevel, &patch_args)?;
    let patch_text = String::from_utf8_lossy(&patch_bytes);
    let mut hunks = parse_unified_diff_hunks(&patch_text, &known_paths);

    let mut batch_specs: Vec<String> = Vec::new();
    let mut base_slots: Vec<Option<usize>> = Vec::with_capacity(entries.len());
    let mut staged_slots: Vec<Option<usize>> = Vec::with_capacity(entries.len());

    for (path, kind) in &entries {
        let base_slot = match kind {
            FileChangeKind::Added | FileChangeKind::Untracked => None,
            FileChangeKind::Modified | FileChangeKind::Deleted => {
                let idx = batch_specs.len();
                batch_specs.push(format!("{}:{path}", opts.base));
                Some(idx)
            }
            FileChangeKind::Renamed { from } => {
                let idx = batch_specs.len();
                batch_specs.push(format!("{}:{from}", opts.base));
                Some(idx)
            }
        };
        let staged_slot = match kind {
            FileChangeKind::Deleted => None,
            FileChangeKind::Added
            | FileChangeKind::Modified
            | FileChangeKind::Renamed { .. }
            | FileChangeKind::Untracked
                if opts.staged_only =>
            {
                let idx = batch_specs.len();
                batch_specs.push(format!(":{path}"));
                Some(idx)
            }
            _ => None,
        };
        base_slots.push(base_slot);
        staged_slots.push(staged_slot);
    }

    let mut batch_results = batch::git_batch_show_text(&toplevel, &batch_specs)?;
    let mut files_by_path: BTreeMap<String, ChangedFile> = BTreeMap::new();
    for ((path, kind), (base_slot, staged_slot)) in entries
        .into_iter()
        .zip(base_slots.into_iter().zip(staged_slots))
    {
        let (added_lines, removed_lines) = hunks.remove(&path).unwrap_or_default();
        let base_content = base_slot.and_then(|idx| batch_results[idx].take());
        let current_content = match &kind {
            FileChangeKind::Deleted => None,
            FileChangeKind::Added
            | FileChangeKind::Modified
            | FileChangeKind::Renamed { .. }
            | FileChangeKind::Untracked => {
                if let Some(idx) = staged_slot {
                    batch_results[idx].take()
                } else {
                    read_worktree_text(&toplevel, &path)?
                }
            }
        };
        files_by_path.insert(
            path.clone(),
            ChangedFile {
                path,
                kind,
                added_lines,
                removed_lines,
                base_content,
                current_content,
            },
        );
    }

    if !opts.staged_only {
        let status_bytes = run_git_stdout(&toplevel, &["status", "--porcelain=v1", "-z", "-uall"])?;
        for entry in parse_porcelain_z(&status_bytes)? {
            if entry.x != '?' || entry.y != '?' {
                continue;
            }
            let current_content = read_worktree_text(&toplevel, &entry.path)?;
            let added_lines = all_line_numbers(current_content.as_deref());
            if let Some(existing) = files_by_path.get_mut(&entry.path)
                && existing.kind == FileChangeKind::Deleted
            {
                existing.kind = FileChangeKind::Modified;
                existing.added_lines = added_lines;
                existing.current_content = current_content;
                continue;
            }
            files_by_path.insert(
                entry.path.clone(),
                ChangedFile {
                    path: entry.path,
                    kind: FileChangeKind::Untracked,
                    added_lines,
                    removed_lines: BTreeSet::new(),
                    base_content: None,
                    current_content,
                },
            );
        }
    }

    Ok(DiffSnapshot {
        repo_root: repo_root.to_path_buf(),
        base_ref: Some(opts.base.clone()),
        has_head: true,
        files: files_by_path.into_values().collect(),
    })
}

fn collect_unborn_head_files(
    toplevel: &Path,
    staged_only: bool,
) -> Result<Vec<ChangedFile>, DiffError> {
    let status_bytes = run_git_stdout(toplevel, &["status", "--porcelain=v1", "-z", "-uall"])?;
    let parsed_entries = parse_porcelain_z(&status_bytes)?;
    let mut files_by_path: BTreeMap<String, ChangedFile> = BTreeMap::new();

    if staged_only {
        let mut batch_specs: Vec<String> = Vec::new();
        let mut staged_entries: Vec<(String, Option<usize>)> = Vec::new();
        for entry in parsed_entries {
            if matches!(entry.x, ' ' | '?' | '!') {
                continue;
            }
            let slot = if entry.x == 'D' {
                None
            } else {
                let idx = batch_specs.len();
                batch_specs.push(format!(":{}", entry.path));
                Some(idx)
            };
            staged_entries.push((entry.path, slot));
        }
        let mut batch_results = batch::git_batch_show_text(toplevel, &batch_specs)?;
        for (path, slot) in staged_entries {
            let current_content = slot.and_then(|idx| batch_results[idx].take());
            let added_lines = all_line_numbers(current_content.as_deref());
            files_by_path.insert(
                path.clone(),
                ChangedFile {
                    path,
                    kind: FileChangeKind::Added,
                    added_lines,
                    removed_lines: BTreeSet::new(),
                    base_content: None,
                    current_content,
                },
            );
        }
        return Ok(files_by_path.into_values().collect());
    }

    for entry in parsed_entries {
        if entry.x == '!' && entry.y == '!' {
            continue;
        }

        let current_content = read_worktree_text(toplevel, &entry.path)?;
        if entry.x != '?' && current_content.is_none() && !toplevel.join(&entry.path).exists() {
            continue;
        }
        let kind = if entry.x == '?' && entry.y == '?' {
            FileChangeKind::Untracked
        } else {
            FileChangeKind::Added
        };
        let added_lines = all_line_numbers(current_content.as_deref());
        files_by_path.insert(
            entry.path.clone(),
            ChangedFile {
                path: entry.path,
                kind,
                added_lines,
                removed_lines: BTreeSet::new(),
                base_content: None,
                current_content,
            },
        );
    }

    Ok(files_by_path.into_values().collect())
}

fn git_command(cwd: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(cwd)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(["-c", "core.quotepath=false"])
        .args(args);
    cmd
}

fn run_git_raw(cwd: &Path, args: &[&str]) -> Result<Output, DiffError> {
    git_command(cwd, args)
        .output()
        .map_err(|source| DiffError::GitSpawn { source })
}

fn run_git_stdout(cwd: &Path, args: &[&str]) -> Result<Vec<u8>, DiffError> {
    let output = run_git_raw(cwd, args)?;
    if !output.status.success() {
        return Err(DiffError::GitFailed {
            args: args.join(" "),
            status: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    Ok(output.stdout)
}

fn resolve_repo_toplevel(repo_root: &Path) -> Result<PathBuf, DiffError> {
    let stdout = run_git_stdout(repo_root, &["rev-parse", "--show-toplevel"])?;
    let trimmed = String::from_utf8(stdout)
        .map_err(|_| DiffError::InvalidUtf8Path)?
        .trim_end_matches(['\r', '\n'])
        .to_owned();
    Ok(PathBuf::from(trimmed))
}

fn has_valid_ref(toplevel: &Path, rev: &str) -> Result<bool, DiffError> {
    if rev.is_empty() || rev.starts_with('-') {
        return Ok(false);
    }
    let output = run_git_raw(toplevel, &["rev-parse", "--verify", "--quiet", rev])?;
    Ok(output.status.success())
}

pub(super) fn git_show_text(toplevel: &Path, spec: &str) -> Result<Option<String>, DiffError> {
    let bytes = run_git_stdout(toplevel, &["show", spec])?;
    Ok(bytes_to_text(bytes))
}

fn read_worktree_text(toplevel: &Path, rel_path: &str) -> Result<Option<String>, DiffError> {
    let path = toplevel.join(rel_path);
    match std::fs::read(&path) {
        Ok(bytes) => Ok(bytes_to_text(bytes)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(source) => Err(DiffError::Io { path, source }),
    }
}

pub(super) fn bytes_to_text(bytes: Vec<u8>) -> Option<String> {
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

pub(super) fn path_to_posix(path: &Path) -> String {
    let mut parts = Vec::new();
    for component in path.components() {
        if let Component::Normal(segment) = component {
            parts.push(segment.to_string_lossy().into_owned());
        }
    }
    parts.join("/")
}

fn all_line_numbers(content: Option<&str>) -> BTreeSet<usize> {
    match content {
        Some(text) => (1..=text.lines().count()).collect(),
        None => BTreeSet::new(),
    }
}
