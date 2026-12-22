# Remand

**The Agent-First Verification Gate — without replacing Oxlint, Clippy, Ruff, or golangci-lint.**

Remand wraps your repository's native linters, formatters, and test runners with diff-aware integrity guards, BLAKE3-hashed test receipts, unidirectional entropy ratchets, and a read-only MCP server designed for coding agents, humans, and CI.

---

## Why Linters Alone Aren't Enough

Native linters excel at catching syntax, style, and local bugs inside a single file. Coding agents fail in a different way — they optimize for exit code `0`:

- Adding inline suppressions (`oxlint-disable`, `eslint-disable`, `@ts-expect-error`, `#[allow(...)]`, `# noqa`, `//nolint`) instead of fixing defects.
- Skipping tests, deleting assertions, or masking races with fixed wall-clock sleeps, retries, and inflated timeouts.
- Editing locked linter, compiler, or CI configuration files to weaken the gate.
- Claiming tests pass from memory without running them against the final workspace tree.
- Growing oversized files, flat directories, and legacy escape hatches over time.

Remand closes that gap while delegating language-specific linting, formatting, and test execution to the native tools your repo already trusts.

## How Remand Compares

| Capability                                                            | Oxlint / Clippy / Ruff / golangci-lint | Lefthook / pre-commit |               Remand               |
| --------------------------------------------------------------------- | :------------------------------------: | :-------------------: | :--------------------------------: |
| Fast language-native lint & format rules                              |                  Yes                   |     Orchestrates      | Delegates (fail-closed if missing) |
| Run arbitrary commands on staged files                                |                   No                   |          Yes          |   Scoped diff/full orchestration   |
| Block new suppressions & `WAIVER(...)` in agent mode                  |                Partial                 |          No           |        Yes (`RMD-WVR-001`)         |
| Block config weakening (allow strict downward ratchet shrink)         |                   No                   |          No           |        Yes (`RMD-CFG-001`)         |
| Block deleted assertions, skipped/focused tests, sleeps & retries     |                Partial                 |          No           |     Yes (`RMD-TST-001`..`005`)     |
| Verify fresh BLAKE3-hashed test receipts per changed scope            |                   No                   |          No           |     Yes (`RMD-EVD-001`..`004`)     |
| Unidirectional entropy ratchets (`sync` down, never up in agent mode) |                   No                   |          No           |     Yes (`RMD-RAT-001`..`002`)     |
| Deterministic `Why / Fix / Do NOT` + `ESCALATE_TO_HUMAN` contract     |                   No                   |          No           | Yes (Compact / JSON / SARIF / MCP) |

## Diagnostic Protocol

Every finding uses the canonical catalog (`catalog/rules.json`) with deterministic exit codes (`0` pass, `1` fix/lower ratchet, `2` escalate to human, `3` operational error) and three machine-parseable output formats (`compact`, `json`, `sarif`):

```text
FAIL (mode=agent, exit=2, 2 issues, 41ms)
RMD-CFG-001 [integrity] [ESCALATE_TO_HUMAN] remand.toml:1:1 — Locked configuration file modified in agent mode
  Why: Editing linter, compiler, workflow, or gate configuration weakens enforcement instead of fixing the underlying code defect.
  Fix: Revert the configuration change and fix the reported source defect directly; in agent mode only strict downward edits inside `[ratchet.*]` are permitted.
  Do NOT: Relax lint rules, widen ignore globs, alter `tsconfig*.json`, or modify CI workflows to bypass a failing check.
RMD-TST-004 [stability] [FIX] src/worker.test.ts:18:9 — Fixed wall-clock sleep inside test code
  Why: Hard-coded sleeps (`setTimeout`, `Bun.sleep`, `waitForTimeout`, `thread::sleep`, `tokio::time::sleep`, `time.sleep`, `asyncio.sleep`, `time.Sleep`) mask race conditions, slow test suites, and flake under load.
  Fix: Await a deterministic completion signal (event, promise, channel, condition variable, or fake timers) instead of sleeping.
  Do NOT: Increase the sleep duration, move it into a helper module, or add a `WAIVER` (this rule is never waivable).
```

When `--mode agent` sees `[ESCALATE_TO_HUMAN]` (exit `2`), the agent must stop immediately and ask a human instead of trying to bypass the rule.

## Built-in Guards & `@judexlabs/remand-lint`

### Core, Guard, & Adapter Rules (`catalog/rules.json`)

- **Governance & Evidence:** `RMD-CFG-001` (locked config edited in agent mode), `RMD-EVD-001`..`004` (missing, stale, empty/skipped, or uncovered test receipt), `RMD-ENV-001` (required native tool missing — fail closed).
- **Entropy Ratchets:** `RMD-RAT-001` (metric exceeded baseline), `RMD-RAT-002` (metric improved — run `remand ratchet sync`), `RMD-ENT-001` (`max_file_lines`, default `500`), `RMD-ENT-002` (`max_files_per_dir`, default `20`).
- **Waivers & Test Integrity (Tree-sitter, JS/TS/Rust/Python/Go):** `RMD-WVR-001` (suppression directives and agent-mode `WAIVER`), `RMD-TST-001` (`.skip`/`.only`/`#[ignore]`/`t.Skip`), `RMD-TST-002` (net reduction in tests or assertions), `RMD-TST-003` (tautological/empty tests), `RMD-TST-004` (fixed sleeps), `RMD-TST-005` (retries or inflated timeouts).
- **Correctness & Contracts:** `RMD-INT-001` (silent error swallowing), `RMD-INT-002` (unsafe panic, stub, or type escape), `RMD-INT-003` (conditional assertions), `RMD-CMT-001` (non-contract narrative comments — allows API docs, directives, headers, and `WHY:` / `INVARIANT:` / `SAFETY:` / `WARNING:` / `WAIVER(reason):`).

### `@judexlabs/remand-lint` (Oxlint + ESLint v9+)

15 deep JS/TS rules shipped as both Oxlint JSON presets (`./oxlint/recommended`, `./oxlint/strict`, `./oxlint/layout`, `./oxlint/all`) and ESLint v9+ flat configs (`configs.recommended`, `configs.strict`, `configs.layout`, `configs.all`). When `@judexlabs/remand-lint` is active in a JS/TS stack, overlapping Tree-sitter rules are automatically superseded to avoid duplicate diagnostics:

- **`recommended` (`RMD-TS-001`..`010`):** `no-test-doubles`, `no-fixed-sleep` (with import/alias tracing), `no-flake-masking`, `no-unsignaled-poll`, `no-conditional-expect`, `no-silent-catch`, `no-imported-mutation`, `no-elapsed-time-bound`, `no-cold-start-in-test`, `strict-msw`.
- **`strict` (adds `RMD-TS-011`..`013`):** `no-double-type-assertion`, `no-unsafe-type-escape`, `contract-comments`.
- **`layout` (`RMD-TS-014`..`015`):** `max-exports-per-module`, `package-exports`.
- **`all`:** all 15 rules.

## 60-Second Quickstart

### 1. Install `remand` (and Optional `@judexlabs/remand-lint`)

**Prebuilt binary (macOS & Linux):**

```bash
curl -fsSL https://github.com/judexlabs/remand/releases/latest/download/install.sh | sh
```

Windows `x86_64` archives (`.zip`) and `SHA256SUMS.txt` are attached to each `remand@*` [GitHub Release](https://github.com/judexlabs/remand/releases). Set `REMAND_VERSION` or `REMAND_INSTALL_DIR` to customize the installer.

**From crates.io (Rust `>= 1.88`):**

```bash
cargo install remand-cli
```

**JS/TS deep lint rules (Oxlint / Vite+ / ESLint v9+):**

```bash
pnpm add -D @judexlabs/remand-lint
```

**From source:**

```bash
git clone https://github.com/judexlabs/remand.git
cd remand
cargo install --path crates/remand-cli
```

### 2. Initialize Your Repository

```bash
remand init --harness claude,cursor,codex,antigravity,git --preset standard
```

This creates `remand.toml`, adds `.remand/` to `.gitignore`, and installs idempotent agent/git hooks for the selected harnesses (`standard` or `strict` preset).

### 3. Run the Gate

```bash
remand check --changed --fast --mode agent   # fast diff-only feedback loop
remand fmt                                    # run native formatters
remand test                                   # run suites & write .remand/receipt.json
remand check --mode agent --require-evidence  # full gate with fresh test receipt
remand ratchet status                         # inspect baselines (sync downward via `remand ratchet sync`)
remand explain RMD-TST-004                    # full rule rationale and remediation
```

### 4. Wire the Multi-Harness Plugin & Read-Only MCP Server

`plugins/remand` ships manifests for Antigravity (`.antigravity-plugin/plugin.json`), Claude Code (`.claude-plugin/plugin.json`), and Codex (`.codex-plugin/plugin.json`), plus root marketplaces (`.agents/plugins/marketplace.json`, `.claude-plugin/marketplace.json`), rules (`plugins/remand/rules/AGENTS.md`), and skill docs (`plugins/remand/skills/remand/SKILL.md`).

The plugin connects to `remand mcp`, a read-only stdio JSON-RPC 2.0 server exposing five tools:

- `remand_check`
- `remand_diff_audit`
- `remand_ratchet_status`
- `remand_test_receipt`
- `remand_explain_rule`

## Support Matrix

| Stack                   | Detection Manifests                                                         | Linter                                       | Formatter         | Test Runner                        | Deep Lint Plugin         |
| ----------------------- | --------------------------------------------------------------------------- | -------------------------------------------- | ----------------- | ---------------------------------- | ------------------------ |
| TypeScript / JavaScript | `package.json`, `tsconfig.json`, `vite.config.*`                            | `vp lint`, `oxlint`, `eslint`                | `vp fmt`, `oxfmt` | `vp test`, `vitest`, `node --test` | `@judexlabs/remand-lint` |
| Rust                    | `Cargo.toml`                                                                | `cargo clippy`                               | `cargo fmt`       | `cargo nextest`, `cargo test`      | Tree-sitter guards       |
| Python                  | `pyproject.toml`, `ruff.toml`, `.ruff.toml`, `requirements.txt`, `setup.py` | `ruff check`                                 | `ruff format`     | `pytest` (JUnit XML)               | Tree-sitter guards       |
| Go                      | `go.mod`                                                                    | `golangci-lint` (optional `go vet` fallback) | `gofmt`           | `go test -json`                    | Tree-sitter guards       |

## Roadmap

- Homebrew, Scoop, and Winget packaging built on top of the GitHub Releases pipeline.
- Expanded multi-package monorepo selective test execution and receipt caching.
- Deeper cross-file AST guards for Rust, Python, and Go (matching `@judexlabs/remand-lint` helper tracing).
- Custom org rule packs layered on top of `catalog/rules.json`.

## License

MIT — see [LICENSE](LICENSE).
