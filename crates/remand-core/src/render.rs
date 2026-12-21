use std::collections::HashSet;

use serde::Serialize;

use crate::catalog::{AgentAction, Domain, RuleCatalog};
use crate::config::{Mode, OutputFormat};
use crate::diagnostic::{Diagnostic, Verdict};

pub const JSON_SCHEMA_VERSION: u32 = 1;
pub const SARIF_SCHEMA_URL: &str = "https://json.schemastore.org/sarif-2.1.0.json";
pub const SARIF_VERSION: &str = "2.1.0";

pub fn render_verdict(
    verdict: &Verdict,
    format: OutputFormat,
    max_issues: Option<usize>,
) -> String {
    match format {
        OutputFormat::Compact => render_compact(verdict, max_issues),
        OutputFormat::Json => render_json(verdict),
        OutputFormat::Sarif => render_sarif(verdict),
    }
}

fn render_compact(verdict: &Verdict, max_issues: Option<usize>) -> String {
    let total = verdict.diagnostics.len();
    let exit_code = verdict.exit_code();
    let noun = if total == 1 { "issue" } else { "issues" };

    if total == 0 {
        return format!(
            "PASS (mode={}, exit={}, 0 {noun}, {}ms)",
            verdict.mode, exit_code, verdict.elapsed_ms
        );
    }

    let limit = max_issues.unwrap_or(total).min(total);
    let mut lines = Vec::with_capacity(limit * 5 + 3);
    lines.push(format!(
        "FAIL (mode={}, exit={}, {total} {noun}, {}ms)",
        verdict.mode, exit_code, verdict.elapsed_ms
    ));

    for diag in verdict.diagnostics.iter().take(limit) {
        lines.push(format!(
            "{} [{}] [{}] {}:{}:{} — {}",
            diag.rule_id,
            domain_as_str(diag.domain),
            action_label(diag.action),
            diag.file,
            diag.line,
            diag.col,
            diag.summary
        ));
        lines.push(format!("  Why: {}", diag.why));
        lines.push(format!("  Fix: {}", diag.fix));
        lines.push(format!("  Do NOT: {}", diag.do_not));
    }

    let remaining = total.saturating_sub(limit);
    if remaining > 0 {
        lines.push(format!(
            "... and {remaining} more (run with --max-issues {total} or --format json for full list)"
        ));
    }

    lines.join("\n")
}

#[derive(Serialize)]
struct JsonVerdict<'a> {
    schema_version: u32,
    status: &'static str,
    exit_code: i32,
    mode: Mode,
    elapsed_ms: u64,
    tree_hash: &'a str,
    issue_count: usize,
    diagnostics: &'a [Diagnostic],
    ratchet_summary: &'a Option<serde_json::Value>,
    evidence_summary: &'a Option<serde_json::Value>,
}

fn render_json(verdict: &Verdict) -> String {
    let payload = JsonVerdict {
        schema_version: JSON_SCHEMA_VERSION,
        status: if verdict.diagnostics.is_empty() {
            "pass"
        } else {
            "fail"
        },
        exit_code: verdict.exit_code(),
        mode: verdict.mode,
        elapsed_ms: verdict.elapsed_ms,
        tree_hash: &verdict.tree_hash,
        issue_count: verdict.diagnostics.len(),
        diagnostics: &verdict.diagnostics,
        ratchet_summary: &verdict.ratchet_summary,
        evidence_summary: &verdict.evidence_summary,
    };
    pretty_json(&payload, "verdict json")
}

fn render_sarif(verdict: &Verdict) -> String {
    let catalog = RuleCatalog::builtin();
    let mut seen_rules = HashSet::new();
    let mut rules = Vec::new();
    let mut results = Vec::with_capacity(verdict.diagnostics.len());

    for diag in &verdict.diagnostics {
        let domain = domain_as_str(diag.domain);
        let action = action_as_str(diag.action);

        if seen_rules.insert(diag.rule_id.as_str()) {
            let short_text = catalog
                .get(&diag.rule_id)
                .map_or(diag.summary.as_str(), |spec| spec.summary.as_str());
            rules.push(serde_json::json!({
                "id": diag.rule_id,
                "shortDescription": { "text": short_text },
                "fullDescription": { "text": diag.why },
                "help": {
                    "text": format!("Why: {}\nFix: {}\nDo NOT: {}", diag.why, diag.fix, diag.do_not)
                },
                "defaultConfiguration": { "level": "error" },
                "properties": {
                    "domain": domain,
                    "action": action,
                    "engine": diag.engine
                }
            }));
        }

        let mut region = serde_json::Map::new();
        region.insert("startLine".to_owned(), serde_json::json!(diag.line.max(1)));
        region.insert("startColumn".to_owned(), serde_json::json!(diag.col.max(1)));
        if let Some(end_line) = diag.end_line.filter(|&v| v >= 1) {
            region.insert("endLine".to_owned(), serde_json::json!(end_line));
        }
        if let Some(end_col) = diag.end_col.filter(|&v| v >= 1) {
            region.insert("endColumn".to_owned(), serde_json::json!(end_col));
        }

        results.push(serde_json::json!({
            "ruleId": diag.rule_id,
            "level": "error",
            "message": {
                "text": format!(
                    "{}\nWhy: {}\nFix: {}\nDo NOT: {}",
                    diag.summary, diag.why, diag.fix, diag.do_not
                )
            },
            "locations": [{
                "physicalLocation": {
                    "artifactLocation": { "uri": diag.file },
                    "region": serde_json::Value::Object(region)
                }
            }],
            "partialFingerprints": {
                "remand/v1": diag.fingerprint
            },
            "properties": {
                "domain": domain,
                "action": action,
                "engine": diag.engine
            }
        }));
    }

    let sarif = serde_json::json!({
        "$schema": SARIF_SCHEMA_URL,
        "version": SARIF_VERSION,
        "runs": [{
            "tool": {
                "driver": {
                    "name": "remand",
                    "version": env!("CARGO_PKG_VERSION"),
                    "informationUri": "https://github.com/judexlabs/remand",
                    "rules": rules
                }
            },
            "results": results
        }]
    });
    pretty_json(&sarif, "sarif")
}

fn pretty_json<T: Serialize>(value: &T, label: &str) -> String {
    match serde_json::to_string_pretty(value) {
        Ok(rendered) => rendered,
        Err(err) => panic!("failed to serialize {label}: {err}"),
    }
}

fn domain_as_str(domain: Domain) -> &'static str {
    match domain {
        Domain::Integrity => "integrity",
        Domain::Correctness => "correctness",
        Domain::Stability => "stability",
        Domain::Contract => "contract",
        Domain::Entropy => "entropy",
    }
}

fn action_as_str(action: AgentAction) -> &'static str {
    match action {
        AgentAction::Fix => "fix",
        AgentAction::LowerRatchet => "lower_ratchet",
        AgentAction::EscalateToHuman => "escalate_to_human",
    }
}

fn action_label(action: AgentAction) -> &'static str {
    match action {
        AgentAction::Fix => "FIX",
        AgentAction::LowerRatchet => "LOWER_RATCHET",
        AgentAction::EscalateToHuman => "ESCALATE_TO_HUMAN",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{AgentAction, Domain};
    use crate::config::{Mode, OutputFormat};
    use crate::diagnostic::{Diagnostic, Verdict};

    fn sample_diag(
        rule_id: &str,
        file: &str,
        line: usize,
        col: usize,
        summary: &str,
    ) -> Diagnostic {
        match Diagnostic::from_catalog(rule_id, file, line, col, summary) {
            Some(d) => d,
            None => panic!("expected builtin rule {rule_id}"),
        }
    }

    #[test]
    fn verdict_sorts_by_domain_priority_and_assigns_deterministic_exit_codes() {
        let empty = Verdict {
            mode: Mode::Agent,
            elapsed_ms: 5,
            tree_hash: "abc".to_owned(),
            diagnostics: vec![],
            ratchet_summary: None,
            evidence_summary: None,
        };
        assert_eq!(empty.exit_code(), 0);

        let mut verdict = Verdict {
            mode: Mode::Agent,
            elapsed_ms: 12,
            tree_hash: "def".to_owned(),
            diagnostics: vec![
                sample_diag("RMD-ENT-001", "src/z.ts", 10, 1, "file too long"),
                sample_diag("RMD-TST-004", "src/b.ts", 4, 2, "fixed sleep"),
                sample_diag("RMD-CFG-001", "remand.toml", 1, 1, "config locked"),
                sample_diag("RMD-TST-004", "src/b.ts", 4, 2, "fixed sleep"),
            ],
            ratchet_summary: None,
            evidence_summary: None,
        };
        verdict.sort_and_dedup();
        assert_eq!(verdict.diagnostics.len(), 3);
        assert_eq!(verdict.diagnostics[0].domain, Domain::Integrity);
        assert_eq!(verdict.diagnostics[1].domain, Domain::Stability);
        assert_eq!(verdict.diagnostics[2].domain, Domain::Entropy);
        assert_eq!(verdict.exit_code(), 2);

        let ratchet_only = Verdict {
            mode: Mode::Agent,
            elapsed_ms: 7,
            tree_hash: "ghi".to_owned(),
            diagnostics: vec![sample_diag(
                "RMD-RAT-002",
                "remand.toml",
                1,
                1,
                "lower ratchet",
            )],
            ratchet_summary: None,
            evidence_summary: None,
        };
        assert_eq!(
            ratchet_only.diagnostics[0].action,
            AgentAction::LowerRatchet
        );
        assert_eq!(ratchet_only.exit_code(), 1);
    }

    #[test]
    fn compact_renderer_folds_beyond_max_issues_and_includes_why_fix_do_not() {
        let diagnostics: Vec<Diagnostic> = (1..=12)
            .map(|i| {
                sample_diag(
                    "RMD-INT-001",
                    "src/app.ts",
                    i,
                    1,
                    &format!("empty catch {i}"),
                )
            })
            .collect();
        let verdict = Verdict {
            mode: Mode::Agent,
            elapsed_ms: 42,
            tree_hash: "012345".to_owned(),
            diagnostics,
            ratchet_summary: None,
            evidence_summary: None,
        };
        let rendered = render_verdict(&verdict, OutputFormat::Compact, Some(10));
        assert_eq!(rendered.matches("Why:").count(), 10);
        assert_eq!(rendered.matches("Fix:").count(), 10);
        assert_eq!(rendered.matches("Do NOT:").count(), 10);
        assert!(rendered.contains("... and 2 more"));

        let folded_all = render_verdict(&verdict, OutputFormat::Compact, Some(0));
        assert_eq!(folded_all.matches("Why:").count(), 0);
        assert!(folded_all.contains("... and 12 more"));

        let empty = Verdict {
            mode: Mode::Human,
            elapsed_ms: 3,
            tree_hash: "000".to_owned(),
            diagnostics: vec![],
            ratchet_summary: None,
            evidence_summary: None,
        };
        let pass = render_verdict(&empty, OutputFormat::Compact, Some(10));
        assert!(pass.starts_with("PASS "));
        assert!(pass.contains("exit=0"));
    }

    #[test]
    fn json_renderer_emits_schema_v1_and_sarif_emits_version_2_1_0() {
        let mut d1 = sample_diag("RMD-WVR-001", "src/a.ts", 0, 0, "new waiver");
        d1.end_line = Some(2);
        d1.end_col = Some(10);
        let d2 = sample_diag("RMD-WVR-001", "src/b.ts", 5, 3, "another waiver");
        let verdict = Verdict {
            mode: Mode::Ci,
            elapsed_ms: 99,
            tree_hash: "deadbeef".to_owned(),
            diagnostics: vec![d1, d2],
            ratchet_summary: Some(serde_json::json!({ "tightened": 0 })),
            evidence_summary: Some(serde_json::json!({ "fresh": true })),
        };
        let json_str = render_verdict(&verdict, OutputFormat::Json, Some(1));
        let json: serde_json::Value = match serde_json::from_str(&json_str) {
            Ok(v) => v,
            Err(err) => panic!("invalid json output: {err}"),
        };
        assert_eq!(json["schema_version"], 1);
        assert_eq!(json["status"], "fail");
        assert_eq!(json["exit_code"], 2);
        assert_eq!(json["issue_count"], 2);
        assert_eq!(json["diagnostics"].as_array().map(Vec::len), Some(2));
        assert_eq!(json["ratchet_summary"]["tightened"], 0);
        assert_eq!(json["evidence_summary"]["fresh"], true);

        let sarif_str = render_verdict(&verdict, OutputFormat::Sarif, Some(1));
        let sarif: serde_json::Value = match serde_json::from_str(&sarif_str) {
            Ok(v) => v,
            Err(err) => panic!("invalid sarif output: {err}"),
        };
        assert_eq!(sarif["version"], "2.1.0");
        assert_eq!(
            sarif["runs"][0]["tool"]["driver"]["rules"]
                .as_array()
                .map(Vec::len),
            Some(1)
        );
        assert_eq!(
            sarif["runs"][0]["results"].as_array().map(Vec::len),
            Some(2)
        );
        assert_eq!(sarif["runs"][0]["tool"]["driver"]["name"], "remand");
        assert_eq!(
            sarif["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["region"]["startLine"],
            1
        );
        assert_eq!(
            sarif["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["region"]["startColumn"],
            1
        );
        assert_eq!(
            sarif["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["region"]["endLine"],
            2
        );
        assert_eq!(
            sarif["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["region"]["endColumn"],
            10
        );
        assert!(
            sarif["runs"][0]["results"][0]["partialFingerprints"]["remand/v1"]
                .as_str()
                .is_some_and(|s| s.len() == 64)
        );
    }
}
