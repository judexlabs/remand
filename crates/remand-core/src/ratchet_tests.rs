use std::fs;

use super::*;
use crate::catalog::AgentAction;
use crate::config::{CONFIG_FILE_NAME, Mode, parse_config};
use crate::diff::{ChangedFile, DiffSnapshot, FileChangeKind};
use crate::governance::check_config_lock;

fn write_lines(root: &Path, rel: &str, count: usize) {
    let full = root.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|err| panic!("mkdir {parent:?}: {err}"));
    }
    let body = "const x = 1;\n".repeat(count);
    fs::write(&full, body).unwrap_or_else(|err| panic!("write {full:?}: {err}"));
}

#[test]
fn ratchet_emits_rmd_rat_001_on_growth_and_rmd_rat_002_lower_ratchet_on_shrink() {
    let dir = tempfile::tempdir().unwrap_or_else(|err| panic!("tempdir: {err}"));
    write_lines(dir.path(), "src/legacy.ts", 540);
    write_lines(dir.path(), "src/grown.ts", 605);

    let initial_toml = r#"
version = 2

[ratchet.max_file_lines]
"src/legacy.ts" = 600
"src/grown.ts" = 600
"src/cleaned.ts" = 530

[ratchet.ts_any]
"src/types.ts" = 3
"#;
    let cfg = parse_config(initial_toml, Path::new(CONFIG_FILE_NAME))
        .unwrap_or_else(|err| panic!("parse_config: {err}"));

    let mut extra = BTreeMap::new();
    extra.insert(
        "ts_any".to_owned(),
        BTreeMap::from([("src/types.ts".to_owned(), 1)]),
    );

    let report = evaluate_entropy_and_ratchets(dir.path(), &cfg, &extra)
        .unwrap_or_else(|err| panic!("evaluate: {err}"));

    let grown = report
        .diagnostics
        .iter()
        .find(|d| d.file == "src/grown.ts")
        .unwrap_or_else(|| panic!("expected diagnostic for src/grown.ts"));
    assert_eq!(grown.rule_id, "RMD-RAT-001");
    assert_eq!(grown.action, AgentAction::Fix);

    let shrunk = report
        .diagnostics
        .iter()
        .find(|d| d.file == "src/legacy.ts")
        .unwrap_or_else(|| panic!("expected diagnostic for src/legacy.ts"));
    assert_eq!(shrunk.rule_id, "RMD-RAT-002");
    assert_eq!(shrunk.action, AgentAction::LowerRatchet);

    let cleaned = report
        .diagnostics
        .iter()
        .find(|d| d.file == "src/cleaned.ts")
        .unwrap_or_else(|| panic!("expected diagnostic for deleted src/cleaned.ts"));
    assert_eq!(cleaned.rule_id, "RMD-RAT-002");
    assert_eq!(cleaned.action, AgentAction::LowerRatchet);

    let any_diag = report
        .diagnostics
        .iter()
        .find(|d| d.file == "src/types.ts")
        .unwrap_or_else(|| panic!("expected diagnostic for src/types.ts"));
    assert_eq!(any_diag.rule_id, "RMD-RAT-002");

    let (synced_toml, lowered) =
        sync_ratchet_downward(initial_toml, &report).unwrap_or_else(|err| panic!("sync: {err}"));
    assert_eq!(lowered, 3);
    let synced_cfg = parse_config(&synced_toml, Path::new(CONFIG_FILE_NAME))
        .unwrap_or_else(|err| panic!("reparse synced: {err}"));
    assert_eq!(
        synced_cfg.ratchet.max_file_lines.get("src/legacy.ts"),
        Some(&540)
    );
    assert_eq!(
        synced_cfg.ratchet.max_file_lines.get("src/grown.ts"),
        Some(&600)
    );
    assert!(
        !synced_cfg
            .ratchet
            .max_file_lines
            .contains_key("src/cleaned.ts")
    );
    assert_eq!(synced_cfg.ratchet.ts_any.get("src/types.ts"), Some(&1));

    let diff = DiffSnapshot {
        repo_root: dir.path().to_path_buf(),
        base_ref: Some("HEAD".to_owned()),
        has_head: true,
        files: vec![ChangedFile {
            path: CONFIG_FILE_NAME.to_owned(),
            kind: FileChangeKind::Modified,
            added_lines: Default::default(),
            removed_lines: Default::default(),
            base_content: Some(initial_toml.to_owned()),
            current_content: Some(synced_toml.clone()),
        }],
    };
    assert!(check_config_lock(&cfg, Mode::Agent, &diff).is_empty());

    write_lines(dir.path(), "src/grown.ts", 600);
    let recheck = evaluate_entropy_and_ratchets(dir.path(), &synced_cfg, &extra)
        .unwrap_or_else(|err| panic!("recheck: {err}"));
    assert!(
        recheck.diagnostics.is_empty(),
        "expected zero diagnostics after sync, got {:?}",
        recheck.diagnostics
    );

    let (resynced, lowered_again) =
        sync_ratchet_downward(&synced_toml, &recheck).unwrap_or_else(|err| panic!("resync: {err}"));
    assert_eq!(lowered_again, 0);
    assert_eq!(resynced, synced_toml);
}

#[test]
fn entropy_counts_source_lines_and_dir_files_excluding_tests_and_gitignored() {
    let dir = tempfile::tempdir().unwrap_or_else(|err| panic!("tempdir: {err}"));
    fs::write(dir.path().join(".gitignore"), "generated_dir/\n")
        .unwrap_or_else(|err| panic!("write .gitignore: {err}"));

    write_lines(dir.path(), "src/a.ts", 12);
    write_lines(dir.path(), "src/b.rs", 510);
    write_lines(dir.path(), "src/c.py", 8);
    write_lines(dir.path(), "src/d.go", 9);

    write_lines(dir.path(), "src/a.test.ts", 600);
    write_lines(dir.path(), "src/a.spec.js", 600);
    write_lines(dir.path(), "src/d_test.go", 600);
    write_lines(dir.path(), "src/test_c.py", 600);
    write_lines(dir.path(), "src/c_test.py", 600);
    write_lines(dir.path(), "tests/integration.rs", 600);
    write_lines(dir.path(), "crates/app/tests/smoke.rs", 600);

    fs::write(
        dir.path().join("src/schema.gen.ts"),
        "// Code generated by tool. DO NOT EDIT.\n".to_owned()
            + &"export const a = 1;\n".repeat(600),
    )
    .unwrap_or_else(|err| panic!("write generated file: {err}"));
    fs::write(
        dir.path().join("src/proto.ts"),
        "// @generated\n".to_owned() + &"export const b = 1;\n".repeat(600),
    )
    .unwrap_or_else(|err| panic!("write @generated file: {err}"));
    write_lines(dir.path(), "generated_dir/big.ts", 600);
    write_lines(dir.path(), "fixtures/sample.ts", 600);
    fs::write(dir.path().join("src/notes.md"), "hello\n".repeat(700))
        .unwrap_or_else(|err| panic!("write notes.md: {err}"));

    let mut cfg = RemandConfig::default();
    cfg.guards.max_files_per_dir = 3;

    let report = evaluate_entropy_and_ratchets(dir.path(), &cfg, &BTreeMap::new())
        .unwrap_or_else(|err| panic!("evaluate: {err}"));

    let line_metrics: BTreeMap<&str, usize> = report
        .metrics
        .iter()
        .filter(|m| m.table == "max_file_lines")
        .map(|m| (m.key.as_str(), m.current))
        .collect();
    assert_eq!(
        line_metrics,
        BTreeMap::from([
            ("src/a.ts", 12),
            ("src/b.rs", 510),
            ("src/c.py", 8),
            ("src/d.go", 9),
        ])
    );

    let dir_metrics: BTreeMap<&str, usize> = report
        .metrics
        .iter()
        .filter(|m| m.table == "max_files_per_dir")
        .map(|m| (m.key.as_str(), m.current))
        .collect();
    assert_eq!(dir_metrics, BTreeMap::from([("src", 4)]));

    let ent_001: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.rule_id == "RMD-ENT-001")
        .collect();
    assert_eq!(ent_001.len(), 1);
    assert_eq!(ent_001[0].file, "src/b.rs");

    let ent_002: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.rule_id == "RMD-ENT-002")
        .collect();
    assert_eq!(ent_002.len(), 1);
    assert_eq!(ent_002[0].file, "src");

    let snapped = snapshot_ratchet_baselines("version = 2\n", &report)
        .unwrap_or_else(|err| panic!("snapshot: {err}"));
    let mut snapped_cfg = parse_config(&snapped, Path::new(CONFIG_FILE_NAME))
        .unwrap_or_else(|err| panic!("parse snapshot: {err}"));
    snapped_cfg.guards.max_files_per_dir = 3;
    assert_eq!(
        snapped_cfg.ratchet.max_file_lines.get("src/b.rs"),
        Some(&510)
    );
    assert_eq!(snapped_cfg.ratchet.max_files_per_dir.get("src"), Some(&4));
    assert!(!snapped_cfg.ratchet.max_file_lines.contains_key("src/a.ts"));

    let after_snap = evaluate_entropy_and_ratchets(dir.path(), &snapped_cfg, &BTreeMap::new())
        .unwrap_or_else(|err| panic!("re-eval snapshot: {err}"));
    assert!(after_snap.diagnostics.is_empty());
}

#[test]
fn entropy_includes_custom_language_extensions_only_when_opted_in() {
    let dir = tempfile::tempdir().unwrap_or_else(|err| panic!("tempdir: {err}"));
    write_lines(dir.path(), "db/schema.sql", 520);
    write_lines(dir.path(), "src/app.ts", 10);

    let without_entropy = r#"
version = 2

[languages.sql]
extensions = [".sql"]
entropy = false
"#;
    let cfg_off = parse_config(without_entropy, Path::new(CONFIG_FILE_NAME))
        .unwrap_or_else(|err| panic!("parse cfg_off: {err}"));
    let report_off = evaluate_entropy_and_ratchets(dir.path(), &cfg_off, &BTreeMap::new())
        .unwrap_or_else(|err| panic!("evaluate off: {err}"));
    assert!(
        !report_off.metrics.iter().any(|m| m.key == "db/schema.sql"),
        "expected db/schema.sql ignored when entropy = false"
    );

    let with_entropy = r#"
version = 2

[languages.sql]
extensions = [".sql"]
entropy = true
"#;
    let cfg_on = parse_config(with_entropy, Path::new(CONFIG_FILE_NAME))
        .unwrap_or_else(|err| panic!("parse cfg_on: {err}"));
    let report_on = evaluate_entropy_and_ratchets(dir.path(), &cfg_on, &BTreeMap::new())
        .unwrap_or_else(|err| panic!("evaluate on: {err}"));
    assert!(
        report_on
            .metrics
            .iter()
            .any(|m| m.table == "max_file_lines" && m.key == "db/schema.sql" && m.current == 520),
        "expected db/schema.sql measured when entropy = true"
    );
    assert!(
        report_on
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-ENT-001" && d.file == "db/schema.sql"),
        "expected RMD-ENT-001 for db/schema.sql when entropy = true"
    );
}

#[test]
fn unobserved_ratchet_tables_are_not_flagged_or_deleted_on_sync() {
    let dir = tempfile::tempdir().unwrap_or_else(|err| panic!("tempdir: {err}"));
    write_lines(dir.path(), "src/a.rs", 10);

    let initial_toml = r#"
version = 2

[ratchet.legacy_waivers]
"src/legacy.ts" = 2

[ratchet.rust_unwrap]
"src/lib.rs" = 3
"#;
    let cfg = parse_config(initial_toml, Path::new(CONFIG_FILE_NAME))
        .unwrap_or_else(|err| panic!("parse_config: {err}"));

    let report = evaluate_entropy_and_ratchets(dir.path(), &cfg, &BTreeMap::new())
        .unwrap_or_else(|err| panic!("evaluate: {err}"));
    assert!(
        report.diagnostics.is_empty(),
        "unobserved legacy_waivers/rust_unwrap must not emit diagnostics, got {:?}",
        report.diagnostics
    );
    assert!(
        !report
            .metrics
            .iter()
            .any(|m| m.table == "legacy_waivers" || m.table == "rust_unwrap")
    );

    let (synced_toml, lowered) =
        sync_ratchet_downward(initial_toml, &report).unwrap_or_else(|err| panic!("sync: {err}"));
    assert_eq!(lowered, 0);
    assert_eq!(synced_toml, initial_toml);

    let synced_cfg = parse_config(&synced_toml, Path::new(CONFIG_FILE_NAME))
        .unwrap_or_else(|err| panic!("reparse synced: {err}"));
    assert_eq!(
        synced_cfg.ratchet.legacy_waivers.get("src/legacy.ts"),
        Some(&2)
    );
    assert_eq!(synced_cfg.ratchet.rust_unwrap.get("src/lib.rs"), Some(&3));

    let mut observed = BTreeMap::new();
    observed.insert(
        "legacy_waivers".to_owned(),
        BTreeMap::from([("src/legacy.ts".to_owned(), 1)]),
    );
    observed.insert(
        "rust_unwrap".to_owned(),
        BTreeMap::from([("src/lib.rs".to_owned(), 1)]),
    );
    let observed_report = evaluate_entropy_and_ratchets(dir.path(), &cfg, &observed)
        .unwrap_or_else(|err| panic!("evaluate observed: {err}"));
    let rat_002: Vec<_> = observed_report
        .diagnostics
        .iter()
        .filter(|d| d.rule_id == "RMD-RAT-002")
        .collect();
    assert_eq!(rat_002.len(), 2);
}
