---
title: Rule Reference
description: Complete catalog index of all 31 canonical Remand rules — 16 built-in core, governance, entropy, and Tree-sitter rules plus 15 @judexlabs/remand-lint JS/TS rules.
---

Remand enforces **<UpstreamCount source="remand" metric="rules" /> canonical rules** organized across two engines: **<UpstreamCount source="remand" metric="remandBuiltInRules" /> built-in rules** inside `remand` (`remand-core`, `remand-adapters`, `remand-guards`) and **<UpstreamCount source="remand" metric="remandLintRules" /> deep JS/TS rules** inside [`@judexlabs/remand-lint`](/docs/rules/remand-lint).

Every rule carries a stable `RMD-*` ID, a domain (`integrity`, `stability`, `correctness`, `contract`, or `entropy`), a default action (`FIX`, `LOWER_RATCHET`, or `ESCALATE_TO_HUMAN`), a `waivable` flag, and structured `Why / Fix / Do NOT` guidance.

## Rule Suites

<DocsCardGrid>
<DocsCard title="Built-in Guards & Core Rules (16)" icon="warning">

<DocsBadge text="JS/TS · Rust" variant="note" /> Config locks, entropy ratchets, missing-tool checks, waivers, test tampering, silent errors, and contract comments.

[Browse Built-in Rules →](/docs/rules/built-in)

</DocsCard>
<DocsCard title="@judexlabs/remand-lint (15)" icon="puzzle">

<DocsBadge text="Vite+ · Oxlint · ESLint v9+" variant="tip" /> Deep JS/TS static rules with import/alias sleep tracing, test-double detection, strict MSW checks, type-escape checks, and layout limits.

[Browse @judexlabs/remand-lint Rules →](/docs/rules/remand-lint)

</DocsCard>
</DocsCardGrid>

## Inspect Any Rule from the CLI

```bash
remand explain RMD-TST-004
```

Coding agents connected over `remand mcp` can query the same catalog metadata via the read-only `remand_explain_rule` tool.

## Domains & Actions

| Term | Meaning |
| --- | --- |
| `FIX` (exit `1`) | Fix the reported source defect, run `remand check --fix` / `remand fmt`, or adjust module boundaries. |
| `LOWER_RATCHET` (exit `1`) | Metric improved below its recorded baseline; run `remand ratchet sync` to lock in the gain. |
| `ESCALATE_TO_HUMAN` (exit `2`) | Stop immediately and ask a human before touching locked configs, suppressions, missing tools, or deleted tests. |
| `waivable: true` | May carry a human-reviewed `WAIVER(reason):` comment in `human` or `ci` mode only (never in `agent` mode). |

## All Rules at a Glance

<RuleIndexTable source="remand" locale="en" />

## Supersession Summary

When `@judexlabs/remand-lint` is active in a JS/TS stack (via native `--print-config` or managed `[languages.ts].preset`), its deeper AST rules automatically supersede matching Tree-sitter checks (`RMD-TS-002` supersedes `RMD-TST-004`; `RMD-TS-003` supersedes `RMD-TST-005`; `RMD-TS-005` supersedes `RMD-INT-003`; `RMD-TS-006` supersedes `RMD-INT-001`; `RMD-TS-011` and `RMD-TS-012` supersede `RMD-INT-002`; `RMD-TS-013` supersedes `RMD-CMT-001` when `guards.contract_comments = "all"` and prefixes match defaults). For Rust stacks, `RMD-INT-002` is automatically deduplicated when every `[package]` manifest denies or forbids all five panic-escape Clippy lints.
