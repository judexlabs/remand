---
title: Quick Start
description: Initialize Remand v2 in a repository, sync managed tools, configure agent and Git hooks, run fast diff checks, format or auto-fix code, and pass the static gate.
---

Run your first end-to-end Remand static verification loop in under a minute after [installing `remand`](/docs/installation).

<DocsSteps>

1. **Initialize the repository and sync tools**

   Generate a v2 `remand.toml`, add `.remand/` to `.gitignore`, install idempotent hooks for the harnesses you use, and optionally prewarm managed tools in `~/.remand/tools/`:

   ```bash
   remand init --harness claude,cursor,codex,antigravity,git --preset standard --sync-tools
   ```

   Both presets default `gate.default_mode` to `"agent"`. Pass `--preset strict` to use `languages.ts.preset = "all"`, audit contract comments across all files, and tighten `max_file_lines` (`400`) and `max_files_per_dir` (`16`).

   Files created or updated safely (existing configs are preserved):

   | Harness / Artifact | File Path | Behavior |
   | --- | --- | --- |
   | Core config | `remand.toml` | Written only if missing (`version = 2`); lists detected stacks as a header comment. |
   | Cache ignore | `.gitignore` | Appends `.remand/` if not already ignored. |
   | `claude` | `.claude/settings.json` | Merges `PostToolUse` (`--changed --fast --mode agent`) and `Stop` (`--mode agent`) hooks. |
   | `cursor` | `.cursor/rules/remand.mdc` | Creates always-applied verification contract rule if missing. |
   | `codex` | `AGENTS.md` | Appends `<!-- remand:begin -->` ... `<!-- remand:end -->` contract block if absent. |
   | `antigravity` | `.agents/rules/remand.md` | Creates verification contract rule if missing. |
   | `git` | `.githooks/pre-commit` | Writes executable `remand check --staged --mode human` hook. Enable with `git config core.hooksPath .githooks`. |

2. **Run the fast feedback loop during edits**

   Use `--changed --fast` while iterating (agent mode is the default) to check config-lock governance and Tree-sitter guards on your diff without running managed adapters or full ratchets:

   ```bash
   remand check --changed --fast
   ```

3. **Format and apply safe auto-fixes**

   Run configured language formatters or apply safe lint fixes and formatting in one pass, or run `remand lint` to skip formatting checks:

   ```bash
   remand fmt
   remand check --fix
   remand lint
   ```

4. **Pass the full static verification gate**

   Run governance checks, Tree-sitter guards, lint, format checks, and entropy ratchets together:

   ```bash
   remand check
   ```

   If the gate exits `2` (`ESCALATE_TO_HUMAN`), stop immediately and review the diagnostic with a human rather than editing locked configs or adding suppressions.

5. **Inspect managed tools, ratchets, and rule rationale**

   Check cached tool slots, active entropy baselines, and tighten any headroom reported by `RMD-RAT-002`:

   ```bash
   remand tools status
   remand ratchet status
   remand ratchet sync
   remand explain RMD-TST-004
   ```

</DocsSteps>

::: warning Existing repositories with legacy debt
On an older codebase that already exceeds default limits (for example, files longer than 500 lines), run `remand ratchet snapshot --mode human` once as a human to record initial baselines in `remand.toml`. `snapshot` is intentionally blocked in `--mode agent` (exit `2`, `RMD-CFG-001`).
:::

## Next Steps

- Learn every flag, mode, output format, and exit code in [CLI & Modes](/docs/cli-and-modes).
- Customize `remand.toml` (v2), managed tool settings, and custom languages in [Configuration](/docs/configuration).
- Connect coding agents to `remand mcp` in [MCP & Agent Plugins](/docs/mcp).
