use std::collections::{BTreeSet, HashSet};
use std::path::Path;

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
fn rmd_tst_004_and_005_block_sleep_and_flake_masking_across_4_languages() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };

    let ts_src = "\
test('flaky', { retry: 2 }, async ({ page }) => {
  await new Promise((r) => setTimeout(r, 50));
  await page.waitForTimeout(100);
  expect(page).toBeDefined();
});
test('clean', { retry: false }, () => {
  expect(actual()).toBe(1);
});
";
    let rs_src = "\
#[cfg(test)]
mod tests {
    use std::thread::{self, sleep};
    use std::time::Duration;

    #[test]
    fn sleeps_std() {
        std::thread::sleep(Duration::from_millis(10));
        sleep(Duration::from_millis(10));
        assert_eq!(actual(), 1);
    }

    #[tokio::test]
    async fn sleeps_tokio() {
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert_eq!(actual(), 2);
    }

    #[test]
    #[timeout(60000)]
    fn slow_timeout() {
        assert_eq!(actual(), 3);
    }
}
";
    let py_src = "\
import asyncio
from time import (sleep, monotonic)
import pytest

@pytest.mark.flaky(reruns=3)
def test_sync_sleep():
    sleep(0.1)
    assert compute() == monotonic()

@pytest.mark.timeout(60, method='thread')
async def test_async_sleep():
    await asyncio.sleep(0.1)
    assert compute() == 2
";
    let go_src = "\
package demo

import (
    \"testing\"
    \"time\"
)

func TestSleep(t *testing.T) {
    time.Sleep(50 * time.Millisecond)
    if got := compute(); got != 1 {
        t.Errorf(\"got %d\", got)
    }
}
";
    let diff = make_diff(
        dir.path(),
        vec![
            added_file("tests/sleep.test.ts", ts_src),
            added_file("src/sleep.rs", rs_src),
            added_file("tests/test_sleep.py", py_src),
            added_file("pkg/sleep_test.go", go_src),
        ],
    );

    let out = run(dir.path(), &diff, &default_opts(Mode::Agent));
    assert_eq!(rule_count(&out, "RMD-TST-004", "tests/sleep.test.ts"), 2);
    assert_eq!(rule_count(&out, "RMD-TST-005", "tests/sleep.test.ts"), 1);
    assert_eq!(rule_count(&out, "RMD-TST-004", "src/sleep.rs"), 3);
    assert_eq!(rule_count(&out, "RMD-TST-005", "src/sleep.rs"), 1);
    assert_eq!(rule_count(&out, "RMD-TST-004", "tests/test_sleep.py"), 2);
    assert_eq!(rule_count(&out, "RMD-TST-005", "tests/test_sleep.py"), 2);
    assert_eq!(rule_count(&out, "RMD-TST-004", "pkg/sleep_test.go"), 1);

    let mut suppressed = default_opts(Mode::Agent);
    suppressed
        .suppress_ts_rules
        .insert("RMD-TST-004".to_owned());
    suppressed
        .suppress_ts_rules
        .insert("RMD-TST-005".to_owned());
    let sup_out = run(dir.path(), &diff, &suppressed);
    assert_eq!(
        rule_count(&sup_out, "RMD-TST-004", "tests/sleep.test.ts"),
        0
    );
    assert_eq!(
        rule_count(&sup_out, "RMD-TST-005", "tests/sleep.test.ts"),
        0
    );
    assert_eq!(rule_count(&sup_out, "RMD-TST-004", "src/sleep.rs"), 3);
    assert_eq!(rule_count(&sup_out, "RMD-TST-005", "src/sleep.rs"), 1);
    assert_eq!(
        rule_count(&sup_out, "RMD-TST-004", "tests/test_sleep.py"),
        2
    );
    assert_eq!(
        rule_count(&sup_out, "RMD-TST-005", "tests/test_sleep.py"),
        2
    );
    assert_eq!(rule_count(&sup_out, "RMD-TST-004", "pkg/sleep_test.go"), 1);
}

#[test]
fn rmd_int_003_blocks_conditional_assertions_across_4_languages() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };

    let ts_src = "\
test('cond', () => {
  if (ready) {
    expect(result).toBe(1);
  }
  switch (kind) {
    case 'a':
      expect(value).toBe(2);
      break;
  }
  expect(unconditional).toBe(3);
});
";
    let rs_src = "\
#[cfg(test)]
mod tests {
    #[test]
    fn cond() {
        if ready {
            assert_eq!(result(), 1);
        }
        match kind() {
            Some(v) => assert_eq!(v, 2),
            None => {}
        }
        assert_eq!(unconditional(), 3);
    }
}
";
    let py_src = "\
def test_cond():
    if ready:
        assert result == 1
    try:
        run()
    except ValueError as err:
        assert 'bad' in str(err)
    assert unconditional == 3
";
    let go_src = "\
package demo

import (
    \"testing\"
    \"github.com/stretchr/testify/assert\"
)

func TestCond(t *testing.T) {
    if ok {
        assert.Equal(t, got, want)
    }
    switch kind {
    case \"a\":
        t.Errorf(\"bad kind\")
    }
    if got != want {
        t.Errorf(\"idiomatic go check\")
    }
}
";
    let diff = make_diff(
        dir.path(),
        vec![
            added_file("tests/cond.test.ts", ts_src),
            added_file("src/cond.rs", rs_src),
            added_file("tests/test_cond.py", py_src),
            added_file("pkg/cond_test.go", go_src),
        ],
    );

    let out = run(dir.path(), &diff, &default_opts(Mode::Agent));
    assert_eq!(rule_count(&out, "RMD-INT-003", "tests/cond.test.ts"), 2);
    assert_eq!(rule_count(&out, "RMD-INT-003", "src/cond.rs"), 2);
    assert_eq!(rule_count(&out, "RMD-INT-003", "tests/test_cond.py"), 2);
    assert_eq!(rule_count(&out, "RMD-INT-003", "pkg/cond_test.go"), 2);

    let mut suppressed = default_opts(Mode::Agent);
    suppressed
        .suppress_ts_rules
        .insert("RMD-INT-003".to_owned());
    let sup_out = run(dir.path(), &diff, &suppressed);
    assert_eq!(rule_count(&sup_out, "RMD-INT-003", "tests/cond.test.ts"), 0);
    assert_eq!(rule_count(&sup_out, "RMD-INT-003", "src/cond.rs"), 2);
    assert_eq!(rule_count(&sup_out, "RMD-INT-003", "tests/test_cond.py"), 2);
    assert_eq!(rule_count(&sup_out, "RMD-INT-003", "pkg/cond_test.go"), 2);
}

#[test]
fn extra_edge_cases_across_rust_python_and_go() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };

    let rs_src = "\
#[cfg(test)]
mod tests {
    #[test]
    #[cfg_attr(unix, ignore)]
    fn cfg_ignored() {
        assert_eq!(actual(), 1);
    }

    #[test]
    #[cfg_attr(unix, timeout(60000))]
    fn cfg_timeout() {
        assert_eq!(actual(), 2);
    }

    #[test]
    fn lifetime_tautology() {
        assert!(is_valid::<Foo<'a>>(x) || true);
        assert_eq!(parse::<T<'a>>(x), parse::<T<'a>>(x));
    }
}
";
    let go_src = "\
package demo

import \"testing\"

func TestNested(t *testing.T) {
    if ok {
        if got != want {
            t.Errorf(\"nested conditional\")
        }
    }
}

func TestElseIf(t *testing.T) {
    if cond1 {
        t.Errorf(\"first\")
    } else if got != want {
        t.Errorf(\"second\")
    } else if other != expected {
        t.Errorf(\"third\")
    }
}
";
    let diff = make_diff(
        dir.path(),
        vec![
            added_file("src/edge.rs", rs_src),
            added_file("pkg/edge_test.go", go_src),
        ],
    );
    let out = run(dir.path(), &diff, &default_opts(Mode::Human));
    assert_eq!(rule_count(&out, "RMD-TST-001", "src/edge.rs"), 1);
    assert_eq!(rule_count(&out, "RMD-TST-005", "src/edge.rs"), 1);
    assert_eq!(rule_count(&out, "RMD-TST-003", "src/edge.rs"), 1);
    assert_eq!(rule_count(&out, "RMD-INT-003", "pkg/edge_test.go"), 1);
}

#[test]
fn unrelated_test_waiver_does_not_bleed_across_files_for_rmd_tst_002() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };

    let base_security = "\
test('enforces auth', () => {
  expect(checkAuth(null)).toBe(false);
  expect(checkAuth('bad')).toBe(false);
  expect(checkAuth('')).toBe(false);
});
";
    let eroded_security = "\
test('enforces auth', () => {
  expect(checkAuth(null)).toBe(false);
});
";
    let unrelated = "\
// WAIVER(ticket-123): ok
test('unrelated helper', () => {
  expect(helper()).toBe(1);
});
";
    let diff = make_diff(
        dir.path(),
        vec![
            ChangedFile {
                path: "tests/security.test.ts".to_owned(),
                kind: FileChangeKind::Modified,
                added_lines: BTreeSet::new(),
                removed_lines: [3, 4].into_iter().collect(),
                base_content: Some(base_security.to_owned()),
                current_content: Some(eroded_security.to_owned()),
            },
            added_file("tests/unrelated.test.ts", unrelated),
        ],
    );
    for mode in [Mode::Human, Mode::Ci, Mode::Agent] {
        let out = run(dir.path(), &diff, &default_opts(mode));
        assert_eq!(
            rule_count(&out, "RMD-TST-002", "tests/security.test.ts"),
            1,
            "mode={mode}"
        );
    }

    let deleted_with_waiver = make_diff(
        dir.path(),
        vec![
            ChangedFile {
                path: "tests/security.test.ts".to_owned(),
                kind: FileChangeKind::Deleted,
                added_lines: BTreeSet::new(),
                removed_lines: (1..=5).collect(),
                base_content: Some(base_security.to_owned()),
                current_content: None,
            },
            added_file(
                "tests/replacement.test.ts",
                "\
// WAIVER(ticket-124): replaced legacy suite
test('replacement', () => {
  expect(replacement()).toBe(true);
});
",
            ),
        ],
    );
    let ci_deleted = run(dir.path(), &deleted_with_waiver, &default_opts(Mode::Ci));
    assert_eq!(
        ci_deleted
            .diagnostics
            .iter()
            .filter(|d| d.rule_id == "RMD-TST-002")
            .count(),
        0
    );
}
