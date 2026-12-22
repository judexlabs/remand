use std::path::Path;

use remand_core::catalog::{Domain, RuleCatalog};
use remand_core::diagnostic::{Diagnostic, compute_fingerprint};
use serde::Deserialize;

use crate::process::{
    AdapterDiagnosticInput, adapter_diagnostic, format_diagnostic, normalize_diag_path,
    tool_crash_diagnostic,
};
use crate::ts::TS_EXTENSIONS;

pub(crate) fn parse_fmt_check_output(
    tool: &str,
    stdout: &str,
    stderr: &str,
    status: i32,
    stack_root: &Path,
    scope: &str,
) -> Vec<Diagnostic> {
    let fix_cmd = if tool == "vp" { "vp fmt" } else { "oxfmt" };
    let mut diags = Vec::new();
    for line in stdout.lines().chain(stderr.lines()) {
        let trimmed = line.trim();
        let path_like = trimmed.strip_prefix("Would reformat: ").or_else(|| {
            if TS_EXTENSIONS.iter().any(|ext| trimmed.ends_with(ext)) && !trimmed.contains(' ') {
                Some(trimmed)
            } else {
                None
            }
        });
        if let Some(file) = path_like {
            let norm = normalize_diag_path(file, stack_root, scope);
            diags.push(format_diagnostic(tool, &norm, 1, fix_cmd));
        }
    }
    if diags.is_empty() {
        diags.push(tool_crash_diagnostic(
            tool,
            scope,
            status,
            stdout,
            stderr,
            "formatter check failed",
        ));
    }
    diags
}

#[derive(Deserialize)]
struct OxlintEnvelope {
    diagnostics: Vec<OxlintDiag>,
}

#[derive(Deserialize)]
struct OxlintDiag {
    message: String,
    code: Option<String>,
    filename: Option<String>,
    help: Option<String>,
    #[serde(default)]
    labels: Vec<OxlintLabel>,
}

#[derive(Deserialize)]
struct OxlintLabel {
    span: Option<OxlintSpan>,
}

#[derive(Deserialize)]
struct OxlintSpan {
    line: Option<usize>,
    column: Option<usize>,
}

pub fn parse_oxlint_json(
    stdout: &str,
    stack_root: &Path,
    scope: &str,
) -> Result<Vec<Diagnostic>, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err("empty JSON output from oxlint".to_owned());
    }
    let items: Vec<OxlintDiag> = if trimmed.starts_with('[') {
        serde_json::from_str(trimmed).map_err(|err| format!("invalid oxlint JSON: {err}"))?
    } else {
        let env: OxlintEnvelope =
            serde_json::from_str(trimmed).map_err(|err| format!("invalid oxlint JSON: {err}"))?;
        env.diagnostics
    };

    let mut diags = Vec::with_capacity(items.len());
    for item in items {
        let span = item.labels.first().and_then(|l| l.span.as_ref());
        let line = span.and_then(|s| s.line).unwrap_or(1).max(1);
        let col = span.and_then(|s| s.column).unwrap_or(1).max(1);
        let raw_file = item.filename.as_deref().unwrap_or(scope);
        let file = normalize_diag_path(raw_file, stack_root, scope);
        let code = item.code.as_deref().unwrap_or("oxlint");
        let fix = item
            .help
            .as_deref()
            .unwrap_or("Fix the reported JS/TS lint diagnostic.");
        diags.push(map_js_lint_diagnostic(JsLintDiagnosticInput {
            code,
            file,
            line,
            col,
            end_line: None,
            end_col: None,
            message: item.message,
            default_fix: fix,
            fallback_engine: "oxlint",
        }));
    }
    Ok(diags)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EslintFileResult {
    file_path: String,
    #[serde(default)]
    messages: Vec<EslintMessage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EslintMessage {
    rule_id: Option<String>,
    severity: u8,
    message: String,
    line: Option<usize>,
    column: Option<usize>,
    end_line: Option<usize>,
    end_column: Option<usize>,
}

pub fn parse_eslint_json(
    stdout: &str,
    stack_root: &Path,
    scope: &str,
) -> Result<Vec<Diagnostic>, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err("empty JSON output from eslint".to_owned());
    }
    let files: Vec<EslintFileResult> =
        serde_json::from_str(trimmed).map_err(|err| format!("invalid eslint JSON: {err}"))?;
    let mut diags = Vec::new();
    for file_entry in files {
        let file = normalize_diag_path(&file_entry.file_path, stack_root, scope);
        for msg in file_entry.messages {
            if msg.severity == 0 {
                continue;
            }
            let code = msg.rule_id.as_deref().unwrap_or("eslint/parse-error");
            diags.push(map_js_lint_diagnostic(JsLintDiagnosticInput {
                code,
                file: file.clone(),
                line: msg.line.unwrap_or(1).max(1),
                col: msg.column.unwrap_or(1).max(1),
                end_line: msg.end_line,
                end_col: msg.end_column,
                message: msg.message,
                default_fix: "Fix the reported ESLint diagnostic.",
                fallback_engine: "eslint",
            }));
        }
    }
    Ok(diags)
}

struct JsLintDiagnosticInput<'a> {
    code: &'a str,
    file: String,
    line: usize,
    col: usize,
    end_line: Option<usize>,
    end_col: Option<usize>,
    message: String,
    default_fix: &'a str,
    fallback_engine: &'a str,
}

fn map_js_lint_diagnostic(input: JsLintDiagnosticInput<'_>) -> Diagnostic {
    let mut diag = if let Some(rule_name) = extract_remand_lint_rule(input.code)
        && let Some(spec) = RuleCatalog::builtin().by_lint_rule(rule_name)
    {
        let summary = if input.message.trim().is_empty() {
            spec.summary.clone()
        } else {
            input.message
        };
        let fingerprint = compute_fingerprint(&spec.id, &input.file, input.line, &summary);
        Diagnostic {
            rule_id: spec.id.clone(),
            domain: spec.domain,
            action: spec.default_action,
            file: input.file,
            line: input.line,
            col: input.col,
            end_line: input.end_line,
            end_col: input.end_col,
            summary,
            why: spec.why.clone(),
            fix: spec.fix.clone(),
            do_not: spec.do_not.clone(),
            engine: "remand-lint".to_owned(),
            fingerprint,
        }
    } else {
        adapter_diagnostic(AdapterDiagnosticInput {
            rule_id: input.code.to_owned(),
            domain: Domain::Correctness,
            file: input.file,
            line: input.line,
            col: input.col,
            summary: input.message,
            why: "Native JS/TS linting detected a defect that must be resolved.".to_owned(),
            fix: input.default_fix.to_owned(),
            do_not: "Disable the lint rule or add inline suppression directives.".to_owned(),
            engine: input.fallback_engine.to_owned(),
        })
    };
    diag.end_line = input.end_line;
    diag.end_col = input.end_col;
    diag
}

fn extract_remand_lint_rule(code: &str) -> Option<&str> {
    for prefix in ["@judexlabs/remand-lint/", "remand-lint/"] {
        if let Some(rest) = code.strip_prefix(prefix) {
            return Some(rest);
        }
    }
    for prefix in ["@judexlabs/remand-lint(", "remand-lint("] {
        if let Some(rest) = code.strip_prefix(prefix)
            && let Some(name) = rest.strip_suffix(')')
        {
            return Some(name);
        }
    }
    None
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VitestJson {
    num_passed_tests: usize,
    num_failed_tests: usize,
    #[serde(default)]
    num_pending_tests: usize,
    #[serde(default)]
    num_todo_tests: usize,
}

pub(crate) fn parse_vitest_json(stdout: &str) -> Result<(usize, usize, usize), String> {
    let parsed: VitestJson =
        serde_json::from_str(stdout.trim()).map_err(|err| format!("invalid vitest JSON: {err}"))?;
    Ok((
        parsed.num_passed_tests,
        parsed.num_failed_tests,
        parsed.num_pending_tests + parsed.num_todo_tests,
    ))
}

pub(crate) fn parse_tap_summary(stdout: &str) -> Result<(usize, usize, usize), String> {
    let mut pass = None;
    let mut fail = None;
    let mut skipped = 0usize;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(n) = trimmed.strip_prefix("# pass ") {
            pass = n.trim().parse::<usize>().ok();
        } else if let Some(n) = trimmed.strip_prefix("# fail ") {
            fail = n.trim().parse::<usize>().ok();
        } else if let Some(n) = trimmed.strip_prefix("# skipped ") {
            skipped = skipped.saturating_add(n.trim().parse::<usize>().unwrap_or(0));
        } else if let Some(n) = trimmed.strip_prefix("# todo ") {
            skipped = skipped.saturating_add(n.trim().parse::<usize>().unwrap_or(0));
        }
    }
    match (pass, fail) {
        (Some(p), Some(f)) => Ok((p, f, skipped)),
        _ => Err("missing TAP summary counts from node --test".to_owned()),
    }
}
