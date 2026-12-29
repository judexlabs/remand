---
title: CI & Troubleshooting
description: Configure GitHub Actions with cached ~/.remand/tools/ and SARIF 2.1.0 uploads, local Git pre-commit hooks, and troubleshoot common Remand exit codes and diagnostics.
---

Use Remand in CI with `--mode ci`, cached managed tools, and `--format sarif` so every pull request passes the same static lint, format, governance, and ratchet guarantees used locally.

## GitHub Actions (with SARIF Upload)

```yaml
name: Verify

on:
  pull_request:
  push:
    branches: [main, release]

permissions:
  contents: read
  security-events: write

jobs:
  remand:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0

      - name: Install Remand
        run: curl -fsSL https://github.com/judexlabs/remand/releases/latest/download/install.sh | sh

      - name: Sync managed tools
        run: remand tools sync

      - name: Run static verification gate
        run: |
          remand check \
            --mode ci \
            --base origin/${{ github.base_ref || github.ref_name }} \
            --format sarif > remand.sarif

      - name: Upload SARIF
        if: always()
        uses: github/codeql-action/upload-sarif@v3
        with:
          sarif_file: remand.sarif
```

::: tip Full git history & tool caching
Keep `fetch-depth: 0` on `actions/checkout` so `--base origin/...` can diff modified lines and detect deleted assertions (`RMD-TST-002`) or newly added suppressions (`RMD-WVR-001`). Optionally cache `~/.remand/tools` between CI runs keyed on `remand.toml` and OS/arch.
:::

## Local Git Pre-Commit Hook

Running `remand init --harness git` creates `.githooks/pre-commit`:

```sh
#!/bin/sh
set -eu
exec remand check --staged --mode human
```

Activate the tracked hooks directory in your clone:

```bash
git config core.hooksPath .githooks
```

Under `--staged`, Remand reads `remand.toml` from `:remand.toml` (falling back to `HEAD:remand.toml`), preventing unstaged config edits from weakening the pre-commit check.

## Troubleshooting

### Exit Code `1` (`FIX` / `LOWER_RATCHET`)

| Diagnostic | Cause & Fix |
| --- | --- |
| `RMD-RAT-001` | Metric grew past its baseline in `remand.toml`. Refactor debt back down; do not raise the baseline. |
| `RMD-RAT-002` | Metric improved below its baseline. Run `remand ratchet sync` to tighten `remand.toml` downward. |
| `RMD-TST-001`..`005` | Skip/focus marker, tautological test, fixed sleep, or retry/inflated timeout. Fix the test or use deterministic signaling. |
| `oxfmt/format` / `rustfmt` | Run `remand fmt` (or `remand check --fix`) to format affected files. |

### Exit Code `2` (`ESCALATE_TO_HUMAN`)

| Diagnostic | Cause & Fix |
| --- | --- |
| `RMD-CFG-001` | Locked config modified in `--mode agent`, or `remand ratchet snapshot --mode agent` was invoked. Revert the config edit or escalate to a human. |
| `RMD-ENV-001` | Missing managed tool, system toolchain, or uncached slot under `--offline`. Run `remand tools sync` online, verify Node.js `>= 22.18.0` if TypeScript/JS is active, or ask a human to provision the system binary. |
| `RMD-WVR-001` | New inline suppression directive or `WAIVER(...)` added in agent mode. Remove the suppression and fix the root defect, or escalate to a human. |
| `RMD-TST-002` | Net reduction in tests or assertions in modified test files. Restore the checks or escalate to a human for confirmation. |

### Exit Code `3` (Operational Error)

- **Unknown rule ID:** Run `remand explain <RULE_ID>` with a canonical `RMD-*` ID from the [Rule Reference](/docs/rules).
- **Config migration required (`version = 1`):** Remove `[evidence]`, rename `[adapters.*]` to `[languages.*]`, remove `skipped_tests` from `[ratchet.*]`, and update to `version = 2` (or re-run `remand init`).
- **Invalid `remand.toml`:** Remand uses strict parsing (`deny_unknown_fields`). Check key spelling, exact semver pins in `[tools.versions]` or custom `npm` tools, and named capture groups `file`/`message` for `format = "regex"`.
- **Git base ref not found:** Fetch the target branch or pass an explicit `--base <ref>`.
