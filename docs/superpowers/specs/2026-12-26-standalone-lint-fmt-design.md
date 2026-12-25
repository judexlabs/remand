# Remand Standalone Agent-First Lint & Format CLI — Design Specification

- **Date:** 2026-12-26
- **Status:** Approved
- **Target Version:** `remand` `0.2.0` (`remand.toml` `version = 2`, JSON verdict `schema_version = 2`)
- **Repository:** `judexlabs/remand` (Public, MIT)

---

## 1. Intent & Why

Remand is an **agent-native, standalone static lint, format, and engineering-discipline CLI** that is directly responsible to coding agents and converses directly with them (via CLI, hooks, and MCP), rather than optimizing for human IDE squiggles.

Previously, Remand acted as a thin wrapper requiring every target repository to pre-install and pre-configure external linters, formatters, and test runners (`vp`, `oxlint`, `oxfmt`, `ruff`, `golangci-lint`, `@judexlabs/remand-lint`) and failing closed (`RMD-ENV-001`) when absent, while also wrapping test execution and BLAKE3 test receipts.

This redesign reshapes Remand around four user-decided principles:

1. **Direct agent ownership:** Remand talks directly to coding agents over CLI, hooks, and read+write MCP tools (`remand_fmt`, `remand_fix`), defaulting to `--mode agent` discipline out of the box.
2. **Standalone batteries-included lint & fmt:** Underlying engines (`oxlint`, `oxfmt`, `@judexlabs/remand-lint`, `ruff`, `golangci-lint`, etc.) are managed as Remand tool dependencies in an isolated user-level cache (`~/.remand/tools/`), never mutating the target repository's `package.json`, `node_modules`, or root dotfiles.
3. **Single self-contained configuration:** `remand.toml` is Remand's sole configuration source. Remand never reverse-engineers or merges external `.oxlintrc*`, `vite.config.*`, `eslint.config.*`, or `ruff.toml`. External linters may coexist independently; for formatting, per-language `fmt = false` and style knobs avoid formatter ping-pong.
4. **Pure static scope:** `remand test` and BLAKE3 test receipts (`RMD-EVD-001..004`, `.remand/receipt.json`, `remand_test_receipt`) are removed completely. Test execution stays with the agent / repository scripts; Remand stays purely static, fast, and trivially extensible to arbitrary languages without test-runner output parsers.

---

## 2. Goals, Non-Goals, and Anti-Goals

### Goals

- Work out of the box on any repository—including a brand-new repository with zero linter configs or devDependencies—via `remand check`, `remand lint`, and `remand fmt`.
- Manage version-pinned tool engines in an isolated user-level cache across three provider types:
  - Isolated `npm` bundles (for NAPI-based tools: `oxlint`, `oxfmt`, `@judexlabs/remand-lint`, optional `oxlint-tsgolint`).
  - SHA-256-verified standalone `binary` archives (`ruff`, `golangci-lint`).
  - `system` toolchains (`cargo clippy`, `rustfmt`, `gofmt`).
- Drive built-in first-class language packs (`ts`, `rust`, `python`, `go`) strictly from `remand.toml` via ephemeral config files under `.remand/cache/` passed with `--config` / `--isolated`, eliminating external config scraping (`detect_lint.rs`).
- Support declarative custom language extensions via `[languages.<id>]` in `remand.toml` (extensions/manifests, optional managed tool, `lint`/`fmt` commands, `sarif`/`json`/`regex`/`exit_code` output parsers) with zero Rust recompilation.
- Preserve Remand's agent-first discipline: deterministic `Why / Fix / Do NOT` diagnostics, exit codes (`0` pass, `1` fix/lower-ratchet, `2` `ESCALATE_TO_HUMAN`, `3` operational error), Tree-sitter anti-cheat guards, config lock (`RMD-CFG-001`), and unidirectional entropy ratchets (`max_file_lines`, `max_files_per_dir`, `legacy_waivers`, `rust_unwrap`, `ts_any`).
- Expose a complete agent dialogue surface over both CLI and MCP (including guarded `remand_fmt` and `remand_fix`).

### Non-Goals

- Running tests or verifying BLAKE3 test receipts (`remand test`, `.remand/receipt.json`, `RMD-EVD-001..004`, `remand_test_receipt`).
- Building an IDE LSP server or syncing Remand rules into human editor configs.
- Parsing, merging, or migrating external `.oxlintrc*`, `vite.config.*`, `eslint.config.*`, or `ruff.toml`.
- Embedding `oxlint`, `oxfmt`, or `ruff` as Rust library crates in `Cargo.toml`.
- Shipping a separate npm launcher package (deferred to a future phase).

### Anti-Goals

- Mutating or polluting a target repository's `package.json`, `node_modules`, lockfiles, or root config files.
- Silently skipping an enabled or detected language when its tool is missing or offline—Remand must always fail closed with `RMD-ENV-001` (`ESCALATE_TO_HUMAN`, exit `2`).
- Allowing `--mode agent` to weaken locked configs, add waivers, or execute unpinned/unverified remote binaries.
- Unresolvable formatting ping-pong when a repository runs an external formatter.
- Breaking public MIT repository hygiene (zero sibling `file:` dependencies, zero local paths, byte-identical `catalog/rules.json` mirror, `plugins/remand/rules/AGENTS.md <= 12` lines).

---

## 3. Constraints

- **Public MIT repository:** Strictly self-contained; `tools/release/src/manifest.ts` parses `Commands` in `crates/remand-cli/src/cli.rs`, `tool_definitions()` in `crates/remand-cli/src/cmd_mcp_tools.rs`, and `catalog/rules.json`.
- **Rust workspace discipline:** Edition 2024, MSRV `1.88`, workspace Clippy denies `unwrap_used`, `expect_used`, `todo`, `unimplemented`, `dbg_macro`, `let_underscore_must_use`; keep `.rs` and `.ts` source files under 500 lines.
- **Keep existing 4 crates** (`remand-core`, `remand-guards`, `remand-adapters`, `remand-cli`) — place the managed tool subsystem under `crates/remand-adapters/src/tools/` _(architect's call: keeps clean internal module separation while avoiding a 5th crates.io crate and new OIDC Trusted Publisher bootstrap)_.
- **Oxc NAPI runtime reality:** `oxlint@1.98+` and `oxfmt@0.83+` ship on npm as NAPI `.node` addons executed through Node.js (`>= 22.18.0`) to support `jsPlugins` (`@judexlabs/remand-lint`), `oxlint-tsgolint`, and full multi-format `oxfmt`. Therefore Node.js is required **only** when an `npm`-backed language (`ts` or custom `npm` tool) is active; pure Rust, Python, and Go repositories never require Node.js.

---

## 4. Approaches Considered

We evaluated three viable architectures (dropping static Rust crate embedding of `oxlint`/`oxfmt`/`ruff` because they do not publish stable embeddable library APIs and cannot cover Go or arbitrary custom languages):

| Approach                                                                                   | Summary                                                                                                                                                                                                                                    | Trade-offs                                                                                                                                                                                                                                                                                             | Outcome                      |
| :----------------------------------------------------------------------------------------- | :----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :--------------------------- |
| **A. Rust Single Binary + Isolated Multi-Source Tool Cache + Declarative `[languages.*]`** | Single Rust binary manages `~/.remand/tools/` via `npm` (isolated), `binary` (SHA-256), and `system` providers; drives tools via `.remand/cache/*` configs generated from `remand.toml`; supports arbitrary `[languages.<id>]` extensions. | Equal first-class support for all languages without forcing Node.js on Rust/Python/Go repos; directly reuses `oxlint` + `oxfmt` + `@judexlabs/remand-lint` without rewriting 15 JS/TS rules; requires a focused `tools/` cache module and initial network fetch (prewarmable via `remand tools sync`). | **Selected (User Decision)** |
| **B. npm-First Distribution**                                                              | Main CLI ships as an npm package declaring `oxlint`, `oxfmt`, `@judexlabs/remand-lint` as direct `dependencies` alongside platform Rust binaries.                                                                                          | Zero custom npm cache logic for JS/TS, but forces Node.js onto pure Rust/Python/Go repositories and treats non-JS toolchains as second-class.                                                                                                                                                          | Rejected                     |
| **C. Zero-Node Pure Rust Kernel**                                                          | Port remaining `@judexlabs/remand-lint` rules into Rust and replace NAPI `oxlint`/`oxfmt` with Biome or limited standalone binaries.                                                                                                       | Zero Node.js dependency, but gives up `oxlint` `jsPlugins`/type-aware and full `oxfmt` format coverage while forcing upfront rewrite/maintenance of all 15 JS/TS rules.                                                                                                                                | Rejected                     |

---

## 5. Architecture & Detailed Design

> Decisions made directly by the user are marked **[User Decision]**; engineering defaults settled during design/builder review are marked **[Architect's Call]** for review.

### 5.1 Removals (Test Runner, Evidence Receipts, & External Config Scraping)

- **[User Decision]** Remove test execution and test receipts end to end:
  - Delete `crates/remand-core/src/evidence.rs`, `crates/remand-core/src/evidence_tests.rs`, `EvidenceConfig`, `RatchetConfig.skipped_tests`, `Verdict.evidence_summary`, and `JsonVerdict.evidence_summary`.
  - Delete `crates/remand-cli/src/cmd_test.rs`, `Commands::Test`, `CheckArgs.require_evidence`, and MCP tool `remand_test_receipt`.
  - Remove `RMD-EVD-001`, `RMD-EVD-002`, `RMD-EVD-003`, and `RMD-EVD-004` from both `catalog/rules.json` and `crates/remand-core/catalog/rules.json`; update `RMD-ENV-001` remediation copy to reference managed tools and `remand tools sync`.
  - Remove `LanguageAdapter::test`, `DetectedStack.has_tests`, `parse_vitest_json`, `parse_tap_summary`, `parse_cargo_test_summary`, `parse_nextest_summary`, `parse_junit_xml`, `parse_go_test_json`, and the unused `quick-xml` workspace dependency.
- **[User Decision]** Remove external linter config reverse-engineering:
  - Delete `crates/remand-adapters/src/detect_lint.rs`, `detect_vp_project`, and `TsRunner::Vp` / `TsRunner::Eslint`.
- **[Architect's Call]** Bump JSON verdict output `JSON_SCHEMA_VERSION` from `1` to `2` since `evidence_summary` is removed from `JsonVerdict`.

### 5.2 Configuration Schema (`remand.toml`, `version = 2`)

- **[Architect's Call]** Bump `CONFIG_VERSION = 2`. Parsing a `version = 1` config returns a clear migration error instructing the user to remove `[evidence]`, rename `[adapters.*]` to `[languages.*]`, or re-run `remand init`.
- **[User Decision]** `[gate].default_mode` defaults to `"agent"` (both in `RemandConfig::default()` and `remand init --preset standard` / `strict`). Precedence remains: explicit `--mode` → `CI=true|1` (`ci`) → `config.gate.default_mode` (`agent`). Humans intentionally editing locked configs or running `remand ratchet snapshot` pass `--mode human`.

```toml
version = 2

[gate]
default_mode = "agent" # "agent" (default) | "human" | "ci"
max_issues = 10
fail_on_missing_tool = true

[tools]
auto_install = true # false or --offline fails closed with RMD-ENV-001
cache_dir = "" # optional; precedence: REMAND_TOOLS_DIR -> cache_dir -> ~/.remand/tools
npm_client = "auto" # "auto" (npm -> pnpm -> bun) | "npm" | "pnpm" | "bun"

# Optional version overrides for built-in tools (human-edited; locked in agent mode)
# [tools.versions]
# oxlint = "1.98.0"
# oxfmt = "0.83.0"
# remand_lint = "0.1.2"
# ruff = "0.14.0"
# golangci_lint = "2.1.0"

[ignore]
paths = ["tests/adversarial/**", "fixtures/**"]

[diff]
base = "HEAD"
lock_configs = [
  "remand.toml",
  "tsconfig*.json",
  "Cargo.toml",
  "pyproject.toml",
  "go.mod",
  ".github/workflows/*",
]
allow_ratchet_shrink_in_agent_mode = true

[guards]
contract_comments = "diff" # "diff" | "all" | "off"
allowed_comment_prefixes = ["WHY", "INVARIANT", "SAFETY", "WARNING", "WAIVER"]
max_file_lines = 500
max_files_per_dir = 20

# Built-in language packs
[languages.ts]
enabled = "auto" # "auto" | true | false
preset = "strict" # "recommended" | "strict" | "all"
type_aware = "auto" # "auto" | true | false
type_check = "auto" # "auto" (matches type_aware) | true | false
fmt = true # set false to avoid ping-pong with an external formatter
fmt_web_assets = false # true also formats CSS/JSON/MD/YAML inside the ts scope
[languages.ts.fmt_options]
single_quote = true
semi = true
print_width = 100
tab_width = 2
trailing_comma = "all"
sort_package_json = true
# Optional structured rule overrides (maps 1:1 to generated oxlint.json)
# [languages.ts.rules]
# "no-console" = "error"
# [[languages.ts.overrides]]
# files = ["packages/remand-lint/src/index.ts"]
# rules = { "remand-lint/max-exports-per-module" = ["error", { max = 7 }] }

[languages.rust]
enabled = "auto"
fmt = true

[languages.python]
enabled = "auto"
fmt = true
select = ["E", "F", "B", "W", "S", "UP", "SIM", "PT", "RUF"]
ignore = []
# line_length = 100

[languages.go]
enabled = "auto"
fmt = true
allow_go_vet_fallback = false

# Declarative custom language extension (no Rust recompilation required)
# [languages.sql]
# enabled = "auto"             # "auto" activates when manifests or matching extension files exist
# extensions = [".sql"]
# manifests = []
# entropy = false              # [Architect's Call] opt-in for max_file_lines / max_files_per_dir
# expand_files = false         # [Architect's Call] false => {files} becomes "." on full runs
# [languages.sql.tool]
# provider = "system"          # "system" | "binary" | "npm"
# bin = "sqlfluff"
# # For provider = "binary": version, url, sha256 (mandatory!), archive = "tar.gz" | "zip" | "raw", bin
# # For provider = "npm": version (exact semver, no ranges), packages = { "pkg" = "1.2.3" }, bin
# [languages.sql.lint]
# command = ["{bin}", "lint", "--format", "json", "{files}"]
# fix_command = ["{bin}", "fix", "{files}"]
# format = "sarif"             # "sarif" | "json" | "regex" | "exit_code"
# # regex = "(?P<file>[^:]+):(?P<line>\\d+):(?P<col>\\d+):\\s*(?P<message>.+)"
# # why = "..."
# # fix = "..."
# # do_not = "..."
# [languages.sql.fmt]
# command = ["{bin}", "format", "{files}"]
# check_command = ["{bin}", "format", "--check", "{files}"]
# check_format = "list_files"  # "list_files" | "exit_code"

[ratchet]
# max_file_lines, max_files_per_dir, legacy_waivers, rust_unwrap, ts_any
```

#### Schema & Config Calls **[Architect's Call]**

- **Structured TS rule overrides:** `[languages.ts.rules]` accepts either severity strings (`"off" | "warn" | "error"`) or `[severity, options]` tuples (`toml::Value` serialized to JSON), and `[[languages.ts.overrides]]` maps directly to `oxlint.json` `overrides`, enabling `preset = "all"` repos (including `remand` itself) to set per-file caps such as `remand-lint/max-exports-per-module`.
- **TS `type_aware` + `type_check` monorepo detection:** When `type_aware = "auto"`, Remand enables `--type-aware` only when `tsconfig.json` exists in the stack root **and** a `node_modules` directory exists at or above the stack root up to `repo_root` (preventing false failures on dependency-free fresh repos while working in monorepos). `type_check = "auto"` follows `type_aware` and passes `--type-check` to `oxlint` (using `oxlint-tsgolint`) so agents catch TypeScript compiler errors alongside lint diagnostics; either can be toggled independently.
- **Custom language semantics:**
  - `enabled = "auto"` activates when any declared `manifests` exist OR (when `manifests` is empty) any non-ignored file matches `extensions`. Declaring a custom language with both `manifests` and `extensions` empty fails config validation.
  - Custom `extensions` are excluded from `max_file_lines` / `max_files_per_dir` entropy scans unless `entropy = true` is explicitly set (default `false` for custom languages, `true` for built-in `ts`/`rust`/`python`/`go`).
  - On full (non-`--changed`) runs, `{files}` expands to `.` unless `expand_files = true` (which walks matching non-ignored files and chunks invocations safely within OS `ARG_MAX` limits).
  - For `lint.format = "regex"`, named captures `file` and `message` are required (`line`, `col`, `rule` optional, defaulting to `1`, `1`, and `<lang_id>`). For `sarif`, `json`, and `regex`, a non-zero exit with zero parsed diagnostics always emits a fail-closed `tool_crash_diagnostic`. For `exit_code`, any non-zero exit emits a single scope diagnostic summarizing stdout/stderr.
  - Command templates substitute `{bin}`, `{root}`, `{config}`, and `{files}` strictly as discrete `argv` elements (never via shell interpolation).

### 5.3 Managed Tool Cache (`crates/remand-adapters/src/tools/`)

- **Cache directory resolution:** `REMAND_TOOLS_DIR` env → `config.tools.cache_dir` (if non-empty) → `~/.remand/tools` (Unix) / `%LOCALAPPDATA%\remand\tools` (Windows).
- **Storage layout & concurrency:**
  - `<cache_root>/<provider>/<tool_id>/<version_or_lock_hash>/` with atomic staging directory → rename → `.ready.json` stamp.
  - Cross-process advisory lockfile per tool slot prevents concurrent agent processes from corrupting an in-progress install.
- **Built-in pinned tool registry:**
  - `oxc` (`npm` provider): installs pinned `oxlint`, `oxfmt`, `@judexlabs/remand-lint` (plus `oxlint-tsgolint` when `type_aware` / `type_check` is active) into `<cache_root>/npm/oxc/<bundle_hash>/`.
    - **[Architect's Call] Supply-chain integrity:** Remand embeds a canonical `package.json` + lockfile (`package-lock.json` with SHA-512 SRI hashes, compiled in via `include_str!`) for the default built-in `oxc` bundle and installs with `--ignore-scripts` (verified: Oxc uses platform `optionalDependencies`, not postinstall scripts). If `[tools.versions]` overrides a built-in npm version or a custom `npm` tool is declared, exact semver versions (no `^`/`~`/ranges) + `--ignore-scripts` are enforced.
  - `ruff` (`binary` provider): pinned release version + 5-platform archive URLs (`aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`) + mandatory compiled-in SHA-256 checksums, downloaded and extracted in pure Rust.
  - `golangci-lint` (`binary` provider): pinned v2 release + 5-platform URLs + mandatory SHA-256 checksums.
  - `cargo` and `gofmt` (`system` provider): resolved from `PATH`.
- **Fail-closed & offline semantics:**
  - If a required tool is missing from cache and (`--offline` or `REMAND_OFFLINE=1` or `!config.tools.auto_install` or network/runtime fails), emit `RMD-ENV-001` (`ESCALATE_TO_HUMAN`, exit `2`) naming the exact missing tool and remediation (`remand tools sync` or installing Node `>= 22.18.0` / `cargo`).
  - Custom `binary` tools MUST specify a pinned 64-hex `sha256` checksum (config validation fails closed otherwise). Because `remand.toml` is locked in `agent` mode (`RMD-CFG-001`), agents cannot inject custom tools or alter pinned versions.

### 5.4 Ephemeral Config Generation & Deterministic Deduplication

- Ephemeral configs are written under `<repo_root>/.remand/cache/` (already ignored by `.gitignore`, `remand-guards`, and `compute_tree_hash`):
  - **`ts`:**
    - Writes `.remand/cache/oxlint.json` loading the managed `@judexlabs/remand-lint` plugin via its resolved path inside `<cache_root>/npm/oxc/<hash>/node_modules/@judexlabs/remand-lint/dist/index.js`, enabling Oxlint built-in rules, preset rules (`recommended` / `strict` / `all`), user `[languages.ts.rules]`, `[[languages.ts.overrides]]`, and `[ignore].paths`.
    - **[Architect's Call] `contract-comments` scope parity:** Because `@judexlabs/remand-lint`'s `contract-comments` rule scans whole files with hardcoded prefixes, the generated `oxlint.json` explicitly disables `remand-lint/contract-comments` whenever `guards.contract_comments != "all"` OR `guards.allowed_comment_prefixes` differs from defaults—leaving Tree-sitter `RMD-CMT-001` active for JS/TS without modifying `@judexlabs/remand-lint`.
    - **Deterministic deduplication:** Whenever managed `oxlint` runs cleanly, `TsAdapter` computes the exact set of superseded Tree-sitter rules directly from the generated `oxlint.json` rule set (including whether `remand-lint/contract-comments` was enabled), eliminating all string scraping from `detect_lint.rs`.
    - Writes `.remand/cache/oxfmt.json` from `[languages.ts.fmt_options]` + `[ignore].paths`, and invokes `<oxfmt> --config .remand/cache/oxfmt.json --disable-nested-config [--check | --write] <targets>`.
    - Unless `fmt_web_assets = true`, `oxfmt` targets only JS/TS extensions (`.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`, `.mjs`, `.cjs`), so non-JS repositories never trigger Node/`oxfmt` on `README.md` or JSON files.
  - **`python`:** Writes `.remand/cache/ruff.toml` from `[languages.python]` + `[ignore].paths` and runs `<ruff> check --config .remand/cache/ruff.toml --isolated --output-format json [--fix] <targets>` and `<ruff> format --config .remand/cache/ruff.toml --isolated [--check] <targets>`.
  - **`rust`:** Runs `cargo clippy [--workspace] --all-targets --message-format=json` and formatting via `cargo fmt --all [-- --check]`.
    - **[Architect's Call] Ignore safety & `--fix`:** In `remand fmt` (write mode), if `[ignore].paths` excludes any `.rs` files in the workspace, invoke `rustfmt --edition <edition>` on non-ignored `.rs` files instead of `cargo fmt --all` so ignored files are never rewritten. `--fix` does **not** run `cargo clippy --fix` (avoids dirty-tree partial edits and rebuild churn); `remand fmt` / `check --fix` still formats Rust via `rustfmt`/`cargo fmt`.
  - **`go`:** Runs managed `<golangci-lint> run --no-config --output.json.path=stdout [--fix]` (or optional `go vet` fallback) and `gofmt`.
    - **[Architect's Call] Ignore safety:** Walk non-ignored `.go` files (excluding `[ignore].paths`) and invoke `gofmt -l` / `gofmt -w` on chunked file paths rather than `.` so ignored files are never modified.

### 5.5 CLI, MCP, and Agent Plugin Surface

- **CLI subcommands:**
  - `remand check [--fix] [--changed] [--staged] [--fast] [--base REF] [--mode agent|human|ci] [--format compact|json|sarif] [--max-issues N] [--all] [--offline]` — full static gate (config lock + lint + fmt check + guards + ratchets; with `--fix`, applies formatting and safe lint auto-fixes first, then re-runs verification).
  - `remand lint [--fix] [--changed] [--staged] [--base REF] [--mode ...] [--format ...] [--max-issues N] [--all] [--offline]` — config lock + lint + guards + ratchets without formatting checks/writes.
  - `remand fmt [--check] [--changed] [--staged] [--format compact|json|sarif] [--offline]` — format active languages (writes in place by default; `--check` verifies without modifying files).
  - `remand tools <status | sync | clean> [--format compact|json]` — inspect cache state, pre-install pinned tools for CI/offline sandboxes, or prune unreferenced cached versions.
  - `remand init [--harness claude,cursor,codex,antigravity,git] [--preset standard|strict] [--sync-tools]` — generate `remand.toml` (v2), `.gitignore` entry for `.remand/`, agent/git hooks, and optionally sync tools.
  - `remand ratchet <status | sync | snapshot> [--mode ...]`
  - `remand explain <RULE_ID>`
  - `remand mcp [--root PATH]`
- **[Architect's Call] `--fix` validation:** Combining `--fix` with `--staged` (index vs working-tree divergence) or `--fast` (adapters skipped) fails immediately with exit `3`. `--fix` is permitted in `--mode agent` strictly for safe formatting and linter auto-fixes (never touching locked configs or adding waivers).
- **[User Decision] MCP server (`remand mcp`) — read + guarded write tools:**
  - Read-only (`readOnlyHint: true, destructiveHint: false, idempotentHint: true`):
    - `remand_check` (`mode`, `changed`, `fast`, `offline`)
    - `remand_lint` (`mode`, `changed`, `fast`, `offline`)
    - `remand_diff_audit` (`mode`)
    - `remand_ratchet_status` (`mode`)
    - `remand_tools_status` ()
    - `remand_explain_rule` (`rule_id`)
  - Guarded mutating (`readOnlyHint: false, destructiveHint: false, idempotentHint: true`):
    - `remand_fmt` (`changed`, `offline`) — runs formatters across active languages and returns a schema-v2 JSON verdict.
    - `remand_fix` (`mode`, `changed`, `offline`) — runs `remand fmt` + safe linter auto-fixes, then executes full verification and returns the final schema-v2 JSON verdict (never modifies locked configs or inserts waivers).
- **Hooks & Plugin (`plugins/remand/`):**
  - `PostToolUse`: `remand check --changed --fast --mode agent`
  - `Stop`: `remand check --mode agent`
  - Git `pre-commit`: `remand check --staged --mode human`
  - Update `plugins/remand/rules/AGENTS.md` (strictly `<= 12` lines), `plugins/remand/skills/remand/SKILL.md`, `crates/remand-cli/tests/plugin_manifests.rs`, `crates/remand-cli/tests/manifest_parity.rs`, and `tools/release/src/manifest.test.ts` to reflect the new subcommands, MCP tools, and removal of `remand test`.

---

## 6. Verification Strategy (For Implementation Phase)

- Unit & contract tests with injected fake `CommandRunner` and fake `ToolProvisioner` (zero live network access in `cargo test --workspace`).
- Lockfile concurrency, SHA-256 verification failure (tampered archive → fail closed), `--offline` missing-tool (`RMD-ENV-001`, exit `2`), ephemeral `.remand/cache/*` config generation, `contract-comments` scope parity, custom `[languages.<id>]` (`sarif`/`json`/`regex`/`exit_code` + command injection safety), `--fix` flag validation, and MCP read/write tool tests.
- Full workspace gates: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `pnpm --filter @judexlabs/remand-lint build && pnpm --filter @judexlabs/remand-lint test && pnpm lint`, and dogfooding `cargo run --bin remand -- check --mode agent` on `remand` itself.

---

## 7. Left to the Builder

- Exact Rust HTTP/TLS/archive/lockfile crate choices (must satisfy MSRV `1.88`, Clippy deny lints, and 5-target cross-compilation in `.github/workflows/release.yml`).
- Internal file decomposition under `crates/remand-adapters/src/tools/` and `crates/remand-adapters/src/custom.rs` (keeping every `.rs` file under 500 lines).
- Exact initial pinned versions and SHA-256 checksum tables for `oxlint`, `oxfmt`, `@judexlabs/remand-lint`, `oxlint-tsgolint`, `ruff`, and `golangci-lint` at implementation time.
