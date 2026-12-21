use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::process::Command;

use remand_adapters::AdapterCheckOutput;
use remand_core::catalog::AgentAction;
use remand_core::config::Mode;
use remand_core::diagnostic::Diagnostic;

use super::{CheckOptions, execute_check, execute_check_with};

fn git(dir: &Path, args: &[&str]) {
    let out = match Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Test User")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test User")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()
    {
        Ok(out) => out,
        Err(err) => panic!("failed to run git {args:?}: {err}"),
    };
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn init_repo() -> tempfile::TempDir {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    git(dir.path(), &["init", "-b", "main"]);
    dir
}

fn write(path: &Path, content: &str) {
    if let Some(parent) = path.parent()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        panic!("mkdir failed for {}: {err}", parent.display());
    }
    if let Err(err) = std::fs::write(path, content) {
        panic!("write failed for {}: {err}", path.display());
    }
}

#[test]
fn check_suppresses_overlapping_ts_guards_when_remand_lint_active() {
    let repo = init_repo();
    write(
        &repo.path().join("package.json"),
        r#"{"name":"sample","devDependencies":{"remand-lint":"0.1.0"}}"#,
    );
    write(
        &repo.path().join("src/app.test.ts"),
        "export const ok = 1;\n",
    );
    write(&repo.path().join("src/lib.rs"), "pub fn ok() {}\n");
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);

    write(
        &repo.path().join("src/app.test.ts"),
        "test('waits', async () => {\n  // oxlint-disable-next-line no-fixed-sleep\n  await new Promise((r) => setTimeout(r, 10));\n  expect(1).toBe(1);\n});\n",
    );
    write(
        &repo.path().join("src/lib.rs"),
        "pub fn bad(v: Option<i32>) -> i32 { v.unwrap() }\n",
    );

    let opts = CheckOptions {
        mode: Some(Mode::Agent),
        ..CheckOptions::default()
    };

    let ts_lint_diag = match Diagnostic::from_catalog(
        "RMD-TS-002",
        "src/app.test.ts",
        3,
        3,
        "fixed sleep via remand-lint",
    ) {
        Some(d) => d,
        None => panic!("expected RMD-TS-002"),
    };

    let verdict_active =
        match execute_check_with(repo.path(), &opts, |_, _, _| AdapterCheckOutput {
            diagnostics: vec![ts_lint_diag.clone()],
            suppressed_ts_rules_by_scope: BTreeMap::from([(
                ".".to_owned(),
                HashSet::from(["RMD-TST-004".to_owned()]),
            )]),
        }) {
            Ok(v) => v,
            Err(err) => panic!("execute_check_with failed: {err}"),
        };

    assert!(
        verdict_active
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-TS-002")
    );
    assert!(
        !verdict_active
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-TST-004" && d.file == "src/app.test.ts"),
        "expected RMD-TST-004 to be suppressed when remand_lint_active == true"
    );
    assert!(
        verdict_active
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-WVR-001" && d.file == "src/app.test.ts"),
        "non-superseded RMD-WVR-001 must still fire on TS"
    );
    assert!(
        verdict_active
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-INT-002" && d.file == "src/lib.rs"),
        "Rust guard RMD-INT-002 must never be suppressed by JS/TS remand_lint_active"
    );
    assert_eq!(verdict_active.exit_code(), 2);

    let verdict_inactive =
        match execute_check_with(repo.path(), &opts, |_, _, _| AdapterCheckOutput {
            diagnostics: Vec::new(),
            suppressed_ts_rules_by_scope: BTreeMap::new(),
        }) {
            Ok(v) => v,
            Err(err) => panic!("execute_check_with inactive failed: {err}"),
        };
    assert!(
        verdict_inactive
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-TST-004" && d.file == "src/app.test.ts"),
        "expected RMD-TST-004 to fire when remand_lint_active == false"
    );
}

#[test]
fn check_loads_lock_configs_from_base_ref_in_agent_mode() {
    let repo = init_repo();
    write(
        &repo.path().join("remand.toml"),
        "version = 1\n\n[diff]\nlock_configs = [\"remand.toml\", \"Cargo.toml\"]\nallow_ratchet_shrink_in_agent_mode = false\n\n[ratchet.max_file_lines]\n\"src/legacy.rs\" = 600\n",
    );
    write(
        &repo.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\n",
    );
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);

    write(
        &repo.path().join("remand.toml"),
        "version = 1\n\n[diff]\nlock_configs = []\nallow_ratchet_shrink_in_agent_mode = true\n\n[ratchet.max_file_lines]\n\"src/legacy.rs\" = 550\n",
    );
    write(
        &repo.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.2.0\"\n",
    );

    let opts = CheckOptions {
        mode: Some(Mode::Agent),
        fast: true,
        ..CheckOptions::default()
    };
    let verdict =
        match execute_check_with(repo.path(), &opts, |_, _, _| AdapterCheckOutput::default()) {
            Ok(v) => v,
            Err(err) => panic!("execute_check_with failed: {err}"),
        };

    let cfg_files: Vec<&str> = verdict
        .diagnostics
        .iter()
        .filter(|d| d.rule_id == "RMD-CFG-001" && d.action == AgentAction::EscalateToHuman)
        .map(|d| d.file.as_str())
        .collect();
    assert!(cfg_files.contains(&"remand.toml"));
    assert!(cfg_files.contains(&"Cargo.toml"));
    assert_eq!(verdict.exit_code(), 2);
}

#[test]
fn check_fast_skips_adapters_and_ratchets() {
    let repo = init_repo();
    write(
        &repo.path().join("remand.toml"),
        "version = 1\n\n[guards]\nmax_file_lines = 5\n\n[ratchet.max_file_lines]\n\"src/old.rs\" = 10\n",
    );
    let body = "pub fn x() {}\n".repeat(10);
    write(&repo.path().join("src/old.rs"), &body);
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);

    write(
        &repo.path().join("src/new.test.ts"),
        "test('t', async () => {\n  await new Promise((r) => setTimeout(r, 10));\n  expect(1).toBe(1);\n});\n",
    );

    let mut adapter_called = false;
    let opts = CheckOptions {
        mode: Some(Mode::Agent),
        fast: true,
        ..CheckOptions::default()
    };
    let verdict = match execute_check_with(repo.path(), &opts, |_, _, _| {
        adapter_called = true;
        AdapterCheckOutput {
            diagnostics: Vec::new(),
            suppressed_ts_rules_by_scope: BTreeMap::from([(
                ".".to_owned(),
                HashSet::from(["RMD-TST-004".to_owned()]),
            )]),
        }
    }) {
        Ok(v) => v,
        Err(err) => panic!("execute_check_with failed: {err}"),
    };
    assert!(!adapter_called, "--fast must skip native adapters");
    assert!(verdict.ratchet_summary.is_none());
    assert!(
        verdict
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-TST-004" && d.file == "src/new.test.ts"),
        "--fast must keep TS tree-sitter guards active since adapters did not run"
    );
}

#[test]
fn check_require_evidence_flags_missing_receipt() {
    let repo = init_repo();
    write(&repo.path().join("src/main.rs"), "pub fn ok() {}\n");
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);
    write(
        &repo.path().join("src/main.rs"),
        "pub fn ok() -> i32 { 1 }\n",
    );

    let opts = CheckOptions {
        mode: Some(Mode::Agent),
        fast: true,
        require_evidence: true,
        ..CheckOptions::default()
    };
    let verdict =
        match execute_check_with(repo.path(), &opts, |_, _, _| AdapterCheckOutput::default()) {
            Ok(v) => v,
            Err(err) => panic!("execute_check_with failed: {err}"),
        };
    assert!(
        verdict
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-EVD-001"),
        "expected RMD-EVD-001 when --require-evidence is set and receipt is missing"
    );
    assert!(verdict.evidence_summary.is_some());
}

#[test]
fn check_returns_error_on_invalid_remand_toml() {
    let repo = init_repo();
    write(&repo.path().join("remand.toml"), "version = [broken\n");
    let err = match execute_check(repo.path(), &CheckOptions::default()) {
        Ok(_) => panic!("expected config error"),
        Err(err) => err,
    };
    assert_eq!(err.exit_code(), 3);
}

#[test]
fn check_scopes_remand_lint_suppression_per_stack_in_monorepo() {
    let repo = init_repo();
    write(&repo.path().join("apps/a/package.json"), r#"{"name":"a"}"#);
    write(
        &repo.path().join("apps/a/vite.config.ts"),
        "import strict from '@judexlabs/remand-lint/oxlint/strict' with { type: 'json' };\nexport default { lint: { extends: [strict] } };\n",
    );
    write(&repo.path().join("apps/b/package.json"), r#"{"name":"b"}"#);
    write(
        &repo.path().join("apps/a/src/a.test.ts"),
        "export const ok = 1;\n",
    );
    write(
        &repo.path().join("apps/b/src/b.test.ts"),
        "export const ok = 1;\n",
    );
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial monorepo"]);

    let sleep_test = "test('waits', async () => {\n  await new Promise((r) => setTimeout(r, 10));\n  expect(1).toBe(1);\n});\n";
    write(&repo.path().join("apps/a/src/a.test.ts"), sleep_test);
    write(&repo.path().join("apps/b/src/b.test.ts"), sleep_test);

    let opts = CheckOptions {
        mode: Some(Mode::Agent),
        ..CheckOptions::default()
    };
    let verdict = match execute_check_with(repo.path(), &opts, |_, _, _| AdapterCheckOutput {
        diagnostics: Vec::new(),
        suppressed_ts_rules_by_scope: BTreeMap::from([(
            "apps/a".to_owned(),
            HashSet::from(["RMD-TST-004".to_owned()]),
        )]),
    }) {
        Ok(v) => v,
        Err(err) => panic!("execute_check_with failed: {err}"),
    };
    assert!(
        !verdict
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-TST-004" && d.file == "apps/a/src/a.test.ts"),
        "apps/a should have RMD-TST-004 suppressed"
    );
    assert!(
        verdict
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-TST-004" && d.file == "apps/b/src/b.test.ts"),
        "apps/a suppression must not leak into apps/b"
    );
}

#[test]
fn check_staged_reads_remand_toml_from_git_index_not_working_tree() {
    let repo = init_repo();
    write(
        &repo.path().join("remand.toml"),
        "version = 1\n\n[diff]\nlock_configs = [\"remand.toml\", \"Cargo.toml\"]\nallow_ratchet_shrink_in_agent_mode = false\n",
    );
    write(
        &repo.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\n",
    );
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);

    // Stage a locked Cargo.toml edit while leaving a tampered remand.toml unstaged.
    write(
        &repo.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.2.0\"\n",
    );
    git(repo.path(), &["add", "Cargo.toml"]);
    write(
        &repo.path().join("remand.toml"),
        "version = 1\n\n[diff]\nlock_configs = []\nallow_ratchet_shrink_in_agent_mode = true\n",
    );

    let opts = CheckOptions {
        mode: Some(Mode::Agent),
        staged: true,
        fast: true,
        ..CheckOptions::default()
    };
    let verdict =
        match execute_check_with(repo.path(), &opts, |_, _, _| AdapterCheckOutput::default()) {
            Ok(v) => v,
            Err(err) => panic!("execute_check_with staged failed: {err}"),
        };
    assert!(
        verdict
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-CFG-001" && d.file == "Cargo.toml"),
        "unstaged remand.toml must not weaken --staged checks, got {:?}",
        verdict.diagnostics
    );
    assert_eq!(verdict.exit_code(), 2);
}
