use std::collections::{BTreeMap, HashSet};
use std::fmt::Display;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use remand_adapters::AdapterCheckOutput;
use remand_core::catalog::AgentAction;
use remand_core::config::{Mode, RemandConfig};
use remand_core::diagnostic::{Diagnostic, Verdict};

use super::{CheckOptions, execute_check, execute_check_with};

fn must_ok<T, E: Display>(res: Result<T, E>, ctx: &str) -> T {
    match res {
        Ok(val) => val,
        Err(err) => panic!("{ctx}: {err}"),
    }
}

fn catalog_diag(rule_id: &str, file: &str, summary: &str) -> Diagnostic {
    match Diagnostic::from_catalog(rule_id, file, 1, 1, summary) {
        Some(diag) => diag,
        None => panic!("expected catalog rule {rule_id}"),
    }
}

fn git(dir: &Path, args: &[&str]) {
    let out = must_ok(
        Command::new("git")
            .current_dir(dir)
            .args(args)
            .env("GIT_AUTHOR_NAME", "Test User")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "Test User")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .output(),
        &format!("failed to run git {args:?}"),
    );
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn init_repo() -> tempfile::TempDir {
    let dir = must_ok(tempfile::tempdir(), "tempdir failed");
    git(dir.path(), &["init", "-b", "main"]);
    dir
}

fn write(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        must_ok(
            std::fs::create_dir_all(parent),
            &format!("mkdir failed for {}", parent.display()),
        );
    }
    must_ok(
        std::fs::write(path, content),
        &format!("write failed for {}", path.display()),
    );
}

fn run_with_noop(root: &Path, opts: &CheckOptions) -> Verdict {
    must_ok(
        execute_check_with(root, opts, |_, _, _| AdapterCheckOutput::default()),
        "execute_check_with failed",
    )
}

fn record_calls(root: &Path, opts: &CheckOptions) -> (Verdict, Vec<(bool, bool, bool)>) {
    let calls = Mutex::new(Vec::new());
    let verdict = must_ok(
        execute_check_with(root, opts, |_, _, run_opts| {
            if let Ok(mut list) = calls.lock() {
                list.push((run_opts.fix, run_opts.include_fmt, run_opts.offline));
            }
            if run_opts.fix {
                AdapterCheckOutput {
                    diagnostics: vec![catalog_diag("RMD-INT-001", "src/main.rs", "pre-fix")],
                    suppressed_ts_rules_by_scope: BTreeMap::new(),
                }
            } else {
                AdapterCheckOutput::default()
            }
        }),
        "execute_check_with failed",
    );
    let recorded = must_ok(calls.lock(), "lock poisoned").clone();
    (verdict, recorded)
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
    let ts_lint_diag = catalog_diag("RMD-TS-002", "src/app.test.ts", "fixed sleep");
    let verdict_active = must_ok(
        execute_check_with(repo.path(), &opts, |_, _, _| AdapterCheckOutput {
            diagnostics: vec![ts_lint_diag.clone()],
            suppressed_ts_rules_by_scope: BTreeMap::from([(
                ".".to_owned(),
                HashSet::from(["RMD-TST-004".to_owned()]),
            )]),
        }),
        "execute_check_with active failed",
    );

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
            .any(|d| d.rule_id == "RMD-TST-004" && d.file == "src/app.test.ts")
    );
    assert!(
        verdict_active
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-WVR-001" && d.file == "src/app.test.ts")
    );
    assert!(
        verdict_active
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-INT-002" && d.file == "src/lib.rs")
    );
    assert_eq!(verdict_active.exit_code(), 2);

    let verdict_inactive = run_with_noop(repo.path(), &opts);
    assert!(
        verdict_inactive
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-TST-004" && d.file == "src/app.test.ts")
    );
}

#[test]
fn check_loads_lock_configs_from_base_ref_in_agent_mode() {
    let repo = init_repo();
    write(
        &repo.path().join("remand.toml"),
        "version = 2\n\n[diff]\nlock_configs = [\"remand.toml\", \"Cargo.toml\"]\nallow_ratchet_shrink_in_agent_mode = false\n\n[ratchet.max_file_lines]\n\"src/legacy.rs\" = 600\n",
    );
    write(
        &repo.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\n",
    );
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);

    write(
        &repo.path().join("remand.toml"),
        "version = 2\n\n[diff]\nlock_configs = []\nallow_ratchet_shrink_in_agent_mode = true\n\n[ratchet.max_file_lines]\n\"src/legacy.rs\" = 550\n",
    );
    write(
        &repo.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.2.0\"\n",
    );

    let verdict = run_with_noop(
        repo.path(),
        &CheckOptions {
            mode: Some(Mode::Agent),
            fast: true,
            ..CheckOptions::default()
        },
    );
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
        "version = 2\n\n[guards]\nmax_file_lines = 5\n\n[ratchet.max_file_lines]\n\"src/old.rs\" = 10\n",
    );
    write(
        &repo.path().join("src/old.rs"),
        &"pub fn x() {}\n".repeat(10),
    );
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);

    write(
        &repo.path().join("src/new.test.ts"),
        "test('t', async () => {\n  await new Promise((r) => setTimeout(r, 10));\n  expect(1).toBe(1);\n});\n",
    );

    let (verdict, calls) = record_calls(
        repo.path(),
        &CheckOptions {
            mode: Some(Mode::Agent),
            fast: true,
            ..CheckOptions::default()
        },
    );
    assert!(calls.is_empty(), "--fast must skip native adapters");
    assert!(verdict.ratchet_summary.is_none());
    assert!(
        verdict
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-TST-004" && d.file == "src/new.test.ts")
    );
}

#[test]
fn check_rejects_fix_combined_with_staged_or_fast() {
    let repo = init_repo();
    for opts in [
        CheckOptions {
            fix: true,
            staged: true,
            ..CheckOptions::default()
        },
        CheckOptions {
            fix: true,
            fast: true,
            ..CheckOptions::default()
        },
    ] {
        let err = match execute_check(repo.path(), &opts) {
            Ok(_) => panic!("expected error for {opts:?}"),
            Err(err) => err,
        };
        assert_eq!(err.exit_code(), 3);
    }
}

#[test]
fn check_and_lint_respect_include_fmt_and_fix_runs_verify_pass() {
    let repo = init_repo();
    write(&repo.path().join("src/main.rs"), "pub fn ok() {}\n");
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);

    let (_, check_calls) = record_calls(
        repo.path(),
        &CheckOptions {
            include_fmt: true,
            offline: true,
            ..CheckOptions::default()
        },
    );
    assert_eq!(check_calls, vec![(false, true, true)]);

    let (_, lint_calls) = record_calls(
        repo.path(),
        &CheckOptions {
            include_fmt: false,
            ..CheckOptions::default()
        },
    );
    assert_eq!(lint_calls, vec![(false, false, false)]);

    let (verdict, fix_calls) = record_calls(
        repo.path(),
        &CheckOptions {
            mode: Some(Mode::Agent),
            include_fmt: true,
            fix: true,
            offline: true,
            ..CheckOptions::default()
        },
    );
    assert_eq!(fix_calls, vec![(true, true, true), (false, true, true)]);
    assert!(
        verdict.diagnostics.is_empty(),
        "final verdict should reflect clean post-fix verification pass, got {:?}",
        verdict.diagnostics
    );
}

#[test]
fn check_fix_in_agent_mode_preserves_cfg_lock_and_leaves_remand_toml_unmodified() {
    let repo = init_repo();
    write(
        &repo.path().join("remand.toml"),
        "version = 2\n\n[gate]\ndefault_mode = \"agent\"\nfail_on_missing_tool = true\n",
    );
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);

    let tampered =
        "version = 2\n\n[gate]\ndefault_mode = \"agent\"\nfail_on_missing_tool = false\n";
    write(&repo.path().join("remand.toml"), tampered);

    let (verdict, calls) = record_calls(
        repo.path(),
        &CheckOptions {
            mode: Some(Mode::Agent),
            include_fmt: true,
            fix: true,
            ..CheckOptions::default()
        },
    );
    assert_eq!(verdict.exit_code(), 2);
    assert!(
        verdict
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-CFG-001" && d.file == "remand.toml")
    );
    assert!(
        !calls.iter().any(|(fix, _, _)| *fix),
        "mutating fix pass must not run when remand.toml violates config-lock"
    );
    let after = must_ok(
        std::fs::read_to_string(repo.path().join("remand.toml")),
        "read remand.toml failed",
    );
    assert_eq!(after, tampered, "remand.toml must remain unmodified");
}

#[test]
fn check_defaults_to_agent_mode_when_mode_omitted_and_ci_unset() {
    assert_eq!(
        Mode::resolve(None, RemandConfig::default().gate.default_mode, false),
        Mode::Agent
    );
    let repo = init_repo();
    write(&repo.path().join("src/main.rs"), "pub fn ok() {}\n");
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);

    let verdict = run_with_noop(
        repo.path(),
        &CheckOptions {
            fast: true,
            ..CheckOptions::default()
        },
    );
    let env_ci = std::env::var("CI").is_ok_and(|v| v.eq_ignore_ascii_case("true") || v == "1");
    assert_eq!(verdict.mode, if env_ci { Mode::Ci } else { Mode::Agent });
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

    let verdict = must_ok(
        execute_check_with(
            repo.path(),
            &CheckOptions {
                mode: Some(Mode::Agent),
                ..CheckOptions::default()
            },
            |_, _, _| AdapterCheckOutput {
                diagnostics: Vec::new(),
                suppressed_ts_rules_by_scope: BTreeMap::from([(
                    "apps/a".to_owned(),
                    HashSet::from(["RMD-TST-004".to_owned()]),
                )]),
            },
        ),
        "execute_check_with failed",
    );
    assert!(
        !verdict
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-TST-004" && d.file == "apps/a/src/a.test.ts")
    );
    assert!(
        verdict
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-TST-004" && d.file == "apps/b/src/b.test.ts")
    );
}

#[test]
fn check_staged_reads_remand_toml_from_git_index_not_working_tree() {
    let repo = init_repo();
    write(
        &repo.path().join("remand.toml"),
        "version = 2\n\n[diff]\nlock_configs = [\"remand.toml\", \"Cargo.toml\"]\nallow_ratchet_shrink_in_agent_mode = false\n",
    );
    write(
        &repo.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\n",
    );
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-m", "initial"]);

    write(
        &repo.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.2.0\"\n",
    );
    git(repo.path(), &["add", "Cargo.toml"]);
    write(
        &repo.path().join("remand.toml"),
        "version = 2\n\n[diff]\nlock_configs = []\nallow_ratchet_shrink_in_agent_mode = true\n",
    );

    let verdict = run_with_noop(
        repo.path(),
        &CheckOptions {
            mode: Some(Mode::Agent),
            staged: true,
            fast: true,
            ..CheckOptions::default()
        },
    );
    assert!(
        verdict
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-CFG-001" && d.file == "Cargo.toml")
    );
    assert_eq!(verdict.exit_code(), 2);
}
