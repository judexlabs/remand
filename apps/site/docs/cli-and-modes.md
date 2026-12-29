---
title: CLI & Modes
description: Reference for all 8 remand subcommands, flags, evaluation mode precedence (agent default, human, ci), output formats (compact, json schema v2, sarif), exit codes, and the ESCALATE_TO_HUMAN stop protocol.
---

Remand exposes eight subcommands designed for consistent behavior across AI coding agents, local developer shells, and CI pipelines.

## Subcommands

| Subcommand | Purpose |
| --- | --- |
| `remand check [flags]` | Run governance, Tree-sitter guards, lint, format check, and ratchet checks. |
| `remand lint [flags]` | Run governance, Tree-sitter guards, lint, and ratchet checks without formatting checks. |
| `remand fmt [flags]` | Format repository files using configured language formatters, or verify with `--check`. |
| `remand tools <status\|sync\|clean> [--format <fmt>]` | Inspect, prewarm, or prune managed tool bundles in `~/.remand/tools/`. |
| `remand init [flags]` | Create v2 `remand.toml`, ignore `.remand/`, install hooks, and optionally `--sync-tools`. |
| `remand ratchet <status\|sync\|snapshot> [--mode <mode>]` | Inspect baselines, tighten improved baselines downward, or snapshot initial debt (human/CI only). |
| `remand explain <RULE_ID>` | Print full catalog metadata (`Why`, `Fix`, `Do NOT`, engine, domain, waivability) for any rule ID. |
| `remand mcp [--root <path>]` | Run the 8-tool stdio JSON-RPC 2.0 MCP server (defaults to the current directory's git root). |

### Global Progress & Logging Flags

| Flag | Default | Effect |
| --- | --- | --- |
| `--progress <auto\|tty\|plain\|never>` | `auto` | Control live progress output on `stderr`. `auto` uses an interactive TTY status block on local terminals and concise stage milestone logs (with 5s slow-task heartbeats) in non-TTY / CI shells. `stdout` stays strictly pure (`compact`, `json`, `sarif`) and `remand mcp` is always silent. |
| `-v`, `--verbose` | `false` | Stream live subprocess `stderr` (such as `cargo clippy` or `npm ci`) and file scan counts to `stderr`. Conflicts with `--quiet`. |
| `-q`, `--quiet` | `false` | Suppress all progress and milestone output on `stderr`. Conflicts with `--verbose`. |

### `remand check` & `remand lint` Flags

| Flag | Default | Effect |
| --- | --- | --- |
| `--mode <agent\|human\|ci>` | Resolved | Override the active evaluation mode. |
| `--format <compact\|json\|sarif>` | `compact` | Select terminal text, schema-v2 JSON, or SARIF 2.1.0 output. |
| `--changed` | `false` | Scope language adapters to changed files. |
| `--staged` | `false` | Check staged index changes and read `remand.toml` governance config from `:remand.toml` / `HEAD:remand.toml`. |
| `--fast` | `false` | Diff governance and Tree-sitter guards only; skips language adapters and ratchet evaluation. |
| `--base <git-ref>` | `diff.base` (`HEAD`) | Override the git base ref used for diff collection (for example, `origin/main`). |
| `--max-issues <N>` | `gate.max_issues` (`10`) | Cap issues printed in `compact` output (JSON and SARIF always return full diagnostics). |
| `--all` | `false` | Audit the entire workspace rather than only diffed lines where supported. |
| `--fix` | `false` | Apply safe auto-fixes (and formatting in `remand check`), then run a verification pass. |
| `--offline` | `false` | Disable network downloads and fail closed (`RMD-ENV-001`) if a managed tool is not cached. |

### `remand fmt` Flags

| Flag | Default | Effect |
| --- | --- | --- |
| `--check` | `false` | Verify formatting without modifying files. |
| `--changed` | `false` | Format or check only changed files. |
| `--staged` | `false` | Format or check staged index files. |
| `--format <compact\|json\|sarif>` | `compact` | Output format for format diagnostics. |
| `--offline` | `false` | Disable network downloads and use cached tools only. |

### `remand init` Flags

| Flag | Default | Accepted Values |
| --- | --- | --- |
| `--harness <list>` | `claude,git` | Comma-separated: `claude`, `cursor`, `codex`, `antigravity`, `git` |
| `--preset <name>` | `standard` | `standard`, `strict` |
| `--sync-tools` | `false` | Prewarm managed tools for detected stacks during initialization. |

## Evaluation Modes & Precedence

Remand resolves the active mode strictly in this order:

1. Explicit `--mode` CLI flag (`agent`, `human`, or `ci`).
2. `CI` environment variable equal to `true` (case-insensitive) or `1` resolves to `ci`.
3. `gate.default_mode` from `remand.toml` (defaults to **`agent`**).

| Mode | Locked Config Edits | `WAIVER(reason):` | `remand ratchet snapshot` |
| --- | --- | --- | --- |
| `agent` (default) | Blocked (`RMD-CFG-001`, exit `2`); only strict downward edits inside `[ratchet.*]` are allowed when `allow_ratchet_shrink_in_agent_mode = true`. | Blocked (`RMD-WVR-001`, exit `2`). | Blocked (`RMD-CFG-001`, exit `2`). |
| `human` | Allowed. | Allowed on waivable rules with non-empty reason. | Allowed. |
| `ci` | Evaluated against baseline ref; enforce via branch protection and `--base`. | Allowed on waivable rules with non-empty reason. | Allowed. |

## Output Formats

### `compact` (Default)

Human- and agent-readable summary line followed by `Why`, `Fix`, and `Do NOT` lines for each finding up to `--max-issues`:

```text
PASS (mode=agent, exit=0, 0 issues, 28ms)
```

### `json` (Schema v2)

Emits a single JSON object with deterministic fields:

```json
{
  "schema_version": 2,
  "status": "pass",
  "exit_code": 0,
  "mode": "agent",
  "elapsed_ms": 28,
  "tree_hash": "<blake3-hex>",
  "issue_count": 0,
  "diagnostics": [],
  "ratchet_summary": null
}
```

### `sarif` (SARIF 2.1.0)

Conforms to `https://json.schemastore.org/sarif-2.1.0.json` for GitHub Code Scanning and CI integrations.

## Exit Codes

| Exit Code | Label | Meaning |
| --- | --- | --- |
| `0` | `PASS` | Zero blocking diagnostics. |
| `1` | `FIX` / `LOWER_RATCHET` | Fix reported source defects, run `remand check --fix` / `remand fmt`, or run `remand ratchet sync`. |
| `2` | `ESCALATE_TO_HUMAN` | Immediate stop-and-ask boundary triggered. |
| `3` | Operational error | Invalid flags, unknown rule ID, malformed/v1 `remand.toml`, git failure, or runner crash. |

## `ESCALATE_TO_HUMAN` Stop Protocol

::: danger Mandatory behavior on exit code 2
When coding agents encounter `[ESCALATE_TO_HUMAN]` or exit code `2`, they must stop immediately and report the rule ID, `file:line:col`, and summary to a human — never retry with alternate flags, edit locked configs, or insert suppressions.
:::

Rules that default to `ESCALATE_TO_HUMAN`:

- `RMD-CFG-001` — Locked configuration file modified in agent mode (or `remand ratchet snapshot --mode agent`).
- `RMD-ENV-001` — Required managed tool or system toolchain is missing (or uncached in `--offline` mode).
- `RMD-WVR-001` — Unapproved suppression directive or agent-mode `WAIVER(...)` added in diff.
- `RMD-TST-002` — Net reduction in tests or assertions across modified test files.
