use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;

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

struct PorcelainEntry {
    x: char,
    y: char,
    path: String,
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

    let mut files_by_path: BTreeMap<String, ChangedFile> = BTreeMap::new();
    for (path, kind) in entries {
        let (added_lines, removed_lines) = hunks.remove(&path).unwrap_or_default();
        let base_content = match &kind {
            FileChangeKind::Added | FileChangeKind::Untracked => None,
            FileChangeKind::Modified | FileChangeKind::Deleted => {
                git_show_text(&toplevel, &format!("{}:{path}", opts.base))?
            }
            FileChangeKind::Renamed { from } => {
                git_show_text(&toplevel, &format!("{}:{from}", opts.base))?
            }
        };
        let current_content = match &kind {
            FileChangeKind::Deleted => None,
            FileChangeKind::Added
            | FileChangeKind::Modified
            | FileChangeKind::Renamed { .. }
            | FileChangeKind::Untracked => {
                if opts.staged_only {
                    git_show_text(&toplevel, &format!(":{path}"))?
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

fn collect_unborn_head_files(
    toplevel: &Path,
    staged_only: bool,
) -> Result<Vec<ChangedFile>, DiffError> {
    let status_bytes = run_git_stdout(toplevel, &["status", "--porcelain=v1", "-z", "-uall"])?;
    let mut files_by_path: BTreeMap<String, ChangedFile> = BTreeMap::new();

    for entry in parse_porcelain_z(&status_bytes)? {
        if staged_only {
            if matches!(entry.x, ' ' | '?' | '!') {
                continue;
            }
            let current_content = match entry.x {
                'D' => None,
                _ => git_show_text(toplevel, &format!(":{}", entry.path))?,
            };
            let added_lines = all_line_numbers(current_content.as_deref());
            files_by_path.insert(
                entry.path.clone(),
                ChangedFile {
                    path: entry.path,
                    kind: FileChangeKind::Added,
                    added_lines,
                    removed_lines: BTreeSet::new(),
                    base_content: None,
                    current_content,
                },
            );
            continue;
        }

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

fn git_show_text(toplevel: &Path, spec: &str) -> Result<Option<String>, DiffError> {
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

fn bytes_to_text(bytes: Vec<u8>) -> Option<String> {
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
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

fn all_line_numbers(content: Option<&str>) -> BTreeSet<usize> {
    match content {
        Some(text) => (1..=text.lines().count()).collect(),
        None => BTreeSet::new(),
    }
}

fn parse_porcelain_z(bytes: &[u8]) -> Result<Vec<PorcelainEntry>, DiffError> {
    let mut entries = Vec::new();
    let mut tokens = bytes.split(|&b| b == 0);
    while let Some(token) = tokens.next() {
        if token.is_empty() {
            break;
        }
        if token.len() < 4 || token[2] != b' ' {
            continue;
        }
        let x = token[0] as char;
        let y = token[1] as char;
        let path = std::str::from_utf8(&token[3..])
            .map_err(|_| DiffError::InvalidUtf8Path)?
            .replace('\\', "/");
        if matches!(x, 'R' | 'C') || matches!(y, 'R' | 'C') {
            // In porcelain v1 -z, rename/copy records emit destination first and source second.
            let _orig = tokens.next();
        }
        entries.push(PorcelainEntry { x, y, path });
    }
    Ok(entries)
}

fn parse_name_status_z(bytes: &[u8]) -> Result<Vec<(String, FileChangeKind)>, DiffError> {
    let mut entries = Vec::new();
    let mut tokens = bytes.split(|&b| b == 0);
    while let Some(status_bytes) = tokens.next() {
        if status_bytes.is_empty() {
            break;
        }
        let status = std::str::from_utf8(status_bytes).map_err(|_| DiffError::InvalidUtf8Path)?;
        let code = status.chars().next();
        match code {
            Some('R') => {
                let (Some(old_bytes), Some(new_bytes)) = (tokens.next(), tokens.next()) else {
                    break;
                };
                let from = std::str::from_utf8(old_bytes)
                    .map_err(|_| DiffError::InvalidUtf8Path)?
                    .replace('\\', "/");
                let path = std::str::from_utf8(new_bytes)
                    .map_err(|_| DiffError::InvalidUtf8Path)?
                    .replace('\\', "/");
                entries.push((path, FileChangeKind::Renamed { from }));
            }
            Some('C') => {
                let (Some(_old_bytes), Some(new_bytes)) = (tokens.next(), tokens.next()) else {
                    break;
                };
                let path = std::str::from_utf8(new_bytes)
                    .map_err(|_| DiffError::InvalidUtf8Path)?
                    .replace('\\', "/");
                entries.push((path, FileChangeKind::Added));
            }
            Some(c) => {
                let Some(path_bytes) = tokens.next() else {
                    break;
                };
                let path = std::str::from_utf8(path_bytes)
                    .map_err(|_| DiffError::InvalidUtf8Path)?
                    .replace('\\', "/");
                let kind = match c {
                    'A' => FileChangeKind::Added,
                    'D' => FileChangeKind::Deleted,
                    _ => FileChangeKind::Modified,
                };
                entries.push((path, kind));
            }
            None => break,
        }
    }
    Ok(entries)
}

fn parse_unified_diff_hunks(
    patch: &str,
    known_paths: &BTreeSet<String>,
) -> BTreeMap<String, (BTreeSet<usize>, BTreeSet<usize>)> {
    let mut result: BTreeMap<String, (BTreeSet<usize>, BTreeSet<usize>)> = BTreeMap::new();
    let mut current_old: Option<String> = None;
    let mut current_key: Option<String> = None;
    let mut remaining_old: usize = 0;
    let mut remaining_new: usize = 0;

    for line in patch.lines() {
        // WHY: track remaining hunk line counts so header-like file content cannot hijack parsing.
        if remaining_old > 0 || remaining_new > 0 {
            if line.starts_with('-') {
                remaining_old = remaining_old.saturating_sub(1);
            } else if line.starts_with('+') {
                remaining_new = remaining_new.saturating_sub(1);
            }
            continue;
        }

        if line.starts_with("diff --git ") {
            current_old = None;
            current_key = None;
        } else if let Some(rest) = line.strip_prefix("rename from ") {
            current_old = Some(normalize_header_path(rest, known_paths));
        } else if let Some(rest) = line.strip_prefix("rename to ") {
            current_key = Some(normalize_header_path(rest, known_paths));
        } else if let Some(rest) = line.strip_prefix("--- ") {
            if rest != "/dev/null"
                && let Some(path) = rest.strip_prefix("a/")
            {
                current_old = Some(normalize_header_path(path, known_paths));
            }
        } else if let Some(rest) = line.strip_prefix("+++ ") {
            if rest == "/dev/null" {
                current_key = current_old.clone();
            } else if let Some(path) = rest.strip_prefix("b/") {
                current_key = Some(normalize_header_path(path, known_paths));
            }
        } else if let Some((old_start, old_count, new_start, new_count)) = parse_hunk_header(line) {
            remaining_old = old_count;
            remaining_new = new_count;
            if let Some(key) = &current_key {
                let (added, removed) = result.entry(key.clone()).or_default();
                if old_count > 0 {
                    removed.extend(old_start..old_start.saturating_add(old_count));
                }
                if new_count > 0 {
                    added.extend(new_start..new_start.saturating_add(new_count));
                }
            }
        }
    }

    result
}

fn normalize_header_path(raw: &str, known_paths: &BTreeSet<String>) -> String {
    let normalized = raw.replace('\\', "/");
    if known_paths.contains(&normalized) {
        return normalized;
    }
    if let Some(trimmed) = normalized.strip_suffix('\t')
        && known_paths.contains(trimmed)
    {
        return trimmed.to_owned();
    }
    normalized
}

fn parse_hunk_header(line: &str) -> Option<(usize, usize, usize, usize)> {
    let rest = line.strip_prefix("@@ -")?;
    let end = rest.find(" @@")?;
    let range_spec = &rest[..end];
    let (old_part, new_part) = range_spec.split_once(" +")?;
    let (old_start, old_count) = parse_hunk_range(old_part)?;
    let (new_start, new_count) = parse_hunk_range(new_part)?;
    Some((old_start, old_count, new_start, new_count))
}

fn parse_hunk_range(spec: &str) -> Option<(usize, usize)> {
    match spec.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((spec.parse().ok()?, 1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_git(repo_root: &Path, args: &[&str]) {
        let output = match Command::new("git")
            .current_dir(repo_root)
            .args(["-c", "core.autocrlf=false"])
            .args(args)
            .output()
        {
            Ok(out) => out,
            Err(err) => panic!("failed to run git {args:?}: {err}"),
        };
        if !output.status.success() {
            panic!(
                "git {args:?} failed ({}):\nstdout: {}\nstderr: {}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    fn init_repo() -> tempfile::TempDir {
        let dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("failed to create tempdir: {err}"),
        };
        run_git(dir.path(), &["init"]);
        run_git(dir.path(), &["config", "user.name", "Remand Test"]);
        run_git(
            dir.path(),
            &["config", "user.email", "remand-test@example.com"],
        );
        run_git(dir.path(), &["config", "commit.gpgsign", "false"]);
        dir
    }

    fn write_file(repo_root: &Path, rel_path: &str, contents: &str) {
        let path = repo_root.join(rel_path);
        if let Some(parent) = path.parent()
            && let Err(err) = std::fs::create_dir_all(parent)
        {
            panic!("failed to create parent dirs for {rel_path}: {err}");
        }
        if let Err(err) = std::fs::write(&path, contents) {
            panic!("failed to write {rel_path}: {err}");
        }
    }

    fn lines(nums: &[usize]) -> BTreeSet<usize> {
        nums.iter().copied().collect()
    }

    fn find_file<'a>(snapshot: &'a DiffSnapshot, path: &str) -> &'a ChangedFile {
        match snapshot.files.iter().find(|f| f.path == path) {
            Some(file) => file,
            None => panic!("expected `{path}` in {:?}", snapshot.files),
        }
    }

    #[test]
    fn collect_diff_handles_unborn_head_without_crashing() {
        let dir = init_repo();
        let src = "export const a = 1;\nexport const b = 2;\nexport const c = 3;\n";
        write_file(dir.path(), "src/index.ts", src);

        let snapshot = match collect_diff(
            dir.path(),
            &DiffOptions {
                base: "HEAD".to_owned(),
                staged_only: false,
            },
        ) {
            Ok(s) => s,
            Err(err) => panic!("collect_diff failed on unborn HEAD: {err}"),
        };

        assert!(!snapshot.has_head);
        assert_eq!(snapshot.base_ref, None);
        assert_eq!(snapshot.repo_root, dir.path());
        assert_eq!(snapshot.files.len(), 1);

        let file = find_file(&snapshot, "src/index.ts");
        assert_eq!(file.kind, FileChangeKind::Untracked);
        assert_eq!(file.added_lines, lines(&[1, 2, 3]));
        assert!(file.removed_lines.is_empty());
        assert_eq!(file.base_content, None);
        assert_eq!(file.current_content.as_deref(), Some(src));
    }

    #[test]
    fn collect_diff_captures_added_line_numbers_base_content_and_untracked_files() {
        let dir = init_repo();
        let a_base = "line1\nline2\nline3\nline4\n";
        let c_base = "remove me\nsecond line\n";
        write_file(dir.path(), "a.ts", a_base);
        write_file(dir.path(), "c.ts", c_base);
        run_git(dir.path(), &["add", "."]);
        run_git(dir.path(), &["commit", "-m", "initial"]);

        let a_curr = "line1\nline2_mod\nline3\nline4_mod\n";
        let b_curr = "export const b = true;\n";
        write_file(dir.path(), "a.ts", a_curr);
        write_file(dir.path(), "b.ts", b_curr);
        if let Err(err) = std::fs::remove_file(dir.path().join("c.ts")) {
            panic!("failed to remove c.ts: {err}");
        }

        let snapshot = match collect_diff(
            dir.path(),
            &DiffOptions {
                base: "HEAD".to_owned(),
                staged_only: false,
            },
        ) {
            Ok(s) => s,
            Err(err) => panic!("collect_diff failed: {err}"),
        };

        assert!(snapshot.has_head);
        assert_eq!(snapshot.base_ref.as_deref(), Some("HEAD"));
        assert_eq!(snapshot.files.len(), 3);

        let a = find_file(&snapshot, "a.ts");
        assert_eq!(a.kind, FileChangeKind::Modified);
        assert_eq!(a.added_lines, lines(&[2, 4]));
        assert_eq!(a.removed_lines, lines(&[2, 4]));
        assert_eq!(a.base_content.as_deref(), Some(a_base));
        assert_eq!(a.current_content.as_deref(), Some(a_curr));

        let b = find_file(&snapshot, "b.ts");
        assert_eq!(b.kind, FileChangeKind::Untracked);
        assert_eq!(b.added_lines, lines(&[1]));
        assert!(b.removed_lines.is_empty());
        assert_eq!(b.base_content, None);
        assert_eq!(b.current_content.as_deref(), Some(b_curr));

        let c = find_file(&snapshot, "c.ts");
        assert_eq!(c.kind, FileChangeKind::Deleted);
        assert!(c.added_lines.is_empty());
        assert_eq!(c.removed_lines, lines(&[1, 2]));
        assert_eq!(c.base_content.as_deref(), Some(c_base));
        assert_eq!(c.current_content, None);
    }

    #[test]
    fn collect_diff_staged_only_ignores_unstaged_edits() {
        let dir = init_repo();
        let base = "one\ntwo\nthree\nfour\n";
        write_file(dir.path(), "app.ts", base);
        run_git(dir.path(), &["add", "."]);
        run_git(dir.path(), &["commit", "-m", "initial"]);

        let staged = "one\ntwo_staged\nthree\nfour\n";
        write_file(dir.path(), "app.ts", staged);
        run_git(dir.path(), &["add", "app.ts"]);

        let unstaged = "one\ntwo_staged\nthree\nfour_unstaged\n";
        write_file(dir.path(), "app.ts", unstaged);
        write_file(dir.path(), "untracked.ts", "export const u = 1;\n");

        let snapshot = match collect_diff(
            dir.path(),
            &DiffOptions {
                base: "HEAD".to_owned(),
                staged_only: true,
            },
        ) {
            Ok(s) => s,
            Err(err) => panic!("collect_diff staged_only failed: {err}"),
        };

        assert!(snapshot.has_head);
        assert_eq!(snapshot.base_ref.as_deref(), Some("HEAD"));
        assert_eq!(snapshot.files.len(), 1);

        let app = find_file(&snapshot, "app.ts");
        assert_eq!(app.kind, FileChangeKind::Modified);
        assert_eq!(app.added_lines, lines(&[2]));
        assert_eq!(app.removed_lines, lines(&[2]));
        assert_eq!(app.base_content.as_deref(), Some(base));
        assert_eq!(app.current_content.as_deref(), Some(staged));
    }

    #[test]
    fn collect_diff_handles_renames_and_unborn_staged_files() {
        let unborn = init_repo();
        let staged_new = "export const first = 1;\n";
        write_file(unborn.path(), "new.ts", staged_new);
        run_git(unborn.path(), &["add", "new.ts"]);
        write_file(
            unborn.path(),
            "new.ts",
            "export const first = 1;\nexport const unstaged = 2;\n",
        );
        write_file(unborn.path(), "ignored.ts", "export const x = 0;\n");

        let unborn_staged = match collect_diff(
            unborn.path(),
            &DiffOptions {
                base: "HEAD".to_owned(),
                staged_only: true,
            },
        ) {
            Ok(s) => s,
            Err(err) => panic!("unborn staged diff failed: {err}"),
        };
        assert!(!unborn_staged.has_head);
        assert_eq!(unborn_staged.base_ref, None);
        assert_eq!(unborn_staged.files.len(), 1);
        let new_file = find_file(&unborn_staged, "new.ts");
        assert_eq!(new_file.kind, FileChangeKind::Added);
        assert_eq!(new_file.added_lines, lines(&[1]));
        assert_eq!(new_file.base_content, None);
        assert_eq!(new_file.current_content.as_deref(), Some(staged_new));

        let repo = init_repo();
        let orig = "a\nb\nc\nd\ne\n";
        write_file(repo.path(), "old.ts", orig);
        run_git(repo.path(), &["add", "."]);
        run_git(repo.path(), &["commit", "-m", "initial"]);

        run_git(repo.path(), &["mv", "old.ts", "renamed.ts"]);
        let updated = "a\nb\nc\nd\ne_mod\n";
        write_file(repo.path(), "renamed.ts", updated);

        let renamed_snapshot = match collect_diff(
            repo.path(),
            &DiffOptions {
                base: "HEAD".to_owned(),
                staged_only: false,
            },
        ) {
            Ok(s) => s,
            Err(err) => panic!("rename diff failed: {err}"),
        };
        assert_eq!(renamed_snapshot.files.len(), 1);
        let renamed = find_file(&renamed_snapshot, "renamed.ts");
        assert_eq!(
            renamed.kind,
            FileChangeKind::Renamed {
                from: "old.ts".to_owned()
            }
        );
        assert_eq!(renamed.added_lines, lines(&[5]));
        assert_eq!(renamed.removed_lines, lines(&[5]));
        assert_eq!(renamed.base_content.as_deref(), Some(orig));
        assert_eq!(renamed.current_content.as_deref(), Some(updated));
    }

    #[test]
    fn collect_diff_handles_header_like_lines_inside_hunks() {
        let dir = init_repo();
        write_file(dir.path(), "patch_test.txt", "before\n");
        run_git(dir.path(), &["add", "."]);
        run_git(dir.path(), &["commit", "-m", "initial"]);

        let tricky = "before\ndiff --git a/fake b/fake\n--- a/fake\n+++ b/fake\n@@ -1 +1 @@\n";
        write_file(dir.path(), "patch_test.txt", tricky);

        let snapshot = match collect_diff(
            dir.path(),
            &DiffOptions {
                base: "HEAD".to_owned(),
                staged_only: false,
            },
        ) {
            Ok(s) => s,
            Err(err) => panic!("diff with header-like content failed: {err}"),
        };

        assert_eq!(snapshot.files.len(), 1);
        let file = find_file(&snapshot, "patch_test.txt");
        assert_eq!(file.kind, FileChangeKind::Modified);
        assert_eq!(file.added_lines, lines(&[2, 3, 4, 5]));
        assert!(file.removed_lines.is_empty());
    }

    #[test]
    fn compute_tree_hash_excludes_docs_and_remand_dir_but_changes_on_code_edit() {
        let dir = init_repo();
        write_file(dir.path(), "src/app.ts", "export const v = 1;\n");
        write_file(dir.path(), "README.md", "# Initial\n");
        write_file(dir.path(), "docs/guide.txt", "v1 docs\n");
        write_file(dir.path(), ".remand/receipt.json", "{\"ok\":true}\n");
        run_git(dir.path(), &["add", "."]);
        run_git(dir.path(), &["commit", "-m", "initial"]);

        let initial = match compute_tree_hash(dir.path(), &[], true) {
            Ok(h) => h,
            Err(err) => panic!("initial hash failed: {err}"),
        };
        assert_eq!(initial.len(), 64);

        write_file(dir.path(), "README.md", "# Changed\n");
        write_file(dir.path(), "docs/guide.txt", "v2 docs\n");
        write_file(dir.path(), ".remand/receipt.json", "{\"ok\":false}\n");
        let after_docs_and_remand = match compute_tree_hash(dir.path(), &[], true) {
            Ok(h) => h,
            Err(err) => panic!("hash after docs/remand edit failed: {err}"),
        };
        assert_eq!(initial, after_docs_and_remand);

        let with_docs_initial = match compute_tree_hash(dir.path(), &[], false) {
            Ok(h) => h,
            Err(err) => panic!("hash with docs enabled failed: {err}"),
        };
        assert_ne!(initial, with_docs_initial);

        write_file(dir.path(), "src/app.ts", "export const v = 2;\n");
        let after_code_edit = match compute_tree_hash(dir.path(), &[], true) {
            Ok(h) => h,
            Err(err) => panic!("hash after code edit failed: {err}"),
        };
        assert_ne!(initial, after_code_edit);
    }

    #[test]
    fn compute_tree_hash_respects_ignore_globs_gitignore_and_hidden_files() {
        let dir = init_repo();
        write_file(dir.path(), ".gitignore", "ignored.log\n");
        write_file(dir.path(), ".github/workflows/ci.yml", "name: ci\n");
        write_file(dir.path(), "fixtures/sample.ts", "export const f = 1;\n");
        write_file(dir.path(), "ignored.log", "noise 1\n");

        let globs = vec!["fixtures/**".to_owned()];
        let h1 = match compute_tree_hash(dir.path(), &globs, true) {
            Ok(h) => h,
            Err(err) => panic!("hash 1 failed: {err}"),
        };

        write_file(dir.path(), "ignored.log", "noise 2\n");
        write_file(dir.path(), "fixtures/sample.ts", "export const f = 2;\n");
        let h2 = match compute_tree_hash(dir.path(), &globs, true) {
            Ok(h) => h,
            Err(err) => panic!("hash 2 failed: {err}"),
        };
        assert_eq!(h1, h2);

        write_file(dir.path(), ".github/workflows/ci.yml", "name: ci-v2\n");
        let h3 = match compute_tree_hash(dir.path(), &globs, true) {
            Ok(h) => h,
            Err(err) => panic!("hash 3 failed: {err}"),
        };
        assert_ne!(h1, h3);
    }
}
