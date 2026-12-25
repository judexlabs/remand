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
