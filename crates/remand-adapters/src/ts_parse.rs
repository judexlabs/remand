use std::path::Path;

use remand_core::catalog::{Domain, RuleCatalog};
use remand_core::diagnostic::{Diagnostic, compute_fingerprint};
use serde::Deserialize;

use crate::process::{
    AdapterDiagnosticInput, adapter_diagnostic, format_diagnostic, normalize_diag_path,
    tool_crash_diagnostic,
};

pub(crate) fn parse_fmt_check_output(
    tool: &str,
    stdout: &str,
    stderr: &str,
    status: i32,
    stack_root: &Path,
    scope: &str,
    extensions: &[&str],
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for line in stdout.lines().chain(stderr.lines()) {
        let trimmed = line.trim();
        let path_like = trimmed.strip_prefix("Would reformat: ").or_else(|| {
            let candidate = strip_trailing_duration(trimmed);
            if extensions.iter().any(|ext| candidate.ends_with(ext)) && !candidate.contains(' ') {
                Some(candidate)
            } else {
                None
            }
        });
        if let Some(file) = path_like {
            let norm = normalize_diag_path(file, stack_root, scope);
            diags.push(format_diagnostic(tool, &norm, 1, tool));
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

fn strip_trailing_duration(line: &str) -> &str {
    let Some(without_close) = line.strip_suffix(')') else {
        return line;
    };
    let Some((candidate, duration)) = without_close.rsplit_once(" (") else {
        return line;
    };
    if is_duration_token(duration) {
        candidate
    } else {
        line
    }
}

fn is_duration_token(token: &str) -> bool {
    const UNITS: &[&str] = &["ns", "us", "µs", "μs", "ms", "s"];
    let Some(num) = UNITS.iter().find_map(|unit| token.strip_suffix(unit)) else {
        return false;
    };
    if num.is_empty() {
        return false;
    }
    let mut saw_digit = false;
    let mut dots = 0usize;
    for b in num.bytes() {
        if b.is_ascii_digit() {
            saw_digit = true;
        } else if b == b'.' {
            dots += 1;
            if dots > 1 {
                return false;
            }
        } else {
            return false;
        }
    }
    saw_digit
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
        let headline = strip_remand_lint_guidance(&input.message);
        let summary = if headline.is_empty() {
            spec.summary.clone()
        } else {
            headline.to_owned()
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

fn strip_remand_lint_guidance(message: &str) -> &str {
    let trimmed = message.trim();
    match trimmed.find("\nWhy:") {
        Some(idx) => trimmed[..idx].trim_end(),
        None => trimmed,
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_oxlint_json_strips_duplicate_remand_lint_guidance_for_lf_and_crlf() {
        let json = r#"{
            "diagnostics": [
                {
                    "message": "Module exports 7 symbols (max 6).\nWhy: Wide surface.\nFix: Split it.\nDo NOT: Bundle.",
                    "code": "remand-lint(max-exports-per-module)",
                    "filename": "src/index.ts",
                    "labels": [{ "span": { "line": 1, "column": 1 } }]
                },
                {
                    "message": "Avoid fixed sleep.\r\nWhy: Flaky.\r\nFix: Await signal.\r\nDo NOT: Raise timeout.",
                    "code": "remand-lint/no-fixed-sleep",
                    "filename": "tests/a.test.ts",
                    "labels": [{ "span": { "line": 2, "column": 3 } }]
                }
            ]
        }"#;
        let diags = match parse_oxlint_json(json, Path::new("/repo"), ".") {
            Ok(list) => list,
            Err(err) => panic!("expected valid oxlint json: {err}"),
        };
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].rule_id, "RMD-TS-014");
        assert_eq!(diags[0].summary, "Module exports 7 symbols (max 6).");
        assert!(!diags[0].summary.contains("Why:"));
        assert!(!diags[0].why.is_empty());
        assert!(!diags[0].fix.is_empty());
        assert!(!diags[0].do_not.is_empty());
        assert_eq!(diags[1].rule_id, "RMD-TS-002");
        assert_eq!(diags[1].summary, "Avoid fixed sleep.");
        assert!(!diags[1].summary.contains("Why:"));
    }

    #[test]
    fn parse_fmt_check_output_handles_vp_fmt_duration_lines() {
        let stdout = concat!(
            "Checking formatting...\n",
            "scratch-fmt.ts (3ms)\n",
            "apps/web/src/a.tsx (12.4ms)\n",
            "Format issues found in above 2 files. Run without `--check` to fix.\n",
            "Finished in 17ms on 2 files using 8 threads.\n",
        );
        let diags = parse_fmt_check_output(
            "vp fmt",
            stdout,
            "",
            1,
            Path::new("/repo"),
            ".",
            &[".ts", ".tsx"],
        );
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].rule_id, "vp fmt/format");
        assert_eq!(diags[0].file, "scratch-fmt.ts");
        assert!(diags[0].fix.contains("vp fmt"));
        assert_eq!(diags[1].rule_id, "vp fmt/format");
        assert_eq!(diags[1].file, "apps/web/src/a.tsx");
        assert!(diags[1].fix.contains("vp fmt"));
    }

    #[test]
    fn parse_fmt_check_output_handles_would_reformat_and_bare_paths() {
        let stdout = "Would reformat: src/a.ts\nsrc/b.ts\n";
        let diags =
            parse_fmt_check_output("oxfmt", stdout, "", 1, Path::new("/repo"), ".", &[".ts"]);
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].rule_id, "oxfmt/format");
        assert_eq!(diags[0].file, "src/a.ts");
        assert_eq!(diags[1].rule_id, "oxfmt/format");
        assert_eq!(diags[1].file, "src/b.ts");
    }

    #[test]
    fn parse_fmt_check_output_falls_back_to_crash_on_unmatched_error() {
        let diags = parse_fmt_check_output(
            "vp fmt",
            "",
            "error: invalid formatter configuration",
            2,
            Path::new("/repo"),
            ".",
            &[".ts"],
        );
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].rule_id, "adapter/vp fmt/crash");
    }
}
