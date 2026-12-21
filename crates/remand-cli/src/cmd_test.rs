use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use remand_adapters::{AdapterError, DetectedStack, detect_stacks, run_adapters_test};
use remand_core::config::{OutputFormat, RemandConfig, load_config};
use remand_core::diagnostic::{Diagnostic, Verdict};
use remand_core::diff::compute_tree_hash;
use remand_core::evidence::{RECEIPT_SCHEMA_VERSION, ScopeReceipt, TestReceipt, write_receipt};
use remand_core::render::render_verdict;

use crate::runner::{CliError, EXIT_ESCALATE, EXIT_FAIL, EXIT_PASS, resolve_mode};

pub fn run_test(repo_root: &Path, extra_args: &[String]) -> Result<i32, CliError> {
    run_test_with(repo_root, extra_args, run_adapters_test)
}

pub(crate) fn run_test_with<F>(
    repo_root: &Path,
    extra_args: &[String],
    run_tests: F,
) -> Result<i32, CliError>
where
    F: FnOnce(
        &[DetectedStack],
        &RemandConfig,
        &[String],
    ) -> Result<Vec<ScopeReceipt>, AdapterError>,
{
    let config = load_config(repo_root)?;
    let stacks = detect_stacks(repo_root, &config);
    let test_stacks: Vec<_> = stacks.into_iter().filter(|s| s.has_tests).collect();
    if test_stacks.is_empty() {
        println!("PASS (no test suites detected)");
        return Ok(EXIT_PASS);
    }

    let pre_hash = compute_tree_hash(repo_root, &config.ignore.paths, true)?;
    let scopes = match run_tests(&test_stacks, &config, extra_args) {
        Ok(receipts) => receipts,
        Err(AdapterError::MissingTool {
            language,
            tool,
            detail,
        }) => {
            if let Some(diag) = Diagnostic::from_catalog(
                "RMD-ENV-001",
                ".",
                1,
                1,
                format!("{language} test runner `{tool}` missing: {detail}"),
            ) {
                let verdict = Verdict {
                    mode: resolve_mode(None, config.gate.default_mode),
                    elapsed_ms: 0,
                    tree_hash: pre_hash,
                    diagnostics: vec![diag],
                    ratchet_summary: None,
                    evidence_summary: None,
                };
                println!(
                    "{}",
                    render_verdict(
                        &verdict,
                        OutputFormat::Compact,
                        Some(config.gate.max_issues)
                    )
                );
                return Ok(EXIT_ESCALATE);
            }
            return Err(CliError::Message(format!(
                "{language} test runner `{tool}` missing: {detail}"
            )));
        }
        Err(err) => return Err(CliError::Adapter(err)),
    };

    // WHY: Refuse to record a receipt if tests mutated or raced with non-ignored workspace files.
    let post_hash = compute_tree_hash(repo_root, &config.ignore.paths, true)?;
    if pre_hash != post_hash {
        eprintln!(
            "FAIL: workspace changed during test run (pre={}, post={}); refusing to write receipt",
            short_hash(&pre_hash),
            short_hash(&post_hash)
        );
        return Ok(EXIT_FAIL);
    }

    let generated_at_epoch_s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let receipt = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash: pre_hash,
        generated_at_epoch_s,
        scopes,
    };
    let receipt_path = write_receipt(repo_root, &config, &receipt)?;

    let mut failed_any = false;
    for scope in &receipt.scopes {
        let status = if scope.exit_code == 0 && scope.failed == 0 {
            "PASS"
        } else {
            failed_any = true;
            "FAIL"
        };
        println!(
            "{status} [{}:{}] {} — passed={}, failed={}, skipped={}, exit={}",
            scope.language,
            scope.scope,
            scope.runner,
            scope.passed,
            scope.failed,
            scope.skipped,
            scope.exit_code
        );
    }
    println!(
        "Receipt written to {}",
        receipt_path
            .strip_prefix(repo_root)
            .unwrap_or(&receipt_path)
            .display()
    );

    Ok(if failed_any { EXIT_FAIL } else { EXIT_PASS })
}

fn short_hash(hash: &str) -> &str {
    let end = hash.char_indices().nth(12).map_or(hash.len(), |(i, _)| i);
    &hash[..end]
}

#[cfg(test)]
mod tests {
    use remand_core::evidence::load_receipt;

    use super::*;

    fn sample_scope() -> ScopeReceipt {
        ScopeReceipt {
            language: "rust".to_owned(),
            scope: ".".to_owned(),
            runner: "cargo test".to_owned(),
            passed: 1,
            failed: 0,
            skipped: 0,
            exit_code: 0,
            scope_hash: "abc".to_owned(),
        }
    }

    fn init_rust_repo() -> tempfile::TempDir {
        let dir = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let src_dir = dir.path().join("src");
        if let Err(err) = std::fs::create_dir_all(&src_dir) {
            panic!("mkdir src failed: {err}");
        }
        if let Err(err) = std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\n",
        ) {
            panic!("write Cargo.toml failed: {err}");
        }
        if let Err(err) = std::fs::write(
            src_dir.join("lib.rs"),
            "#[test]\nfn ok() { assert_eq!(1, 1); }\n",
        ) {
            panic!("write src/lib.rs failed: {err}");
        }
        dir
    }

    #[test]
    fn run_test_rejects_pre_post_tree_hash_drift_without_writing_receipt() {
        let repo = init_rust_repo();
        let code = match run_test_with(repo.path(), &[], |_, _, _| {
            if let Err(err) = std::fs::write(
                repo.path().join("src/lib.rs"),
                "#[test]\nfn ok() { assert_eq!(2, 2); }\n",
            ) {
                panic!("failed to mutate source during test: {err}");
            }
            Ok(vec![sample_scope()])
        }) {
            Ok(c) => c,
            Err(err) => panic!("run_test_with returned unexpected error: {err}"),
        };
        assert_eq!(code, EXIT_FAIL);
        assert!(
            !repo.path().join(".remand/receipt.json").exists(),
            "receipt must not be written when workspace changed during test run"
        );
    }

    #[test]
    fn run_test_stamps_receipt_with_pre_run_tree_hash_when_clean() {
        let repo = init_rust_repo();
        let expected_hash =
            match compute_tree_hash(repo.path(), &RemandConfig::default().ignore.paths, true) {
                Ok(h) => h,
                Err(err) => panic!("compute_tree_hash failed: {err}"),
            };
        let code = match run_test_with(repo.path(), &[], |_, _, _| Ok(vec![sample_scope()])) {
            Ok(c) => c,
            Err(err) => panic!("run_test_with failed: {err}"),
        };
        assert_eq!(code, EXIT_PASS);
        let receipt = match load_receipt(repo.path(), &RemandConfig::default()) {
            Ok(Some(r)) => r,
            Ok(None) => panic!("expected receipt to be written"),
            Err(err) => panic!("failed to load receipt: {err}"),
        };
        assert_eq!(receipt.tree_hash, expected_hash);
    }
}
