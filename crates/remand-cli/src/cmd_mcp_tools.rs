use serde_json::{Value, json};

pub(super) fn tool_definitions() -> Value {
    let readonly = json!({
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true
    });
    let mode_prop = json!({
        "type": "string",
        "enum": ["agent", "human", "ci"],
        "default": "agent",
        "description": "Evaluation mode (defaults to \"agent\")."
    });
    json!([
        {
            "name": "remand_check",
            "description": "Run the read-only remand verification gate and return a schema-v1 JSON verdict.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "mode": mode_prop,
                    "changed": { "type": "boolean", "default": false, "description": "Scope native adapters to changed files." },
                    "fast": { "type": "boolean", "default": false, "description": "Skip native adapters and ratchet evaluation." },
                    "require_evidence": { "type": "boolean", "default": false, "description": "Require a fresh passing test receipt." }
                }
            }
        },
        {
            "name": "remand_diff_audit",
            "description": "Run diff collection, config-lock governance, and Tree-sitter guards only (no native adapters, evidence, or ratchets).",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "mode": mode_prop
                }
            }
        },
        {
            "name": "remand_ratchet_status",
            "description": "Inspect unidirectional ratchet baselines and entropy metrics without modifying remand.toml.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "mode": mode_prop
                }
            }
        },
        {
            "name": "remand_test_receipt",
            "description": "Read .remand/receipt.json and compare its recorded tree hash against the current workspace.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {}
            }
        },
        {
            "name": "remand_explain_rule",
            "description": "Return full built-in rule catalog metadata and remediation guidance for a rule ID.",
            "annotations": readonly,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["rule_id"],
                "properties": {
                    "rule_id": { "type": "string", "description": "Canonical rule ID (e.g., RMD-TST-004)." }
                }
            }
        }
    ])
}
