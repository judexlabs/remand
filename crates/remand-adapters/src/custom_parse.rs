use std::path::{Path, PathBuf};

use regex::Regex;
use remand_core::catalog::Domain;
use remand_core::config::{CustomLanguageConfig, CustomLintConfig};
use remand_core::diagnostic::Diagnostic;
use serde_json::Value;

use crate::DetectedStack;
use crate::process::{
    AdapterDiagnosticInput, adapter_diagnostic, normalize_diag_path, path_to_posix,
    truncate_snippet,
};

const MAX_SNIPPET_CHARS: usize = 240;

const GENERIC_JSON_ARRAY_KEYS: &[&str] = &[
    "diagnostics",
    "issues",
    "findings",
    "results",
    "errors",
    "messages",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomDiagDefaults {
    pub why: String,
    pub fix: String,
    pub do_not: String,
}

impl CustomDiagDefaults {
    pub fn from_lint_config(lang_id: &str, lint: &CustomLintConfig) -> Self {
        Self {
            why: non_empty_or_owned(
                lint.why.as_deref(),
                format!("Custom linter for `{lang_id}` reported a violation."),
            ),
            fix: non_empty_or_owned(
                lint.fix.as_deref(),
                format!("Fix the reported `{lang_id}` lint diagnostic."),
            ),
            do_not: non_empty_or_owned(
                lint.do_not.as_deref(),
                format!(
                    "Suppress or ignore `{lang_id}` lint findings without fixing the root cause."
                ),
            ),
        }
    }
}

pub fn parse_sarif_diagnostics(
    stdout: &str,
    stack_root: &Path,
    scope: &str,
    lang_id: &str,
    defaults: &CustomDiagDefaults,
) -> Result<Vec<Diagnostic>, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err(format!("empty SARIF output from `{lang_id}`"));
    }
    let root: Value =
        serde_json::from_str(trimmed).map_err(|err| format!("invalid SARIF JSON: {err}"))?;
    let Some(runs) = root.get("runs").and_then(Value::as_array) else {
        return Err("SARIF JSON missing `runs` array".to_owned());
    };

    let (default_why, default_fix, default_do_not) = resolved_defaults(lang_id, defaults);
    let mut diagnostics = Vec::new();
    for run in runs {
        let engine = run
            .get("tool")
            .and_then(|t| t.get("driver"))
            .and_then(|d| d.get("name"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(lang_id);
        let Some(raw_results) = run.get("results") else {
            continue;
        };
        if raw_results.is_null() {
            continue;
        }
        let Some(results) = raw_results.as_array() else {
            return Err("SARIF run `results` field must be an array or null".to_owned());
        };
        for item in results {
            diagnostics.push(sarif_result_to_diag(
                item,
                stack_root,
                scope,
                lang_id,
                engine,
                (&default_why, &default_fix, &default_do_not),
            ));
        }
    }
    Ok(diagnostics)
}

pub fn parse_generic_json_diagnostics(
    stdout: &str,
    stack_root: &Path,
    scope: &str,
    lang_id: &str,
    defaults: &CustomDiagDefaults,
) -> Result<Vec<Diagnostic>, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Err(format!("empty JSON output from `{lang_id}`"));
    }
    let root: Value =
        serde_json::from_str(trimmed).map_err(|err| format!("invalid JSON output: {err}"))?;
    let items = extract_generic_json_items(&root)?;
    let (default_why, default_fix, default_do_not) = resolved_defaults(lang_id, defaults);

    let mut diagnostics = Vec::with_capacity(items.len());
    for item in items {
        diagnostics.push(generic_json_item_to_diag(
            item,
            stack_root,
            scope,
            lang_id,
            (&default_why, &default_fix, &default_do_not),
        ));
    }
    Ok(diagnostics)
}

pub fn parse_regex_diagnostics(
    output: &str,
    pattern: &str,
    stack_root: &Path,
    scope: &str,
    lang_id: &str,
    defaults: &CustomDiagDefaults,
) -> Result<Vec<Diagnostic>, String> {
    let compiled = Regex::new(pattern).map_err(|err| format!("invalid regex: {err}"))?;
    let has_file = compiled.capture_names().flatten().any(|n| n == "file");
    let has_message = compiled.capture_names().flatten().any(|n| n == "message");
    if !has_file || !has_message {
        return Err("regex must define named capture groups `file` and `message`".to_owned());
    }

    let (default_why, default_fix, default_do_not) = resolved_defaults(lang_id, defaults);
    let mut diagnostics = Vec::new();
    for line in output.lines() {
        let Some(caps) = compiled.captures(line) else {
            continue;
        };
        let raw_file = caps
            .name("file")
            .map(|m| m.as_str().trim())
            .unwrap_or(scope);
        let summary = caps
            .name("message")
            .map(|m| m.as_str().trim())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{lang_id} lint issue detected"));
        let line_no = caps
            .name("line")
            .and_then(|m| m.as_str().parse::<usize>().ok())
            .unwrap_or(1)
            .max(1);
        let col_no = caps
            .name("col")
            .and_then(|m| m.as_str().parse::<usize>().ok())
            .unwrap_or(1)
            .max(1);
        let rule_id = caps
            .name("rule")
            .map(|m| m.as_str().trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(lang_id)
            .to_owned();

        diagnostics.push(adapter_diagnostic(AdapterDiagnosticInput {
            rule_id,
            domain: Domain::Correctness,
            file: normalize_diag_path(raw_file, stack_root, scope),
            line: line_no,
            col: col_no,
            summary,
            why: default_why.clone(),
            fix: default_fix.clone(),
            do_not: default_do_not.clone(),
            engine: lang_id.to_owned(),
        }));
    }
    Ok(diagnostics)
}

fn sarif_result_to_diag(
    item: &Value,
    stack_root: &Path,
    scope: &str,
    lang_id: &str,
    engine: &str,
    defaults: (&str, &str, &str),
) -> Diagnostic {
    let rule_id = item
        .get("ruleId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(lang_id)
        .to_owned();
    let summary = item
        .get("message")
        .and_then(|m| str_field(m, &["text", "markdown"]))
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{lang_id} lint issue detected"));
    let physical = item
        .get("locations")
        .and_then(Value::as_array)
        .and_then(|locs| locs.first())
        .and_then(|loc| loc.get("physicalLocation"));
    let raw_file = physical
        .and_then(|p| p.get("artifactLocation"))
        .and_then(|a| a.get("uri"))
        .and_then(Value::as_str)
        .map(strip_file_uri)
        .unwrap_or(scope);
    let region = physical.and_then(|p| p.get("region"));
    let line = region
        .and_then(|r| usize_field(r, &["startLine"]))
        .unwrap_or(1)
        .max(1);
    let col = region
        .and_then(|r| usize_field(r, &["startColumn"]))
        .unwrap_or(1)
        .max(1);
    let mut diag = adapter_diagnostic(AdapterDiagnosticInput {
        rule_id,
        domain: Domain::Correctness,
        file: normalize_diag_path(raw_file, stack_root, scope),
        line,
        col,
        summary,
        why: defaults.0.to_owned(),
        fix: defaults.1.to_owned(),
        do_not: defaults.2.to_owned(),
        engine: engine.to_owned(),
    });
    diag.end_line = region
        .and_then(|r| usize_field(r, &["endLine"]))
        .filter(|n| *n >= 1);
    diag.end_col = region
        .and_then(|r| usize_field(r, &["endColumn"]))
        .filter(|n| *n >= 1);
    diag
}

fn generic_json_item_to_diag(
    item: &Value,
    stack_root: &Path,
    scope: &str,
    lang_id: &str,
    defaults: (&str, &str, &str),
) -> Diagnostic {
    let nested_loc = item
        .get("location")
        .or_else(|| item.get("pos"))
        .or_else(|| item.get("position"));
    let raw_file = str_field(item, &["file", "filename", "filepath", "path", "uri"])
        .or_else(|| {
            nested_loc
                .and_then(|loc| str_field(loc, &["file", "filename", "filepath", "path", "uri"]))
        })
        .map(strip_file_uri)
        .unwrap_or(scope);
    let line = usize_field(
        item,
        &[
            "line",
            "line_no",
            "lineno",
            "start_line",
            "startLine",
            "row",
        ],
    )
    .or_else(|| nested_loc.and_then(|loc| usize_field(loc, &["line", "startLine", "row"])))
    .unwrap_or(1)
    .max(1);
    let col = usize_field(
        item,
        &[
            "col",
            "column",
            "col_no",
            "colno",
            "start_col",
            "startColumn",
            "start_column",
        ],
    )
    .or_else(|| nested_loc.and_then(|loc| usize_field(loc, &["col", "column", "startColumn"])))
    .unwrap_or(1)
    .max(1);
    let rule_id = str_field(
        item,
        &["rule", "rule_id", "ruleId", "code", "id", "check", "linter"],
    )
    .filter(|s| !s.is_empty())
    .unwrap_or(lang_id)
    .to_owned();
    let summary = str_field(item, &["message", "msg", "summary", "text", "description"])
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{lang_id} lint issue detected"));

    adapter_diagnostic(AdapterDiagnosticInput {
        rule_id,
        domain: Domain::Correctness,
        file: normalize_diag_path(raw_file, stack_root, scope),
        line,
        col,
        summary,
        why: non_empty_or_owned(str_field(item, &["why"]), defaults.0.to_owned()),
        fix: non_empty_or_owned(str_field(item, &["fix"]), defaults.1.to_owned()),
        do_not: non_empty_or_owned(str_field(item, &["do_not"]), defaults.2.to_owned()),
        engine: lang_id.to_owned(),
    })
}

fn extract_generic_json_items(root: &Value) -> Result<&[Value], String> {
    if let Some(arr) = root.as_array() {
        return Ok(arr.as_slice());
    }
    let Some(obj) = root.as_object() else {
        return Err("JSON lint output must be an array or object".to_owned());
    };
    for key in GENERIC_JSON_ARRAY_KEYS {
        if let Some(val) = obj.get(*key) {
            if val.is_null() {
                return Ok(&[]);
            }
            return val
                .as_array()
                .map(Vec::as_slice)
                .ok_or_else(|| format!("JSON `{key}` field must be an array or null"));
        }
    }
    Err(
        "JSON lint object missing diagnostics array (`diagnostics`/`issues`/`findings`/`results`/`errors`/`messages`)"
            .to_owned(),
    )
}

fn strip_file_uri(raw: &str) -> &str {
    let Some(rest) = raw.strip_prefix("file://") else {
        return raw;
    };
    if rest.starts_with('/') && rest.as_bytes().get(2) == Some(&b':') {
        &rest[1..]
    } else {
        rest
    }
}

fn resolved_defaults(lang_id: &str, defaults: &CustomDiagDefaults) -> (String, String, String) {
    (
        non_empty_or_owned(
            Some(defaults.why.as_str()),
            format!("Custom linter for `{lang_id}` reported a violation."),
        ),
        non_empty_or_owned(
            Some(defaults.fix.as_str()),
            format!("Fix the reported `{lang_id}` lint diagnostic."),
        ),
        non_empty_or_owned(
            Some(defaults.do_not.as_str()),
            format!("Suppress or ignore `{lang_id}` lint findings without fixing the root cause."),
        ),
    )
}

fn non_empty_or_owned(value: Option<&str>, fallback: String) -> String {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or(fallback)
}

fn str_field<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| value.get(*k).and_then(Value::as_str))
}

fn usize_field(value: &Value, keys: &[&str]) -> Option<usize> {
    keys.iter()
        .find_map(|k| value.get(*k).and_then(Value::as_u64))
        .and_then(|n| usize::try_from(n).ok())
}

pub(crate) fn has_changed_manifest_in_scope(
    stack: &DetectedStack,
    files: &[PathBuf],
    manifests: &[String],
) -> bool {
    let scope_prefix = format!("{}/", stack.scope);
    files.iter().any(|path| {
        let rel = if path.is_absolute() {
            let Ok(stripped) = path.strip_prefix(&stack.root) else {
                return false;
            };
            path_to_posix(stripped)
        } else {
            let norm = path_to_posix(path);
            if stack.scope == "." {
                norm
            } else if let Some(rest) = norm.strip_prefix(&scope_prefix) {
                rest.to_owned()
            } else {
                return false;
            }
        };
        let file_name = rel.rsplit('/').next().unwrap_or(&rel);
        manifests.iter().any(|m| m == file_name || m == &rel)
    })
}

pub(crate) fn summarize_output(stdout: &str, stderr: &str) -> String {
    if !stderr.trim().is_empty() {
        truncate_snippet(stderr, MAX_SNIPPET_CHARS)
    } else if !stdout.trim().is_empty() {
        truncate_snippet(stdout, MAX_SNIPPET_CHARS)
    } else {
        "no output captured".to_owned()
    }
}

pub(crate) fn format_fix_command_display(
    command: &[String],
    lang_cfg: &CustomLanguageConfig,
    lang_id: &str,
) -> String {
    let bin_name = lang_cfg
        .tool
        .as_ref()
        .map(|t| t.bin.as_str())
        .unwrap_or(lang_id);
    command
        .iter()
        .map(|tok| match tok.as_str() {
            "{bin}" => bin_name,
            "{files}" => ".",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" ")
}
