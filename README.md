<a href="https://remand.judexlabs.com">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/judexlabs/remand/release/.github/assets/hero-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/judexlabs/remand/release/.github/assets/hero-light.svg" />
    <img alt="Remand — Standalone agent-first static lint, format, and integrity gate" src="https://raw.githubusercontent.com/judexlabs/remand/release/.github/assets/hero-light.svg" width="100%" />
  </picture>
</a>

<p align="center">
  <a href="https://remand.judexlabs.com">Overview</a> &#183;
  <a href="https://remand.judexlabs.com/docs">Docs</a> &#183;
  <a href="https://remand.judexlabs.com/docs/rules">Rules</a> &#183;
  <a href="https://github.com/judexlabs/remand/releases">Releases</a> &#183;
  <a href="https://crates.io/crates/remand-cli">crates.io</a>
</p>

## Quick Start

```bash
curl -fsSL https://github.com/judexlabs/remand/releases/latest/download/install.sh | sh
remand init --harness claude,cursor,codex,antigravity,git --sync-tools
remand check --changed --fast
```

Also available via `cargo install remand-cli`, [GitHub Releases](https://github.com/judexlabs/remand/releases) (Windows `.zip` + `SHA256SUMS.txt`), and standalone `@judexlabs/remand-lint` on [npm](https://www.npmjs.com/package/@judexlabs/remand-lint). See [Installation](https://remand.judexlabs.com/docs/installation).

## What It Catches

Agent mode is the default, returning deterministic exit codes: `0` pass, `1` fix or lower ratchet, `2` escalate to human, `3` operational error.

```text
FAIL (mode=agent, exit=2, 2 issues, 41ms)
RMD-CFG-001 [integrity] [ESCALATE_TO_HUMAN] remand.toml:1:1 — Locked configuration file modified in agent mode
  Fix: Revert the config change; only strict downward edits inside `[ratchet.*]` are permitted.
RMD-TST-004 [stability] [FIX] src/worker.test.ts:18:9 — Fixed wall-clock sleep inside test code
  Fix: Await a deterministic completion signal instead of sleeping (never waivable).
```

## Core Capabilities

- **Native-first, zero drift:** Runs your existing Vite+, Oxlint, Oxfmt, or Clippy config first; falls back to an isolated `~/.remand/tools/` cache with zero repo pollution.
- **Anti-cheat Tree-sitter guards:** 31 catalog rules (`catalog/rules.json`) plus 15 `@judexlabs/remand-lint` JS/TS rules block suppressions, skipped tests, deleted assertions, sleeps, and locked-config edits.
- **Unidirectional entropy ratchets:** Keeps file size (`max_file_lines`), directory count (`max_files_per_dir`), and baselines strictly moving downward in agent mode (`remand ratchet sync`).
- **Agent-native MCP & custom packs:** Ships an 8-tool `remand mcp` stdio server, multi-harness plugins (Antigravity, Claude Code, Codex), and declarative `[languages.<id>]` adapters.

## Documentation

| Topic                               | Link                                                                                                   |
| :---------------------------------- | :----------------------------------------------------------------------------------------------------- |
| Installation & managed tool cache   | [remand.judexlabs.com/docs/installation](https://remand.judexlabs.com/docs/installation)               |
| Rules (31 core + 15 JS/TS lint)     | [remand.judexlabs.com/docs/rules](https://remand.judexlabs.com/docs/rules)                             |
| CLI subcommands, modes & exit codes | [remand.judexlabs.com/docs/cli-and-modes](https://remand.judexlabs.com/docs/cli-and-modes)             |
| `remand.toml` (v2) configuration    | [remand.judexlabs.com/docs/configuration](https://remand.judexlabs.com/docs/configuration)             |
| Supported stacks & custom languages | [remand.judexlabs.com/docs/stacks-and-adapters](https://remand.judexlabs.com/docs/stacks-and-adapters) |
| MCP server & harness plugins        | [remand.judexlabs.com/docs/mcp](https://remand.judexlabs.com/docs/mcp)                                 |

## License

Source code and tooling are licensed under **MIT** ([LICENSE](LICENSE)). Documentation prose under `apps/site/docs/**` and `apps/site/zh-cn/docs/**` is **CC BY 4.0** ([LICENSE-DOCS](LICENSE-DOCS)). Trademarks, brand marks, and self-hosted fonts are covered in [NOTICE](NOTICE).

---

<p align="center">
  Part of <a href="https://judexlabs.com"><strong>Judex Labs</strong></a> &#183;
  <a href="https://github.com/judexlabs">All Projects</a> &#183;
  <a href="https://judexlabs.com/docs">Docs</a> &#183;
  <a href="https://github.com/orgs/judexlabs/discussions">Discussions</a>
</p>
