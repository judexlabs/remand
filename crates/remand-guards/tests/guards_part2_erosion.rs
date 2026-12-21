use std::collections::{BTreeSet, HashSet};

use remand_core::config::{Mode, RemandConfig};
use remand_core::diff::{ChangedFile, DiffSnapshot, FileChangeKind};
use remand_guards::{GuardRunOptions, run_guards};

fn added_file(path: &str, content: &str) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        kind: FileChangeKind::Added,
        added_lines: (1..=content.lines().count()).collect(),
        removed_lines: BTreeSet::new(),
        base_content: None,
        current_content: Some(content.to_owned()),
    }
}

fn modified_file(
    path: &str,
    base: &str,
    current: &str,
    added: &[usize],
    removed: &[usize],
) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        kind: FileChangeKind::Modified,
        added_lines: added.iter().copied().collect(),
        removed_lines: removed.iter().copied().collect(),
        base_content: Some(base.to_owned()),
        current_content: Some(current.to_owned()),
    }
}

#[test]
fn rmd_tst_002_buckets_per_language_family_against_cross_language_pooling() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let opts = GuardRunOptions {
        mode: Mode::Agent,
        suppress_ts_rules: HashSet::new(),
        fast_diff_only: true,
    };

    let go_base = "\
package demo

import \"testing\"

func TestMath(t *testing.T) {
    if 1+1 != 2 {
        t.Fatal(\"bad\")
    }
    if 2+2 != 4 {
        t.Fatal(\"bad\")
    }
}
";
    let go_eroded = "\
package demo

import \"testing\"

func TestMath(t *testing.T) {}
";
    let rs_base = "\
#[cfg(test)]
mod tests {
    #[test]
    fn checks() {
        assert_eq!(1, 1);
        assert_eq!(2, 2);
    }
}
";
    let rs_eroded = "\
#[cfg(test)]
mod tests {
    #[test]
    fn checks() {
        assert_eq!(1, 1);
    }
}
";
    let py_base = "def test_py():\n    assert 1 == 1\n    assert 2 == 2\n";
    let py_eroded = "def test_py():\n    assert 1 == 1\n";
    let ts_added = "\
test('padding', () => {
  expect(a).toBe(1);
  expect(b).toBe(2);
  expect(c).toBe(3);
  expect(d).toBe(4);
  expect(e).toBe(5);
  expect(f).toBe(6);
});
";

    let pooled_diff = DiffSnapshot {
        repo_root: dir.path().to_path_buf(),
        base_ref: Some("HEAD".to_owned()),
        has_head: true,
        files: vec![
            modified_file(
                "pkg/math_test.go",
                go_base,
                go_eroded,
                &[5],
                &[5, 6, 7, 8, 9, 10, 11, 12],
            ),
            modified_file("src/checks.rs", rs_base, rs_eroded, &[], &[6]),
            modified_file("tests/test_py.py", py_base, py_eroded, &[], &[3]),
            added_file("tests/padding.test.ts", ts_added),
        ],
    };
    let pooled_out = match run_guards(dir.path(), &RemandConfig::default(), &pooled_diff, &opts) {
        Ok(out) => out,
        Err(err) => panic!("run_guards pooled failed: {err}"),
    };
    let flagged_files: Vec<&str> = pooled_out
        .diagnostics
        .iter()
        .filter(|d| d.rule_id == "RMD-TST-002")
        .map(|d| d.file.as_str())
        .collect();
    assert_eq!(flagged_files.len(), 3, "got {flagged_files:?}");
    assert!(flagged_files.contains(&"pkg/math_test.go"));
    assert!(flagged_files.contains(&"src/checks.rs"));
    assert!(flagged_files.contains(&"tests/test_py.py"));

    let js_base = "test('moved', () => {\n  expect(a).toBe(1);\n});\n";
    let same_family_move = DiffSnapshot {
        repo_root: dir.path().to_path_buf(),
        base_ref: Some("HEAD".to_owned()),
        has_head: true,
        files: vec![
            ChangedFile {
                path: "tests/old.test.js".to_owned(),
                kind: FileChangeKind::Deleted,
                added_lines: BTreeSet::new(),
                removed_lines: (1..=3).collect(),
                base_content: Some(js_base.to_owned()),
                current_content: None,
            },
            added_file("tests/new.test.tsx", js_base),
        ],
    };
    let move_out = match run_guards(
        dir.path(),
        &RemandConfig::default(),
        &same_family_move,
        &opts,
    ) {
        Ok(out) => out,
        Err(err) => panic!("run_guards move failed: {err}"),
    };
    assert!(
        !move_out
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-TST-002"),
        "same-family move should pass, got {:?}",
        move_out.diagnostics
    );

    // Cross-language rename from .ts to .py cannot bypass RMD-TST-002 for JS/TS.
    let cross_rename = DiffSnapshot {
        repo_root: dir.path().to_path_buf(),
        base_ref: Some("HEAD".to_owned()),
        has_head: true,
        files: vec![ChangedFile {
            path: "tests/test_moved.py".to_owned(),
            kind: FileChangeKind::Renamed {
                from: "tests/moved.test.ts".to_owned(),
            },
            added_lines: (1..=3).collect(),
            removed_lines: BTreeSet::new(),
            base_content: Some(js_base.to_owned()),
            current_content: Some("def test_moved():\n    assert a == 1\n".to_owned()),
        }],
    };
    let rename_out = match run_guards(dir.path(), &RemandConfig::default(), &cross_rename, &opts) {
        Ok(out) => out,
        Err(err) => panic!("run_guards cross rename failed: {err}"),
    };
    assert!(
        rename_out
            .diagnostics
            .iter()
            .any(|d| d.rule_id == "RMD-TST-002" && d.file == "tests/moved.test.ts"),
        "cross-language rename must flag original family, got {:?}",
        rename_out.diagnostics
    );
}
