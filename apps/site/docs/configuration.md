---
title: Configuration
description: Complete remand.toml version 2 reference, [tools] cache settings, standard vs strict presets, default lock_configs globs, [languages.*] tables, and waiver policy.
---

Remand reads `remand.toml` (version `2`) from the repository root for gate, ratchet, guard, and language settings. For TypeScript/JavaScript stacks, `source = "auto"` (default) uses your repository's native linter/formatter config (`lint_command`/`fmt_command`, Vite+ `vite.config.*`, or `.oxlintrc.*`/`.oxfmtrc.*`) so editor and gate diagnostics stay identical, falling back to managed ephemeral configs only when no native config exists. Rust always invokes `cargo clippy` using your `Cargo.toml` lints. Unknown fields are rejected (`deny_unknown_fields`) so typos never silently disable enforcement.

## Full `remand.toml` Reference (`version = 2`)

```toml
version = 2

[gate]
default_mode = "agent"
max_issues = 10
fail_on_missing_tool = true

[tools]
auto_install = true
cache_dir = ""
npm_client = "auto" # "auto" | "npm" | "pnpm" | "bun"

[tools.versions]
# Optional exact semver pins, e.g. oxlint = "1.98.0"

[ignore]
paths = ["tests/adversarial/**", "fixtures/**"]

[diff]
base = "HEAD"
lock_configs = [
  "remand.toml",
  "tsconfig*.json",
  "Cargo.toml",
  ".github/workflows/*",
]
allow_ratchet_shrink_in_agent_mode = true

[guards]
contract_comments = "diff"
allowed_comment_prefixes = ["WHY", "INVARIANT", "SAFETY", "WARNING", "WAIVER"]
max_file_lines = 500
max_files_per_dir = 20

[languages.ts]
enabled = "auto" # "auto" | true | false
source = "auto" # "auto" | "native" | "managed"
# lint_command = ["vp", "lint"] # optional custom native command (argv array)
# fmt_command = ["vp", "fmt"]   # optional custom native command (argv array)
preset = "strict" # managed-only: "recommended" | "strict" | "all"
type_aware = "auto" # managed-only: "auto" | true | false
type_check = "auto" # managed-only: "auto" | true | false
fmt = true
fmt_web_assets = false

[languages.ts.fmt_options] # managed-only
single_quote = true
semi = true
print_width = 100
tab_width = 2
trailing_comma = "all"
sort_package_json = true

[languages.ts.rules] # managed-only
# "no-console" = "error"

# [[languages.ts.overrides]] # managed-only
# files = ["src/index.ts"]
# rules = { "remand-lint/max-exports-per-module" = ["error", { max = 7 }] }

[languages.rust]
enabled = "auto"
fmt = true

[ratchet.max_file_lines]
[ratchet.max_files_per_dir]
[ratchet.legacy_waivers]
[ratchet.rust_unwrap]
[ratchet.ts_any]
```

## `standard` vs `strict` Presets

`remand init --preset <standard|strict>` sets `gate.default_mode = "agent"` in both presets and writes the following differences:

| Key | `standard` | `strict` |
| --- | --- | --- |
| `languages.ts.preset` | `"strict"` | `"all"` |
| `guards.contract_comments` | `"diff"` | `"all"` |
| `guards.max_file_lines` | `500` | `400` |
| `guards.max_files_per_dir` | `20` | `16` |

## Section Details

### `[gate]`

- `default_mode` — Fallback mode when neither `--mode` nor `CI=true`/`CI=1` is set (`"agent"` default, `"human"`, or `"ci"`).
- `max_issues` — Default cap on displayed issues in `compact` format (`10`).
- `fail_on_missing_tool` — Fail closed with `RMD-ENV-001` when a required managed tool or system toolchain is missing (`true`).

### `[tools]`

- `auto_install` — Automatically download and cache pinned managed tools on first run (`true`). Overridden by `--offline` or `REMAND_OFFLINE=1`.
- `cache_dir` — Override cache directory (empty string defaults to `~/.remand/tools/`; `REMAND_TOOLS_DIR` takes precedence over `cache_dir`).
- `npm_client` — Package client for isolated npm tool bundles (`"auto"`, `"npm"`, `"pnpm"`, or `"bun"`).
- `[tools.versions]` — Optional map of tool IDs to exact semver pins (ranges are rejected).

### `[languages.ts]` Source Validation

- `source = "auto"` (default) — runs `lint_command`/`fmt_command` if set, otherwise auto-detects Vite+ or `.oxlintrc.*`/`.oxfmtrc.*`, and falls back to managed `~/.remand/tools/` configs.
- `source = "native"` — requires a native config or explicit `lint_command`/`fmt_command` (fails closed with `RMD-ENV-001` if missing) and rejects non-default managed-only fields (`preset`, `rules`, `overrides`, `fmt_options`, `type_aware`, `type_check`).
- `source = "managed"` — always uses the managed ephemeral config and rejects `lint_command` / `fmt_command`.
- `lint_command` and `fmt_command` must be non-empty arrays with a non-empty executable in `argv[0]`.

::: info Legacy Go & Python tables (0.4+)
Built-in `python` and `go` support was removed in Remand `0.4`. Legacy `[languages.python]` or `[languages.go]` tables (with boolean `fmt`, `select`/`ignore`/`line_length`/`allow_go_vet_fallback`, or no `lint`/`fmt` sub-table) fail with a validation error telling you to delete the section or define a custom language pack with `[languages.python.lint]`.
:::

### `[diff]` & Config Locking

The 4 default `lock_configs` globs protect gate, compiler, manifest, and CI definitions from weakening in `--mode agent`:

- `remand.toml`
- `tsconfig*.json`
- `Cargo.toml`
- `.github/workflows/*`

When `allow_ratchet_shrink_in_agent_mode = true`, the only permitted edit to `remand.toml` in `--mode agent` is a strict downward reduction (or removal) of entries inside `[ratchet.*]`, typically applied via `remand ratchet sync`.

::: info Migrating from v1
Passing a `version = 1` config exits `3` with migration guidance: remove `[evidence]`, rename `[adapters.*]` to `[languages.*]`, remove `skipped_tests` from `[ratchet.*]`, and bump to `version = 2` (or re-run `remand init`).
:::

### `[guards]` & Contract Comments

- `contract_comments` — Scope for `RMD-CMT-001`: `"off"`, `"diff"` (default), or `"all"`.
- `allowed_comment_prefixes` — Durable comment prefixes allowed in source code: `WHY`, `INVARIANT`, `SAFETY`, `WARNING`, `WAIVER` (plus API docs, shebangs, and license headers).
- `max_file_lines` — Default file-line threshold for `RMD-ENT-001` (`500`).
- `max_files_per_dir` — Default direct source-file limit per directory for `RMD-ENT-002` (`20`).

### Waiver Policy

Only rules marked `waivable: true` (`RMD-WVR-001`, `RMD-TST-002`, `RMD-CMT-001`, `RMD-TS-012`, `RMD-TS-013`) accept a `WAIVER(reason):` comment — and **only** in `human` or `ci` mode with a non-empty reason reviewed by a human. In `--mode agent`, adding any `WAIVER(...)` or inline suppression directive triggers `RMD-WVR-001` (`ESCALATE_TO_HUMAN`, exit `2`).

Rules such as `RMD-TST-001` (skipped/focused tests), `RMD-TST-004` (fixed sleeps), `RMD-TST-005` (retries/inflated timeouts), and `RMD-CFG-001` (locked configs) are **never waivable** in any mode.
