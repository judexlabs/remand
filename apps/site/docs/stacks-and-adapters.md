---
title: Language Stacks & Adapters
description: Auto-detection manifests, native-first TS resolution (Vite+/Oxlint/Oxfmt), managed fallback cache, Rust Clippy dedupe, @judexlabs/remand-lint supersession, and custom [languages.<id>] packs.
---

Remand automatically detects TypeScript/JavaScript and Rust stacks across your repository, collapses nested roots inside the same language stack, and runs your repository's native linter/formatter first before falling back to pinned engines in `~/.remand/tools/`.

## Detection Manifests & Support Matrix

| Stack | Manifests / Extensions | Tool Source | Formatter | Deep Guards / Plugin |
| --- | --- | --- | --- | --- |
| TypeScript / JavaScript (`ts`) | `package.json`, `tsconfig.json`, `vite.config.*`, `.oxlintrc.*` | Native-first (`lint_command`/`fmt_command`, Vite+, `.oxlintrc.*`/`.oxfmtrc.*`) or isolated npm fallback (`oxlint`, `oxfmt`, `@judexlabs/remand-lint`, `oxlint-tsgolint`) | `vp fmt` / `oxfmt` | `@judexlabs/remand-lint` |
| Rust (`rust`) | `Cargo.toml` | System (`cargo clippy`) | `cargo fmt` | Tree-sitter guards (dedupes `RMD-INT-002`) |
| Custom (`[languages.<id>]`) | `extensions` / `manifests` in `remand.toml` | `system`, `binary` (SHA-256), or `npm` (exact semver) | Optional command | Optional entropy |

Built-in Python and Go adapters were removed in `0.4`. Wrap external linters such as Ruff or golangci-lint using declarative `[languages.<id>]` packs below if your repository uses them.

### Native-First JS/TS Resolution (`[languages.ts].source`)

Lint and format runners are resolved independently in strict precedence order:

- **Lint:** `lint_command` -> `source = "managed"` -> Vite+ (`vite-plus` in `package.json` deps/devDeps and `vite.config.*` -> `vp lint`) -> `.oxlintrc.json` / `.oxlintrc.jsonc` / `oxlint.config.ts` (`oxlint`) -> `RMD-ENV-001` (if `source = "native"`) -> managed fallback.
- **Format:** `fmt_command` -> `source = "managed"` -> Vite+ (`vp fmt`) -> `.oxfmtrc.json` / `.oxfmtrc.jsonc` (`oxfmt`) -> `RMD-ENV-001` (if `source = "native"`) -> managed fallback.

In native mode, Remand omits `--config`, `--disable-nested-config`, `--type-aware`, and `--type-check` so your repository config controls them directly. Executables without path separators resolve from ancestor `node_modules/.bin` up to the repo root first, then `PATH`.

### Skipped Directories

Directory discovery honors `.gitignore` and `ignore.paths` in `remand.toml`, and always skips:

- `.git`
- `.remand`
- `node_modules`
- `target`
- `.venv`
- `venv`
- `__pycache__`
- `dist`
- `build`

## Managed Tool Cache & Fail-Closed Behavior

Remand provisions and caches fallback and custom tools in `~/.remand/tools/` (overridden by `REMAND_TOOLS_DIR` or `tools.cache_dir`):

- **Isolated npm bundle (`oxc`):** Needed only when TS lint or format resolves to managed fallback. Installs pinned `oxlint`, `oxfmt`, `@judexlabs/remand-lint`, and `oxlint-tsgolint` via an embedded npm lockfile with SRI integrity checks (`--ignore-scripts`). Requires Node.js `>= 22.18.0`.
- **Custom verified binaries:** Downloads release archives declared under `[languages.<id>.tool]` over TLS (`ring`), checks exact SHA-256 digests before atomic commit, and rejects archive path traversal or escaping symlinks.
- **System toolchains (`cargo`):** Resolves directly from `PATH`.
- **Cache CLI:** Inspect with `remand tools status`, prewarm online with `remand tools sync`, and prune unreferenced slots with `remand tools clean`. Pass `--offline` (or set `REMAND_OFFLINE=1`) to forbid network access.

Generated ephemeral configs (for managed `oxlint` and `oxfmt` runs) are written strictly under `.remand/cache/` so your repository root stays clean.

Each language supports `enabled = "auto" | true | false` in `remand.toml`:

- `"auto"` (default) — runs whenever matching manifests or extensions are detected.
- `true` — forces the language adapter to run at the repository root even if manifests are absent.
- `false` — disables the language adapter explicitly.

::: info Fail-closed missing toolchains (RMD-ENV-001)
When `gate.fail_on_missing_tool = true` (default) and an active stack lacks its managed tool or system toolchain (or is uncached in `--offline` mode), Remand exits `2` (`ESCALATE_TO_HUMAN`) with `RMD-ENV-001`. It never silently skips a check.
:::

## Automatic Guard Deduplication

### TypeScript / JavaScript (`@judexlabs/remand-lint`)

In **managed** mode, Remand drives `@judexlabs/remand-lint` directly from `[languages.ts]` in `remand.toml` and suppresses overlapping Tree-sitter guard rules per stack. In **native** mode, after clean lint runs, Remand executes `<prefix> --print-config` once: rules set to `"deny"`, `"error"`, or `2` qualify for supersession, while any rule weakened to a non-error level inside `overrides[].rules` disqualifies its superseded guard rule (so `RMD-INT-002` stays active if `no-double-type-assertion` is turned off in test overrides). If `--print-config` fails, Remand keeps all guards active rather than risking silent misses.

| Enabled `@judexlabs/remand-lint` Rule(s) | Superseded Built-in Rules |
| --- | --- |
| `preset = "recommended"` (managed) | `RMD-TST-004`, `RMD-TST-005`, `RMD-INT-001`, `RMD-INT-003` |
| `preset = "strict"` or `"all"` (managed) | `RMD-TST-004`, `RMD-TST-005`, `RMD-INT-001`, `RMD-INT-003`, `RMD-INT-002` (plus `RMD-CMT-001` only when `guards.contract_comments = "all"` and prefixes match defaults) |
| `"remand-lint/no-fixed-sleep"` at error/`deny` | `RMD-TST-004` |
| `"remand-lint/no-flake-masking"` at error/`deny` | `RMD-TST-005` |
| `"remand-lint/no-silent-catch"` at error/`deny` | `RMD-INT-001` |
| `"remand-lint/no-conditional-expect"` at error/`deny` | `RMD-INT-003` |
| Both `no-double-type-assertion` and `no-unsafe-type-escape` at error/`deny` | `RMD-INT-002` |

### Rust (`cargo clippy`)

When `cargo clippy` finishes without a tool crash and **every** `[package]` manifest under the stack root explicitly sets all five of `unwrap_used`, `expect_used`, `todo`, `unimplemented`, and `dbg_macro` to `"deny"` or `"forbid"` (either in its own `[lints.clippy]` or via `[lints] workspace = true` inheriting `[workspace.lints.clippy]`), Remand suppresses the overlapping Rust `RMD-INT-002` guard diagnostic to avoid duplicate reports. Group lints such as `clippy::all` do not trigger deduplication.

Non-overlapping guards (`RMD-WVR-001`, `RMD-TST-001`, `RMD-TST-002`, `RMD-TST-003`, `RMD-ENT-001`, `RMD-ENT-002`) always remain active across both stacks.

## Declarative Custom Languages (`[languages.<id>]`)

Extend Remand to any language or linter in `remand.toml` using discrete `argv` arrays (no shell string interpolation) and placeholders `{bin}`, `{files}`, `{root}`, and `{config}`:

```toml
[languages.sql]
extensions = [".sql"]
entropy = false

[languages.sql.tool]
provider = "system" # "system" | "binary" | "npm"
bin = "sqlfluff"

[languages.sql.lint]
command = ["{bin}", "lint", "--format", "json", "{files}"]
fix_command = ["{bin}", "fix", "{files}"]
format = "json" # "sarif" | "json" | "regex" | "exit_code"

[languages.sql.fmt]
command = ["{bin}", "format", "{files}"]
check_command = ["{bin}", "format", "--check", "{files}"]
check_format = "exit_code" # "list_files" | "exit_code"
```

- `provider = "binary"` requires `version`, `url`, and a 64-character hex `sha256` digest (`archive`: `"tar.gz"`, `"zip"`, or `"raw"`).
- `provider = "npm"` requires exact semver pins in `version` or `packages` (no ranges).
- `format = "regex"` requires named capture groups `file` and `message` in `regex`.
