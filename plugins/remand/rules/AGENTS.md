# Remand Verification Rules

- Run `remand check --changed --fast` during edits and `remand check` before finishing (defaults to `--mode agent`; use `remand lint` to skip formatting or `remand fmt` to format files).
- Run `remand tools sync` if managed tools are missing in offline environments; never disable languages in `remand.toml` to silence `RMD-ENV-001`.
- On `RMD-RAT-002`, run `remand ratchet sync` to tighten baselines downward; never raise baselines or run `remand ratchet snapshot` in agent mode.
- Treat `ESCALATE_TO_HUMAN` (exit `2`) as an immediate stop-and-ask signal; do not edit locked configs or bypass the gate.
- Never add inline suppressions (`oxlint-disable`, `eslint-disable`, `@ts-expect-error`, `#[allow(...)]`, `# noqa`, `//nolint`) or `WAIVER(...)` comments in `--mode agent`.
- Use `remand explain <RULE_ID>` (or MCP tool `remand_explain_rule`) for exact rule rationale, fix steps, and forbidden workarounds.
