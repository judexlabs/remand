# AGENTS.md — Remand

## Visibility & License

`judexlabs/remand` is a **PUBLIC, MIT-licensed** repository. All source files, comments, test fixtures, commit messages, and pull requests are publicly visible.

## Repository Layout

- `catalog/rules.json` — single source of truth for all `RMD-*` rule IDs, domains, actions, and `Why / Fix / Do NOT` metadata.
- `crates/remand-core` — config parsing, rule catalog, diff/BLAKE3 tree hashing, governance locks, evidence receipts, entropy ratchets, and Compact/JSON/SARIF renderers.
- `crates/remand-guards` — Tree-sitter AST guards for JS/TS, Rust, Python, and Go (suppressions, test integrity, sleeps/retries, silent errors, contract comments, entropy counts).
- `crates/remand-adapters` — native toolchain adapters (`vp`/Oxlint/ESLint, Clippy/rustfmt, Ruff, golangci-lint/gofmt) with fail-closed missing-tool handling.
- `crates/remand-cli` — `remand` binary (`check`, `fmt`, `test`, `init`, `ratchet`, `explain`, and read-only stdio `mcp`) plus adversarial and manifest contract tests.
- `packages/remand-lint` (`@judexlabs/remand-lint`) — 15 Oxlint/ESLint v9+ rules and dual presets (`recommended`, `strict`, `layout`, `all`).
- `plugins/remand` — multi-harness agent plugin manifests, skill, and concise end-user rules.
  - Note: `plugins/remand/rules/AGENTS.md` is the **end-user plugin rule**, not this contributor guide.

## Public Hygiene & Security Boundaries

- **Strictly self-contained:** never add relative parent-directory `file:` dependencies, workspace overrides, imports, or references to sibling repositories or private packages.
- **No secrets or local paths:** never commit tokens, credentials, `.env` files, `.remand/receipt.json`, or machine-specific absolute filesystem paths (validated by `crates/remand-cli/tests/plugin_manifests.rs`).
- **Keep modules concise:** keep `.rs` and `.ts` source files under 500 lines and avoid `unwrap()`/`expect()`/`todo!()`/`unimplemented!()`/`dbg!()` in Rust (workspace Clippy lints deny them).
- **Pre-commit check:** inspect `git status` and `git diff` before committing or pushing.

## Verification Commands

Prerequisites: Rust (`cargo` / `rustc` >= 1.88), Node.js `>=22.18.0`, and `pnpm`.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm --filter @judexlabs/remand-lint build
pnpm --filter @judexlabs/remand-lint test
pnpm exec vp lint
cargo run --bin remand -- test
cargo run --bin remand -- check --mode agent --require-evidence
```

- Always build `@judexlabs/remand-lint` before running `vp lint` or `remand check`, because presets load the built bundle (`dist/index.js`).
- Do not add inline suppressions or `WAIVER(...)` comments in `--mode agent`.
