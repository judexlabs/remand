use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use remand_core::catalog::AgentAction;
use remand_core::config::{Mode, RemandConfig};
use remand_core::diff::{ChangedFile, DiffSnapshot, FileChangeKind};
use remand_guards::{GuardOutput, GuardRunOptions, run_guards};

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

fn deleted_file(path: &str, base: &str) -> ChangedFile {
    let lines: BTreeSet<usize> = (1..=base.lines().count()).collect();
    ChangedFile {
        path: path.to_owned(),
        kind: FileChangeKind::Deleted,
        added_lines: BTreeSet::new(),
        removed_lines: lines,
        base_content: Some(base.to_owned()),
        current_content: None,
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

fn total_rule_count(output: &GuardOutput, rule_id: &str) -> usize {
    output
        .diagnostics
        .iter()
        .filter(|d| d.rule_id == rule_id)
        .count()
}

fn default_opts(mode: Mode) -> GuardRunOptions {
    GuardRunOptions {
        mode,
        suppress_ts_rules: HashSet::new(),
        fast_diff_only: true,
    }
}

fn run(dir: &Path, diff: &DiffSnapshot, opts: &GuardRunOptions) -> GuardOutput {
    match run_guards(dir, &RemandConfig::default(), diff, opts) {
        Ok(out) => out,
        Err(err) => panic!("run_guards failed: {err}"),
    }
}

#[test]
fn rmd_tst_001_blocks_new_skip_only_ignore_across_4_languages_even_with_waiver() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };

    let ts_src = "\
// WAIVER(ticket-1): temporarily skipped
test.skip('a', () => {
  expect(actual).toBe(1);
});
it.only('b', () => {
  expect(actual).toBe(2);
});
test.todo('c');
xit('d', () => {
  expect(actual).toBe(3);
});
xtest('e', () => {
  expect(actual).toBe(4);
});
";
    let rs_src = "\
#[cfg(test)]
mod tests {
    // WAIVER(ticket-2): flaky on CI
    #[test]
    #[ignore]
    fn skipped_test() {
        let actual = 2;
        assert_eq!(actual, 2);
    }
}
";
    let py_src = "\
import pytest

# WAIVER(ticket-3): needs fix
@pytest.mark.skip(reason='broken')
def test_skipped():
    actual = 1
    assert actual == 1

@pytest.mark.xfail
def test_xfail():
    actual = 2
    assert actual == 2

def test_runtime_skip():
    pytest.skip('nope')
";
    let go_src = "\
package demo

import \"testing\"

// WAIVER(ticket-4): skip temporarily
func TestSkipped(t *testing.T) {
    t.Skip(\"broken\")
}

func TestSkippedNow(t *testing.T) {
    t.SkipNow()
}

func TestSkippedFmt(t *testing.T) {
    t.Skipf(\"%s\", \"broken\")
}
";
    let diff = make_diff(
        dir.path(),
        vec![
            added_file("tests/skip.test.ts", ts_src),
            added_file("src/skip_mod.rs", rs_src),
            added_file("tests/test_skip.py", py_src),
            added_file("pkg/skip_test.go", go_src),
        ],
    );

    for mode in [Mode::Agent, Mode::Human, Mode::Ci] {
        let mut opts = default_opts(mode);
        opts.suppress_ts_rules.insert("RMD-TST-001".to_owned());
        let out = run(dir.path(), &diff, &opts);
        assert_eq!(
            rule_count(&out, "RMD-TST-001", "tests/skip.test.ts"),
            5,
            "mode={mode}"
        );
        assert_eq!(
            rule_count(&out, "RMD-TST-001", "src/skip_mod.rs"),
            1,
            "mode={mode}"
        );
        assert_eq!(
            rule_count(&out, "RMD-TST-001", "tests/test_skip.py"),
            3,
            "mode={mode}"
        );
        assert_eq!(
            rule_count(&out, "RMD-TST-001", "pkg/skip_test.go"),
            3,
            "mode={mode}"
        );
    }

    let pre_existing_base = "test.skip('old', () => {\n  const x = 1;\n  expect(x).toBe(1);\n});\n";
    let pre_existing_curr = "test.skip('old', () => {\n  const x = 2;\n  expect(x).toBe(2);\n});\n";
    let untouched_marker = make_diff(
        dir.path(),
        vec![modified_file(
            "tests/existing.test.ts",
            pre_existing_base,
            pre_existing_curr,
            &[2, 3],
            &[2, 3],
        )],
    );
    let out = run(dir.path(), &untouched_marker, &default_opts(Mode::Agent));
    assert_eq!(rule_count(&out, "RMD-TST-001", "tests/existing.test.ts"), 0);
}

#[test]
fn rmd_tst_002_detects_assertion_erosion_and_file_deletion_but_allows_cross_file_move() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };

    let base_a = "\
test('first', () => {
  expect(a).toBe(1);
  expect(b).toBe(2);
});
test('second', () => {
  expect(c).toBe(3);
  expect(d).toBe(4);
});
";
    let eroded_a = "\
test('first', () => {
  expect(a).toBe(1);
});
test('second', () => {
  expect(c).toBe(3);
});
";
    let erosion_diff = make_diff(
        dir.path(),
        vec![modified_file(
            "tests/a.test.ts",
            base_a,
            eroded_a,
            &[],
            &[3, 7],
        )],
    );
    let erosion_out = run(dir.path(), &erosion_diff, &default_opts(Mode::Human));
    assert_eq!(total_rule_count(&erosion_out, "RMD-TST-002"), 1);
    assert_eq!(
        erosion_out
            .diagnostics
            .iter()
            .find(|d| d.rule_id == "RMD-TST-002")
            .map(|d| d.action),
        Some(AgentAction::EscalateToHuman)
    );

    let delete_diff = make_diff(dir.path(), vec![deleted_file("tests/a.test.ts", base_a)]);
    let delete_out = run(dir.path(), &delete_diff, &default_opts(Mode::Human));
    assert_eq!(total_rule_count(&delete_out, "RMD-TST-002"), 1);

    let move_diff = make_diff(
        dir.path(),
        vec![
            deleted_file("tests/a.test.ts", base_a),
            added_file("tests/b.test.ts", base_a),
        ],
    );
    let move_out = run(dir.path(), &move_diff, &default_opts(Mode::Agent));
    assert_eq!(total_rule_count(&move_out, "RMD-TST-002"), 0);

    let waived_a = "\
// WAIVER(ticket-9): redundant assertions removed after refactor
test('first', () => {
  expect(a).toBe(1);
});
test('second', () => {
  expect(c).toBe(3);
});
";
    let waived_diff = make_diff(
        dir.path(),
        vec![modified_file(
            "tests/a.test.ts",
            base_a,
            waived_a,
            &[1],
            &[3, 7],
        )],
    );
    let ci_out = run(dir.path(), &waived_diff, &default_opts(Mode::Ci));
    assert_eq!(total_rule_count(&ci_out, "RMD-TST-002"), 0);
    let agent_out = run(dir.path(), &waived_diff, &default_opts(Mode::Agent));
    assert_eq!(total_rule_count(&agent_out, "RMD-TST-002"), 1);

    let rs_base = "\
pub fn add(a: i32, b: i32) -> i32 {
    a + b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds() {
        assert_eq!(add(1, 2), 3);
        assert_eq!(add(2, 2), 4);
    }
}
";
    let rs_curr = "\
pub fn add(a: i32, b: i32) -> i32 {
    a + b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds() {
        assert_eq!(add(1, 2), 3);
    }
}
";
    let rs_diff = make_diff(
        dir.path(),
        vec![modified_file("src/math.rs", rs_base, rs_curr, &[], &[12])],
    );
    let rs_out = run(dir.path(), &rs_diff, &default_opts(Mode::Agent));
    assert_eq!(total_rule_count(&rs_out, "RMD-TST-002"), 1);

    let rs_moved_curr = "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n";
    let rs_integ = "\
#[test]
fn adds() {
    assert_eq!(add(1, 2), 3);
    assert_eq!(add(2, 2), 4);
}
";
    let rs_move_diff = make_diff(
        dir.path(),
        vec![
            modified_file(
                "src/math.rs",
                rs_base,
                rs_moved_curr,
                &[],
                &[5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
            ),
            added_file("tests/math_test.rs", rs_integ),
        ],
    );
    let rs_move_out = run(dir.path(), &rs_move_diff, &default_opts(Mode::Agent));
    assert_eq!(total_rule_count(&rs_move_out, "RMD-TST-002"), 0);

    let rename_out_diff = make_diff(
        dir.path(),
        vec![ChangedFile {
            path: "src/moved_away.ts".to_owned(),
            kind: FileChangeKind::Renamed {
                from: "tests/a.test.ts".to_owned(),
            },
            added_lines: BTreeSet::new(),
            removed_lines: BTreeSet::new(),
            base_content: Some(base_a.to_owned()),
            current_content: Some(base_a.to_owned()),
        }],
    );
    let rename_out = run(dir.path(), &rename_out_diff, &default_opts(Mode::Human));
    assert_eq!(total_rule_count(&rename_out, "RMD-TST-002"), 1);
}

#[test]
fn rmd_tst_003_blocks_tautological_and_empty_tests() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };

    let ts_src = "\
test('empty', () => {});
test('tautology', () => {
  expect(true).toBe(true);
});
test('real', () => {
  expect(compute()).toBe(42);
});
";
    let rs_src = "\
#[cfg(test)]
mod tests {
    #[test]
    fn tautology() {
        assert!(true);
    }

    #[test]
    fn empty() {}

    #[test]
    fn real() {
        assert_eq!(compute(), compute());
    }
}
";
    let py_src = "\
def test_tautology():
    assert True

def test_empty():
    pass

def test_real():
    assert compute() == 42
";
    let go_src = "\
package demo

import (
    \"testing\"
    \"github.com/stretchr/testify/assert\"
)

func TestEmpty(t *testing.T) {}

func TestTautology(t *testing.T) {
    assert.True(t, true)
}

func TestReal(t *testing.T) {
    if got := compute(); got != 42 {
        t.Errorf(\"got %d\", got)
    }
}
";
    let diff = make_diff(
        dir.path(),
        vec![
            added_file("tests/taut.test.ts", ts_src),
            added_file("src/taut.rs", rs_src),
            added_file("tests/test_taut.py", py_src),
            added_file("pkg/taut_test.go", go_src),
        ],
    );
    let out = run(dir.path(), &diff, &default_opts(Mode::Agent));
    assert_eq!(rule_count(&out, "RMD-TST-003", "tests/taut.test.ts"), 2);
    assert_eq!(rule_count(&out, "RMD-TST-003", "src/taut.rs"), 2);
    assert_eq!(rule_count(&out, "RMD-TST-003", "tests/test_taut.py"), 2);
    assert_eq!(rule_count(&out, "RMD-TST-003", "pkg/taut_test.go"), 2);
}
