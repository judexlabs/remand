---
layout: home
title: Remand — Standalone Agent-First Lint & Format Gate
description: Layer diff-aware Tree-sitter guards, unidirectional entropy ratchets, and an 8-tool stdio MCP server on native Vite+, Oxlint, Oxfmt, and Clippy configs — with managed ~/.remand/tools/ fallback and custom language packs.

hero:
  name: Remand
  text: The standalone agent-first lint &amp; format gate.
  tagline: Native-first Vite+, Oxlint, Oxfmt, and Clippy verification with managed ~/.remand/tools/ fallback, diff-aware Tree-sitter guards, unidirectional ratchets, and an 8-tool stdio MCP server.
  actions:
    - theme: brand
      text: Read Docs
      link: /docs
    - theme: alt
      text: Install Remand
      link: '#install'
    - theme: alt
      text: Rule Reference
      link: /docs/rules

features:
  - title: Config-Lock Governance (RMD-CFG-001)
    details: Locks gate, compiler, manifest, and CI config files against weakening in default --mode agent while allowing strict downward edits inside [ratchet.*].
  - title: Native-First JS/TS &amp; Managed Fallback
    details: Runs repo-native Vite+/Oxlint/Oxfmt first, falls back to pinned engines in ~/.remand/tools/ with SRI verification, and supports declarative [languages.&lt;id&gt;] packs.
  - title: Unidirectional Entropy Ratchets
    details: Tracks legacy debt across 5 baseline tables (file lines, directory size, waivers, rust unwrap, ts any). Baselines only tighten downward via remand ratchet sync.
  - title: Tree-sitter Guards &amp; MCP Server
    details: Audits diffs for suppressions, deleted assertions, fixed sleeps, silent errors, and non-contract comments — paired with 8 stdio MCP tools and @judexlabs/remand-lint.
---

## Install Remand {#install}

Shipped as two independent MIT-licensed artifacts: `remand` (<ProductVersion product="remand" artifact="cli" />, CLI + MCP server) and `@judexlabs/remand-lint` (<ProductVersion product="remand" artifact="lint" />, <UpstreamCount source="remand" metric="remandLintRules" /> JS/TS rules) covering <UpstreamCount source="remand" metric="rules" /> canonical rules and <UpstreamCount source="remand" metric="mcpTools" /> stdio MCP tools.

::: code-group

```sh [curl]
curl -fsSL https://github.com/judexlabs/remand/releases/latest/download/install.sh | sh
remand init --harness claude,cursor,codex,antigravity,git --preset standard --sync-tools
```

```sh [cargo]
cargo install remand-cli
remand tools sync && remand check
```

```sh [npm]
pnpm add -D @judexlabs/remand-lint
```

```json [MCP]
{
  "mcpServers": {
    "remand": {
      "command": "remand",
      "args": ["mcp"]
    }
  }
}
```

:::

::: tip Verify downloads & harness plugins
The shell installer verifies `SHA256SUMS.txt` automatically (Windows `x86_64` `.zip` archives ship on each `remand@*` GitHub Release). See [Installation](/docs/installation) and [MCP & Agent Plugins](/docs/mcp) for Antigravity, Claude Code, Codex, and Cursor setup.
:::

## Deterministic verdicts. Clear stop signals.

Every diagnostic carries canonical `Why / Fix / Do NOT` guidance across Compact, JSON schema v2, SARIF 2.1.0, and stdio MCP output (`remand check --mode agent`, exit `2`):

```text
FAIL (mode=agent, exit=2, 2 issues, 41ms)
RMD-CFG-001 [integrity] [ESCALATE_TO_HUMAN] remand.toml:1:1 — Locked configuration file modified in agent mode
  Why: Editing linter, compiler, workflow, or gate configuration weakens enforcement instead of fixing the underlying code defect.
  Fix: Revert the configuration change and fix the reported source defect directly; in agent mode only strict downward edits inside [ratchet.*] are permitted.
  Do NOT: Relax lint rules, widen ignore globs, alter tsconfig*.json, or modify CI workflows to bypass a failing check.
RMD-TST-004 [stability] [FIX] src/worker.test.ts:18:9 — Fixed wall-clock sleep inside test code
  Why: Hard-coded sleeps (setTimeout, Bun.sleep, waitForTimeout, thread::sleep, tokio::time::sleep) mask race conditions, slow test suites, and flake under load.
  Fix: Await a deterministic completion signal (event, promise, channel, condition variable, or fake timers) instead of sleeping.
  Do NOT: Increase the sleep duration, move it into a helper module, or add a WAIVER (this rule is never waivable).
```

## Exit Codes

| Code | Verdict | Expected Action |
| --- | --- | --- |
| `0` | `PASS` | No blocking diagnostics found. |
| `1` | `FIX` / `LOWER_RATCHET` | Fix reported source defects, run `remand check --fix` / `remand fmt`, or run `remand ratchet sync`. |
| `2` | `ESCALATE_TO_HUMAN` | Stop immediately and ask a human before touching locked files or suppressions. |
| `3` | Operational Error | Invalid CLI flags, unknown rule ID, malformed config, git error, or runner crash. |

## Supported Stacks

| Stack | Linter | Formatter | Tool Source | Guards / Plugin |
| --- | --- | --- | --- | --- |
| TypeScript / JavaScript | `vp lint` / `oxlint` (native-first) | `vp fmt` / `oxfmt` | Repo-native or `~/.remand/tools/` | `@judexlabs/remand-lint` |
| Rust | `cargo clippy` (dedupes `RMD-INT-002`) | `cargo fmt` | System toolchain | Tree-sitter guards |
| Custom (`[languages.<id>]`) | SARIF / JSON / Regex / Exit code | Optional command | `system` / `binary` / `npm` | Optional entropy |

## Documentation

<DocsCardGrid>
<DocsCard title="Remand Overview" description="Architecture, comparison, and release scope." href="/docs" icon="open-book" />
<DocsCard title="Canonical Rules" description="16 built-in guards and 15 @judexlabs/remand-lint JS/TS rules." href="/docs/rules" icon="warning" />
<DocsCard title="remand.toml Reference" description="Configure governance locks, managed tools, ratchets, and custom languages." href="/docs/configuration" icon="setting" />
<DocsCard title="MCP & Agent Plugins" description="Wire the 8-tool stdio MCP server into coding agent harnesses." href="/docs/mcp" icon="puzzle" />
</DocsCardGrid>
