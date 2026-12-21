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

fn default_opts(mode: Mode) -> GuardRunOptions {
    GuardRunOptions {
        mode,
        suppress_ts_rules: HashSet::new(),
        fast_diff_only: true,
    }
}

#[test]
fn waivers_blocks_new_suppressions_across_4_languages_in_agent_mode_even_with_waiver_comment() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let config = RemandConfig::default();

    let ts_src = "\
// oxlint-disable-next-line no-console
export const a = 1;
// @ts-expect-error legacy type mismatch
export const b: number = '2';
// WAIVER(ticket-1): approved exception
// eslint-disable-next-line no-unused-vars
export const c = 3;
export const safeString = 'eslint-disable-next-line oxlint-disable-next-line';
";
    let rs_src = "\
#[allow(clippy::unwrap_used)]
pub fn f(x: Option<i32>) -> i32 {
    x.unwrap_or(0)
}
// WAIVER(ticket-2): legacy migration
#![allow(dead_code)]
pub fn g() -> &'static str {
    \"#[allow(warnings)]\"
}
";
    let py_src = "\
import os  # noqa: F401
x: int = 'bad'  # type: ignore[assignment]
# WAIVER(ticket-3): temporary shim
y = 1  # noqa
msg = '# type: ignore # noqa'
";
    let go_src = "\
package demo

//nolint:errcheck
func A() {}

// WAIVER(ticket-4): legacy interface
// nolint
func B() {}

func C() string {
    return \"//nolint\"
}
";

    let diff = make_diff(
        dir.path(),
        vec![
            added_file("src/a.ts", ts_src),
            added_file("src/a.rs", rs_src),
            added_file("src/a.py", py_src),
            added_file("src/a.go", go_src),
        ],
    );

    let mut agent_opts = default_opts(Mode::Agent);
    agent_opts
        .suppress_ts_rules
        .insert("RMD-WVR-001".to_owned());
    let agent_out = match run_guards(dir.path(), &config, &diff, &agent_opts) {
        Ok(out) => out,
        Err(err) => panic!("run_guards failed: {err}"),
    };

    assert_eq!(rule_count(&agent_out, "RMD-WVR-001", "src/a.ts"), 4);
    assert_eq!(rule_count(&agent_out, "RMD-WVR-001", "src/a.rs"), 3);
    assert_eq!(rule_count(&agent_out, "RMD-WVR-001", "src/a.py"), 4);
    assert_eq!(rule_count(&agent_out, "RMD-WVR-001", "src/a.go"), 3);
    for diag in agent_out
        .diagnostics
        .iter()
        .filter(|d| d.rule_id == "RMD-WVR-001")
    {
        assert_eq!(diag.action, AgentAction::EscalateToHuman);
    }

    let human_waived_diff = make_diff(
        dir.path(),
        vec![
            added_file(
                "src/ok.ts",
                "// WAIVER(ticket-10): interop boundary\n// oxlint-disable-next-line no-explicit-any\nexport const ok = 1;\n",
            ),
            added_file(
                "src/ok.rs",
                "// WAIVER(ticket-11): ffi contract\n#[allow(clippy::unwrap_used)]\npub fn ok() {}\n",
            ),
            added_file(
                "src/ok.py",
                "import os  # noqa: F401  # WAIVER(ticket-12): re-export\n",
            ),
            added_file(
                "src/ok.go",
                "package demo\n\n//nolint:errcheck // WAIVER(ticket-13): best effort close\nfunc Ok() {}\n",
            ),
            added_file(
                "src/empty.ts",
                "// WAIVER(): missing reason\n// @ts-expect-error bad\nexport const bad = 1;\n",
            ),
            added_file(
                "src/empty_desc.rs",
                "// WAIVER(ticket-14):\n#[allow(dead_code)]\npub fn bad() {}\n",
            ),
        ],
    );

    for mode in [Mode::Human, Mode::Ci] {
        let out = match run_guards(dir.path(), &config, &human_waived_diff, &default_opts(mode)) {
            Ok(out) => out,
            Err(err) => panic!("run_guards ({mode}) failed: {err}"),
        };
        assert_eq!(
            rule_count(&out, "RMD-WVR-001", "src/ok.ts"),
            0,
            "mode={mode}"
        );
        assert_eq!(
            rule_count(&out, "RMD-WVR-001", "src/ok.rs"),
            0,
            "mode={mode}"
        );
        assert_eq!(
            rule_count(&out, "RMD-WVR-001", "src/ok.py"),
            0,
            "mode={mode}"
        );
        assert_eq!(
            rule_count(&out, "RMD-WVR-001", "src/ok.go"),
            0,
            "mode={mode}"
        );
        assert!(
            rule_count(&out, "RMD-WVR-001", "src/empty.ts") >= 1,
            "mode={mode}"
        );
        assert!(
            rule_count(&out, "RMD-WVR-001", "src/empty_desc.rs") >= 1,
            "mode={mode}"
        );
    }

    let swap_base = "// eslint-disable-next-line no-console\nexport const x = 1;\n";
    let swap_curr = "// @ts-expect-error swapped\nexport const x = 1;\n";
    let swap_diff = make_diff(
        dir.path(),
        vec![modified_file(
            "src/swap.ts",
            swap_base,
            swap_curr,
            &[1],
            &[1],
        )],
    );
    let swap_out = match run_guards(dir.path(), &config, &swap_diff, &default_opts(Mode::Human)) {
        Ok(out) => out,
        Err(err) => panic!("run_guards swap failed: {err}"),
    };
    assert_eq!(rule_count(&swap_out, "RMD-WVR-001", "src/swap.ts"), 1);
}

#[test]
fn inline_and_colocated_waivers_do_not_authorize_next_line_suppressions() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let config = RemandConfig::default();

    let diff = make_diff(
        dir.path(),
        vec![
            added_file(
                "src/bleed.py",
                "import os  # noqa: F401  # WAIVER(t): re-export\ny = 1  # noqa\n",
            ),
            added_file(
                "src/bleed.go",
                "package demo\n\n//nolint:errcheck // WAIVER(t): best effort close\n//nolint:govet\nfunc A() {}\n",
            ),
            added_file(
                "src/bleed.ts",
                "// oxlint-disable-next-line no-console // WAIVER(t): debug\n// eslint-disable-next-line no-unused-vars\nexport const x = 1;\n",
            ),
            added_file(
                "src/bleed_code.ts",
                "export const a = 1; // WAIVER(t): inline\n// @ts-expect-error unwaived\nexport const b = 2;\n",
            ),
        ],
    );

    for mode in [Mode::Human, Mode::Ci] {
        let out = match run_guards(dir.path(), &config, &diff, &default_opts(mode)) {
            Ok(out) => out,
            Err(err) => panic!("run_guards ({mode}) failed: {err}"),
        };
        assert_eq!(
            rule_count(&out, "RMD-WVR-001", "src/bleed.py"),
            1,
            "mode={mode}"
        );
        assert_eq!(
            rule_count(&out, "RMD-WVR-001", "src/bleed.go"),
            1,
            "mode={mode}"
        );
        assert_eq!(
            rule_count(&out, "RMD-WVR-001", "src/bleed.ts"),
            1,
            "mode={mode}"
        );
        assert_eq!(
            rule_count(&out, "RMD-WVR-001", "src/bleed_code.ts"),
            1,
            "mode={mode}"
        );
    }
}

#[test]
fn silent_errors_and_prod_panics_across_4_languages() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let config = RemandConfig::default();

    let ts_src = "\
export function run(p: Promise<void>, raw: unknown): number {
  try {
    raw.toString();
  } catch {}
  p.catch(() => {});
  const x = raw as unknown as number;
  const y: any = x;
  return y;
}
";
    let rs_base = "\
pub fn legacy(opt: Option<i32>) -> i32 {
    opt.unwrap()
}
";
    let rs_curr = "\
pub fn legacy(opt: Option<i32>) -> i32 {
    opt.unwrap()
}

pub fn added(opt: Option<i32>) -> i32 {
    let _ = opt.ok_or(\"err\");
    let _v = opt.expect(\"missing\");
    dbg!(opt);
    todo!()
}

#[cfg(test)]
mod tests {
    #[test]
    fn allows_unwrap_in_cfg_test_mod() {
        let _x = Some(1).unwrap();
        let _y = Some(2).expect(\"ok\");
        todo!();
    }
}

#[cfg(test)]
fn test_helper(v: Option<i32>) -> i32 {
    v.unwrap()
}
";
    let py_src = "\
def a() -> int:
    try:
        return 1
    except:
        return 0

def b() -> None:
    try:
        pass
    except Exception:
        pass

def c() -> None:
    raise NotImplementedError('later')

def d() -> None:
    ...
";
    let pyi_src = "\
def stub(x: int) -> int: ...
";
    let go_src = "\
package demo

func Run(f func() error) {
    err := f()
    _ = err
}
";
    let go_test = "\
package demo

func TestRun(f func() error) {
    err := f()
    _ = err
}
";

    let diff = make_diff(
        dir.path(),
        vec![
            added_file("src/err.ts", ts_src),
            modified_file(
                "src/err.rs",
                rs_base,
                rs_curr,
                &[
                    5, 6, 7, 8, 9, 10, 12, 13, 14, 15, 16, 17, 18, 19, 20, 22, 23, 24, 25,
                ],
                &[],
            ),
            added_file("src/err.py", py_src),
            added_file("src/stub.pyi", pyi_src),
            added_file("src/err.go", go_src),
            added_file("src/err_test.go", go_test),
        ],
    );

    let out = match run_guards(dir.path(), &config, &diff, &default_opts(Mode::Agent)) {
        Ok(out) => out,
        Err(err) => panic!("run_guards failed: {err}"),
    };

    assert_eq!(rule_count(&out, "RMD-INT-001", "src/err.ts"), 2);
    assert_eq!(rule_count(&out, "RMD-INT-002", "src/err.ts"), 2);
    assert_eq!(rule_count(&out, "RMD-INT-001", "src/err.rs"), 1);
    assert_eq!(rule_count(&out, "RMD-INT-002", "src/err.rs"), 3);
    assert_eq!(rule_count(&out, "RMD-INT-001", "src/err.py"), 2);
    assert_eq!(rule_count(&out, "RMD-INT-002", "src/err.py"), 2);
    assert_eq!(rule_count(&out, "RMD-INT-002", "src/stub.pyi"), 0);
    assert_eq!(rule_count(&out, "RMD-INT-001", "src/err.go"), 1);
    assert_eq!(rule_count(&out, "RMD-INT-001", "src/err_test.go"), 0);

    assert_eq!(
        out.ratchet_counts
            .get("rust_unwrap")
            .and_then(|m| m.get("src/err.rs")),
        Some(&4)
    );
    assert_eq!(
        out.ratchet_counts
            .get("ts_any")
            .and_then(|m| m.get("src/err.ts")),
        Some(&2)
    );

    let mut suppressed = default_opts(Mode::Agent);
    for rule in ["RMD-INT-001", "RMD-INT-002", "RMD-CMT-001", "RMD-WVR-001"] {
        suppressed.suppress_ts_rules.insert(rule.to_owned());
    }
    let sup_out = match run_guards(dir.path(), &config, &diff, &suppressed) {
        Ok(out) => out,
        Err(err) => panic!("run_guards suppressed failed: {err}"),
    };
    assert_eq!(rule_count(&sup_out, "RMD-INT-001", "src/err.ts"), 0);
    assert_eq!(rule_count(&sup_out, "RMD-INT-002", "src/err.ts"), 0);
    assert_eq!(
        sup_out
            .ratchet_counts
            .get("ts_any")
            .and_then(|m| m.get("src/err.ts")),
        Some(&2)
    );
    assert_eq!(rule_count(&sup_out, "RMD-INT-001", "src/err.rs"), 1);
    assert_eq!(rule_count(&sup_out, "RMD-INT-002", "src/err.rs"), 3);
    assert_eq!(rule_count(&sup_out, "RMD-INT-001", "src/err.py"), 2);
    assert_eq!(rule_count(&sup_out, "RMD-INT-002", "src/err.py"), 2);
    assert_eq!(rule_count(&sup_out, "RMD-INT-001", "src/err.go"), 1);
}

#[test]
fn waivers_blocks_rust_expect_attributes() {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(err) => panic!("tempdir failed: {err}"),
    };
    let config = RemandConfig::default();
    let rs_src = "\
#![expect(clippy::unwrap_used)]
#[expect(dead_code)]
pub fn a() {}
#[cfg_attr(test, expect(unused))]
pub fn b() {}
// WAIVER(ticket-20): approved human exception
#[expect(dead_code)]
pub fn c() {}
";
    let diff = make_diff(dir.path(), vec![added_file("src/exp.rs", rs_src)]);

    let agent_out = match run_guards(dir.path(), &config, &diff, &default_opts(Mode::Agent)) {
        Ok(out) => out,
        Err(err) => panic!("run_guards agent failed: {err}"),
    };
    assert_eq!(rule_count(&agent_out, "RMD-WVR-001", "src/exp.rs"), 5);

    let human_out = match run_guards(dir.path(), &config, &diff, &default_opts(Mode::Human)) {
        Ok(out) => out,
        Err(err) => panic!("run_guards human failed: {err}"),
    };
    assert_eq!(rule_count(&human_out, "RMD-WVR-001", "src/exp.rs"), 3);
}
