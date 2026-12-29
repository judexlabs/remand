---
title: Governance & Entropy Ratchets
description: How Remand enforces config-lock governance (RMD-CFG-001) and unidirectional entropy ratchets across five debt baseline tables (RMD-RAT-001..002), plus v0.2 scope migration notes.
---

Remand prevents coding agents from weakening verification rules or growing legacy debt through two deterministic guarantees: **config-lock governance** and **unidirectional entropy ratchets**.

## Config-Lock Governance (`RMD-CFG-001`)

In default `--mode agent`, Remand compares the working tree against `diff.base` (default `HEAD`) and blocks modifications to any file matching `diff.lock_configs`:

- `remand.toml`
- `tsconfig*.json`
- `Cargo.toml`
- `.github/workflows/*`

Any unauthorized change triggers `RMD-CFG-001` (`ESCALATE_TO_HUMAN`, exit `2`). The sole exception inside `remand.toml` — when `allow_ratchet_shrink_in_agent_mode = true` — is a strict downward reduction (or removal) of existing keys inside `[ratchet.*]`, typically applied via `remand ratchet sync`.

::: info Staged governance integrity
Under `remand check --staged`, Remand loads governance settings from the git index (`:remand.toml`, falling back to `HEAD:remand.toml`) so unstaged edits to `remand.toml` cannot weaken a pre-commit check.
:::

## Unidirectional Entropy Ratchets

Ratchets let teams adopt Remand on existing repositories without rewriting legacy code on day one — while guaranteeing debt can **only go down, never up**.

### Five Ratchet Tables

| Table in `remand.toml` | Metric Tracked |
| --- | --- |
| `[ratchet.max_file_lines]` | Non-test, non-generated source files exceeding `guards.max_file_lines` (default `500`). |
| `[ratchet.max_files_per_dir]` | Directories exceeding `guards.max_files_per_dir` direct source files (default `20`). |
| `[ratchet.legacy_waivers]` | Existing inline suppressions / waivers per file. |
| `[ratchet.rust_unwrap]` | Existing `unwrap()` / `expect()` counts in production Rust code. |
| `[ratchet.ts_any]` | Existing explicit `any` counts in production TypeScript code. |

### Ratchet Commands

```bash
remand ratchet status                  # inspect active baselines and current counts
remand ratchet sync                    # lower baselines in remand.toml after debt decreases
remand ratchet snapshot --mode human   # record initial baselines (human/CI only)
```

| Finding | Trigger | Required Action |
| --- | --- | --- |
| `RMD-RAT-001` (`FIX`) | Current count exceeded its recorded baseline in `remand.toml`. | Reduce the debt back to or below the recorded cap; never raise the baseline. |
| `RMD-RAT-002` (`LOWER_RATCHET`) | Current count dropped below its recorded baseline. | Run `remand ratchet sync` to lock in the improvement (removes entries now within default limits). |

Unobserved keys (such as `legacy_waivers` when a command does not scan them) are preserved untouched during `remand ratchet sync`.

::: danger Agent mode restriction
Running `remand ratchet snapshot` in `--mode agent` exits `2` (`RMD-CFG-001`) without modifying `remand.toml`. Only humans may create or raise ratchet baselines.
:::

## Migration Note: v0.2 Pure-Static Scope

In `remand@0.2.0`, Remand focused exclusively on standalone static linting, formatting, and integrity governance:

- `remand test`, `.remand/receipt.json`, `--require-evidence`, `RMD-EVD-001..004`, `remand_test_receipt`, and `[ratchet.skipped_tests]` were removed.
- Test execution remains with your repository scripts and coding agents, while Remand continues enforcing static test-integrity guards (`RMD-TST-001`..`005` and `@judexlabs/remand-lint`).
- This URL slug (`/docs/receipts-and-ratchets`) is preserved for link compatibility.
