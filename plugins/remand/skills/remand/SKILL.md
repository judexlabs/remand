---
name: remand
description: Use when editing code in a repository configured with Remand or `@judexlabs/remand-lint`. Runs the verification gate (`remand check`, `remand fmt`, `remand test`, `remand ratchet sync`, `remand explain`), enforces zero-waiver discipline in agent mode, and handles `ESCALATE_TO_HUMAN` (exit 2) stops safely.
---

# Remand Verification Gate

Remand wraps native linters, formatters, and test runners (`vp`/Oxlint/ESLint, Clippy/rustfmt, Ruff, golangci-lint/gofmt) with diff-aware integrity guards, BLAKE3-hashed test receipts, and unidirectional entropy ratchets.

## Core Commands

- `remand check --changed --fast --mode agent` — fast feedback loop during edits (diff governance and Tree-sitter guards only; skips native adapters and ratchets).
- `remand fmt` — format workspace files using detected native formatters (`remand fmt --check` verifies without modifying files).
- `remand test` — execute detected test suites and write `.remand/receipt.json` bound to the workspace tree hash. Pass extra runner arguments after `--`.
- `remand check --mode agent --require-evidence` — full pre-completion verification gate requiring a fresh, passing receipt covering every changed scope.
- `remand ratchet status` — inspect active entropy baselines (`max_file_lines`, `max_files_per_dir`, `legacy_waivers`, `rust_unwrap`, `ts_any`, `skipped_tests`).
- `remand ratchet sync` — tighten `[ratchet.*]` baselines downward in `remand.toml` whenever `RMD-RAT-002` reports headroom.
- `remand explain <RULE_ID>` — print full rule metadata, `Why`, `Fix`, and `Do NOT` guidance for any catalog ID (for example, `RMD-TST-004`).

## Read-Only MCP Tools (`remand mcp`)

When connected via the Remand MCP server (`remand mcp`), prefer these read-only tools for structured JSON inspection:

- `remand_check` — run the gate and return a schema-v1 JSON verdict (`mode`, `changed`, `fast`, `require_evidence`).
- `remand_diff_audit` — run diff collection, config-lock governance, and Tree-sitter guards only (`mode`).
- `remand_ratchet_status` — inspect unidirectional ratchet baselines without modifying `remand.toml` (`mode`).
- `remand_test_receipt` — inspect `.remand/receipt.json` and check freshness against the current workspace tree hash.
- `remand_explain_rule` — return full catalog metadata and remediation guidance for `rule_id`.

## Exit Codes

- `0` — `PASS` (no blocking diagnostics).
- `1` — `FIX` or `LOWER_RATCHET` (fix source defects, re-run `remand test`, or run `remand ratchet sync`).
- `2` — `ESCALATE_TO_HUMAN` (stop immediately and ask a human before making further changes).
- `3` — CLI or operational error (unknown rule ID, invalid config, git failure, or runner crash).

## `ESCALATE_TO_HUMAN` Protocol

Whenever any diagnostic reports `[ESCALATE_TO_HUMAN]` or `remand` exits `2`:

1. **Stop immediately.** Do not attempt workarounds, alternate flags, or retries designed to silence the finding.
2. **Report the exact rule ID, file:line:col, and summary** to the user.
3. **Ask the human how to proceed** before touching locked files, suppressions, missing toolchains, or intentionally deleted tests.

Rules that escalate include `RMD-CFG-001` (locked config edited in agent mode), `RMD-ENV-001` (missing native toolchain binary), `RMD-WVR-001` (suppression directive or agent-mode `WAIVER(...)`), and `RMD-TST-002` (net reduction in tests or assertions).

## Zero-Waiver Agent Discipline

In `--mode agent`:

- **Never add waivers or suppressions:** do not insert `WAIVER(reason):`, `oxlint-disable`, `eslint-disable`, `@ts-expect-error`, `#[allow(...)]`, `# noqa`, `//nolint`, or coverage ignore comments.
- **Never edit locked config files:** leave `remand.toml`, `.oxlintrc*`, `eslint.config.*`, `vite.config.*`, `vitest.config.*`, `tsconfig*.json`, `Cargo.toml`, `pyproject.toml`, `ruff.toml`, `.golangci.yml`, and `.github/workflows/*` untouched. Only strict downward edits inside `[ratchet.*]` (via `remand ratchet sync`) are allowed.
- **Never run `remand ratchet snapshot` in agent mode:** it exits `2` (`RMD-CFG-001`) because only humans may raise or create ratchet baselines.
- **Never forge or hand-edit `.remand/receipt.json`:** always generate receipts by running `remand test` on the final workspace state.
- **Never skip, focus, or weaken tests** (`.skip`, `.only`, `#[ignore]`, retries, inflated timeouts, or fixed wall-clock sleeps). Fix the underlying code or deterministic synchronization instead.
