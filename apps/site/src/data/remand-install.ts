export interface RemandInstallTab {
  readonly id: 'binary' | 'cargo' | 'lint' | 'mcp';
  readonly label: string;
  readonly commandLabel: string;
  readonly command: string;
  readonly secondaryLabel?: string;
  readonly secondaryCommand?: string;
  readonly note: string;
}

export const REMAND_INSTALL_TABS: readonly RemandInstallTab[] = [
  {
    id: 'binary',
    label: 'macOS / Linux',
    commandLabel: 'Prebuilt binary installer',
    command:
      'curl -fsSL https://github.com/judexlabs/remand/releases/latest/download/install.sh | sh',
    secondaryLabel: 'Initialize repository',
    secondaryCommand:
      'remand init --harness claude,cursor,codex,antigravity,git --preset standard --sync-tools',
    note: 'Verifies SHA256SUMS.txt automatically. Windows x86_64 .zip archives are attached to each remand@* GitHub Release.',
  },
  {
    id: 'cargo',
    label: 'Cargo',
    commandLabel: 'Install from crates.io',
    command: 'cargo install remand-cli',
    secondaryLabel: 'Sync tools & run full gate',
    secondaryCommand: 'remand tools sync && remand check',
    note: 'Requires Rust >= 1.88.',
  },
  {
    id: 'lint',
    label: 'JS / TS Lint',
    commandLabel: 'Install deep rule plugin',
    command: 'pnpm add -D @judexlabs/remand-lint',
    secondaryLabel: 'Vite+ / Oxlint preset',
    secondaryCommand: `import { defineConfig } from 'vite-plus';
import remandLintStrict from '@judexlabs/remand-lint/oxlint/strict' with { type: 'json' };

export default defineConfig({
  lint: { extends: [remandLintStrict] },
});`,
    note: 'Ships 15 deep JS/TS rules for Vite+/Oxlint and ESLint v9+; remand also auto-bundles @judexlabs/remand-lint inside ~/.remand/tools/ and supersedes overlapping Tree-sitter checks.',
  },
  {
    id: 'mcp',
    label: 'MCP & Plugins',
    commandLabel: 'Install plugin for Antigravity, Claude Code, or Codex',
    command: `# Antigravity
agy plugin install https://github.com/judexlabs/remand/tree/release/plugins/remand

# Claude Code
/plugin marketplace add judexlabs/remand
/plugin install remand@remand

# Codex
codex plugin marketplace add judexlabs/remand
codex plugin add remand@remand`,
    secondaryLabel: 'Generic MCP Client (stdio)',
    secondaryCommand: `{
  "mcpServers": {
    "remand": {
      "command": "remand",
      "args": ["mcp"]
    }
  }
}`,
    note: 'Stdio JSON-RPC 2.0 server exposing 8 tools (6 read-only: remand_check, remand_lint, remand_diff_audit, remand_ratchet_status, remand_tools_status, remand_explain_rule; 2 mutating: remand_fmt, remand_fix).',
  },
] as const;

export const REMAND_STACKS = [
  {
    stack: 'TypeScript / JavaScript',
    manifests: 'package.json, tsconfig.json, .ts/.tsx/.js/.jsx',
    linter: 'oxlint (+ type-aware)',
    formatter: 'oxfmt',
    source: 'Isolated npm (~/.remand/tools)',
    guards: '@judexlabs/remand-lint',
  },
  {
    stack: 'Rust',
    manifests: 'Cargo.toml',
    linter: 'cargo clippy',
    formatter: 'cargo fmt',
    source: 'System toolchain',
    guards: 'Tree-sitter guards',
  },
  {
    stack: 'Python',
    manifests: 'pyproject.toml, ruff.toml, requirements.txt, setup.py',
    linter: 'ruff check',
    formatter: 'ruff format',
    source: 'SHA-256 binary (~/.remand/tools)',
    guards: 'Tree-sitter guards',
  },
  {
    stack: 'Go',
    manifests: 'go.mod',
    linter: 'golangci-lint (optional go vet)',
    formatter: 'gofmt',
    source: 'SHA-256 binary + system gofmt',
    guards: 'Tree-sitter guards',
  },
  {
    stack: 'Custom ([languages.<id>])',
    manifests: 'extensions / manifests in remand.toml',
    linter: 'SARIF / JSON / Regex / Exit code',
    formatter: 'Optional command',
    source: 'system / binary / npm',
    guards: 'Optional entropy',
  },
] as const;

export const REMAND_PILLARS = [
  {
    code: 'RMD-CFG-001',
    title: 'Config-Lock Governance',
    body: 'Locks gate, compiler, manifest, and CI config files against weakening in default --mode agent while allowing strict downward edits inside [ratchet.*].',
  },
  {
    code: 'managed-tools',
    title: 'Managed Tool Cache & Custom Languages',
    body: 'Provisions pinned oxlint, oxfmt, @judexlabs/remand-lint, ruff, and golangci-lint in ~/.remand/tools/ with SRI/SHA-256 verification — plus declarative [languages.<id>] extensions.',
  },
  {
    code: 'RMD-RAT-001..002',
    title: 'Unidirectional Entropy Ratchets',
    body: 'Tracks legacy debt across 5 baseline tables (file lines, directory size, waivers, rust unwrap, ts any). Baselines only tighten downward via remand ratchet sync.',
  },
  {
    code: 'catalog-and-mcp',
    title: 'Tree-sitter Guards, @judexlabs/remand-lint & MCP',
    body: 'Audits diffs for suppressions, deleted assertions, fixed sleeps, silent errors, and non-contract comments — paired with 8 stdio MCP tools (6 read-only, 2 idempotent mutating).',
  },
] as const;

export const REMAND_VERDICT_SAMPLE = `FAIL (mode=agent, exit=2, 2 issues, 41ms)
RMD-CFG-001 [integrity] [ESCALATE_TO_HUMAN] remand.toml:1:1 — Locked configuration file modified in agent mode
  Why: Editing linter, compiler, workflow, or gate configuration weakens enforcement instead of fixing the underlying code defect.
  Fix: Revert the configuration change and fix the reported source defect directly; in agent mode only strict downward edits inside [ratchet.*] are permitted.
  Do NOT: Relax lint rules, widen ignore globs, alter tsconfig*.json, or modify CI workflows to bypass a failing check.
RMD-TST-004 [stability] [FIX] src/worker.test.ts:18:9 — Fixed wall-clock sleep inside test code
  Why: Hard-coded sleeps (setTimeout, Bun.sleep, waitForTimeout, thread::sleep, tokio::time::sleep, time.sleep, asyncio.sleep, time.Sleep) mask race conditions, slow test suites, and flake under load.
  Fix: Await a deterministic completion signal (event, promise, channel, condition variable, or fake timers) instead of sleeping.
  Do NOT: Increase the sleep duration, move it into a helper module, or add a WAIVER (this rule is never waivable).`;

export const REMAND_EXIT_CODES = [
  { code: '0', label: 'PASS', tone: 'pass', meaning: 'No blocking diagnostics found.' },
  {
    code: '1',
    label: 'FIX / LOWER_RATCHET',
    tone: 'warn',
    meaning:
      'Fix reported source defects, run remand check --fix / remand fmt, or run remand ratchet sync.',
  },
  {
    code: '2',
    label: 'ESCALATE_TO_HUMAN',
    tone: 'accent',
    meaning: 'Stop immediately and ask a human before touching locked files or suppressions.',
  },
  {
    code: '3',
    label: 'Operational Error',
    tone: 'muted',
    meaning: 'Invalid CLI flags, unknown rule ID, malformed config, git error, or runner crash.',
  },
] as const;
