<div align="center">
  <a href="https://judexlabs.com/remand">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/judexlabs/.github/release/brand/judex-mark-dark.svg" />
      <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/judexlabs/.github/release/brand/judex-mark-light.svg" />
      <img alt="Remand" src="https://raw.githubusercontent.com/judexlabs/.github/release/brand/judex-mark-light.svg" width="48" height="48" />
    </picture>
  </a>
  <h1>Remand</h1>
  <p><strong>The standalone agent-first static lint, format, and integrity gate.</strong></p>
  <p>
    <a href="https://judexlabs.com/remand">Overview</a> &#183;
    <a href="https://judexlabs.com/docs/remand">Docs</a> &#183;
    <a href="https://judexlabs.com/docs/remand/rules">Rules</a> &#183;
    <a href="https://github.com/judexlabs/remand/releases">Releases</a> &#183;
    <a href="https://crates.io/crates/remand-cli">crates.io</a> &#183;
    <a href="https://www.npmjs.com/package/@judexlabs/remand-lint">npm (@judexlabs/remand-lint)</a> &#183;
    <a href="https://github.com/orgs/judexlabs/discussions">Discussions</a>
  </p>
</div>

Remand manages pinned lint and format engines (`oxlint`, `oxfmt`, `@judexlabs/remand-lint`, `ruff`, `golangci-lint`) in an isolated user-level cache (`~/.remand/tools/`), configures everything from a single `remand.toml` (v2), and layers diff-aware Tree-sitter anti-cheat guards, unidirectional entropy ratchets, and an eight-tool MCP server built for coding agents, humans, and CI.

---

## Why Standalone Agent-First Linting

Traditional linters assume humans maintain dotfiles and devDependencies in every repository. Coding agents fail in a different way — they optimize for exit code `0`:

- Adding inline suppressions (`oxlint-disable`, `eslint-disable`, `@ts-expect-error`, `#[allow(...)]`, `# noqa`, `//nolint`) instead of fixing defects.
- Skipping tests, deleting assertions, or masking races with fixed wall-clock sleeps, retries, and inflated timeouts.
- Editing locked compiler, manifest, or CI configuration files to weaken the gate.
- Growing oversized files, flat directories, and legacy escape hatches over time.

Remand owns the static lint, format, and integrity loop directly—with zero pollution of the target repo's `package.json`, `node_modules`, or root dotfiles—and supports arbitrary custom languages via `[languages.<id>]` in `remand.toml`. Test execution stays with your repository scripts and agents.

## How Remand Compares

| Capability                                                            | Oxlint / Clippy / Ruff / golangci-lint | Lefthook / pre-commit |               Remand               |
| --------------------------------------------------------------------- | :------------------------------------: | :-------------------: | :--------------------------------: |
| Works out of the box with zero repo devDependencies or dotfiles       |                   No                   |          No           | Yes (isolated `~/.remand/tools/`)  |
| Single self-contained config (`remand.toml` v2)                       |                   No                   |        Partial        |                Yes                 |
| Block new suppressions & `WAIVER(...)` in agent mode                  |                Partial                 |          No           |        Yes (`RMD-WVR-001`)         |
| Block config weakening (allow strict downward ratchet shrink)         |                   No                   |          No           |        Yes (`RMD-CFG-001`)         |
| Block deleted assertions, skipped/focused tests, sleeps & retries     |                Partial                 |          No           |     Yes (`RMD-TST-001`..`005`)     |
| Unidirectional entropy ratchets (`sync` down, never up in agent mode) |                   No                   |          No           |     Yes (`RMD-RAT-001`..`002`)     |
| Declarative custom language packs (`sarif` / `json` / `regex`)        |                   No                   |     Orchestrates      |      Yes (`[languages.<id>]`)      |
| Deterministic `Why / Fix / Do NOT` + `ESCALATE_TO_HUMAN` contract     |                   No                   |          No           | Yes (Compact / JSON / SARIF / MCP) |

## Diagnostic Protocol

Every finding uses the canonical 31-rule catalog (`catalog/rules.json`) with deterministic exit codes (`0` pass, `1` fix/lower ratchet, `2` escalate to human, `3` operational error) and three output formats (`compact`, `json` schema v2, `sarif`). Agent mode is the default when `--mode` and `CI` are unset:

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

When agent mode sees `[ESCALATE_TO_HUMAN]` (exit `2`), the agent must stop immediately and ask a human instead of trying to bypass the rule. Humans pass `--mode human` when intentionally editing locked configs or snapshotting ratchets.

## Built-in Guards & `@judexlabs/remand-lint`

### Core, Guard, & Adapter Rules (`catalog/rules.json` — 31 Rules)

- **Governance & Environment:** `RMD-CFG-001` (locked config edited in agent mode), `RMD-ENV-001` (missing managed tool or system toolchain — fail closed).
- **Entropy Ratchets:** `RMD-RAT-001` (metric exceeded baseline), `RMD-RAT-002` (metric improved — run `remand ratchet sync`), `RMD-ENT-001` (`max_file_lines`, default `500`), `RMD-ENT-002` (`max_files_per_dir`, default `20`).
- **Waivers & Test Integrity (Tree-sitter, JS/TS/Rust/Python/Go):** `RMD-WVR-001` (suppression directives and agent-mode `WAIVER`), `RMD-TST-001` (`.skip`/`.only`/`#[ignore]`/`t.Skip`), `RMD-TST-002` (net reduction in tests or assertions), `RMD-TST-003` (tautological/empty tests), `RMD-TST-004` (fixed sleeps), `RMD-TST-005` (retries or inflated timeouts).
- **Correctness & Contracts:** `RMD-INT-001` (silent error swallowing), `RMD-INT-002` (unsafe panic, stub, or type escape), `RMD-INT-003` (conditional assertions), `RMD-CMT-001` (non-contract narrative comments — allows API docs, directives, headers, and `WHY:` / `INVARIANT:` / `SAFETY:` / `WARNING:` / `WAIVER(reason):`).

### `@judexlabs/remand-lint` (Oxlint + ESLint v9+)

15 deep JS/TS rules shipped as both Oxlint JSON presets (`./oxlint/recommended`, `./oxlint/strict`, `./oxlint/layout`, `./oxlint/all`) and ESLint v9+ flat configs (`configs.recommended`, `configs.strict`, `configs.layout`, `configs.all`). Remand installs `@judexlabs/remand-lint` automatically inside its isolated JS/TS tool bundle and supersedes overlapping Tree-sitter rules per stack to avoid duplicate diagnostics:

- **`recommended` (`RMD-TS-001`..`010`):** `no-test-doubles`, `no-fixed-sleep` (with import/alias tracing), `no-flake-masking`, `no-unsignaled-poll`, `no-conditional-expect`, `no-silent-catch`, `no-imported-mutation`, `no-elapsed-time-bound`, `no-cold-start-in-test`, `strict-msw`.
- **`strict` (adds `RMD-TS-011`..`013`):** `no-double-type-assertion`, `no-unsafe-type-escape`, `contract-comments`.
- **`layout` (`RMD-TS-014`..`015`):** `max-exports-per-module`, `package-exports`.
- **`all`:** all 15 rules.

## 60-Second Quickstart

### 1. Install `remand`

**Prebuilt binary (macOS & Linux):**

```bash
curl -fsSL https://github.com/judexlabs/remand/releases/latest/download/install.sh | sh
```

Windows `x86_64` archives (`.zip`) and `SHA256SUMS.txt` are attached to each `remand@*` [GitHub Release](https://github.com/judexlabs/remand/releases). Set `REMAND_VERSION` or `REMAND_INSTALL_DIR` to customize the installer.

**From crates.io (Rust `>= 1.88`):**

```bash
cargo install remand-cli
```

**Optional standalone JS/TS lint plugin (for direct Oxlint / Vite+ / ESLint v9+ usage):**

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
remand init --harness claude,cursor,codex,antigravity,git --preset standard --sync-tools
```

This creates a v2 `remand.toml` (with `default_mode = "agent"`), adds `.remand/` to `.gitignore`, installs idempotent agent/git hooks for the selected harnesses (`standard` or `strict` preset), and optionally prewarms managed tools in `~/.remand/tools/` (override with `REMAND_TOOLS_DIR`).

### 3. Run the Gate (8 CLI Subcommands)

```bash
remand check --changed --fast   # fast diff-only feedback loop (agent mode default)
remand check                    # full static gate: governance, guards, lint, fmt check, ratchets
remand check --fix              # apply safe auto-fixes and formatting, then re-verify
remand lint                     # governance, guards, lint, and ratchets without format check
remand fmt                      # format files using configured language formatters (--check to verify)
remand tools status             # inspect managed cache (also: `remand tools sync`, `remand tools clean`)
remand ratchet status           # inspect baselines (sync downward via `remand ratchet sync`)
remand explain RMD-TST-004      # full rule rationale and remediation
```

Pass `--offline` to `check`, `lint`, or `fmt` to prohibit network installs and fail closed (`RMD-ENV-001`, exit `2`) if a managed tool is not cached. Control live progress output on `stderr` with global flags `--progress <auto|tty|plain|never>` (defaults to `auto`: live TTY status or concise non-TTY milestone logs with slow-task heartbeats), `-v`/`--verbose` (streams live subprocess `stderr`), or `-q`/`--quiet` (silence; `remand mcp` is always silent).

### 4. Wire the Multi-Harness Plugin & MCP Server

`plugins/remand` ships manifests for Antigravity (`.antigravity-plugin/plugin.json`), Claude Code (`.claude-plugin/plugin.json`), and Codex (`.codex-plugin/plugin.json`), plus root marketplaces (`.agents/plugins/marketplace.json`, `.claude-plugin/marketplace.json`), rules (`plugins/remand/rules/AGENTS.md`), and skill docs (`plugins/remand/skills/remand/SKILL.md`).

The plugin connects to `remand mcp`, a stdio JSON-RPC 2.0 server exposing eight tools:

- **Read-only:** `remand_check`, `remand_lint`, `remand_diff_audit`, `remand_ratchet_status`, `remand_tools_status`, `remand_explain_rule`
- **Mutating (idempotent, lock-safe):** `remand_fmt`, `remand_fix`

## Support Matrix

| Stack                   | Detection Manifests / Extensions                                            | Managed Tool / Source                                      | Formatter        | Config Table         |
| ----------------------- | --------------------------------------------------------------------------- | ---------------------------------------------------------- | ---------------- | -------------------- |
| TypeScript / JavaScript | `package.json`, `tsconfig.json`, `.ts`/`.tsx`/`.js`/`.jsx`                  | Isolated npm (`oxlint`, `oxfmt`, `@judexlabs/remand-lint`) | `oxfmt`          | `[languages.ts]`     |
| Rust                    | `Cargo.toml`                                                                | System (`cargo clippy`)                                    | `cargo fmt`      | `[languages.rust]`   |
| Python                  | `pyproject.toml`, `ruff.toml`, `.ruff.toml`, `requirements.txt`, `setup.py` | SHA-256 binary (`ruff`)                                    | `ruff format`    | `[languages.python]` |
| Go                      | `go.mod`                                                                    | SHA-256 binary (`golangci-lint`) + system `gofmt`          | `gofmt`          | `[languages.go]`     |
| Custom Languages        | `extensions` / `manifests` in `remand.toml`                                 | `system`, `binary` (SHA-256), or `npm` (exact semver)      | Optional command | `[languages.<id>]`   |

Node.js (`>= 22.18.0`) is required only when an `npm`-backed language (`ts` or a custom `npm` tool) is active; pure Rust, Python, and Go repositories never require Node.js.

## Roadmap

- Homebrew, Scoop, and Winget packaging built on top of the GitHub Releases pipeline.
- Expanded first-party custom language recipes built on `[languages.<id>]`.
- Deeper cross-file AST guards for Rust, Python, and Go (matching `@judexlabs/remand-lint` helper tracing).
- Custom org rule packs layered on top of `catalog/rules.json`.

## License

MIT — see [LICENSE](LICENSE).

---

<p align="center">
  <strong>Judex Labs Ecosystem:</strong>
  <a href="https://judexlabs.com">judexlabs.com</a> &#183;
  <a href="https://github.com/judexlabs/docket">docket</a> &#183;
  <a href="https://github.com/judexlabs/remand">remand</a> &#183;
  <a href="https://github.com/judexlabs/inquest">inquest</a> &#183;
  <a href="https://github.com/judexlabs/assize">assize</a> &#183;
  <a href="https://github.com/judexlabs/miter">miter</a> &#183;
  <a href="https://github.com/judexlabs/rubric">rubric</a> &#183;
  <a href="https://github.com/judexlabs/website">website</a>
</p>
