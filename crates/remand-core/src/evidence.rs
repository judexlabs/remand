#[cfg(test)]
#[path = "evidence_tests.rs"]
mod tests;

use std::collections::{BTreeMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::config::RemandConfig;
use crate::diagnostic::Diagnostic;
use crate::diff::{DiffError, DiffSnapshot, FileChangeKind, compute_tree_hash};

pub const RECEIPT_SCHEMA_VERSION: u32 = 1;

const RULE_MISSING_OR_FAILED: &str = "RMD-EVD-001";
const RULE_STALE_TREE: &str = "RMD-EVD-002";
const RULE_ZERO_OR_SKIPPED: &str = "RMD-EVD-003";
const RULE_SCOPE_MISMATCH: &str = "RMD-EVD-004";
const MAX_TEMP_ATTEMPTS: usize = 32;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeReceipt {
    pub language: String,
    pub scope: String,
    pub runner: String,
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    pub exit_code: i32,
    pub scope_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestReceipt {
    pub schema_version: u32,
    pub tree_hash: String,
    pub generated_at_epoch_s: u64,
    pub scopes: Vec<ScopeReceipt>,
}

#[derive(Debug, thiserror::Error)]
pub enum EvidenceError {
    #[error("failed to create receipt directory {path}: {source}")]
    CreateDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to write receipt {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to read receipt {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to serialize receipt: {source}")]
    Serialize {
        #[source]
        source: serde_json::Error,
    },
    #[error("failed to parse receipt {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("failed to compute workspace tree hash: {source}")]
    TreeHash {
        #[from]
        source: DiffError,
    },
}

pub fn write_receipt(
    repo_root: &Path,
    config: &RemandConfig,
    receipt: &TestReceipt,
) -> Result<PathBuf, EvidenceError> {
    let path = repo_root.join(&config.evidence.receipt_path);
    let parent = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => repo_root,
    };
    std::fs::create_dir_all(parent).map_err(|source| EvidenceError::CreateDir {
        path: parent.to_path_buf(),
        source,
    })?;

    let mut payload =
        serde_json::to_vec_pretty(receipt).map_err(|source| EvidenceError::Serialize { source })?;
    payload.push(b'\n');

    let (tmp_path, mut tmp_file) = create_temp_file(parent)?;
    let write_result = tmp_file
        .write_all(&payload)
        .and_then(|()| tmp_file.sync_all());
    drop(tmp_file);
    if let Err(source) = write_result {
        std::fs::remove_file(&tmp_path).ok();
        return Err(EvidenceError::Write {
            path: tmp_path,
            source,
        });
    }

    if let Err(source) = std::fs::rename(&tmp_path, &path) {
        std::fs::remove_file(&tmp_path).ok();
        return Err(EvidenceError::Write { path, source });
    }

    Ok(path)
}

pub fn load_receipt(
    repo_root: &Path,
    config: &RemandConfig,
) -> Result<Option<TestReceipt>, EvidenceError> {
    let path = repo_root.join(&config.evidence.receipt_path);
    let bytes = match std::fs::read(&path) {
        Ok(contents) => contents,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(EvidenceError::Read { path, source }),
    };
    // WHY: Parse raw bytes so binary corruption triggers EvidenceError::Parse and fails closed as RMD-EVD-001.
    let receipt =
        serde_json::from_slice(&bytes).map_err(|source| EvidenceError::Parse { path, source })?;
    Ok(Some(receipt))
}

pub fn verify_evidence(
    repo_root: &Path,
    config: &RemandConfig,
    diff: &DiffSnapshot,
    changed_scopes: &[(String, String)],
    scopes_with_tests: &HashSet<(String, String)>,
) -> Result<Vec<Diagnostic>, EvidenceError> {
    if !config.evidence.require_receipt || is_docs_only_diff(diff) {
        return Ok(Vec::new());
    }

    let receipt_label = normalize_path(&config.evidence.receipt_path);
    let receipt = match load_receipt(repo_root, config) {
        Ok(Some(parsed)) => parsed,
        Ok(None) => {
            return Ok(evd_diag(
                RULE_MISSING_OR_FAILED,
                &receipt_label,
                format!("missing test receipt at `{receipt_label}`"),
            )
            .into_iter()
            .collect());
        }
        Err(EvidenceError::Parse { source, .. }) => {
            return Ok(evd_diag(
                RULE_MISSING_OR_FAILED,
                &receipt_label,
                format!("corrupt or unparseable test receipt at `{receipt_label}`: {source}"),
            )
            .into_iter()
            .collect());
        }
        Err(err) => return Err(err),
    };

    if receipt.schema_version != RECEIPT_SCHEMA_VERSION {
        return Ok(evd_diag(
            RULE_MISSING_OR_FAILED,
            &receipt_label,
            format!(
                "unsupported test receipt schema version {} at `{receipt_label}`; expected {RECEIPT_SCHEMA_VERSION}",
                receipt.schema_version
            ),
        )
        .into_iter()
        .collect());
    }

    let mut diagnostics = Vec::new();
    let current_tree_hash = compute_tree_hash(repo_root, &config.ignore.paths, true)?;
    if receipt.tree_hash != current_tree_hash
        && let Some(diag) = evd_diag(
            RULE_STALE_TREE,
            &receipt_label,
            format!(
                "stale test receipt at `{receipt_label}`: recorded tree hash `{}` does not match workspace `{}`",
                short_hash(&receipt.tree_hash),
                short_hash(&current_tree_hash)
            ),
        )
    {
        diagnostics.push(diag);
    }

    if receipt.scopes.is_empty() && changed_scopes.is_empty() {
        if let Some(diag) = evd_diag(
            RULE_MISSING_OR_FAILED,
            &receipt_label,
            format!("test receipt at `{receipt_label}` contains no recorded scope runs"),
        ) {
            diagnostics.push(diag);
        }
        return Ok(diagnostics);
    }

    let normalized_with_tests: HashSet<(String, String)> = scopes_with_tests
        .iter()
        .map(|(lang, scope)| (lang.clone(), normalize_scope(scope)))
        .collect();

    let mut covered_scopes: HashSet<(&str, String)> = HashSet::new();
    for entry in &receipt.scopes {
        let norm_scope = normalize_scope(&entry.scope);
        let file_label = norm_scope.as_str();

        if entry.exit_code != 0 || entry.failed > 0 {
            if let Some(diag) = evd_diag(
                RULE_MISSING_OR_FAILED,
                file_label,
                format!(
                    "failing test receipt for `{}:{norm_scope}` (exit_code={}, failed={}, passed={})",
                    entry.language, entry.exit_code, entry.failed, entry.passed
                ),
            ) {
                diagnostics.push(diag);
            }
        } else {
            if entry.passed == 0
                && scope_has_tests(&normalized_with_tests, &entry.language, &norm_scope)
                && let Some(diag) = evd_diag(
                    RULE_ZERO_OR_SKIPPED,
                    file_label,
                    format!(
                        "scope `{}:{norm_scope}` has tests but executed 0 passing tests",
                        entry.language
                    ),
                )
            {
                diagnostics.push(diag);
            }

            let allowed_skipped = allowed_skipped_for_scope(config, &entry.language, &norm_scope);
            if entry.skipped > allowed_skipped
                && let Some(diag) = evd_diag(
                    RULE_ZERO_OR_SKIPPED,
                    file_label,
                    format!(
                        "scope `{}:{norm_scope}` skipped {} tests, exceeding allowed limit {allowed_skipped}",
                        entry.language, entry.skipped
                    ),
                )
            {
                diagnostics.push(diag);
            }
        }

        covered_scopes.insert((entry.language.as_str(), norm_scope));
    }

    let mut seen_changed: HashSet<(&str, String)> = HashSet::new();
    for (language, scope) in changed_scopes {
        let norm_scope = normalize_scope(scope);
        if !seen_changed.insert((language.as_str(), norm_scope.clone())) {
            continue;
        }
        if !scope_has_tests(&normalized_with_tests, language, &norm_scope) {
            continue;
        }
        let is_covered = covered_scopes.contains(&(language.as_str(), norm_scope.clone()))
            || covered_scopes.contains(&(language.as_str(), ".".to_owned()));
        if !is_covered
            && let Some(diag) = evd_diag(
                RULE_SCOPE_MISMATCH,
                &norm_scope,
                format!(
                    "changed scope `{language}:{norm_scope}` has no covering test run in `{receipt_label}`"
                ),
            )
        {
            diagnostics.push(diag);
        }
    }

    Ok(diagnostics)
}

fn create_temp_file(parent: &Path) -> Result<(PathBuf, File), EvidenceError> {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());

    for _ in 0..MAX_TEMP_ATTEMPTS {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".receipt.{pid}.{nanos}.{seq}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            Err(source) => {
                return Err(EvidenceError::Write {
                    path: candidate,
                    source,
                });
            }
        }
    }

    Err(EvidenceError::Write {
        path: parent.to_path_buf(),
        source: std::io::Error::new(
            ErrorKind::AlreadyExists,
            "exhausted unique temporary receipt filename attempts",
        ),
    })
}

fn is_docs_only_diff(diff: &DiffSnapshot) -> bool {
    !diff.files.is_empty()
        && diff.files.iter().all(|file| {
            let from_ok = match &file.kind {
                FileChangeKind::Renamed { from } => is_doc_path(from),
                _ => true,
            };
            is_doc_path(&file.path) && from_ok
        })
}

fn is_doc_path(raw: &str) -> bool {
    let norm = normalize_path(raw);
    norm.ends_with(".md") || norm.starts_with("docs/")
}

fn scope_has_tests(
    scopes_with_tests: &HashSet<(String, String)>,
    language: &str,
    norm_scope: &str,
) -> bool {
    if norm_scope == "." {
        scopes_with_tests.iter().any(|(lang, _)| lang == language)
    } else {
        scopes_with_tests
            .iter()
            .any(|(lang, scope)| lang == language && scope == norm_scope)
    }
}

fn allowed_skipped_for_scope(config: &RemandConfig, language: &str, norm_scope: &str) -> usize {
    let prefix = format!("{norm_scope}/");
    let mut qualified_cap = None;
    let mut exact_cap = None;
    let mut unqualified_children: BTreeMap<String, usize> = BTreeMap::new();
    let mut same_lang_children: BTreeMap<String, usize> = BTreeMap::new();

    for (raw_key, &cap) in &config.ratchet.skipped_tests {
        let (key_lang, key_scope) = parse_ratchet_key(raw_key);
        match key_lang {
            Some(lang) if lang != language => continue,
            Some(_) if key_scope == norm_scope => {
                qualified_cap = Some(cap);
            }
            None if key_scope == norm_scope => {
                exact_cap = Some(cap);
            }
            Some(_) => {
                if norm_scope == "." || key_scope.starts_with(&prefix) {
                    same_lang_children.insert(key_scope, cap);
                }
            }
            None => {
                if norm_scope == "." || key_scope.starts_with(&prefix) {
                    unqualified_children.insert(key_scope, cap);
                }
            }
        }
    }

    if let Some(cap) = qualified_cap {
        return cap;
    }
    if let Some(cap) = exact_cap {
        return cap;
    }

    for (key, cap) in same_lang_children {
        unqualified_children.insert(key, cap);
    }
    if unqualified_children.is_empty() {
        return config.evidence.max_skipped_tests;
    }

    let mut total = 0usize;
    for (key, &cap) in &unqualified_children {
        if !has_parent_key(key, &unqualified_children) {
            total = total.saturating_add(cap);
        }
    }
    total
}

fn parse_ratchet_key(raw_key: &str) -> (Option<&str>, String) {
    match raw_key.split_once(':') {
        Some((lang, scope)) => (Some(lang), normalize_scope(scope)),
        None => (None, normalize_scope(raw_key)),
    }
}

fn has_parent_key(key: &str, keys: &BTreeMap<String, usize>) -> bool {
    let mut search_from = key.len();
    while let Some(slash) = key[..search_from].rfind('/') {
        if keys.contains_key(&key[..slash]) {
            return true;
        }
        search_from = slash;
    }
    false
}

fn normalize_path(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    replaced.strip_prefix("./").unwrap_or(&replaced).to_owned()
}

fn normalize_scope(raw: &str) -> String {
    let norm = normalize_path(raw);
    let trimmed = norm.trim_end_matches('/');
    if trimmed.is_empty() {
        ".".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn short_hash(hash: &str) -> String {
    hash.chars().take(12).collect()
}

fn evd_diag(rule_id: &str, file: &str, summary: String) -> Option<Diagnostic> {
    Diagnostic::from_catalog(rule_id, file, 1, 1, summary)
}
