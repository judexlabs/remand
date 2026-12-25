use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

const RAW_CATALOG: &str = include_str!("../catalog/rules.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    Integrity,
    Correctness,
    Stability,
    Contract,
    Entropy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Engine {
    RemandCore,
    RemandGuards,
    RemandAdapters,
    RemandLint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentAction {
    Fix,
    LowerRatchet,
    EscalateToHuman,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleSpec {
    pub id: String,
    pub domain: Domain,
    pub engine: Engine,
    pub lint_rule: Option<String>,
    pub supersedes: Vec<String>,
    pub languages: Vec<String>,
    pub default_action: AgentAction,
    pub waivable: bool,
    pub summary: String,
    pub why: String,
    pub fix: String,
    pub do_not: String,
}

pub struct RuleCatalog {
    rules: Vec<RuleSpec>,
    by_id: HashMap<String, usize>,
    by_lint_rule: HashMap<String, usize>,
}

impl RuleCatalog {
    pub fn builtin() -> &'static RuleCatalog {
        static BUILTIN: OnceLock<RuleCatalog> = OnceLock::new();
        BUILTIN.get_or_init(|| {
            let rules: Vec<RuleSpec> = match serde_json::from_str(RAW_CATALOG) {
                Ok(parsed) => parsed,
                Err(err) => panic!("built-in catalog/rules.json failed to parse: {err}"),
            };
            let mut by_id = HashMap::with_capacity(rules.len());
            let mut by_lint_rule = HashMap::new();
            for (idx, rule) in rules.iter().enumerate() {
                if by_id.insert(rule.id.clone(), idx).is_some() {
                    panic!("duplicate rule id in catalog/rules.json: {}", rule.id);
                }
                if let Some(lint_rule) = &rule.lint_rule
                    && by_lint_rule.insert(lint_rule.clone(), idx).is_some()
                {
                    panic!("duplicate lint_rule in catalog/rules.json: {lint_rule}");
                }
            }
            RuleCatalog {
                rules,
                by_id,
                by_lint_rule,
            }
        })
    }

    pub fn get(&self, id: &str) -> Option<&RuleSpec> {
        self.by_id.get(id).and_then(|&idx| self.rules.get(idx))
    }

    pub fn by_lint_rule(&self, lint_rule: &str) -> Option<&RuleSpec> {
        self.by_lint_rule
            .get(lint_rule)
            .and_then(|&idx| self.rules.get(idx))
    }

    pub fn all(&self) -> &[RuleSpec] {
        &self.rules
    }

    pub fn superseded_by_active_lint(&self) -> HashSet<&str> {
        let mut superseded = HashSet::new();
        for rule in &self.rules {
            if rule.engine == Engine::RemandLint {
                for target in &rule.supersedes {
                    superseded.insert(target.as_str());
                }
            }
        }
        superseded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_loads_all_rules_with_valid_metadata_and_supersedes() {
        let catalog = RuleCatalog::builtin();
        assert_eq!(catalog.all().len(), 31);
        assert!(catalog.get("RMD-EVD-001").is_none());
        assert!(catalog.get("RMD-EVD-002").is_none());
        assert!(catalog.get("RMD-EVD-003").is_none());
        assert!(catalog.get("RMD-EVD-004").is_none());
        let env_rule = match catalog.get("RMD-ENV-001") {
            Some(r) => r,
            None => panic!("expected RMD-ENV-001"),
        };
        assert!(env_rule.fix.contains("remand tools sync"));
        assert_eq!(catalog.get("RMD-CFG-001").map(|r| r.waivable), Some(false));
        assert_eq!(catalog.get("RMD-WVR-001").map(|r| r.waivable), Some(true));
        assert_eq!(catalog.get("RMD-TST-001").map(|r| r.waivable), Some(false));
        assert_eq!(catalog.get("RMD-TST-002").map(|r| r.waivable), Some(true));
        assert_eq!(catalog.get("RMD-TST-004").map(|r| r.waivable), Some(false));
        assert_eq!(catalog.get("RMD-TST-005").map(|r| r.waivable), Some(false));
        assert_eq!(catalog.get("RMD-CMT-001").map(|r| r.waivable), Some(true));
        assert_eq!(catalog.get("RMD-TS-012").map(|r| r.waivable), Some(true));
        assert_eq!(catalog.get("RMD-TS-013").map(|r| r.waivable), Some(true));
        assert_eq!(
            catalog.get("RMD-RAT-002").map(|r| r.default_action),
            Some(AgentAction::LowerRatchet)
        );
        assert_eq!(
            catalog.get("RMD-CFG-001").map(|r| r.default_action),
            Some(AgentAction::EscalateToHuman)
        );
        assert_eq!(
            catalog.get("RMD-ENV-001").map(|r| r.default_action),
            Some(AgentAction::EscalateToHuman)
        );

        let mut seen_ids = HashSet::new();
        for rule in catalog.all() {
            assert!(
                seen_ids.insert(rule.id.as_str()),
                "duplicate rule id {}",
                rule.id
            );
            assert!(
                !rule.summary.trim().is_empty(),
                "missing summary for {}",
                rule.id
            );
            assert!(!rule.why.trim().is_empty(), "missing why for {}", rule.id);
            assert!(!rule.fix.trim().is_empty(), "missing fix for {}", rule.id);
            assert!(
                !rule.do_not.trim().is_empty(),
                "missing do_not for {}",
                rule.id
            );
            for target in &rule.supersedes {
                assert!(
                    catalog.get(target).is_some(),
                    "broken supersedes {} -> {}",
                    rule.id,
                    target
                );
            }
        }

        let mut seen_lint_rules = HashSet::new();
        for (rule, lint_rule) in catalog
            .all()
            .iter()
            .filter_map(|rule| rule.lint_rule.as_deref().map(|lint| (rule, lint)))
        {
            assert!(
                seen_lint_rules.insert(lint_rule),
                "duplicate lint_rule {}",
                lint_rule
            );
            assert_eq!(
                catalog.by_lint_rule(lint_rule).map(|r| r.id.as_str()),
                Some(rule.id.as_str())
            );
        }
        assert!(!seen_lint_rules.is_empty());

        let superseded = catalog.superseded_by_active_lint();
        assert!(superseded.contains("RMD-TST-004"));
        assert!(superseded.contains("RMD-TST-005"));
        assert!(superseded.contains("RMD-INT-001"));
        assert!(superseded.contains("RMD-INT-002"));
        assert!(superseded.contains("RMD-INT-003"));
        assert!(superseded.contains("RMD-CMT-001"));
        assert!(!superseded.contains("RMD-WVR-001"));
    }

    #[test]
    fn domain_ordering_matches_triage_priority() {
        assert!(Domain::Integrity < Domain::Correctness);
        assert!(Domain::Correctness < Domain::Stability);
        assert!(Domain::Stability < Domain::Contract);
        assert!(Domain::Contract < Domain::Entropy);
    }

    #[test]
    fn by_lint_rule_maps_all_fifteen_ts_rules() {
        let catalog = RuleCatalog::builtin();
        let lint_rules: Vec<_> = catalog
            .all()
            .iter()
            .filter(|r| r.engine == Engine::RemandLint)
            .collect();
        assert_eq!(lint_rules.len(), 15);
        assert_eq!(
            catalog
                .by_lint_rule("no-fixed-sleep")
                .map(|r| r.id.as_str()),
            Some("RMD-TS-002")
        );
        assert_eq!(
            catalog
                .by_lint_rule("no-unsafe-type-escape")
                .map(|r| r.waivable),
            Some(true)
        );
        assert_eq!(catalog.by_lint_rule("does-not-exist"), None);
    }
}
