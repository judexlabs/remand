use std::path::Path;

use ignore::WalkBuilder;
use toml::Value;

const REQUIRED_PANIC_LINTS: &[&str] = &[
    "unwrap_used",
    "expect_used",
    "todo",
    "unimplemented",
    "dbg_macro",
];

const CLIPPY_GROUPS: &[&str] = &[
    "all",
    "restriction",
    "pedantic",
    "nursery",
    "cargo",
    "complexity",
    "correctness",
    "perf",
    "style",
    "suspicious",
];

const SKIPPED_DIRS: &[&str] = &["target", "node_modules", ".git", ".remand"];

pub(crate) fn clippy_denies_panic_escapes(stack_root: &Path) -> bool {
    let root_manifest_path = stack_root.join("Cargo.toml");
    let root_doc = match read_manifest(&root_manifest_path) {
        Some(doc) => doc,
        None => return false,
    };
    let workspace_clippy = root_doc
        .get("workspace")
        .and_then(|v| v.get("lints"))
        .and_then(|v| v.get("clippy"))
        .and_then(Value::as_table);

    let mut walker = WalkBuilder::new(stack_root);
    walker
        .hidden(false)
        .parents(false)
        .ignore(true)
        .git_ignore(true)
        .git_exclude(true)
        .git_global(false)
        .require_git(false);

    walker.filter_entry(|entry| {
        if entry.depth() == 0 {
            return true;
        }
        if !entry.file_type().is_some_and(|ft| ft.is_dir()) {
            return true;
        }
        let Some(name) = entry.file_name().to_str() else {
            return true;
        };
        !SKIPPED_DIRS.contains(&name)
    });

    let mut saw_root = false;
    let mut package_count = 0usize;

    for result in walker.build() {
        let Ok(entry) = result else {
            return false;
        };
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        if entry.file_name() != "Cargo.toml" {
            continue;
        }
        let path = entry.path();
        if path == root_manifest_path {
            saw_root = true;
            if !check_package_manifest(&root_doc, workspace_clippy, &mut package_count) {
                return false;
            }
            continue;
        }
        let Some(doc) = read_manifest(path) else {
            return false;
        };
        if doc.get("workspace").is_some_and(Value::is_table) {
            return false;
        }
        if !check_package_manifest(&doc, workspace_clippy, &mut package_count) {
            return false;
        }
    }

    if !saw_root && !check_package_manifest(&root_doc, workspace_clippy, &mut package_count) {
        return false;
    }

    package_count > 0
}

fn read_manifest(path: &Path) -> Option<Value> {
    let raw = std::fs::read_to_string(path).ok()?;
    toml::from_str::<Value>(&raw).ok()
}

fn check_package_manifest(
    doc: &Value,
    workspace_clippy: Option<&toml::map::Map<String, Value>>,
    package_count: &mut usize,
) -> bool {
    if !doc.get("package").is_some_and(Value::is_table) {
        return true;
    }
    *package_count += 1;

    let lints_table = doc.get("lints").and_then(Value::as_table);
    let inherits_workspace = lints_table
        .and_then(|t| t.get("workspace"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let effective_clippy = if inherits_workspace {
        workspace_clippy
    } else {
        lints_table
            .and_then(|t| t.get("clippy"))
            .and_then(Value::as_table)
    };

    let Some(clippy) = effective_clippy else {
        return false;
    };
    let mut max_weak_group_priority: Option<i64> = None;
    for group in CLIPPY_GROUPS {
        let Some(val) = clippy.get(*group) else {
            continue;
        };
        let Some((level, prio)) = parse_lint_entry(val) else {
            return false;
        };
        if !matches!(level, "deny" | "forbid") {
            max_weak_group_priority =
                Some(max_weak_group_priority.map_or(prio, |cur| cur.max(prio)));
        }
    }
    REQUIRED_PANIC_LINTS.iter().all(|lint| {
        let Some(val) = clippy.get(*lint) else {
            return false;
        };
        let Some((level, prio)) = parse_lint_entry(val) else {
            return false;
        };
        matches!(level, "deny" | "forbid")
            && max_weak_group_priority.is_none_or(|weak_prio| prio > weak_prio)
    })
}

fn parse_lint_entry(val: &Value) -> Option<(&str, i64)> {
    match val {
        Value::String(level) => Some((level.as_str(), 0)),
        Value::Table(map) => {
            let level = map.get("level").and_then(Value::as_str)?;
            let prio = match map.get("priority") {
                None => 0,
                Some(p) => p.as_integer()?,
            };
            Some((level, prio))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_manifest(root: &Path, rel: &str, contents: &str) {
        let full = root.join(rel);
        if let Some(parent) = full.parent()
            && let Err(err) = std::fs::create_dir_all(parent)
        {
            panic!("mkdir failed: {err}");
        }
        if let Err(err) = std::fs::write(&full, contents) {
            panic!("write failed: {err}");
        }
    }

    #[test]
    fn workspace_root_denying_all_five_and_inheriting_member_passes() {
        let tmp = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        write_manifest(
            tmp.path(),
            "Cargo.toml",
            r#"
[workspace]
members = ["crates/a"]

[workspace.lints.clippy]
unwrap_used = "deny"
expect_used = "forbid"
todo = { level = "deny", priority = -1 }
unimplemented = { level = "forbid" }
dbg_macro = "deny"
"#,
        );
        write_manifest(
            tmp.path(),
            "crates/a/Cargo.toml",
            r#"
[package]
name = "a"

[lints]
workspace = true
"#,
        );
        assert!(clippy_denies_panic_escapes(tmp.path()));
    }

    #[test]
    fn workspace_member_without_lints_or_with_warn_fails() {
        let missing = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        write_manifest(
            missing.path(),
            "Cargo.toml",
            r#"
[workspace]
members = ["crates/a"]

[workspace.lints.clippy]
unwrap_used = "deny"
expect_used = "deny"
todo = "deny"
unimplemented = "deny"
dbg_macro = "deny"
"#,
        );
        write_manifest(
            missing.path(),
            "crates/a/Cargo.toml",
            "[package]\nname = \"a\"\n",
        );
        assert!(!clippy_denies_panic_escapes(missing.path()));

        let warned = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        write_manifest(
            warned.path(),
            "Cargo.toml",
            r#"
[package]
name = "single"

[lints.clippy]
unwrap_used = "deny"
expect_used = "warn"
todo = "deny"
unimplemented = "deny"
dbg_macro = "deny"
"#,
        );
        assert!(!clippy_denies_panic_escapes(warned.path()));
    }

    #[test]
    fn single_package_denying_all_five_passes() {
        let tmp = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        write_manifest(
            tmp.path(),
            "Cargo.toml",
            r#"
[package]
name = "single"

[lints.clippy]
unwrap_used = "deny"
expect_used = "deny"
todo = "deny"
unimplemented = "deny"
dbg_macro = "deny"
"#,
        );
        assert!(clippy_denies_panic_escapes(tmp.path()));
    }

    #[test]
    fn priority_and_nested_workspace_rules_are_enforced() {
        let ok_prio = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        write_manifest(
            ok_prio.path(),
            "Cargo.toml",
            r#"
[package]
name = "ok-prio"

[lints.clippy]
all = { level = "warn", priority = -1 }
unwrap_used = "deny"
expect_used = "deny"
todo = "deny"
unimplemented = "deny"
dbg_macro = "deny"
"#,
        );
        assert!(clippy_denies_panic_escapes(ok_prio.path()));

        let lower_prio = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        write_manifest(
            lower_prio.path(),
            "Cargo.toml",
            r#"
[package]
name = "lower-prio"

[lints.clippy]
restriction = { level = "allow", priority = -1 }
unwrap_used = { level = "deny", priority = -2 }
expect_used = "deny"
todo = "deny"
unimplemented = "deny"
dbg_macro = "deny"
"#,
        );
        assert!(!clippy_denies_panic_escapes(lower_prio.path()));

        let equal_prio = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        write_manifest(
            equal_prio.path(),
            "Cargo.toml",
            r#"
[package]
name = "equal-prio"

[lints.clippy]
restriction = { level = "allow", priority = 0 }
unwrap_used = "deny"
expect_used = "deny"
todo = "deny"
unimplemented = "deny"
dbg_macro = "deny"
"#,
        );
        assert!(!clippy_denies_panic_escapes(equal_prio.path()));

        let nested_ws = match tempfile::tempdir() {
            Ok(d) => d,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        write_manifest(
            nested_ws.path(),
            "Cargo.toml",
            r#"
[workspace]
members = ["crates/a"]

[workspace.lints.clippy]
unwrap_used = "deny"
expect_used = "deny"
todo = "deny"
unimplemented = "deny"
dbg_macro = "deny"
"#,
        );
        write_manifest(
            nested_ws.path(),
            "crates/a/Cargo.toml",
            "[package]\nname = \"a\"\n\n[lints]\nworkspace = true\n",
        );
        write_manifest(
            nested_ws.path(),
            "sub/Cargo.toml",
            "[workspace]\nmembers = []\n",
        );
        assert!(!clippy_denies_panic_escapes(nested_ws.path()));
    }
}
