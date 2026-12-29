---
title: MCP Server & Agent Plugins
description: Connect Antigravity, Claude Code, Codex, Cursor, and generic MCP clients to the 8-tool remand mcp stdio JSON-RPC 2.0 server returning schema-v2 JSON verdicts.
---

`remand mcp [--root <path>]` runs a local stdio JSON-RPC 2.0 MCP server supporting protocol versions `2024-11-05` and `2025-03-26`. When `--root` is omitted, it defaults to the current working directory's git root.

Remand exposes **8 tools**: **6 read-only** tools (`readOnlyHint: true`, `destructiveHint: false`, `idempotentHint: true`) and **2 idempotent mutating** tools (`readOnlyHint: false`, `destructiveHint: false`, `idempotentHint: true`) that format or auto-fix code while preserving agent-mode config locks. All check/lint/fmt/fix tools return **schema-v2** JSON verdicts.

## Connect Your Agent Harness

Ensure the `remand` binary is installed on your `PATH` (see [Installation](/docs/installation)) before wiring the plugin or MCP server.

<DocsTabs :items='[{"value":"antigravity","label":"Antigravity"},{"value":"claude-code","label":"Claude Code"},{"value":"codex","label":"Codex"},{"value":"cursor","label":"Cursor & AGENTS.md"},{"value":"other","label":"Other MCP Clients"}]'>
<DocsTabItem value="antigravity">

Install the Remand plugin directly from the `release` branch (manifest at `plugins/remand/.antigravity-plugin/plugin.json`):

```bash
agy plugin install https://github.com/judexlabs/remand/tree/release/plugins/remand
```

Optionally scaffold repository-local rules with `remand init --harness antigravity`.

</DocsTabItem>

<DocsTabItem value="claude-code">

Add the marketplace and install the plugin (manifest at `.claude-plugin/marketplace.json`):

```text
/plugin marketplace add judexlabs/remand
/plugin install remand@remand
```

To also add `PostToolUse` and `Stop` hooks to `.claude/settings.json`, run `remand init --harness claude`.

</DocsTabItem>

<DocsTabItem value="codex">

Add the marketplace and install the plugin (manifest at `.agents/plugins/marketplace.json`):

```bash
codex plugin marketplace add judexlabs/remand
codex plugin add remand@remand
```

To append the `<!-- remand:begin -->` verification contract to `AGENTS.md`, run `remand init --harness codex`.

</DocsTabItem>

<DocsTabItem value="cursor">

Generate `.cursor/rules/remand.mdc` and/or append the contract block to `AGENTS.md`:

```bash
remand init --harness cursor,codex
```

Then register the `remand mcp` stdio server using the generic `mcpServers` config shown in the next tab.

</DocsTabItem>

<DocsTabItem value="other">

Register `remand mcp` in any stdio MCP client configuration:

```json
{
  "mcpServers": {
    "remand": {
      "command": "remand",
      "args": ["mcp"]
    }
  }
}
```

Pass `"args": ["mcp", "--root", "/path/to/repo"]` if your client does not launch the server from inside the repository.

</DocsTabItem>
</DocsTabs>

## MCP Tools (8)

| Tool | Access | Purpose | Parameters |
| --- | --- | --- | --- |
| `remand_check` | Read-only | Run governance, guards, lint, format check, and ratchets; return schema-v2 JSON verdict. | `mode` (`"agent" \| "human" \| "ci"`, default `"agent"`), `changed` (`boolean`, default `false`), `fast` (`boolean`, default `false`), `offline` (`boolean`, default `false`) |
| `remand_lint` | Read-only | Run governance, guards, lint, and ratchets without format checks; return schema-v2 JSON verdict. | `mode` (`"agent" \| "human" \| "ci"`, default `"agent"`), `changed` (`boolean`, default `false`), `fast` (`boolean`, default `false`), `offline` (`boolean`, default `false`) |
| `remand_diff_audit` | Read-only | Run diff collection, config-lock governance, and Tree-sitter guards only (no adapters or ratchets). | `mode` (`"agent" \| "human" \| "ci"`, default `"agent"`) |
| `remand_ratchet_status` | Read-only | Inspect unidirectional ratchet baselines and entropy metrics without editing `remand.toml`. | `mode` (`"agent" \| "human" \| "ci"`, default `"agent"`) |
| `remand_tools_status` | Read-only | Inspect managed tool cache status and resolved cache root for detected repository stacks. | *(none)* |
| `remand_explain_rule` | Read-only | Return full catalog metadata and remediation guidance for a rule ID. | `rule_id` (`string`, required — for example, `"RMD-TST-004"`) |
| `remand_fmt` | Mutating | Format repository files using configured language formatters; return schema-v2 JSON verdict. | `changed` (`boolean`, default `false`), `offline` (`boolean`, default `false`) |
| `remand_fix` | Mutating | Apply safe auto-fixes and formatting while preserving config locks, then run a verification pass. | `mode` (`"agent" \| "human" \| "ci"`, default `"agent"`), `changed` (`boolean`, default `false`), `offline` (`boolean`, default `false`) |

## Zero-Waiver Agent Discipline

::: info Rules shipped in plugins/remand/rules/AGENTS.md
- Run `remand check --changed --fast` during edits and `remand check` before finishing (defaults to `--mode agent`; use `remand lint` to skip formatting or `remand fmt` to format files).
- Run `remand tools sync` if managed tools are missing in offline environments; never disable languages in `remand.toml` to silence `RMD-ENV-001`.
- On `RMD-RAT-002`, run `remand ratchet sync` to tighten baselines downward; never raise baselines or run `remand ratchet snapshot` in agent mode.
- Treat `ESCALATE_TO_HUMAN` (exit `2`) as an immediate stop-and-ask signal; do not edit locked configs or bypass the gate.
- Never add inline suppressions (`oxlint-disable`, `eslint-disable`, `@ts-expect-error`, `#[allow(...)]`, `# noqa`, `//nolint`) or `WAIVER(...)` comments in `--mode agent`.
- Use `remand explain <RULE_ID>` (or MCP tool `remand_explain_rule`) for exact rule rationale, fix steps, and forbidden workarounds.
:::
