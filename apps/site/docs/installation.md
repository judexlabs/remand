---
title: Installation
description: Install the remand CLI via prebuilt macOS/Linux installer, Windows release archive, crates.io, or source, and manage pinned engines in ~/.remand/tools/.
---

Remand ships as two independently versioned MIT-licensed artifacts:

- **`remand`** (`remand-cli` <ProductVersion product="remand" artifact="cli" /> on crates.io) — the standalone Rust CLI binary containing core governance, entropy ratchets, Tree-sitter guards, isolated tool provisioning, built-in and custom language adapters, and the 8-tool `remand mcp` server.
- **`@judexlabs/remand-lint`** (<ProductVersion product="remand" artifact="lint" /> on npm) — <UpstreamCount source="remand" metric="remandLintRules" /> deep JS/TS lint rules, automatically bundled inside `~/.remand/tools/` for TypeScript/JavaScript stacks and also installable standalone for Vite+/Oxlint and ESLint v9+.

## Prebuilt Binary (macOS & Linux)

The POSIX shell installer downloads the matching release archive from [GitHub Releases](https://github.com/judexlabs/remand/releases), verifies its checksum against `SHA256SUMS.txt`, and installs the `remand` binary:

```bash
curl -fsSL https://github.com/judexlabs/remand/releases/latest/download/install.sh | sh
```

Customize the download with environment variables when pinning versions or installing to a custom directory:

| Variable | Purpose |
| --- | --- |
| `REMAND_VERSION` | Install a specific release version (for example, <ProductVersion product="remand" artifact="cli" />) instead of `latest`. |
| `REMAND_INSTALL_DIR` | Override the destination directory for the `remand` binary. |

Prebuilt release archives are published for five targets:

- `aarch64-apple-darwin`
- `x86_64-apple-darwin`
- `x86_64-unknown-linux-gnu`
- `aarch64-unknown-linux-gnu`
- `x86_64-pc-windows-msvc` (`.zip` archive with `SHA256SUMS.txt`)

## Windows

Download the `x86_64-pc-windows-msvc` `.zip` archive and `SHA256SUMS.txt` from the [latest `remand@*` GitHub Release](https://github.com/judexlabs/remand/releases), verify the SHA-256 hash, extract `remand.exe`, and place it on your `PATH`.

## From crates.io (Rust `>= 1.88`)

```bash
cargo install remand-cli
```

## Optional: `@judexlabs/remand-lint` (Standalone JS/TS)

Remand automatically provisions `@judexlabs/remand-lint` inside its isolated JS/TS tool cache. If you also run Vite+, Oxlint, or ESLint v9+ directly (Node.js `>= 22.18.0`), install it as a dev dependency:

```bash
pnpm add -D @judexlabs/remand-lint
```

See [@judexlabs/remand-lint Rules](/docs/rules/remand-lint) for preset setup.

## From Source

```bash
git clone https://github.com/judexlabs/remand.git
cd remand
cargo install --path crates/remand-cli
```

## Verify Installation

Confirm the CLI binary is available, inspect the managed tool cache, and view a built-in rule entry:

```bash
remand --version
remand tools status
remand explain RMD-TST-004
```

::: tip Managed tool cache & Node.js
When no native JS/TS config is found (or `source = "managed"`), Remand provisions pinned `oxlint`, `oxfmt`, and `@judexlabs/remand-lint` into `~/.remand/tools/` (override with `REMAND_TOOLS_DIR`). Use `remand tools sync` to prewarm caches for offline/CI runs, and pass `--offline` (or set `REMAND_OFFLINE=1`) to forbid network downloads. Node.js (`>= 22.18.0`) is required only when an `npm`-backed stack (`ts` or a custom `npm` tool) is active; pure Rust repos never require Node.js.
:::

## Next Steps

- Initialize `remand.toml` (v2), `.gitignore`, and agent/git hooks in [Quick Start](/docs/quick-start).
- Wire the 8-tool MCP server into your coding agent in [MCP & Agent Plugins](/docs/mcp).
