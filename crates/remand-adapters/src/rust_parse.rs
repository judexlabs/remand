use std::collections::BTreeSet;
use std::path::Path;

use remand_core::catalog::Domain;
use remand_core::diagnostic::Diagnostic;
use serde::Deserialize;

use crate::process::{
    AdapterDiagnosticInput, adapter_diagnostic, format_diagnostic, normalize_diag_path,
    tool_crash_diagnostic,
};

#[derive(Deserialize)]
struct CargoMessage {
    reason: String,
    message: Option<CompilerMessage>,
}

#[derive(Deserialize)]
struct CompilerMessage {
    message: String,
    code: Option<CompilerCode>,
    level: String,
    #[serde(default)]
    spans: Vec<CompilerSpan>,
    #[serde(default)]
    children: Vec<CompilerChild>,
}

#[derive(Deserialize)]
struct CompilerCode {
    code: String,
}

#[derive(Deserialize)]
struct CompilerSpan {
    file_name: String,
    is_primary: bool,
    line_start: usize,
    column_start: usize,
    line_end: Option<usize>,
    column_end: Option<usize>,
    suggested_replacement: Option<String>,
}

#[derive(Deserialize)]
struct CompilerChild {
    level: String,
    message: String,
}

pub fn parse_clippy_json(
    stdout: &str,
    stack_root: &Path,
    scope: &str,
) -> Result<Vec<Diagnostic>, String> {
    let mut diags = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let record: CargoMessage = serde_json::from_str(trimmed)
            .map_err(|err| format!("invalid cargo clippy JSON line: {err}"))?;
        if record.reason != "compiler-message" {
            continue;
        }
        let Some(msg) = record.message else {
            continue;
        };
        if !matches!(msg.level.as_str(), "error" | "warning") {
            continue;
        }
        if msg.code.is_none()
            && msg.spans.is_empty()
            && (msg.message.starts_with("aborting due to ") || msg.message.contains("emitted"))
        {
            continue;
        }

        let primary = msg
            .spans
            .iter()
            .find(|s| s.is_primary)
            .or_else(|| msg.spans.first());
        let (file, line_no, col_no, end_line, end_col) = match primary {
            Some(span) => (
                normalize_diag_path(&span.file_name, stack_root, scope),
                span.line_start.max(1),
                span.column_start.max(1),
                span.line_end,
                span.column_end,
            ),
            None => (scope.to_owned(), 1, 1, None, None),
        };
        let rule_id = msg
            .code
            .as_ref()
            .map_or("rustc", |c| c.code.as_str())
            .to_owned();
        let fix = primary
            .and_then(|s| s.suggested_replacement.as_ref())
            .filter(|s| !s.trim().is_empty())
            .map(|r| format!("Suggested replacement: `{}`", r.trim()))
            .or_else(|| {
                msg.children
                    .iter()
                    .find(|child| child.level == "help")
                    .map(|child| child.message.clone())
            })
            .unwrap_or_else(|| "Fix the reported Rust compiler or clippy diagnostic.".to_owned());

        let mut diag = adapter_diagnostic(AdapterDiagnosticInput {
            rule_id,
            domain: Domain::Correctness,
            file,
            line: line_no,
            col: col_no,
            summary: msg.message,
            why: "Rust compiler and clippy diagnostics enforce correctness and safety guarantees."
                .to_owned(),
            fix,
            do_not: "Add `#[allow(...)]` attributes to silence the diagnostic.".to_owned(),
            engine: "cargo clippy".to_owned(),
        });
        diag.end_line = end_line;
        diag.end_col = end_col;
        diags.push(diag);
    }
    Ok(diags)
}

pub(crate) fn parse_cargo_fmt_check(
    stdout: &str,
    stderr: &str,
    status: i32,
    stack_root: &Path,
    scope: &str,
    fix_cmd: &str,
) -> Vec<Diagnostic> {
    let mut seen = BTreeSet::new();
    let mut diags = Vec::new();
    for line in stdout.lines().chain(stderr.lines()) {
        if let Some(rest) = line.trim().strip_prefix("Diff in ")
            && let Some((file_part, rest_line)) = rest.split_once(':')
        {
            let line_no = rest_line
                .trim_end_matches(':')
                .parse::<usize>()
                .unwrap_or(1)
                .max(1);
            let norm = normalize_diag_path(file_part.trim(), stack_root, scope);
            if seen.insert(norm.clone()) {
                diags.push(format_diagnostic("rustfmt", &norm, line_no, fix_cmd));
            }
        }
    }
    if diags.is_empty() {
        diags.push(tool_crash_diagnostic(
            fix_cmd,
            scope,
            status,
            stdout,
            stderr,
            "rustfmt check failed",
        ));
    }
    diags
}

enum PackageEdition {
    Found(String),
    Workspace,
    MissingKey,
    NoSection,
}

pub(crate) fn resolve_rust_edition(file_abs: &Path, stack_root: &Path) -> String {
    let mut needs_workspace = false;
    let mut current = file_abs.parent();
    while let Some(dir) = current {
        let manifest = dir.join("Cargo.toml");
        if manifest.is_file()
            && let Ok(content) = std::fs::read_to_string(&manifest)
        {
            if !needs_workspace {
                match read_package_edition(&content) {
                    PackageEdition::Found(ed) => return ed,
                    PackageEdition::Workspace => needs_workspace = true,
                    // WHY: In Cargo, a `[package]` section without `edition` defaults to 2015 rather than inheriting the workspace root edition.
                    PackageEdition::MissingKey => return "2015".to_owned(),
                    PackageEdition::NoSection => {}
                }
            }
            if needs_workspace && let Some(ed) = read_workspace_package_edition(&content) {
                return ed;
            }
        }
        if dir == stack_root {
            break;
        }
        current = dir.parent();
    }
    if needs_workspace
        && let Ok(root_content) = std::fs::read_to_string(stack_root.join("Cargo.toml"))
        && let Some(ed) = read_workspace_package_edition(&root_content)
    {
        return ed;
    }
    "2015".to_owned()
}

fn read_package_edition(content: &str) -> PackageEdition {
    let mut saw_package = false;
    let mut section = String::new();
    for raw_line in content.lines() {
        let without_comment = raw_line.split('#').next().unwrap_or("").trim();
        if without_comment.is_empty() {
            continue;
        }
        if let Some(header) = without_comment
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
        {
            section = header.trim().to_owned();
            if section == "package" {
                saw_package = true;
            }
            continue;
        }
        if section != "package" {
            continue;
        }
        let Some((key, val)) = without_comment.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        if key == "edition.workspace" && val == "true" {
            return PackageEdition::Workspace;
        }
        if key == "edition" {
            if val.contains("workspace") && val.contains("true") {
                return PackageEdition::Workspace;
            }
            let unquoted = val.trim_matches('"').trim_matches('\'');
            if !unquoted.is_empty() {
                return PackageEdition::Found(unquoted.to_owned());
            }
        }
    }
    if saw_package {
        PackageEdition::MissingKey
    } else {
        PackageEdition::NoSection
    }
}

fn read_workspace_package_edition(content: &str) -> Option<String> {
    let mut section = String::new();
    for raw_line in content.lines() {
        let without_comment = raw_line.split('#').next().unwrap_or("").trim();
        if without_comment.is_empty() {
            continue;
        }
        if let Some(header) = without_comment
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
        {
            section = header.trim().to_owned();
            continue;
        }
        if section != "workspace.package" {
            continue;
        }
        let Some((key, val)) = without_comment.split_once('=') else {
            continue;
        };
        if key.trim() == "edition" {
            let unquoted = val.trim().trim_matches('"').trim_matches('\'');
            if !unquoted.is_empty() {
                return Some(unquoted.to_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_fixture(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        if let Some(parent) = path.parent()
            && let Err(err) = std::fs::create_dir_all(parent)
        {
            panic!("mkdir failed for {}: {err}", parent.display());
        }
        if let Err(err) = std::fs::write(&path, content) {
            panic!("write failed for {}: {err}", path.display());
        }
    }

    #[test]
    fn resolve_rust_edition_defaults_to_2015_when_member_package_omits_edition() {
        let tmp = match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(err) => panic!("tempdir failed: {err}"),
        };
        let root = tmp.path();
        write_fixture(
            root,
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nedition = \"2024\"\n",
        );
        write_fixture(
            root,
            "crates/legacy/Cargo.toml",
            "[package]\nname = \"legacy\"\n",
        );
        write_fixture(root, "crates/legacy/src/lib.rs", "pub fn old() {}\n");
        write_fixture(
            root,
            "crates/inherited/Cargo.toml",
            "[package]\nname = \"inherited\"\nedition.workspace = true\n",
        );
        write_fixture(root, "crates/inherited/src/lib.rs", "pub fn cur() {}\n");

        assert_eq!(
            resolve_rust_edition(&root.join("crates/legacy/src/lib.rs"), root),
            "2015"
        );
        assert_eq!(
            resolve_rust_edition(&root.join("crates/inherited/src/lib.rs"), root),
            "2024"
        );
    }
}
