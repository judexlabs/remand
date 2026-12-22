use std::collections::{BTreeMap, BTreeSet};

use super::{DiffError, FileChangeKind};

pub(super) struct PorcelainEntry {
    pub(super) x: char,
    pub(super) y: char,
    pub(super) path: String,
}

pub(super) fn parse_porcelain_z(bytes: &[u8]) -> Result<Vec<PorcelainEntry>, DiffError> {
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
            // WHY: In porcelain v1 -z, rename/copy records emit destination first and source second, so discard the extra source token.
            let _orig = tokens.next();
        }
        entries.push(PorcelainEntry { x, y, path });
    }
    Ok(entries)
}

pub(super) fn parse_name_status_z(
    bytes: &[u8],
) -> Result<Vec<(String, FileChangeKind)>, DiffError> {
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

pub(super) fn parse_unified_diff_hunks(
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
            } else if line.starts_with(' ') {
                remaining_old = remaining_old.saturating_sub(1);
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
