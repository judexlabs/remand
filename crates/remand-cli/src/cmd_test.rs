use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use remand_adapters::{AdapterError, detect_stacks, run_adapters_test};
use remand_core::config::{OutputFormat, load_config};
use remand_core::diagnostic::{Diagnostic, Verdict};
use remand_core::diff::compute_tree_hash;
use remand_core::evidence::{RECEIPT_SCHEMA_VERSION, TestReceipt, write_receipt};
use remand_core::render::render_verdict;

use crate::runner::{CliError, EXIT_ESCALATE, EXIT_FAIL, EXIT_PASS, resolve_mode};

pub fn run_test(repo_root: &Path, extra_args: &[String]) -> Result<i32, CliError> {
    let config = load_config(repo_root)?;
    let stacks = detect_stacks(repo_root, &config);
    let test_stacks: Vec<_> = stacks.into_iter().filter(|s| s.has_tests).collect();
    if test_stacks.is_empty() {
        println!("PASS (no test suites detected)");
        return Ok(EXIT_PASS);
    }

    let scopes = match run_adapters_test(&test_stacks, &config, extra_args) {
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
                    tree_hash: compute_tree_hash(repo_root, &config.ignore.paths, true)?,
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

    let tree_hash = compute_tree_hash(repo_root, &config.ignore.paths, true)?;
    let generated_at_epoch_s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let receipt = TestReceipt {
        schema_version: RECEIPT_SCHEMA_VERSION,
        tree_hash,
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
