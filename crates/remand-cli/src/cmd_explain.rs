use remand_core::catalog::{AgentAction, Domain, Engine, RuleCatalog};

use crate::runner::CliError;

pub fn run_explain(rule_id: &str) -> Result<String, CliError> {
    let Some(spec) = RuleCatalog::builtin().get(rule_id) else {
        return Err(CliError::UnknownRule {
            rule_id: rule_id.to_owned(),
        });
    };

    let mut lines = vec![
        format!("Rule: {}", spec.id),
        format!("Domain: {}", domain_label(spec.domain)),
        format!("Engine: {}", engine_label(spec.engine)),
        format!("Default action: {}", action_label(spec.default_action)),
        format!("Waivable: {}", if spec.waivable { "yes" } else { "no" }),
        format!("Languages: {}", spec.languages.join(", ")),
    ];
    if let Some(lint_rule) = &spec.lint_rule {
        lines.push(format!("Lint rule: {lint_rule}"));
    }
    if !spec.supersedes.is_empty() {
        lines.push(format!("Supersedes: {}", spec.supersedes.join(", ")));
    }
    lines.push(String::new());
    lines.push(format!("Summary: {}", spec.summary));
    lines.push(format!("Why: {}", spec.why));
    lines.push(format!("Fix: {}", spec.fix));
    lines.push(format!("Do NOT: {}", spec.do_not));

    Ok(lines.join("\n"))
}

fn domain_label(domain: Domain) -> &'static str {
    match domain {
        Domain::Integrity => "integrity",
        Domain::Correctness => "correctness",
        Domain::Stability => "stability",
        Domain::Contract => "contract",
        Domain::Entropy => "entropy",
    }
}

fn engine_label(engine: Engine) -> &'static str {
    match engine {
        Engine::RemandCore => "remand-core",
        Engine::RemandGuards => "remand-guards",
        Engine::RemandAdapters => "remand-adapters",
        Engine::RemandLint => "remand-lint",
    }
}

fn action_label(action: AgentAction) -> &'static str {
    match action {
        AgentAction::Fix => "fix",
        AgentAction::LowerRatchet => "lower_ratchet",
        AgentAction::EscalateToHuman => "escalate_to_human",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explain_returns_full_metadata_for_valid_id_and_exit_3_for_unknown() {
        let out = match run_explain("RMD-TST-004") {
            Ok(s) => s,
            Err(err) => panic!("expected metadata for RMD-TST-004: {err}"),
        };
        assert!(out.contains("RMD-TST-004"));
        assert!(out.contains("stability"));
        assert!(out.contains("remand-guards"));
        assert!(out.contains("Why:"));
        assert!(out.contains("Fix:"));
        assert!(out.contains("Do NOT:"));

        let err = match run_explain("RMD-NOPE-999") {
            Ok(_) => panic!("expected error for unknown rule ID"),
            Err(e) => e,
        };
        assert_eq!(err.exit_code(), 3);
    }
}
