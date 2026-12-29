---
title: Remand Verification Gate
description: Overview of Remand — the standalone agent-first static lint, format, and integrity gate managing pinned engines in ~/.remand/tools/ with a single remand.toml (v2).
---

<DocsBadge text="MIT" variant="note" />

Remand (<ProductVersion product="remand" artifact="cli" />) is the **standalone agent-first static lint, format, and integrity gate** for TypeScript/JavaScript and Rust repositories. It prefers your repository's native Vite+, Oxlint, Oxfmt, or Clippy configuration first, falls back to an isolated user-level cache (`~/.remand/tools/`) when no native JS/TS config is present, and layers diff-aware Tree-sitter guards, unidirectional entropy ratchets, custom language packs, and an 8-tool stdio MCP server.

## Why Standalone Agent-First Linting

Traditional linters assume humans maintain dotfiles and `devDependencies` in every repository. AI coding agents fail differently — they optimize for exit code `0`:

- Adding inline suppression directives (`oxlint-disable`, `eslint-disable`, `@ts-expect-error`, `#[allow(...)]`) instead of fixing defects.
- Skipping tests, deleting assertions, or masking races with fixed wall-clock sleeps, retries, and inflated timeouts.
- Editing locked compiler, manifest, or CI configuration files to weaken the gate.
- Growing oversized files, flat directories, and legacy escape hatches over time.

Remand keeps your existing linter and editor diagnostics in sync (via `source = "auto"`), falls back to an isolated tool cache with zero repo pollution when no native JS/TS config exists, and supports arbitrary custom languages via `[languages.<id>]` in `remand.toml`. Test execution stays with your repository scripts and agents.

## How Remand Compares

| Capability | Oxlint / Clippy | Lefthook / pre-commit | Remand |
| --- | --- | --- | --- |
| Uses your existing oxlint / Vite+ / clippy config | Yes | Yes | Yes (native-first, zero drift) |
| Works out of the box with zero repo devDependencies or dotfiles | No | No | Yes (isolated `~/.remand/tools/`) |
| Single self-contained config (`remand.toml` v2) | No | Partial | Yes |
| Block new suppressions & `WAIVER(...)` in agent mode | Partial | No | Yes (`RMD-WVR-001`) |
| Block config weakening (allow strict downward ratchet shrink) | No | No | Yes (`RMD-CFG-001`) |
| Block deleted assertions, skipped/focused tests, sleeps & retries | Partial | No | Yes (`RMD-TST-001`..`005`) |
| Unidirectional entropy ratchets (`sync` down, never up in agent mode) | No | No | Yes (`RMD-RAT-001`..`002`) |
| Declarative custom language packs (`sarif` / `json` / `regex` / `exit_code`) | No | Orchestrates | Yes (`[languages.<id>]`) |
| Deterministic `Why / Fix / Do NOT` + `ESCALATE_TO_HUMAN` contract | No | No | Yes (Compact / JSON / SARIF / MCP) |

## Core Pillars

<DocsCardGrid>
<DocsCard title="Diff Governance & Tree-sitter Guards" icon="warning">

Locks gate, compiler, manifest, and CI configs against weakening in default `--mode agent`, and audits JS/TS and Rust diffs for suppressions, test tampering, silent errors, and non-contract comments.

</DocsCard>
<DocsCard title="Native-First JS/TS & Managed Fallback" icon="approve-check">

Uses repo-native Vite+, Oxlint, and Oxfmt (or custom `lint_command`/`fmt_command`) first, falls back to pinned engines in `~/.remand/tools/` with embedded npm SRI verification, and supports declarative `[languages.<id>]` extensions.

</DocsCard>
<DocsCard title="Unidirectional Entropy Ratchets" icon="setting">

Track legacy debt (`max_file_lines`, `max_files_per_dir`, `legacy_waivers`, `rust_unwrap`, `ts_any`) in `remand.toml`. Baselines only tighten downward via `remand ratchet sync`.

</DocsCard>
<DocsCard title="Stdio MCP & @judexlabs/remand-lint" icon="puzzle">

Exposes 8 stdio MCP tools (6 read-only, 2 idempotent mutating), plus 15 deep JS/TS rules automatically bundled in `~/.remand/tools/` and available standalone for Vite+/Oxlint and ESLint v9+.

</DocsCard>
</DocsCardGrid>

## Diagnostic Protocol & Exit Codes

Every finding comes from the canonical <UpstreamCount source="remand" metric="rules" />-rule catalog with deterministic remediation fields (`Why`, `Fix`, `Do NOT`) and three machine-parseable output formats (`compact`, `json` schema v2, `sarif`):

```text
FAIL (mode=agent, exit=2, 2 issues, 41ms)
RMD-CFG-001 [integrity] [ESCALATE_TO_HUMAN] remand.toml:1:1 — Locked configuration file modified in agent mode
  Why: Editing linter, compiler, workflow, or gate configuration weakens enforcement instead of fixing the underlying code defect.
  Fix: Revert the configuration change and fix the reported source defect directly; in agent mode only strict downward edits inside `[ratchet.*]` are permitted.
  Do NOT: Relax lint rules, widen ignore globs, alter `tsconfig*.json`, or modify CI workflows to bypass a failing check.
RMD-TST-004 [stability] [FIX] src/worker.test.ts:18:9 — Fixed wall-clock sleep inside test code
  Why: Hard-coded sleeps (`setTimeout`, `Bun.sleep`, `waitForTimeout`, `thread::sleep`, `tokio::time::sleep`) mask race conditions, slow test suites, and flake under load.
  Fix: Await a deterministic completion signal (event, promise, channel, condition variable, or fake timers) instead of sleeping.
  Do NOT: Increase the sleep duration, move it into a helper module, or add a `WAIVER` (this rule is never waivable).
```

| Exit Code | Meaning | Expected Action |
| --- | --- | --- |
| `0` | `PASS` | No blocking diagnostics found. |
| `1` | `FIX` / `LOWER_RATCHET` | Fix reported source defects, run `remand check --fix` / `remand fmt`, or run `remand ratchet sync`. |
| `2` | `ESCALATE_TO_HUMAN` | Stop immediately and ask a human before touching locked files, suppressions, or missing tools. |
| `3` | Operational error | Fix invalid CLI flags, unknown rule IDs, malformed/v1 config, git errors, or runner crashes. |

::: info No silent skips
When an enabled or detected stack lacks its managed tool or system toolchain (or runs with `--offline` on an uncached slot), Remand fails closed with `RMD-ENV-001` (exit `2`) instead of silently skipping verification.
:::

## Supported Stacks

| Stack | Linter | Formatter | Tool Source | Deep Guards / Plugin |
| --- | --- | --- | --- | --- |
| TypeScript / JavaScript | `vp lint` / `oxlint` (native-first) | `vp fmt` / `oxfmt` | Repo-native or `~/.remand/tools/` | `@judexlabs/remand-lint` |
| Rust | `cargo clippy` (dedupes `RMD-INT-002`) | `cargo fmt` | System toolchain | Tree-sitter guards |
| Custom (`[languages.<id>]`) | `sarif` / `json` / `regex` / `exit_code` | Optional command | `system` / `binary` / `npm` | Optional entropy |

## Release Scope & Planned

| Capability | Status |
| --- | --- |
| `remand` CLI (8 subcommands, default `agent` mode + `human` / `ci`) | Shipped |
| <UpstreamCount source="remand" metric="remandBuiltInRules" /> built-in core, governance, entropy, and Tree-sitter rules | Shipped |
| `@judexlabs/remand-lint` (<UpstreamCount source="remand" metric="remandLintRules" /> rules for Oxlint/Vite+ and ESLint v9+) | Shipped |
| Isolated multi-source managed tool cache (`~/.remand/tools/`) | Shipped |
| Built-in adapters for TS/JS (native-first) & Rust (Clippy dedupe) + `[languages.<id>]` | Shipped |
| 5-table unidirectional entropy ratchets & config-lock governance | Shipped |
| Stdio MCP server (8 tools: 6 read-only, 2 idempotent mutating) & plugins | Shipped |
| Compact, JSON schema v2, and SARIF 2.1.0 output formats | Shipped |
| Prebuilt macOS/Linux installer (`SHA256SUMS.txt`) & Windows `x86_64` archives | Shipped |
| Homebrew, Scoop, and Winget package distribution | Planned |
| Expanded first-party custom language recipes on `[languages.<id>]` | Planned |
| Deeper cross-file AST guards for Rust | Planned |
| Custom org rule packs layered on top of `catalog/rules.json` | Planned |

## Next Steps

- Install `remand` (and optionally `@judexlabs/remand-lint`) in [Installation](/docs/installation).
- Initialize `remand.toml` (v2), sync tools, and run your first gate check in [Quick Start](/docs/quick-start).
- Browse all <UpstreamCount source="remand" metric="rules" /> canonical rules in the [Rule Reference](/docs/rules).
- Connect coding agents to the 8-tool server in [MCP & Agent Plugins](/docs/mcp).
