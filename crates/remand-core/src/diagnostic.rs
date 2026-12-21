use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::catalog::{AgentAction, Domain, Engine, RuleCatalog};
use crate::config::Mode;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub rule_id: String,
    pub domain: Domain,
    pub action: AgentAction,
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub end_line: Option<usize>,
    pub end_col: Option<usize>,
    pub summary: String,
    pub why: String,
    pub fix: String,
    pub do_not: String,
    pub engine: String,
    pub fingerprint: String,
}

impl Diagnostic {
    pub fn from_catalog(
        rule_id: &str,
        file: impl Into<String>,
        line: usize,
        col: usize,
        summary: impl Into<String>,
    ) -> Option<Self> {
        let spec = RuleCatalog::builtin().get(rule_id)?;
        let file = file.into();
        let raw_summary = summary.into();
        let summary = if raw_summary.trim().is_empty() {
            spec.summary.clone()
        } else {
            raw_summary
        };
        let fingerprint = compute_fingerprint(&spec.id, &file, line, &summary);
        Some(Self {
            rule_id: spec.id.clone(),
            domain: spec.domain,
            action: spec.default_action,
            file,
            line,
            col,
            end_line: None,
            end_col: None,
            summary,
            why: spec.why.clone(),
            fix: spec.fix.clone(),
            do_not: spec.do_not.clone(),
            engine: engine_as_str(spec.engine).to_owned(),
            fingerprint,
        })
    }
}

pub fn compute_fingerprint(rule_id: &str, file: &str, line: usize, summary: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(rule_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(file.as_bytes());
    hasher.update(b"\0");
    hasher.update(line.to_string().as_bytes());
    hasher.update(b"\0");
    hasher.update(summary.as_bytes());
    hasher.finalize().to_hex().to_string()
}

fn engine_as_str(engine: Engine) -> &'static str {
    match engine {
        Engine::RemandCore => "remand-core",
        Engine::RemandGuards => "remand-guards",
        Engine::RemandAdapters => "remand-adapters",
        Engine::RemandLint => "remand-lint",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdict {
    pub mode: Mode,
    pub elapsed_ms: u64,
    pub tree_hash: String,
    pub diagnostics: Vec<Diagnostic>,
    pub ratchet_summary: Option<serde_json::Value>,
    pub evidence_summary: Option<serde_json::Value>,
}

impl Verdict {
    pub fn exit_code(&self) -> i32 {
        if self.diagnostics.is_empty() {
            0
        } else if self
            .diagnostics
            .iter()
            .any(|d| d.action == AgentAction::EscalateToHuman)
        {
            2
        } else {
            1
        }
    }

    pub fn sort_and_dedup(&mut self) {
        self.diagnostics.sort_by(|a, b| {
            (a.domain, a.file.as_str(), a.line, a.col, a.rule_id.as_str()).cmp(&(
                b.domain,
                b.file.as_str(),
                b.line,
                b.col,
                b.rule_id.as_str(),
            ))
        });
        let mut seen = HashSet::with_capacity(self.diagnostics.len());
        self.diagnostics.retain(|d| {
            seen.insert((d.rule_id.clone(), d.file.clone(), d.line, d.summary.clone()))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_catalog_populates_fields_and_computes_deterministic_blake3_fingerprint() {
        assert!(Diagnostic::from_catalog("RMD-DOES-NOT-EXIST", "a.ts", 1, 1, "x").is_none());

        let d1 = match Diagnostic::from_catalog("RMD-INT-001", "src/a.ts", 10, 2, "") {
            Some(d) => d,
            None => panic!("expected RMD-INT-001 in builtin catalog"),
        };
        assert!(!d1.summary.trim().is_empty());
        assert_eq!(d1.engine, "remand-guards");
        assert_eq!(d1.fingerprint.len(), 64);

        let d2 = match Diagnostic::from_catalog("RMD-INT-001", "src/a.ts", 10, 8, &d1.summary) {
            Some(d) => d,
            None => panic!("expected RMD-INT-001 in builtin catalog"),
        };
        assert_eq!(d1.fingerprint, d2.fingerprint);

        let d3 = match Diagnostic::from_catalog("RMD-INT-001", "src/a.ts", 11, 2, &d1.summary) {
            Some(d) => d,
            None => panic!("expected RMD-INT-001 in builtin catalog"),
        };
        assert_ne!(d1.fingerprint, d3.fingerprint);
    }
}
