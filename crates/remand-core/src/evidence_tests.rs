use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use super::*;
use crate::config::RemandConfig;
use crate::diff::{ChangedFile, DiffSnapshot, FileChangeKind, compute_tree_hash};

fn test_config() -> RemandConfig {
    let mut cfg = RemandConfig::default();
    cfg.evidence.require_receipt = true;
    cfg
}

fn write_file(root: &Path, rel: &str, contents: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap_or_else(|err| panic!("mkdir {parent:?}: {err}"));
    }
    std::fs::write(&path, contents).unwrap_or_else(|err| panic!("write {path:?}: {err}"));
}

fn diff_with(repo_root: &Path, files: Vec<ChangedFile>) -> DiffSnapshot {
    DiffSnapshot {
        repo_root: repo_root.to_path_buf(),
        base_ref: Some("HEAD".to_owned()),
        has_head: true,
        files,
    }
}

fn modified(path: &str) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        kind: FileChangeKind::Modified,
        added_lines: BTreeSet::new(),
        removed_lines: BTreeSet::new(),
        base_content: Some("old".to_owned()),
        current_content: Some("new".to_owned()),
    }
}

fn renamed(from: &str, to: &str) -> ChangedFile {
    ChangedFile {
        path: to.to_owned(),
        kind: FileChangeKind::Renamed {
            from: from.to_owned(),
        },
        added_lines: BTreeSet::new(),
        removed_lines: BTreeSet::new(),
        base_content: Some("old".to_owned()),
        current_content: Some("old".to_owned()),
    }
}

fn scope_entry(
    language: &str,
    scope: &str,
    passed: usize,
    failed: usize,
    skipped: usize,
    exit_code: i32,
    scope_hash: &str,
) -> ScopeReceipt {
    ScopeReceipt {
        language: language.to_owned(),
        scope: scope.to_owned(),
        runner: "vitest".to_owned(),
        passed,
        failed,
        skipped,
        exit_code,
        scope_hash: scope_hash.to_owned(),
    }
}

fn rule_ids(diags: &[Diagnostic]) -> Vec<&str> {
    diags.iter().map(|d| d.rule_id.as_str()).collect()
}

fn make_tempdir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap_or_else(|err| panic!("tempdir: {err}"))
}

fn tree_hash(root: &Path, cfg: &RemandConfig) -> String {
    compute_tree_hash(root, &cfg.ignore.paths, true)
        .unwrap_or_else(|err| panic!("compute_tree_hash: {err}"))
}

#[test]
fn docs_only_diff_skips_receipt_requirement() {
    let dir = make_tempdir();
    write_file(dir.path(), "README.md", "# docs\n");
    write_file(dir.path(), "docs/guide.md", "guide\n");
    let cfg = test_config();
    let diff = diff_with(
        dir.path(),
        vec![modified("README.md"), modified("docs/guide.md")],
    );
    let scopes = vec![("ts".to_owned(), "packages/a".to_owned())];
    let with_tests = HashSet::from([("ts".to_owned(), "packages/a".to_owned())]);

    let diags = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence: {err}"));
    assert!(
        diags.is_empty(),
        "docs-only diff must skip receipt: {diags:?}"
    );

    let rename_from_code = diff_with(dir.path(), vec![renamed("src/lib.rs", "docs/old.md")]);
    let diags = verify_evidence(dir.path(), &cfg, &rename_from_code, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence: {err}"));
    assert_eq!(rule_ids(&diags), vec!["RMD-EVD-001"]);
}

#[test]
fn disabled_require_receipt_skips_verification() {
    let dir = make_tempdir();
    write_file(dir.path(), "src/app.ts", "export const x = 1;\n");
    let cfg = RemandConfig::default();
    let diff = diff_with(dir.path(), vec![modified("src/app.ts")]);
    let scopes = vec![("ts".to_owned(), ".".to_owned())];
    let with_tests = HashSet::from([("ts".to_owned(), ".".to_owned())]);

    let diags = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence: {err}"));
    assert!(diags.is_empty());
}

#[test]
fn missing_or_failed_receipt_emits_rmd_evd_001() {
    let dir = make_tempdir();
    write_file(dir.path(), "src/app.ts", "export const x = 1;\n");
    let cfg = test_config();
    let diff = diff_with(dir.path(), vec![modified("src/app.ts")]);
    let scopes = vec![("ts".to_owned(), ".".to_owned())];
    let with_tests = HashSet::from([("ts".to_owned(), ".".to_owned())]);

    let missing = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence missing: {err}"));
    assert_eq!(rule_ids(&missing), vec!["RMD-EVD-001"]);

    write_file(dir.path(), ".remand/receipt.json", "{not valid json");
    assert!(matches!(
        load_receipt(dir.path(), &cfg),
        Err(EvidenceError::Parse { .. })
    ));
    let corrupt = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence corrupt: {err}"));
    assert_eq!(rule_ids(&corrupt), vec!["RMD-EVD-001"]);

    let hash = tree_hash(dir.path(), &cfg);
    let bad_schema = TestReceipt {
        schema_version: 99,
        tree_hash: hash.clone(),
        generated_at_epoch_s: 1_700_000_000,
        scopes: vec![scope_entry("ts", ".", 3, 0, 0, 0, &hash)],
    };
    let written = write_receipt(dir.path(), &cfg, &bad_schema)
        .unwrap_or_else(|err| panic!("write_receipt: {err}"));
    assert_eq!(written, dir.path().join(".remand/receipt.json"));
    let wrong_schema = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence bad schema: {err}"));
    assert_eq!(rule_ids(&wrong_schema), vec!["RMD-EVD-001"]);

    let failing = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash: hash.clone(),
        generated_at_epoch_s: 1_700_000_001,
        scopes: vec![scope_entry("ts", ".", 2, 1, 0, 1, &hash)],
    };
    write_receipt(dir.path(), &cfg, &failing)
        .unwrap_or_else(|err| panic!("write_receipt failing: {err}"));
    let loaded = load_receipt(dir.path(), &cfg).unwrap_or_else(|err| panic!("load_receipt: {err}"));
    assert_eq!(loaded, Some(failing));

    let failed_diags = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence failed receipt: {err}"));
    assert_eq!(rule_ids(&failed_diags), vec!["RMD-EVD-001"]);
}

#[test]
fn stale_tree_hash_after_code_edit_emits_rmd_evd_002() {
    let dir = make_tempdir();
    write_file(dir.path(), "src/app.ts", "export const x = 1;\n");
    let cfg = test_config();
    let initial_hash = tree_hash(dir.path(), &cfg);
    let receipt = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash: initial_hash.clone(),
        generated_at_epoch_s: 1_700_000_000,
        scopes: vec![scope_entry("ts", ".", 4, 0, 0, 0, &initial_hash)],
    };
    write_receipt(dir.path(), &cfg, &receipt).unwrap_or_else(|err| panic!("write_receipt: {err}"));

    let diff = diff_with(dir.path(), vec![modified("src/app.ts")]);
    let scopes = vec![("ts".to_owned(), ".".to_owned())];
    let with_tests = HashSet::from([("ts".to_owned(), ".".to_owned())]);

    let fresh = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence fresh: {err}"));
    assert!(
        fresh.is_empty(),
        "expected fresh receipt to pass: {fresh:?}"
    );

    write_file(dir.path(), "README.md", "docs update\n");
    let still_fresh = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence after doc edit: {err}"));
    assert!(still_fresh.is_empty(), "doc edit must not stale receipt");

    write_file(dir.path(), "src/app.ts", "export const x = 2;\n");
    let stale = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence stale: {err}"));
    assert_eq!(rule_ids(&stale), vec!["RMD-EVD-002"]);
}

#[test]
fn zero_passed_in_tested_scope_or_excess_skipped_emits_rmd_evd_003_while_zero_test_bin_pkg_passes()
{
    let dir = make_tempdir();
    write_file(dir.path(), "crates/lib/src/lib.rs", "pub fn a() {}\n");
    write_file(dir.path(), "crates/bin/src/main.rs", "fn main() {}\n");
    let mut cfg = test_config();
    let hash = tree_hash(dir.path(), &cfg);
    let diff = diff_with(
        dir.path(),
        vec![
            modified("crates/lib/src/lib.rs"),
            modified("crates/bin/src/main.rs"),
        ],
    );
    let scopes = vec![
        ("rust".to_owned(), "crates/lib".to_owned()),
        ("rust".to_owned(), "crates/bin".to_owned()),
    ];
    let with_tests = HashSet::from([("rust".to_owned(), "crates/lib".to_owned())]);

    let zero_in_tested = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash: hash.clone(),
        generated_at_epoch_s: 1_700_000_000,
        scopes: vec![
            scope_entry("rust", "crates/lib", 0, 0, 0, 0, &hash),
            scope_entry("rust", "crates/bin", 0, 0, 0, 0, &hash),
        ],
    };
    write_receipt(dir.path(), &cfg, &zero_in_tested)
        .unwrap_or_else(|err| panic!("write_receipt zero: {err}"));
    let zero_diags = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence zero: {err}"));
    assert_eq!(rule_ids(&zero_diags), vec!["RMD-EVD-003"]);
    assert_eq!(zero_diags[0].file, "crates/lib");

    let zero_bin_only = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash: hash.clone(),
        generated_at_epoch_s: 1_700_000_001,
        scopes: vec![
            scope_entry("rust", "crates/lib", 5, 0, 0, 0, &hash),
            scope_entry("rust", "crates/bin", 0, 0, 0, 0, &hash),
        ],
    };
    write_receipt(dir.path(), &cfg, &zero_bin_only)
        .unwrap_or_else(|err| panic!("write_receipt bin ok: {err}"));
    let ok_diags = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence bin ok: {err}"));
    assert!(
        ok_diags.is_empty(),
        "zero-test bin pkg must pass: {ok_diags:?}"
    );

    let excess_skipped = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash: hash.clone(),
        generated_at_epoch_s: 1_700_000_002,
        scopes: vec![
            scope_entry("rust", "crates/lib", 5, 0, 2, 0, &hash),
            scope_entry("rust", "crates/bin", 0, 0, 0, 0, &hash),
        ],
    };
    write_receipt(dir.path(), &cfg, &excess_skipped)
        .unwrap_or_else(|err| panic!("write_receipt skipped: {err}"));
    let skip_diags = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence skipped: {err}"));
    assert_eq!(rule_ids(&skip_diags), vec!["RMD-EVD-003"]);

    cfg.ratchet.skipped_tests.insert("crates/lib".to_owned(), 2);
    let ratcheted_ok = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence ratcheted: {err}"));
    assert!(ratcheted_ok.is_empty(), "scope ratchet must allow 2 skips");

    cfg.ratchet.skipped_tests.clear();
    cfg.ratchet
        .skipped_tests
        .insert("crates/lib/src/a.rs".to_owned(), 1);
    cfg.ratchet
        .skipped_tests
        .insert("crates/lib/src/b.rs".to_owned(), 1);
    let file_key_ok = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence file ratchet: {err}"));
    assert!(
        file_key_ok.is_empty(),
        "matching file key ratchets sum to 2"
    );

    cfg.ratchet.skipped_tests.clear();
    cfg.evidence.max_skipped_tests = 2;
    let global_limit_ok = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence max_skipped: {err}"));
    assert!(global_limit_ok.is_empty());
}

#[test]
fn scope_mismatch_emits_rmd_evd_004() {
    let dir = make_tempdir();
    write_file(
        dir.path(),
        "packages/a/src/index.ts",
        "export const a = 1;\n",
    );
    write_file(
        dir.path(),
        "packages/b/src/index.ts",
        "export const b = 2;\n",
    );
    let cfg = test_config();
    let hash = tree_hash(dir.path(), &cfg);
    let receipt = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash: hash.clone(),
        generated_at_epoch_s: 1_700_000_000,
        scopes: vec![scope_entry("ts", "packages/b", 3, 0, 0, 0, &hash)],
    };
    write_receipt(dir.path(), &cfg, &receipt).unwrap_or_else(|err| panic!("write_receipt: {err}"));

    let diff = diff_with(dir.path(), vec![modified("packages/a/src/index.ts")]);
    let changed_scopes = vec![("ts".to_owned(), "packages/a".to_owned())];
    let with_tests = HashSet::from([("ts".to_owned(), "packages/a".to_owned())]);

    let diags = verify_evidence(dir.path(), &cfg, &diff, &changed_scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence mismatch: {err}"));
    assert_eq!(rule_ids(&diags), vec!["RMD-EVD-004"]);
    assert_eq!(diags[0].file, "packages/a");

    let repo_wide = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash: hash.clone(),
        generated_at_epoch_s: 1_700_000_001,
        scopes: vec![scope_entry("ts", ".", 6, 0, 0, 0, &hash)],
    };
    write_receipt(dir.path(), &cfg, &repo_wide)
        .unwrap_or_else(|err| panic!("write_receipt repo_wide: {err}"));
    let covered = verify_evidence(dir.path(), &cfg, &diff, &changed_scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence repo_wide: {err}"));
    assert!(covered.is_empty(), "repo-wide scope `.` covers subpackage");
}

#[test]
fn skipped_ratchet_prefers_qualified_key_and_avoids_nested_double_counting() {
    let dir = make_tempdir();
    write_file(dir.path(), "crates/lib/src/a.rs", "pub fn a() {}\n");
    let mut cfg = test_config();
    let hash = tree_hash(dir.path(), &cfg);
    let diff = diff_with(dir.path(), vec![modified("crates/lib/src/a.rs")]);
    let scopes = vec![("rust".to_owned(), "crates/lib".to_owned())];
    let with_tests = HashSet::from([("rust".to_owned(), "crates/lib".to_owned())]);

    let receipt_two_skipped = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash: hash.clone(),
        generated_at_epoch_s: 1_700_000_000,
        scopes: vec![scope_entry("rust", "crates/lib", 5, 0, 2, 0, &hash)],
    };
    write_receipt(dir.path(), &cfg, &receipt_two_skipped)
        .unwrap_or_else(|err| panic!("write_receipt: {err}"));

    // Qualified key lower than unqualified key must win (1 < 2 -> RMD-EVD-003).
    cfg.ratchet.skipped_tests.insert("crates/lib".to_owned(), 3);
    cfg.ratchet
        .skipped_tests
        .insert("rust:crates/lib".to_owned(), 1);
    cfg.ratchet
        .skipped_tests
        .insert("ts:crates/lib".to_owned(), 5);
    let qualified_lower = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence qualified lower: {err}"));
    assert_eq!(rule_ids(&qualified_lower), vec!["RMD-EVD-003"]);

    // Qualified key higher than unqualified key must win (2 >= 2 -> pass).
    cfg.ratchet.skipped_tests.insert("crates/lib".to_owned(), 0);
    cfg.ratchet
        .skipped_tests
        .insert("rust:crates/lib".to_owned(), 2);
    let qualified_higher = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence qualified higher: {err}"));
    assert!(qualified_higher.is_empty());

    // Other-language qualified key must be ignored so unqualified key applies (1 < 2 -> RMD-EVD-003).
    cfg.ratchet.skipped_tests.clear();
    cfg.ratchet.skipped_tests.insert("crates/lib".to_owned(), 1);
    cfg.ratchet
        .skipped_tests
        .insert("ts:crates/lib".to_owned(), 5);
    let other_lang_ignored = verify_evidence(dir.path(), &cfg, &diff, &scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence other lang: {err}"));
    assert_eq!(rule_ids(&other_lang_ignored), vec!["RMD-EVD-003"]);

    // For repo-wide scope `.`, nested child keys must not double-count (`crates/lib`: 2 + `crates/lib/src/a.rs`: 1 => 2, not 3).
    let root_receipt_three = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash: hash.clone(),
        generated_at_epoch_s: 1_700_000_001,
        scopes: vec![scope_entry("rust", ".", 5, 0, 3, 0, &hash)],
    };
    write_receipt(dir.path(), &cfg, &root_receipt_three)
        .unwrap_or_else(|err| panic!("write_receipt root: {err}"));
    cfg.ratchet.skipped_tests.clear();
    cfg.ratchet.skipped_tests.insert("crates/lib".to_owned(), 2);
    cfg.ratchet
        .skipped_tests
        .insert("crates/lib/src/a.rs".to_owned(), 1);
    cfg.ratchet
        .skipped_tests
        .insert("ts:packages/other".to_owned(), 5);
    let root_scopes = vec![("rust".to_owned(), ".".to_owned())];
    let root_three = verify_evidence(dir.path(), &cfg, &diff, &root_scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence root three: {err}"));
    assert_eq!(rule_ids(&root_three), vec!["RMD-EVD-003"]);

    let root_receipt_two = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash: hash,
        generated_at_epoch_s: 1_700_000_002,
        scopes: vec![scope_entry("rust", ".", 5, 0, 2, 0, "h")],
    };
    write_receipt(dir.path(), &cfg, &root_receipt_two)
        .unwrap_or_else(|err| panic!("write_receipt root two: {err}"));
    let root_two = verify_evidence(dir.path(), &cfg, &diff, &root_scopes, &with_tests)
        .unwrap_or_else(|err| panic!("verify_evidence root two: {err}"));
    assert!(root_two.is_empty());
}
