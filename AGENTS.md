# AGENTS.md — Remand

## Visibility & License

`judexlabs/remand` is a **PUBLIC, dual-licensed** repository. All source files, comments, test fixtures, commit messages, and pull requests are publicly visible.

- **Code, CLI, guards, adapters, `@judexlabs/remand-lint`, release tooling, site source, and config examples:** MIT License (`MIT`, see `LICENSE`).
- **Documentation prose under `apps/site/docs/**` and `apps/site/zh-cn/docs/**`:** Creative Commons Attribution 4.0 International (`CC BY 4.0`, see `LICENSE-DOCS`).
- **Trademarks, brand assets, & self-hosted fonts:** Judex Labs trademarks and brand assets are reserved; self-hosted `Inter` and `JetBrains Mono` variable fonts are licensed under `SIL OFL-1.1` (see `NOTICE`).

## Repository Layout

- `catalog/rules.json` — single source of truth for all 31 `RMD-*` rule IDs, domains, actions, and `Why / Fix / Do NOT` metadata (mirrored byte-identically to `crates/remand-core/catalog/rules.json` for cross-platform `cargo package` builds; enforced by tests).
- `crates/remand-core` — v2 config parsing (`[gate]`, `[tools]`, `[languages.*]`), rule catalog, diff/BLAKE3 tree hashing, governance locks, entropy ratchets, and Compact/JSON (schema v2)/SARIF renderers.
- `crates/remand-guards` — Tree-sitter AST guards for JS/TS and Rust (suppressions, test integrity, sleeps/retries, silent errors, contract comments, entropy counts).
- `crates/remand-adapters` — standalone tool cache & provisioner (`tools/`), native-first TS runner (`ts_source.rs`, `ts_native.rs`) with ephemeral fallback (`ephemeral.rs`), built-in adapters (`vp`/`oxlint`/`oxfmt` + `@judexlabs/remand-lint`, Clippy/rustfmt with `rust_lints.rs` `RMD-INT-002` dedupe), and declarative custom `[languages.<id>]` runner with fail-closed missing-tool handling (`RMD-ENV-001`).
- `crates/remand-cli` — `remand` binary (8 subcommands: `check`, `lint`, `fmt`, `tools`, `init`, `ratchet`, `explain`, and stdio `mcp` exposing 8 tools) plus adversarial and manifest contract tests.
- `packages/remand-lint` (`@judexlabs/remand-lint`) — 15 Oxlint/ESLint v9+ rules and dual presets (`recommended`, `strict`, `layout`, `all`).
- `plugins/remand` — multi-harness agent plugin manifests, skill, and concise end-user rules (`<= 12` lines).
  - Note: `plugins/remand/rules/AGENTS.md` is the **end-user plugin rule**, not this contributor guide.
- `tools/release` (`@judexlabs/release-tool`) — zero-runtime-dependency `judex-release` CLI, `git-cliff` changelog integration (`cliff.toml`), tag/manifest verification, and release-note extraction.
- `apps/site` (`@judexlabs/remand-site`, `"private": true`) — standalone bilingual product and documentation site for `remand.judexlabs.com` (VitePress 2.0 static assets on Cloudflare Worker `judexlabs-remand`), reading same-repo `catalog/rules.json`, `Cargo.toml`, and `packages/remand-lint/package.json`.
- `LICENSE-DOCS` — Creative Commons Attribution 4.0 International (`CC BY 4.0`) license governing documentation prose under `apps/site/docs/**` and `apps/site/zh-cn/docs/**`.
- `NOTICE` — trademark/brand reservation and `SIL OFL-1.1` attribution for self-hosted fonts bundled by `apps/site`.
- `scripts/install.sh` — POSIX shell installer for `remand@*` GitHub Release archives with mandatory SHA-256 verification.

## Public Hygiene & Security Boundaries

- **Strictly self-contained:** never add relative parent-directory `file:` dependencies, workspace overrides, imports, or references to sibling repositories or private packages.
- **No secrets or local paths:** never commit tokens, credentials, `.env` files, or machine-specific absolute filesystem paths (validated by `crates/remand-cli/tests/plugin_manifests.rs`).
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
pnpm --filter @judexlabs/release-tool test
pnpm lint
pnpm format
cargo run --bin remand -- check --mode agent
pnpm site:dev
pnpm site:build
pnpm site:check
pnpm site:test
pnpm site:preview
```

- Always build `@judexlabs/remand-lint` before running `pnpm lint` or `pnpm site:check` (`vp check --deny-warnings`), because presets load the built bundle (`dist/index.js`).
- `remand.toml` (v2) defaults to `default_mode = "agent"`; pass `--mode human` when intentionally editing locked configs or snapshotting ratchets.
- Git pre-commit hook (`.vite-hooks/pre-commit`) runs `vp staged`, executing `vp check --fix` on staged `*.{ts,tsx,js,jsx,mjs,json}` files. Enable it locally with `pnpm exec vp hooks enable`.
- Do not add inline suppressions or `WAIVER(...)` comments in `--mode agent`.

### Release & Changelog

Two targets are versioned and tagged independently using `tools/release` (`judex-release`) and `git-cliff` (`cliff.toml`):

- `cli` (`remand@<semver>`) — updates root `Cargo.toml` (`[workspace.package]` + internal `[workspace.dependencies]`), `Cargo.lock`, all 7 version fields across the 5 `plugins/remand` and marketplace JSON files, and root `CHANGELOG.md`.
- `lint` (`@judexlabs/remand-lint@<semver>`) — updates `packages/remand-lint/package.json` and `packages/remand-lint/CHANGELOG.md`.

```bash
pnpm release cli --dry-run
pnpm release lint --dry-run
pnpm release cli [--with-lint] [patch|minor|major|prepatch|preminor|premajor|<semver>] [--preid <id>]
pnpm release lint [patch|minor|major|prepatch|preminor|premajor|<semver>] [--preid <id>]
```

- Pass `--allow-empty --note "<reason>"` only when cutting a release with no visible Conventional Commits.
- Pushing tags (`git push origin release --follow-tags`) triggers `.github/workflows/release.yml`:
  - `@judexlabs/remand-lint@*`: verifies tag/changelog, builds/tests/lints, idempotently publishes to npm via Trusted Publishing (OIDC, no `NPM_TOKEN`), and creates or updates its GitHub Release (`--latest=false`).
  - `remand@*`: verifies tag/manifests/catalog parity/changelog, idempotently publishes pending crates to crates.io in topological order (`remand-core` -> `remand-guards` -> `remand-adapters` -> `remand-cli`) via `rust-lang/crates-io-auth-action@v1` (OIDC, no long-lived `CARGO_REGISTRY_TOKEN`), builds 5-platform release archives (`aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`), and creates or updates the `--latest` GitHub Release (for stable tags) with `SHA256SUMS.txt` and `install.sh`.
- **First-time `0.1.0` OIDC bootstrap** (both npm and crates.io require packages/crates to exist before configuring Trusted Publishing):
  1. Run `pnpm release cli 0.1.0` and `pnpm release lint 0.1.0` on `release` (or `pnpm release cli 0.1.0 --with-lint`).
  2. Publish once locally:
     - npm: `pnpm --filter @judexlabs/remand-lint publish --access public`
     - crates.io (after `cargo login`), in topological order:
       - `cargo publish -p remand-core`
       - `cargo publish -p remand-guards`
       - `cargo publish -p remand-adapters`
       - `cargo publish -p remand-cli`
  3. Configure Trusted Publishers:
     - npmjs.com (`@judexlabs/remand-lint`): GitHub Actions, owner `judexlabs`, repository `remand`, workflow `release.yml`, blank environment.
     - crates.io (`remand-core`, `remand-guards`, `remand-adapters`, `remand-cli`): GitHub Actions, owner `judexlabs`, repository `remand`, workflow `release.yml`, blank environment.
  4. Run `git push origin release --follow-tags`; `release.yml` detects all `0.1.0` packages/crates are already live, skips registry uploads, builds the 5-platform binaries, and publishes both GitHub Releases.

### Product & Docs Site (`apps/site`)

- `apps/site` runs VitePress 2.0 (`2.0.0-alpha.21`) as pure static assets (`dist/`) on Cloudflare Workers Static Assets (`wrangler.jsonc`, `html_handling: "drop-trailing-slash"`, `not_found_handling: "404-page"`), with a standalone bundler `apps/site/tsconfig.json` (`"moduleResolution": "Bundler"`, `"paths": { "@/*": ["./src/*"] }`) and zero `rolldown` version pins or overrides.
- `remand.toml` (and root `vite.config.ts`) ignore generated, Vue SFC, and Markdown site files: `apps/site/dist/**`, `apps/site/.wrangler/**`, `apps/site/.vitepress/cache/**`, `apps/site/.vitepress/dist/**`, `apps/site/**/*.vue`, and `apps/site/**/*.md`.
- **Cloudflare Workers Git Build settings** (`judexlabs-remand`):
  - Root directory: `/`
  - Build command: `pnpm site:build`
  - Deploy command: `pnpm --filter @judexlabs/remand-site exec wrangler deploy`
  - Custom domain: `remand.judexlabs.com`
  - Watch paths: `apps/site/*`, `catalog/rules.json`, `Cargo.toml`, `packages/remand-lint/package.json`, `pnpm-lock.yaml`

### Website & Documentation Sync

- `apps/site` reads same-repo `catalog/rules.json`, `Cargo.toml`, and `packages/remand-lint/package.json` directly (zero `website` sync on normal releases).
- Keep `apps/site` aligned when changing `catalog/rules.json`, `@judexlabs/remand-lint` rules, CLI subcommands, MCP tools, `remand.toml` config schema, or supported stacks, and verify with `pnpm site:build && pnpm site:check && pnpm site:test`.
- Package versions (`remand-cli` on crates.io, `@judexlabs/remand-lint` on npm) are fetched dynamically by `https://judexlabs.com/api/versions`.
