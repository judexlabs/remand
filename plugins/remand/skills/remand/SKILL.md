---
name: remand
description: Use when editing code in a repository configured with Remand or `@judexlabs/remand-lint`. Runs the standalone agent-first static verification gate (`remand check`, `remand lint`, `remand fmt`, `remand tools`, `remand ratchet sync`, `remand explain`), enforces zero-waiver discipline in agent mode, and handles `ESCALATE_TO_HUMAN` (exit 2) stops safely.
---

# Remand Verification Gate

Remand is a standalone agent-first static lint, format, and integrity gate for TypeScript/JavaScript, Rust, and declarative custom `[languages.*]` packs. It prefers repo-native JS/TS configs (`lint_command`/`fmt_command`, Vite+, `.oxlintrc.*`/`.oxfmtrc.*`) with `--print-config` guard deduplication, falls back to pinned engines (`oxlint`, `oxfmt`, `@judexlabs/remand-lint`) in `~/.remand/tools/` (overridable via `REMAND_TOOLS_DIR`), deduplicates Rust `RMD-INT-002` when Clippy denies all five panic-escape lints, and layers diff-aware Tree-sitter integrity guards and unidirectional entropy ratchets configured in `remand.toml` (v2).

## Core Commands

- `remand check --changed --fast` — fast feedback loop during edits (diff governance and Tree-sitter guards only; defaults to `--mode agent`).
- `remand check` — full static verification gate (governance, guards, lint, format check, and entropy ratchets; defaults to `--mode agent`). Pass `--fix` to apply safe auto-fixes and formatting before re-verifying, or `--offline` to forbid downloads.
- `remand lint` — run governance, guards, lint, and ratchets without formatting checks (supports `--changed`, `--staged`, `--fast`, `--fix`, `--offline`).
- `remand fmt` — format workspace files using configured language formatters (`remand fmt --check` verifies without modifying files; supports `--changed`, `--staged`, `--offline`).
- `remand tools status` — inspect managed tool cache state and resolved cache root for detected stacks (`sync` pre-installs pinned tools online; `clean` prunes unreferenced slots).
- `remand ratchet status` — inspect active entropy baselines (`max_file_lines`, `max_files_per_dir`, `legacy_waivers`, `rust_unwrap`, `ts_any`).
- `remand ratchet sync` — tighten `[ratchet.*]` baselines downward in `remand.toml` whenever `RMD-RAT-002` reports headroom.
- `remand explain <RULE_ID>` — print full rule metadata, `Why`, `Fix`, and `Do NOT` guidance for any catalog ID (for example, `RMD-TST-004`).

## MCP Tools (`remand mcp`)

When connected via the Remand MCP server (`remand mcp`), use these eight structured JSON tools (schema v2 verdicts):

Read-only tools:

- `remand_check` — run the full static gate (`mode`, `changed`, `fast`, `offline`).
- `remand_lint` — run governance, guards, lint, and ratchets without format checks (`mode`, `changed`, `fast`, `offline`).
- `remand_diff_audit` — run diff collection, config-lock governance, and Tree-sitter guards only (`mode`).
- `remand_ratchet_status` — inspect unidirectional ratchet baselines without modifying `remand.toml` (`mode`).
- `remand_tools_status` — inspect managed tool cache status for detected stacks.
- `remand_explain_rule` — return full catalog metadata and remediation guidance for `rule_id`.

Mutating tools (idempotent, non-destructive):

- `remand_fmt` — format repository files using configured language formatters (`changed`, `offline`).
- `remand_fix` — apply safe auto-fixes and formatting while preserving agent-mode config locks, then run a verification pass (`mode`, `changed`, `offline`).

## Exit Codes

- `0` — `PASS` (no blocking diagnostics).
- `1` — `FIX` or `LOWER_RATCHET` (fix source defects or run `remand ratchet sync`).
- `2` — `ESCALATE_TO_HUMAN` (stop immediately and ask a human before making further changes).
- `3` — CLI or operational error (unknown rule ID, invalid/v1 config, git failure, or runner crash).

## `ESCALATE_TO_HUMAN` Protocol

Whenever any diagnostic reports `[ESCALATE_TO_HUMAN]` or `remand` exits `2`:

1. **Stop immediately.** Do not attempt workarounds, alternate flags, or retries designed to silence the finding.
2. **Report the exact rule ID, file:line:col, and summary** to the user.
3. **Ask the human how to proceed** before touching locked files, suppressions, missing toolchains, or intentionally deleted tests.

Rules that escalate include `RMD-CFG-001` (locked config edited in agent mode), `RMD-ENV-001` (missing managed tool or system toolchain), `RMD-WVR-001` (suppression directive or agent-mode `WAIVER(...)`), and `RMD-TST-002` (net reduction in tests or assertions).

## Zero-Waiver Agent Discipline

In default `--mode agent`:

- **Never add waivers or suppressions:** do not insert `WAIVER(reason):`, `oxlint-disable`, `eslint-disable`, `@ts-expect-error`, `#[allow(...)]`, or coverage ignore comments.
- **Never edit locked config files:** leave `remand.toml`, `tsconfig*.json`, `Cargo.toml`, and `.github/workflows/*` untouched. Only strict downward edits inside `[ratchet.*]` (via `remand ratchet sync`) are allowed.
- **Never disable languages or run `remand ratchet snapshot` in agent mode:** `snapshot` exits `2` (`RMD-CFG-001`) because only humans may raise or create ratchet baselines.
- **Never skip, focus, or weaken tests** (`.skip`, `.only`, `#[ignore]`, retries, inflated timeouts, or fixed wall-clock sleeps). Fix the underlying code or deterministic synchronization instead.
