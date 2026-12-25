# Remand Standalone Agent-First Lint & Format CLI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Transform `remand` into a standalone, pure-static, agent-first lint/format CLI with an isolated multi-source managed tool cache (`oxlint`, `oxfmt`, `@judexlabs/remand-lint`, `ruff`, `golangci-lint`, system toolchains), declarative `[languages.<id>]` extensibility, and read+write MCP tools (`remand_fmt`, `remand_fix`), while removing `remand test` and BLAKE3 test receipts.

**Architecture:** Keep the existing 4-crate Rust workspace (`remand-core`, `remand-guards`, `remand-adapters`, `remand-cli`). Upgrade `remand.toml` to `version = 2` (`default_mode = "agent"`, `[tools]`, `[languages.*]`) and JSON verdicts to `schema_version = 2`; add a version-pinned, lockfile-synchronized managed tool cache under `crates/remand-adapters/src/tools/`; generate ephemeral engine configs under `.remand/cache/` so Remand owns its rules deterministically without scraping external repo configs.

**Tech Stack:** Rust (Edition 2024, MSRV `1.88`), `clap`, `serde`/`serde_json`/`toml`, `globset`/`ignore`, `blake3`, `tree-sitter`, `ureq` (`rustls`), `sha2`, `flate2`/`tar`/`zip`, `regex`, `fs2`; TypeScript/Vite+ (`tools/release`, `@judexlabs/remand-lint`).

**Spec:** `docs/superpowers/specs/2026-12-26-standalone-lint-fmt-design.md`

## Global Constraints

- Public MIT repository (`judexlabs/remand`): strictly self-contained, zero sibling `file:` dependencies, zero local absolute paths, zero secrets.
- `catalog/rules.json` and `crates/remand-core/catalog/rules.json` must remain byte-identical (31 rules after removing `RMD-EVD-001..004`).
- Rust Edition 2024, MSRV `1.88`; workspace Clippy denies `unwrap_used`, `expect_used`, `todo`, `unimplemented`, `dbg_macro`, `let_underscore_must_use`.
- Keep every `.rs` and `.ts` source file under `500` lines.
- Keep the existing 4-crate workspace (`remand-core`, `remand-guards`, `remand-adapters`, `remand-cli`); do not add a 5th crates.io crate.
- `plugins/remand/rules/AGENTS.md` must stay `<= 12` lines and mention `ESCALATE_TO_HUMAN`.
- `cargo test --workspace` must make zero live network requests (inject fake `CommandRunner` and fake `ToolProvisioner`).
- Never mutate a target repo's `package.json`, `node_modules`, lockfiles, or root dotfiles; ephemeral configs live exclusively under `.remand/cache/`.

## Review Focus

- **Archive path traversal (zip-slip) during binary extraction:** A `.tar.gz` or `.zip` containing `../escape` or absolute paths must be rejected before writing outside the staging dir, leaving `<cache_root>` untouched (pinned in Task 2).
- **Concurrent agent tool installation races:** Two parallel `remand check` calls hitting an empty cache slot must serialize via per-slot advisory lockfile so the second observes `.ready.json` without corrupting the install (pinned in Task 2).
- **Non-JS repository with JSON/Markdown/YAML files:** A pure Rust, Python, or Go repo containing `README.md`, `config.json`, or `.github/workflows/ci.yml` must not activate `ts` or require Node.js/`oxfmt` (pinned in Task 3).
- **Filenames with spaces or shell metacharacters in custom language `{files}`:** A changed file such as `src/my file$(whoami).sql` must pass as a literal discrete `argv` element with zero shell interpolation (pinned in Task 5).
- **`--fix` / MCP `remand_fix` when a locked config is tampered:** Running `--fix` or `remand_fix` in `agent` mode with an unauthorized edit to `remand.toml` must still emit `RMD-CFG-001` (`exit = 2`) and must never overwrite `remand.toml` (pinned in Task 6 & Task 7).

---

## File Structure Map

- **Core (`crates/remand-core`):**
  - Delete `src/evidence.rs`, `src/evidence_tests.rs`.
  - Create `src/config_languages.rs` (language & custom tool config structs + validation, keeping `src/config.rs` `< 500` lines).
  - Modify `src/lib.rs`, `src/config.rs`, `src/config_tests.rs`, `src/catalog.rs`, `src/diagnostic.rs`, `src/render.rs`, `src/governance.rs`, `src/ratchet.rs`, `src/ratchet_scan.rs`, `src/ratchet_tests.rs`, `Cargo.toml`, `catalog/rules.json` + root `catalog/rules.json`.
- **Adapters & Managed Tools (`crates/remand-adapters`):**
  - Delete `src/detect_lint.rs`.
  - Create `assets/oxc-lock/package.json`, `assets/oxc-lock/package-lock.json` (canonical pinned `oxc` lockfile with SHA-512 SRI hashes).
  - Create `src/tools/{mod.rs,registry.rs,binary.rs,npm.rs,tests.rs}` (managed tool cache, providers, advisory lock, atomic install, status/sync/clean).
  - Create `src/ephemeral.rs` (`.remand/cache/{oxlint.json,oxfmt.json,ruff.toml}` generators + deterministic Tree-sitter suppression calculation).
  - Create `src/custom.rs` (declarative `[languages.<id>]` adapter + SARIF/JSON/Regex/exit-code parsers).
  - Modify `Cargo.toml`, `src/lib.rs`, `src/detect.rs`, `src/process.rs`, `src/ts.rs`, `src/ts_parse.rs`, `src/python.rs`, `src/rust.rs`, `src/go.rs`, `tests/{adapters.rs,adapters_extra.rs,adapters_review_fixes.rs,common/*}`, plus create `tests/custom_language.rs`.
- **CLI, MCP, Plugin, & Release Metadata (`crates/remand-cli`, `plugins/remand`, `tools/release`):**
  - Delete `crates/remand-cli/src/cmd_test.rs`.
  - Create `crates/remand-cli/src/cmd_tools.rs`.
  - Modify `crates/remand-cli/Cargo.toml`, `crates/remand-cli/src/{cli.rs,main.rs,runner.rs,cmd_check.rs,cmd_check_tests.rs,cmd_fmt.rs,cmd_init.rs,cmd_init_tests.rs,cmd_ratchet.rs,cmd_mcp.rs,cmd_mcp_tools.rs,cmd_mcp_tests.rs}`.
  - Modify `crates/remand-cli/tests/{adversarial.rs,manifest_parity.rs,plugin_manifests.rs}`, `plugins/remand/rules/AGENTS.md`, `plugins/remand/skills/remand/SKILL.md`, `tools/release/src/manifest.test.ts`, `remand.toml`, `README.md`, `AGENTS.md`.

---

### Task 1: Core Config v2, Catalog Cleanup, & Evidence Removal (`remand-core`)

**Files:**

- Delete: `crates/remand-core/src/evidence.rs`, `crates/remand-core/src/evidence_tests.rs`
- Create: `crates/remand-core/src/config_languages.rs`
- Modify: `catalog/rules.json`, `crates/remand-core/catalog/rules.json`, `crates/remand-core/Cargo.toml`, `crates/remand-core/src/lib.rs`, `crates/remand-core/src/catalog.rs`, `crates/remand-core/src/config.rs`, `crates/remand-core/src/config_tests.rs`, `crates/remand-core/src/diagnostic.rs`, `crates/remand-core/src/render.rs`, `crates/remand-core/src/governance.rs`, `crates/remand-core/src/ratchet.rs`, `crates/remand-core/src/ratchet_scan.rs`, `crates/remand-core/src/ratchet_tests.rs`

**Interfaces:**

- Produces in `remand_core::config`:
  - `CONFIG_VERSION: u32 = 2`
  - `RemandConfig { version, gate, tools, ignore, diff, guards, languages, ratchet }` (`gate.default_mode` defaults to `Mode::Agent`; `diff.lock_configs` defaults to `["remand.toml", "tsconfig*.json", "Cargo.toml", "pyproject.toml", "go.mod", ".github/workflows/*"]`)
  - `ToolsConfig { auto_install: bool, cache_dir: String, npm_client: NpmClient, versions: BTreeMap<String, String> }`
  - `NpmClient` (`Auto`, `Npm`, `Pnpm`, `Bun`)
  - `LanguagesConfig { ts: TsLanguageConfig, rust: RustLanguageConfig, python: PythonLanguageConfig, go: GoLanguageConfig, custom: BTreeMap<String, CustomLanguageConfig> }` (serialized/deserialized cleanly via flattened custom map while validating built-in keys)
  - `TsLanguageConfig { enabled: Toggle, preset: TsPreset, type_aware: Toggle, type_check: Toggle, fmt: bool, fmt_web_assets: bool, fmt_options: TsFmtOptions, rules: BTreeMap<String, toml::Value>, overrides: Vec<TsRuleOverride> }`
  - `TsPreset` (`Recommended`, `Strict`, `All`; default `Strict`), `TsFmtOptions { single_quote: bool, semi: bool, print_width: usize, tab_width: usize, trailing_comma: String, sort_package_json: bool }`, `TsRuleOverride { files: Vec<String>, rules: BTreeMap<String, toml::Value> }`
  - `RustLanguageConfig { enabled: Toggle, fmt: bool }`, `PythonLanguageConfig { enabled: Toggle, fmt: bool, select: Vec<String>, ignore: Vec<String>, line_length: Option<usize> }`, `GoLanguageConfig { enabled: Toggle, fmt: bool, allow_go_vet_fallback: bool }`
  - `CustomLanguageConfig { enabled: Toggle, extensions: Vec<String>, manifests: Vec<String>, entropy: bool, expand_files: bool, tool: Option<CustomToolConfig>, lint: Option<CustomLintConfig>, fmt: Option<CustomFmtConfig> }`
  - `CustomToolConfig`, `CustomToolProvider` (`System`, `Binary`, `Npm`), `CustomArchiveKind` (`TarGz`, `Zip`, `Raw`), `CustomLintConfig`, `CustomLintFormat` (`Sarif`, `Json`, `Regex`, `ExitCode`), `CustomFmtConfig`, `CustomFmtCheckFormat` (`ListFiles`, `ExitCode`)
  - `ConfigError::MigrationRequired { found: u32 }` (when `version == 1`), `ConfigError::Validation { message: String }`
- Produces in `remand_core::diagnostic` & `remand_core::render`:
  - `Verdict` without `evidence_summary`; `JSON_SCHEMA_VERSION: u32 = 2`
- Produces in `remand_core::ratchet`:
  - `RatchetConfig` without `skipped_tests`; `evaluate_entropy_and_ratchets` reads `entropy_extra_extensions(&config)` from `config.languages.custom` entries where `entropy == true`.

- [ ] **Step 1: Write failing tests in `crates/remand-core/src/config_tests.rs`, `catalog.rs`, `render.rs`, and `ratchet_tests.rs`**

Add/update tests asserting:

- `RemandConfig::default().version == 2` and `RemandConfig::default().gate.default_mode == Mode::Agent`.
- `parse_config("version = 1\n", ...)` returns `Err(ConfigError::MigrationRequired { found: 1 })` with a message mentioning `[evidence]` and `[languages.*]`.
- Parsing a full v2 `remand.toml` with `[tools]`, `[languages.ts]` (`preset = "all"`, `[languages.ts.rules]`, `[[languages.ts.overrides]]` tuple rule `["error", { max = 7 }]`), and `[languages.sql]` succeeds.
- Validation rejects: custom binary tool missing 64-hex `sha256`; custom npm tool with caret range (`^1.0.0`); custom language with empty `extensions` and empty `manifests`; custom `lint.format = "regex"` missing `(?P<file>...)` or `(?P<message>...)`.
- `RuleCatalog::builtin().all().len() == 31` and `catalog.get("RMD-EVD-001").is_none()`.
- `render_verdict(..., OutputFormat::Json, ...)` outputs `schema_version == 2` with no `evidence_summary` key.
- `evaluate_entropy_and_ratchets` includes custom `.sql` files only when `[languages.sql].entropy = true` and ignores them when `entropy = false`.

- [ ] **Step 2: Run `cargo test -p remand-core` to verify tests fail**

Run: `cargo test -p remand-core`
Expected: FAIL (compile/assertion failures against v1 schema, 35 rules, and `evidence_summary`).

- [ ] **Step 3: Implement Task 1 changes in `remand-core` and `catalog/rules.json`**

- Remove `RMD-EVD-001..004` from `catalog/rules.json`, update `RMD-ENV-001` (`why`/`fix` for managed tools & `remand tools sync`), and mirror byte-identically to `crates/remand-core/catalog/rules.json`.
- Delete `evidence.rs` and `evidence_tests.rs`; remove `pub mod evidence;` from `lib.rs` and update `Cargo.toml` description.
- Create `crates/remand-core/src/config_languages.rs` with all built-in and custom language config types + `validate_languages_config(&LanguagesConfig) -> Result<(), ConfigError>` (validate 64-hex lowercase/uppercase `sha256`, exact semver without `^`/`~`/`*`/`>`/`<`/`=`, non-empty `manifests || extensions`, regex named capture presence for `file` and `message`).
- Update `config.rs` (`CONFIG_VERSION = 2`, `Mode::Agent` default, `ToolsConfig`, `LanguagesConfig`, `RatchetConfig` without `skipped_tests`, migration error on `version = 1`).
- Update `diagnostic.rs`, `render.rs` (`JSON_SCHEMA_VERSION = 2`), `governance.rs` tests, `ratchet.rs` (drop `TABLE_SKIPPED_TESTS`), and `ratchet_scan.rs` (`scan_entropy_counts(repo_root, ignore_globs, extra_extensions)`).
- Keep `regex` out of `remand-core` if unnecessary (named capture validation for `(?P<file>` / `(?P<message>` or `(?<file>` can either be validated structurally or via `regex` workspace dep—use `regex` in `remand-core` as well so invalid regex syntax fails fast at config parse time).

- [ ] **Step 4: Run `remand-core` tests and Clippy**

Run: `cargo test -p remand-core && cargo clippy -p remand-core --all-targets -- -D warnings`
Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add catalog/rules.json crates/remand-core/ Cargo.toml Cargo.lock
git commit -m "refactor(core): introduce config v2, remove evidence receipts, and trim rule catalog to 31 rules"
```

---

### Task 2: Managed Tool Cache & Multi-Source Provisioner (`crates/remand-adapters/src/tools/`)

**Files:**

- Modify: `Cargo.toml` (remove `quick-xml`; add `fs2 = "0.4"`, `flate2 = "1"`, `regex = "1"`, `sha2 = "0.10"`, `tar = "0.4"`, `ureq = { version = "3", default-features = false, features = ["rustls"] }`, `zip = { version = "2", default-features = false, features = ["deflate"] }`), `crates/remand-adapters/Cargo.toml`
- Create: `crates/remand-adapters/assets/oxc-lock/package.json`, `crates/remand-adapters/assets/oxc-lock/package-lock.json`
- Create: `crates/remand-adapters/src/tools/mod.rs`, `crates/remand-adapters/src/tools/registry.rs`, `crates/remand-adapters/src/tools/binary.rs`, `crates/remand-adapters/src/tools/npm.rs`, `crates/remand-adapters/src/tools/tests.rs`

**Interfaces:**

- Consumes: `remand_core::config::{RemandConfig, ToolsConfig, NpmClient, CustomToolConfig, CustomToolProvider, CustomArchiveKind}`, `crate::process::{CommandRunner, SystemCommandRunner}`
- Produces in `remand_adapters::tools`:
  - `pub enum ToolId { Oxc { type_aware: bool }, Ruff, GolangciLint, Cargo, Gofmt, Custom(String) }`
  - `pub struct ToolResolution { pub bin_path: PathBuf, pub root_dir: PathBuf, pub version: String, pub provider: &'static str }`
  - `pub struct ToolStatusEntry { pub id: String, pub provider: &'static str, pub version: String, pub installed: bool, pub path: Option<PathBuf>, pub detail: Option<String> }`
  - `pub enum ToolError { OfflineOrDisabled { tool: String, detail: String }, MissingRuntime { tool: String, runtime: String, detail: String }, ChecksumMismatch { tool: String, expected: String, actual: String }, UnsafeArchivePath { tool: String, entry: String }, InstallFailed { tool: String, detail: String }, Io { path: PathBuf, source: std::io::Error } }`
  - `pub trait ToolProvisioner: Send + Sync { fn resolve(&self, id: &ToolId, config: &RemandConfig, offline: bool) -> Result<ToolResolution, ToolError>; fn sync(&self, ids: &[ToolId], config: &RemandConfig) -> Result<Vec<ToolStatusEntry>, ToolError>; fn status(&self, ids: &[ToolId], config: &RemandConfig) -> Vec<ToolStatusEntry>; fn clean(&self, config: &RemandConfig) -> Result<usize, ToolError>; }`
  - `pub struct SystemToolProvisioner<R: CommandRunner = SystemCommandRunner>`
  - `pub fn resolve_cache_root(config: &ToolsConfig) -> PathBuf` (precedence: `REMAND_TOOLS_DIR` → non-empty `config.cache_dir` → `~/.remand/tools` / `%LOCALAPPDATA%\remand\tools`)
  - `pub fn extract_tar_gz_safe(bytes: &[u8], dest: &Path, tool: &str) -> Result<(), ToolError>` and `pub fn extract_zip_safe(bytes: &[u8], dest: &Path, tool: &str) -> Result<(), ToolError>`
  - `pub fn verify_sha256_hex(bytes: &[u8], expected_hex: &str, tool: &str) -> Result<(), ToolError>`

- [ ] **Step 1: Generate embedded `oxc` lockfile assets and write failing tests in `crates/remand-adapters/src/tools/tests.rs`**

Generate canonical `crates/remand-adapters/assets/oxc-lock/package.json` + `package-lock.json` pinning exact `oxlint`, `oxfmt`, `@judexlabs/remand-lint`, and `oxlint-tsgolint` (matching versions in the workspace).

Write unit tests in `tools/tests.rs` (zero live network access, injected fake downloader + fake `CommandRunner`):

- `cache_root_precedence_prefers_env_then_config_then_home`
- `binary_install_verifies_sha256_writes_ready_stamp_and_reuses_cache`
- `binary_install_rejects_tampered_sha256_and_leaves_cache_clean`
- `extract_tar_gz_and_zip_reject_path_traversal_entries` _(Review Focus #1: `../escape` and `/abs/path` return `ToolError::UnsafeArchivePath` without writing outside staging dir)_
- `concurrent_provision_serializes_via_advisory_lockfile` _(Review Focus #2: two threads resolving the same uncached slot both succeed while invoking the underlying installer exactly once)_
- `offline_or_auto_install_false_returns_offline_error_for_uncached_tool`
- `npm_provider_runs_ignore_scripts_checks_node_version_and_resolves_bin`
- `tools_clean_removes_only_unreferenced_cached_versions`

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p remand-adapters tools::tests`
Expected: FAIL (module/types do not exist yet).

- [ ] **Step 3: Implement `crates/remand-adapters/src/tools/{mod.rs,registry.rs,binary.rs,npm.rs}`**

- `registry.rs`: pinned built-in specs for `oxc` (embedded `package.json` + `package-lock.json` via `include_str!`), `ruff` (5-platform URL + SHA-256 table), `golangci-lint` v2 (5-platform URL + SHA-256 table), `cargo`, and `gofmt`; helper to compute bundle hash incorporating `[tools.versions]` overrides.
- `binary.rs`: `BinaryFetcher` trait (`fetch(&self, url: &str) -> Result<Vec<u8>, ToolError>`) with `UreqBinaryFetcher` default; `verify_sha256_hex`; `extract_tar_gz_safe` & `extract_zip_safe` rejecting any entry with `Component::ParentDir`, `Component::RootDir`, `Component::Prefix`, or symlinks pointing outside dest.
- `npm.rs`: verifies `node --version` is `>= 22.18.0`; chooses client per `config.tools.npm_client` (`npm` preferred for embedded `package-lock.json` via `npm ci --ignore-scripts --no-audit --no-fund`; falls back cleanly when overrides/custom npm packages specify exact versions using `<client> install --ignore-scripts`); writes to temp staging dir, atomically renames to final cache slot, stamps `.ready.json`.
- `mod.rs`: `SystemToolProvisioner` coordinating per-slot `.lock` file (`fs2::FileExt::lock_exclusive`), `.ready.json` double-check after acquiring lock, `resolve`, `sync`, `status`, and `clean`. Keep each file `< 500` lines.

- [ ] **Step 4: Run tool tests and Clippy**

Run: `cargo test -p remand-adapters tools::tests && cargo clippy -p remand-adapters --all-targets -- -D warnings`
Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml Cargo.lock crates/remand-adapters/Cargo.toml crates/remand-adapters/assets/ crates/remand-adapters/src/tools/
git commit -m "feat(adapters): add isolated multi-source managed tool cache with SHA-256 and lockfile integrity"
```

---

### Task 3: Stack Detection Overhaul & Ephemeral Config Generators (`remand-adapters`)

**Files:**

- Delete: `crates/remand-adapters/src/detect_lint.rs`
- Create: `crates/remand-adapters/src/ephemeral.rs`
- Modify: `crates/remand-adapters/src/detect.rs`, `crates/remand-adapters/src/process.rs`

**Interfaces:**

- Consumes: `remand_core::config::{RemandConfig, TsPreset, CommentScope}`, `crate::tools::ToolResolution`
- Produces in `remand_adapters::detect`:
  - `pub struct DetectedStack { pub language: String, pub root: PathBuf, pub scope: String }` (no `has_tests`, no `suppressed_ts_rules`)
  - `pub fn detect_stacks(repo_root: &Path, config: &RemandConfig) -> Vec<DetectedStack>` (built-in `ts`/`rust`/`python`/`go` + custom `[languages.<id>]` activated by `manifests` or non-ignored `extensions`)
  - `pub fn has_ancestor_node_modules(stack_root: &Path, repo_root: &Path) -> bool`
- Produces in `remand_adapters::ephemeral`:
  - `pub struct GeneratedTsConfigs { pub oxlint_config_path: PathBuf, pub oxfmt_config_path: PathBuf, pub suppressed_guard_rules: HashSet<String> }`
  - `pub fn write_ts_ephemeral_configs(repo_root: &Path, scope: &str, config: &RemandConfig, oxc_tool: &ToolResolution) -> Result<GeneratedTsConfigs, AdapterError>`
  - `pub fn write_python_ephemeral_config(repo_root: &Path, scope: &str, config: &RemandConfig) -> Result<PathBuf, AdapterError>`
- Produces in `remand_adapters::process`:
  - `pub fn chunk_paths_for_argv(paths: &[String], max_bytes: usize) -> Vec<Vec<String>>`

- [ ] **Step 1: Write failing tests in `crates/remand-adapters/src/ephemeral.rs` and `detect.rs`**

Assert:

- `non_js_repo_with_readme_json_and_yaml_does_not_detect_ts` _(Review Focus #3: repo containing `Cargo.toml`, `src/lib.rs`, `README.md`, `config.json`, `.github/workflows/ci.yml` detects ONLY `rust`, never `ts`)_.
- `detect_stacks_activates_custom_language_from_extensions_when_manifests_empty`.
- `has_ancestor_node_modules_finds_root_node_modules_for_monorepo_subpackage`.
- `write_ts_ephemeral_configs_disables_contract_comments_when_guards_scope_is_diff_or_custom_prefixes`, returning `suppressed_guard_rules` **without** `RMD-CMT-001`; when `guards.contract_comments == All` with default prefixes and `preset == Strict`, `oxlint.json` enables `remand-lint/contract-comments` and `suppressed_guard_rules` **includes** `RMD-CMT-001`.
- `write_ts_ephemeral_configs_includes_rules_overrides_and_managed_plugin_path` (verifies `jsPlugins` points into `oxc_tool.root_dir/node_modules/@judexlabs/remand-lint/dist/index.js` and `overrides` matches `[[languages.ts.overrides]]`).
- `write_python_ephemeral_config_emits_select_ignore_line_length_and_exclude`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p remand-adapters ephemeral`
Expected: FAIL.

- [ ] **Step 3: Implement `ephemeral.rs`, update `detect.rs` & `process.rs`, and delete `detect_lint.rs`**

- Delete `detect_lint.rs`.
- In `ephemeral.rs`: scope cache filenames safely per stack scope (e.g. `.remand/cache/<scope_slug>-oxlint.json`, `<scope_slug>-oxfmt.json`, `<scope_slug>-ruff.toml`) so multi-package monorepos never clobber sibling configs.
- Map `TsPreset::Recommended` / `Strict` / `All` to exact `@judexlabs/remand-lint` rule lists matching `catalog/rules.json`, apply `contract-comments` guard parity check, merge `[languages.ts.rules]` and `[[languages.ts.overrides]]`, and derive `suppressed_guard_rules` strictly from which `remand-lint/*` rules are enabled at `"error"` in the emitted config.
- In `process.rs`: update `missing_tool_diagnostic` to advise `remand tools sync`; strip external linter dotfiles (`.oxlintrc*`, `vite.config.*`, `eslint.config.*`, `ruff.toml`, `.golangci.yml`) from `is_full_trigger_config`; add `chunk_paths_for_argv`.

- [ ] **Step 4: Run tests and Clippy**

Run: `cargo test -p remand-adapters ephemeral && cargo test -p remand-adapters detect`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/remand-adapters/src/
git commit -m "refactor(adapters): replace external config scraping with deterministic ephemeral configs and custom detection"
```

---

### Task 4: Built-in Static Adapters (`TsAdapter`, `PythonAdapter`, `RustAdapter`, `GoAdapter`)

**Files:**

- Modify: `crates/remand-adapters/src/lib.rs`, `crates/remand-adapters/src/ts.rs`, `crates/remand-adapters/src/ts_parse.rs`, `crates/remand-adapters/src/python.rs`, `crates/remand-adapters/src/rust.rs`, `crates/remand-adapters/src/go.rs`
- Modify: `crates/remand-adapters/tests/adapters.rs`, `crates/remand-adapters/tests/adapters_extra.rs`, `crates/remand-adapters/tests/adapters_review_fixes.rs`, `crates/remand-adapters/tests/common/mod.rs`

**Interfaces:**

- Consumes: `crate::tools::{ToolId, ToolProvisioner, SystemToolProvisioner}`, `crate::ephemeral::{write_ts_ephemeral_configs, write_python_ephemeral_config}`, `crate::detect::{DetectedStack, has_ancestor_node_modules}`
- Produces in `remand_adapters`:
  - `pub struct AdapterRunOptions<'a> { pub repo_root: &'a Path, pub changed_files: Option<&'a [PathBuf]>, pub fix: bool, pub include_fmt: bool, pub offline: bool }`
  - `pub trait LanguageAdapter: Send + Sync { fn language(&self) -> &str; fn lint(&self, stack: &DetectedStack, config: &RemandConfig, opts: &AdapterRunOptions<'_>) -> AdapterCheckOutput; fn fmt(&self, stack: &DetectedStack, config: &RemandConfig, check_only: bool, opts: &AdapterRunOptions<'_>) -> Vec<Diagnostic>; }`
  - `pub fn run_adapters_check(stacks: &[DetectedStack], config: &RemandConfig, opts: &AdapterRunOptions<'_>) -> AdapterCheckOutput` (runs `lint`, and when `opts.include_fmt` also runs `fmt` check/write per `opts.fix`)
  - `pub fn run_adapters_fmt(stacks: &[DetectedStack], config: &RemandConfig, check_only: bool, opts: &AdapterRunOptions<'_>) -> Vec<Diagnostic>`
  - `pub fn required_tools_for_stacks(stacks: &[DetectedStack], config: &RemandConfig, repo_root: &Path) -> Vec<ToolId>`

- [ ] **Step 1: Update adapter tests in `crates/remand-adapters/tests/` to cover new contracts**

Write/update tests with fake `CommandRunner` + fake `ToolProvisioner`:

- `TsAdapter`: invokes managed `oxlint` with `--config <repo>/.remand/cache/...oxlint.json --format json`, adds `--fix` when `opts.fix`, adds `--type-aware` & `--type-check` when `tsconfig.json` + ancestor `node_modules` exist (and omits them when no `node_modules` exist in `"auto"` mode), invokes managed `oxfmt` with `--config ... --disable-nested-config` on JS/TS extensions only (unless `fmt_web_assets = true`), skips `oxfmt` when `languages.ts.fmt = false`, emits `RMD-ENV-001` when provisioner returns `OfflineOrDisabled` or `MissingRuntime`.
- `PythonAdapter`: invokes managed `ruff` with `--config ...ruff.toml --isolated`, passes `--fix` when `opts.fix`, skips `ruff format` when `languages.python.fmt = false`.
- `RustAdapter`: runs `cargo clippy` (does NOT pass `--fix` even when `opts.fix == true`); in `fmt` write mode with an ignored `.rs` file under `[ignore].paths`, invokes `rustfmt --edition ...` on only non-ignored `.rs` files instead of `cargo fmt --all`.
- `GoAdapter`: invokes managed `golangci-lint run --no-config --output.json.path=stdout` (with `--fix` when `opts.fix`); invokes `gofmt -l`/`-w` on chunked non-ignored `.go` files so `[ignore].paths` files are never rewritten.

- [ ] **Step 2: Run `cargo test -p remand-adapters` to verify failure**

Run: `cargo test -p remand-adapters`
Expected: FAIL.

- [ ] **Step 3: Refactor `lib.rs`, `ts.rs`, `ts_parse.rs`, `python.rs`, `rust.rs`, and `go.rs`**

- Remove all `test(...)` methods, `ScopeReceipt` usage, `parse_eslint_json`, `parse_vitest_json`, `parse_tap_summary`, `parse_cargo_test_summary`, `parse_nextest_summary`, `parse_junit_xml`, `parse_go_test_json`.
- Wire `ToolProvisioner` (defaulting to `SystemToolProvisioner`, injectable via `with_runner_and_tools` for tests) into `TsAdapter`, `PythonAdapter`, `RustAdapter`, `GoAdapter`.
- Map `ToolError::OfflineOrDisabled` / `MissingRuntime` to `RMD-ENV-001` (`ESCALATE_TO_HUMAN`); map `ChecksumMismatch` / `InstallFailed` to fail-closed integrity diagnostic.
- Implement ignore-safe file walking for Rust `fmt` (fallback to `rustfmt --edition <edition>` when any workspace `.rs` matches `[ignore].paths`) and Go `gofmt`.

- [ ] **Step 4: Run all adapter tests and Clippy**

Run: `cargo test -p remand-adapters && cargo clippy -p remand-adapters --all-targets -- -D warnings`
Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/remand-adapters/
git commit -m "refactor(adapters): drive built-in static adapters from managed tools and ephemeral configs"
```

---

### Task 5: Declarative Custom Language Adapter (`[languages.<custom>]`)

**Files:**

- Create: `crates/remand-adapters/src/custom.rs`, `crates/remand-adapters/tests/custom_language.rs`
- Modify: `crates/remand-adapters/src/lib.rs`

**Interfaces:**

- Consumes: `remand_core::config::CustomLanguageConfig`, `crate::tools::{ToolId, ToolProvisioner}`, `crate::process::{CommandRunner, chunk_paths_for_argv, adapter_diagnostic, format_diagnostic, tool_crash_diagnostic}`
- Produces in `remand_adapters::custom`:
  - `pub struct CustomLanguageAdapter<R: CommandRunner, P: ToolProvisioner>` implementing `LanguageAdapter`
  - `pub fn parse_sarif_diagnostics(stdout: &str, stack_root: &Path, scope: &str, lang_id: &str, defaults: &CustomDiagDefaults) -> Result<Vec<Diagnostic>, String>`
  - `pub fn parse_generic_json_diagnostics(stdout: &str, stack_root: &Path, scope: &str, lang_id: &str, defaults: &CustomDiagDefaults) -> Result<Vec<Diagnostic>, String>`
  - `pub fn parse_regex_diagnostics(output: &str, pattern: &str, stack_root: &Path, scope: &str, lang_id: &str, defaults: &CustomDiagDefaults) -> Result<Vec<Diagnostic>, String>`

- [ ] **Step 1: Write failing tests in `crates/remand-adapters/tests/custom_language.rs`**

Assert:

- `custom_lint_parses_sarif_json_regex_and_exit_code_formats` (all 4 formats produce valid `Diagnostic`s with normalized paths and `why`/`fix`/`do_not`).
- `custom_lint_nonzero_with_zero_parsed_findings_emits_crash_diagnostic` (for `sarif`, `json`, `regex`).
- `custom_fmt_check_handles_list_files_and_exit_code_and_runs_write_command`.
- `custom_command_substitutes_files_with_spaces_and_shell_metacharacters_safely` _(Review Focus #4: changed file `src/my file$(whoami).sql` is passed verbatim as a single `CommandSpec.args` element with no shell invocation)_.
- `custom_expand_files_chunks_large_file_lists_within_argv_budget`.
- `custom_language_with_managed_binary_tool_resolves_bin_template`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p remand-adapters --test custom_language`
Expected: FAIL.

- [ ] **Step 3: Implement `crates/remand-adapters/src/custom.rs` and wire into `lib.rs`**

- Substitute `{bin}`, `{root}`, `{config}`, `{files}` token-by-token on `Vec<String>` argv templates (`{files}` splices multiple argv items when a file list is present, or `"."` on full runs when `!expand_files`).
- Support `lint.fix_command` when `opts.fix == true` (fall back to `lint.command` if `fix_command` is absent).
- In `lib.rs`, when `adapter_for_language` receives a non-built-in `stack.language` present in `config.languages.custom`, construct `CustomLanguageAdapter` and include its tool in `required_tools_for_stacks`.

- [ ] **Step 4: Run tests and Clippy**

Run: `cargo test -p remand-adapters && cargo clippy -p remand-adapters --all-targets -- -D warnings`
Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/remand-adapters/src/custom.rs crates/remand-adapters/src/lib.rs crates/remand-adapters/tests/custom_language.rs
git commit -m "feat(adapters): add declarative custom language adapter with SARIF/JSON/regex/exit-code parsers"
```

---

### Task 6: CLI Surface Overhaul (`check`, `lint`, `fmt`, `tools`, `init`, `ratchet`, Remove `test`)

**Files:**

- Delete: `crates/remand-cli/src/cmd_test.rs`
- Create: `crates/remand-cli/src/cmd_tools.rs`
- Modify: `crates/remand-cli/Cargo.toml`, `crates/remand-cli/src/cli.rs`, `crates/remand-cli/src/main.rs`, `crates/remand-cli/src/runner.rs`, `crates/remand-cli/src/cmd_check.rs`, `crates/remand-cli/src/cmd_check_tests.rs`, `crates/remand-cli/src/cmd_fmt.rs`, `crates/remand-cli/src/cmd_init.rs`, `crates/remand-cli/src/cmd_init_tests.rs`, `crates/remand-cli/src/cmd_ratchet.rs`

**Interfaces:**

- Consumes: `remand_adapters::{AdapterRunOptions, detect_stacks, run_adapters_check, run_adapters_fmt, required_tools_for_stacks}`, `remand_adapters::tools::{ToolProvisioner, SystemToolProvisioner}`
- Produces in `remand_cli`:
  - `Commands` enum variants in exact order: `Check`, `Lint`, `Fmt`, `Tools`, `Init`, `Ratchet`, `Explain`, `Mcp` (note: `tools/release/src/manifest.ts` parses this enum order directly!)
  - `CheckOptions { mode, format, changed, staged, fast, base, max_issues, all, include_fmt, fix, offline }`
  - `pub fn execute_check(repo_root: &Path, opts: &CheckOptions) -> Result<Verdict, CliError>`
  - `pub fn execute_fmt(repo_root: &Path, opts: &FmtOptions) -> Result<Verdict, CliError>`
  - `pub fn run_tools(repo_root: &Path, action: ToolsAction, format: FormatArg) -> Result<(i32, String), CliError>`

- [ ] **Step 1: Write/update failing CLI unit tests in `cli.rs`, `cmd_check_tests.rs`, `cmd_init_tests.rs`, `cmd_ratchet.rs`, and `cmd_tools.rs`**

Assert:

- `cli.rs`: parses `check --fix --offline`, `lint --fix --changed --offline`, `fmt --check --changed --format json --offline`, `tools status --format json`, `tools sync`, `tools clean`, `init --sync-tools`; rejects removed `test` subcommand and `--require-evidence` flag.
- `cmd_check_tests.rs`:
  - Combining `--fix` with `--staged` or `--fast` returns `CliError::Message(...)` (exit `3`).
  - `check` runs lint + fmt check; `lint` (`include_fmt: false`) skips fmt; `check --fix` runs fmt + lint fix before final verification.
  - `check --fix` in `agent` mode with an unauthorized edit to `remand.toml` still reports `RMD-CFG-001` (`exit_code() == 2`) and leaves `remand.toml` unmodified _(Review Focus #5)_.
  - Default mode when `--mode` omitted and `CI` unset is `Mode::Agent`.
- `cmd_init_tests.rs`: generates `version = 2`, `default_mode = "agent"`, `[tools]`, `[languages.ts]`, Claude `Stop` hook is `"remand check --mode agent"` (no `--require-evidence`).
- `cmd_tools.rs`: `status`, `sync`, `clean` render both compact and JSON outputs using fake `ToolProvisioner`.

- [ ] **Step 2: Run CLI unit tests to verify failure**

Run: `cargo test -p remand-cli --bin remand`
Expected: FAIL.

- [ ] **Step 3: Implement CLI changes and `cmd_tools.rs`**

- Delete `cmd_test.rs`; remove `EvidenceError` from `runner.rs`.
- Update `cli.rs` and `main.rs` with exact `Commands` order (`Check`, `Lint`, `Fmt`, `Tools`, `Init`, `Ratchet`, `Explain`, `Mcp`).
- Refactor `cmd_check.rs`: remove `verify_evidence` / `evidence_summary`; validate `!(opts.fix && (opts.staged || opts.fast))`; when `opts.fix`, run config-lock check first, then run fmt write (if `opts.include_fmt`) and adapter fixes, then run a clean verification pass (or emit post-fix diagnostics + guards + ratchets) so returned `Verdict` accurately reflects remaining defects after fixes.
- Update `cmd_fmt.rs` (`execute_fmt` returning `Verdict`, supporting `--check`, `--changed`, `--staged`, `--format`, `--offline`), `cmd_init.rs` (v2 template + optional `--sync-tools`), `cmd_ratchet.rs` (drop `evidence_summary` & `skipped_tests`, update fixtures to `version = 2`), and implement `cmd_tools.rs`.

- [ ] **Step 4: Run CLI binary unit tests and Clippy**

Run: `cargo test -p remand-cli --bin remand && cargo clippy -p remand-cli --bin remand -- -D warnings`
Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/remand-cli/Cargo.toml crates/remand-cli/src/
git commit -m "feat(cli): add lint and tools subcommands, remove test receipts, and default to agent mode"
```

---

### Task 7: Agent-Native MCP Server (`remand_lint`, `remand_tools_status`, `remand_fmt`, `remand_fix`)

**Files:**

- Modify: `crates/remand-cli/src/cmd_mcp_tools.rs`, `crates/remand-cli/src/cmd_mcp.rs`, `crates/remand-cli/src/cmd_mcp_tests.rs`

**Interfaces:**

- Consumes: `crate::cmd_check::{CheckOptions, execute_check}`, `crate::cmd_fmt::{FmtOptions, execute_fmt}`, `remand_adapters::tools::{ToolProvisioner, SystemToolProvisioner}`, `remand_adapters::{detect_stacks, required_tools_for_stacks}`
- Produces in `cmd_mcp_tools::tool_definitions()` in exact order:
  1. `remand_check` (read-only: `mode`, `changed`, `fast`, `offline`)
  2. `remand_lint` (read-only: `mode`, `changed`, `fast`, `offline`)
  3. `remand_diff_audit` (read-only: `mode`)
  4. `remand_ratchet_status` (read-only: `mode`)
  5. `remand_tools_status` (read-only: `{}`)
  6. `remand_explain_rule` (read-only: `rule_id`)
  7. `remand_fmt` (mutating, `readOnlyHint: false, destructiveHint: false, idempotentHint: true`: `changed`, `offline`)
  8. `remand_fix` (mutating, `readOnlyHint: false, destructiveHint: false, idempotentHint: true`: `mode`, `changed`, `offline`)

- [ ] **Step 1: Update failing MCP unit tests in `crates/remand-cli/src/cmd_mcp_tests.rs`**

Assert:

- `tools/list` returns the exact 8 tools above with correct `readOnlyHint` annotations (`true` for first 6, `false` for `remand_fmt` and `remand_fix`).
- `remand_test_receipt` returns tool error (`unknown tool`).
- `remand_check` rejects removed `require_evidence` argument and accepts `offline`.
- `remand_lint` invokes `execute_check` with `include_fmt: false` and returns `schema_version == 2` JSON.
- `remand_tools_status` returns JSON array of managed tool statuses and cache root.
- `remand_fmt` invokes `execute_fmt` (`check_only: false`) and returns `schema_version == 2` JSON.
- `remand_fix` invokes `execute_check` (`include_fmt: true, fix: true`), still returns `RMD-CFG-001` (`exit_code == 2`) when `remand.toml` is modified in agent mode, and never alters `remand.toml` _(Review Focus #5)_.

- [ ] **Step 2: Run MCP unit tests to verify failure**

Run: `cargo test -p remand-cli --bin remand cmd_mcp`
Expected: FAIL.

- [ ] **Step 3: Implement updated `cmd_mcp_tools.rs` and `cmd_mcp.rs`**

Keep `tool_definitions()` JSON literal structure compatible with `tools/release/src/manifest.ts`'s parser (`fn tool_definitions()` containing `json!([...])` with top-level `"name"` and `"description"` string literals).

- [ ] **Step 4: Run MCP unit tests and Clippy**

Run: `cargo test -p remand-cli --bin remand cmd_mcp && cargo clippy -p remand-cli --bin remand -- -D warnings`
Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/remand-cli/src/cmd_mcp.rs crates/remand-cli/src/cmd_mcp_tools.rs crates/remand-cli/src/cmd_mcp_tests.rs
git commit -m "feat(mcp): add remand_lint, remand_tools_status, remand_fmt, and remand_fix tools"
```

---

### Task 8: Plugin Contract, Manifest Parity, Adversarial Tests, & Repo Dogfooding

**Files:**

- Modify: `plugins/remand/rules/AGENTS.md`, `plugins/remand/skills/remand/SKILL.md`
- Modify: `crates/remand-cli/tests/plugin_manifests.rs`, `crates/remand-cli/tests/manifest_parity.rs`, `crates/remand-cli/tests/adversarial.rs`
- Modify: `tools/release/src/manifest.test.ts`
- Modify: `remand.toml`, `README.md`, `AGENTS.md`

**Interfaces:**

- Consumes: 8 CLI subcommands from Task 6, 8 MCP tools from Task 7, 31 catalog rules from Task 1, v2 `remand.toml` schema from Task 1.

- [ ] **Step 1: Update contract & adversarial tests first (`plugin_manifests.rs`, `manifest_parity.rs`, `adversarial.rs`, `manifest.test.ts`)**

- `plugin_manifests.rs`: check `SKILL.md` mentions `remand check`, `remand lint`, `remand fmt`, `remand tools`, `remand ratchet sync`, `remand explain`, `ESCALATE_TO_HUMAN` (and does NOT mention `remand test`); keep `plugins/remand/rules/AGENTS.md <= 12` lines.
- `manifest_parity.rs`: update `EXPECTED_SUBCOMMANDS` (8), `EXPECTED_MCP_TOOLS` (8), and rule count (`31`).
- `adversarial.rs`:
  - Update all fixture `remand.toml` files to `version = 2` and `[languages.*]`; test `tsconfig.json` for TS config lock (`RMD-CFG-001`).
  - Add assertion verifying bare `remand check` (no `--mode`, no `CI` env) defaults to `agent` mode and exits `2` on `RMD-WVR-001` / `RMD-CFG-001`.
  - Replace the removed stale-receipt test with an end-to-end `--offline` missing-tool test asserting `RMD-ENV-001` (`exit = 2`) when a managed tool is not cached in `REMAND_TOOLS_DIR`.
  - Update `mcp_stdio_roundtrip` to verify all 8 MCP tools (including `remand_lint`, `remand_tools_status`, `remand_fmt`, `remand_fix`).
- `tools/release/src/manifest.test.ts`: update expected `rules` length (`31`), `cliSubcommands` (8), and `mcpTools` (8).

- [ ] **Step 2: Run integration tests to confirm failures before updating docs/plugin/config**

Run: `cargo test -p remand-cli --tests && pnpm --filter @judexlabs/release-tool test`
Expected: FAIL on `plugin_manifests` (`SKILL.md` still references old commands) and `remand.toml` dogfooding.

- [ ] **Step 3: Update `plugins/remand/`, `remand.toml`, `README.md`, and `AGENTS.md`**

- Rewrite `plugins/remand/rules/AGENTS.md` (<= 12 lines) and `plugins/remand/skills/remand/SKILL.md` for standalone `remand check` / `lint` / `fmt` / `tools` and all 8 MCP tools.
- Migrate repo root `remand.toml` to `version = 2` with `preset = "all"`, `[languages.ts.fmt_options]`, and the 5 `[[languages.ts.overrides]]` entries for `remand-lint/max-exports-per-module` matching `vite.config.ts`.
- Update `README.md` and `AGENTS.md` to reflect the standalone agent-first lint/fmt architecture, v2 config, 8 CLI subcommands, 8 MCP tools, and updated verification commands (removing `remand test` / `--require-evidence`).

- [ ] **Step 4: Run integration tests and release-tool tests**

Run: `cargo test -p remand-cli --tests && pnpm --filter @judexlabs/release-tool test`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add plugins/remand/ crates/remand-cli/tests/ tools/release/src/manifest.test.ts remand.toml README.md AGENTS.md
git commit -m "docs(remand): align plugin, release manifest tests, adversarial suite, and repo config with v2"
```

---

### Task 9: Full Workspace Verification & Dogfooding Gate

**Files:**

- Verify only (fix any formatting, Clippy, lint, or file-size issues surfaced).

- [ ] **Step 1: Check source file line counts (`< 500` lines rule)**

Run: `find crates packages tools -type f \( -name '*.rs' -o -name '*.ts' \) -not -path '*/target/*' -not -path '*/node_modules/*' -not -path '*/dist/*' -exec wc -l {} + | awk '$1 >= 500 && $2 != "total" { print }'`
Expected: Empty output (no `.rs` or `.ts` file `>= 500` lines).

- [ ] **Step 2: Run all Rust and TypeScript verification gates**

Run:

```bash
cargo fmt --all -- --check && \
cargo clippy --workspace --all-targets -- -D warnings && \
cargo test --workspace && \
pnpm --filter @judexlabs/remand-lint build && \
pnpm --filter @judexlabs/remand-lint test && \
pnpm --filter @judexlabs/release-tool test && \
pnpm lint
```

Expected: All commands exit `0` with 0 warnings.

- [ ] **Step 3: Dogfood `remand` on its own repository**

Run:

```bash
cargo run --bin remand -- tools status --format json && \
cargo run --bin remand -- check --fast --mode agent
```

Expected: `tools status` outputs valid JSON; `check --fast --mode agent` prints `PASS (mode=agent, exit=0, ...)`. (If online, also run `cargo run --bin remand -- tools sync && cargo run --bin remand -- check --mode agent` to verify live managed `oxc` + `rust` end-to-end.)

- [ ] **Step 4: Verify git cleanliness and public hygiene**

Run: `git status && git diff --stat`
Expected: Clean working tree, zero local paths, zero secrets, zero untracked `.remand/` artifacts.
