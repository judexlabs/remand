use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use remand_core::config::{CommentScope, Mode, RemandConfig};
use remand_core::diff::{ChangedFile, DiffSnapshot, FileChangeKind};
use remand_guards::{GuardLang, GuardOutput, GuardRunOptions, run_guards};

fn added_file(path: &str, content: &str) -> ChangedFile {
    let lines: BTreeSet<usize> = (1..=content.lines().count()).collect();
    ChangedFile {
        path: path.to_owned(),
        kind: FileChangeKind::Added,
        added_lines: lines,
        removed_lines: BTreeSet::new(),
        base_content: None,
        current_content: Some(content.to_owned()),
    }
}

fn make_diff(root: &Path, files: Vec<ChangedFile>) -> DiffSnapshot {
    DiffSnapshot {
        repo_root: root.to_path_buf(),
        base_ref: Some("HEAD".to_owned()),
        has_head: true,
        files,
    }
}

fn rule_count(output: &GuardOutput, rule_id: &str, file: &str) -> usize {
    output
        .diagnostics
        .iter()
        .filter(|d| d.rule_id == rule_id && d.file == file)
        .count()
}

fn rules_for_file<'a>(output: &'a GuardOutput, file: &str) -> Vec<&'a str> {
    output
        .diagnostics
        .iter()
        .filter(|d| d.file == file)
        .map(|d| d.rule_id.as_str())
        .collect()
}

fn default_opts(mode: Mode) -> GuardRunOptions {
    GuardRunOptions {
        mode,
        suppress_ts_rules: HashSet::new(),
        fast_diff_only: true,
    }
}

#[test]
fn contract_comments_allows_docs_and_structured_prefixes_blocks_prose() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let config = RemandConfig::default();

    let ts_src = "\
// SPDX-License-Identifier: MIT
/** Adds two numbers. */
export function add(a: number, b: number): number {
  // WHY: avoid overflow on large inputs
  // INVARIANT: inputs are finite numbers
  // SAFETY: checked at caller boundary
  // WARNING: changes affect wire format
  // WAIVER(ticket-5): kept for parity
  // increment counter
  return a + b;
}
";
    let rs_src = "\
//! Module docs.
/// Function docs.
pub fn inc(x: i32) -> i32 {
    // WHY: saturating avoids panic on release builds
    // increment counter
    x.saturating_add(1)
}
";
    let py_src = "\
#!/usr/bin/env python3
\"\"\"Module docstring.\"\"\"
def inc(x: int) -> int:
    \"\"\"Function docstring.\"\"\"
    # WHY: keep integer return type
    # increment counter
    return x + 1
";
    let go_src = "\
// Package demo provides helpers.
package demo

//go:build linux

// Inc increments x.
func Inc(x int) int {
    // WHY: preserve wrapping semantics
    // increment counter
    return x + 1
}

// helper does internal work
func helper(x int) int {
    return x
}
";

    let diff = make_diff(
        dir.path(),
        vec![
            added_file("src/cmt.ts", ts_src),
            added_file("src/cmt.rs", rs_src),
            added_file("src/cmt.py", py_src),
            added_file("src/cmt.go", go_src),
        ],
    );

    let out = match run_guards(dir.path(), &config, &diff, &default_opts(Mode::Human)) {
        Ok(out) => out,
        Err(err) => panic!("run_guards failed: {err}"),
    };

    assert_eq!(
        rule_count(&out, "RMD-CMT-001", "src/cmt.ts"),
        1,
        "{:?}",
        rules_for_file(&out, "src/cmt.ts")
    );
    assert_eq!(
        rule_count(&out, "RMD-CMT-001", "src/cmt.rs"),
        1,
        "{:?}",
        rules_for_file(&out, "src/cmt.rs")
    );
    assert_eq!(
        rule_count(&out, "RMD-CMT-001", "src/cmt.py"),
        1,
        "{:?}",
        rules_for_file(&out, "src/cmt.py")
    );
    assert_eq!(
        rule_count(&out, "RMD-CMT-001", "src/cmt.go"),
        2,
        "{:?}",
        rules_for_file(&out, "src/cmt.go")
    );

    let mut off_cfg = RemandConfig::default();
    off_cfg.guards.contract_comments = CommentScope::Off;
    let off_out = match run_guards(dir.path(), &off_cfg, &diff, &default_opts(Mode::Human)) {
        Ok(out) => out,
        Err(err) => panic!("run_guards off failed: {err}"),
    };
    assert_eq!(
        off_out
            .diagnostics
            .iter()
            .filter(|d| d.rule_id == "RMD-CMT-001")
            .count(),
        0
    );
}

#[test]
fn language_detection_test_paths_and_ignore_globs() {
    assert_eq!(
        GuardLang::from_path(Path::new("a.ts")),
        Some(GuardLang::TypeScript)
    );
    assert_eq!(
        GuardLang::from_path(Path::new("a.tsx")),
        Some(GuardLang::Tsx)
    );
    assert_eq!(
        GuardLang::from_path(Path::new("a.js")),
        Some(GuardLang::JavaScript)
    );
    assert_eq!(
        GuardLang::from_path(Path::new("a.rs")),
        Some(GuardLang::Rust)
    );
    assert_eq!(
        GuardLang::from_path(Path::new("a.py")),
        Some(GuardLang::Python)
    );
    assert_eq!(GuardLang::from_path(Path::new("a.go")), Some(GuardLang::Go));
    assert_eq!(GuardLang::from_path(Path::new("README.md")), None);

    assert!(GuardLang::is_test_path(
        "src/foo.test.ts",
        GuardLang::TypeScript
    ));
    assert!(GuardLang::is_test_path(
        "tests/integration.rs",
        GuardLang::Rust
    ));
    assert!(GuardLang::is_test_path(
        "src/test_foo.py",
        GuardLang::Python
    ));
    assert!(GuardLang::is_test_path("pkg/foo_test.go", GuardLang::Go));
    assert!(!GuardLang::is_test_path("src/main.rs", GuardLang::Rust));

    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let config = RemandConfig::default();
    let diff = make_diff(
        dir.path(),
        vec![added_file(
            "fixtures/bad.rs",
            "pub fn f(x: Option<i32>) -> i32 { x.unwrap() }\n",
        )],
    );
    let out = match run_guards(dir.path(), &config, &diff, &default_opts(Mode::Agent)) {
        Ok(out) => out,
        Err(err) => panic!("run_guards failed: {err}"),
    };
    assert!(out.diagnostics.is_empty());
    assert!(out.ratchet_counts.is_empty());
}

#[test]
fn workspace_scan_comment_scoping_and_edge_cases() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let src_dir = dir.path().join("src");
    let fix_dir = dir.path().join("fixtures");
    if let Err(err) =
        std::fs::create_dir_all(&src_dir).and_then(|()| std::fs::create_dir_all(&fix_dir))
    {
        panic!("create_dir_all failed: {err}");
    }
    if let Err(err) = std::fs::write(
        src_dir.join("legacy.rs"),
        "// old narrative\npub fn legacy(v: Option<i32>) -> i32 { v.unwrap() }\n",
    ) {
        panic!("write legacy.rs failed: {err}");
    }
    if let Err(err) = std::fs::write(
        src_dir.join("legacy.tsx"),
        "// old ts narrative\nexport const v: any = 1;\n",
    ) {
        panic!("write legacy.tsx failed: {err}");
    }
    if let Err(err) = std::fs::write(
        fix_dir.join("ignored.rs"),
        "// ignored\npub fn f(v: Option<i32>) -> i32 { v.unwrap() }\n",
    ) {
        panic!("write ignored.rs failed: {err}");
    }

    let mut config = RemandConfig::default();
    config.guards.contract_comments = CommentScope::All;

    let diff = make_diff(
        dir.path(),
        vec![
            added_file(
                "src/waiver_edge.ts",
                "/*\n * WAIVER(ticket-16): justified\n */\n// @ts-expect-error legacy\nexport const a = 1;\n// WAIVER(ticket-15): #123\n// oxlint-disable-next-line no-console\nexport const b = 2;\n",
            ),
            added_file(
                "src/view.js",
                "export function f(p) { p.catch(function() {}); }\n",
            ),
        ],
    );

    let mut opts = GuardRunOptions {
        mode: Mode::Human,
        suppress_ts_rules: HashSet::from(["RMD-CMT-001".to_owned()]),
        fast_diff_only: false,
    };
    let out = match run_guards(dir.path(), &config, &diff, &opts) {
        Ok(out) => out,
        Err(err) => panic!("run_guards failed: {err}"),
    };

    assert_eq!(rule_count(&out, "RMD-WVR-001", "src/waiver_edge.ts"), 0);
    assert_eq!(rule_count(&out, "RMD-INT-001", "src/view.js"), 1);
    assert_eq!(rule_count(&out, "RMD-CMT-001", "src/legacy.tsx"), 0);
    assert_eq!(rule_count(&out, "RMD-CMT-001", "src/legacy.rs"), 1);
    assert_eq!(
        out.ratchet_counts
            .get("rust_unwrap")
            .and_then(|m| m.get("src/legacy.rs")),
        Some(&1)
    );
    assert_eq!(
        out.ratchet_counts
            .get("rust_unwrap")
            .and_then(|m| m.get("fixtures/ignored.rs")),
        None
    );
    assert_eq!(
        out.ratchet_counts
            .get("ts_any")
            .and_then(|m| m.get("src/legacy.tsx")),
        Some(&1)
    );

    opts.fast_diff_only = true;
    let fast_out = match run_guards(dir.path(), &config, &diff, &opts) {
        Ok(out) => out,
        Err(err) => panic!("run_guards fast failed: {err}"),
    };
    assert_eq!(fast_out.ratchet_counts.get("rust_unwrap"), None);
    assert_eq!(rule_count(&fast_out, "RMD-CMT-001", "src/legacy.rs"), 0);
}

#[test]
fn multiparagraph_rustdoc_blank_lines_are_allowed_without_waiving_prose() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let config = RemandConfig::default();

    let rs_src = "\
//! Module summary.
//!
//! Second module paragraph.

/// Function summary.
///
/// Second function paragraph.
// prose right after rustdoc
pub fn inc(x: i32) -> i32 {
    x.saturating_add(1)
}
";
    let diff = make_diff(dir.path(), vec![added_file("src/doc.rs", rs_src)]);
    let out = match run_guards(dir.path(), &config, &diff, &default_opts(Mode::Human)) {
        Ok(out) => out,
        Err(err) => panic!("run_guards failed: {err}"),
    };
    assert_eq!(
        rule_count(&out, "RMD-CMT-001", "src/doc.rs"),
        1,
        "{:?}",
        rules_for_file(&out, "src/doc.rs")
    );
}

#[test]
fn contract_comments_allows_vitest_and_jest_environment_directives() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let config = RemandConfig::default();

    let vitest_src = "// @vitest-environment jsdom\nexport const ok = 1;\n";
    let jest_src = "// @jest-environment node\nexport const ok = 2;\n";
    let diff = make_diff(
        dir.path(),
        vec![
            added_file("src/a.test.ts", vitest_src),
            added_file("src/b.test.ts", jest_src),
        ],
    );

    let out = match run_guards(dir.path(), &config, &diff, &default_opts(Mode::Human)) {
        Ok(out) => out,
        Err(err) => panic!("run_guards failed: {err}"),
    };

    assert_eq!(
        rule_count(&out, "RMD-CMT-001", "src/a.test.ts"),
        0,
        "{:?}",
        rules_for_file(&out, "src/a.test.ts")
    );
    assert_eq!(
        rule_count(&out, "RMD-CMT-001", "src/b.test.ts"),
        0,
        "{:?}",
        rules_for_file(&out, "src/b.test.ts")
    );
}
