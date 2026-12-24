import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { afterAll, describe, expect, it } from 'vite-plus/test';
import { readCargoWorkspaceVersions } from '../cargo-manifest.ts';
import { extractReleaseNotes, runRelease, verifyReleaseTag } from '../release.ts';
import { RELEASE_TARGETS } from '../targets.ts';

const REPO_ROOT = path.resolve(import.meta.dirname, '..', '..', '..', '..');
const REAL_CLIFF_BIN = path.join(REPO_ROOT, 'node_modules', '.bin', 'git-cliff');
const REAL_CLIFF_CONFIG = path.join(REPO_ROOT, 'cliff.toml');
const NOOP_CMD = [process.execPath, '-e', ''];

const tempDirs: string[] = [];

function runGit(cwd: string, args: readonly string[]): string {
  return execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
}

function writeFileRel(cwd: string, relPath: string, content: string): void {
  const fullPath = path.join(cwd, relPath);
  fs.mkdirSync(path.dirname(fullPath), { recursive: true });
  fs.writeFileSync(fullPath, content, 'utf8');
}

function writeJsonRel(cwd: string, relPath: string, data: unknown): void {
  writeFileRel(cwd, relPath, `${JSON.stringify(data, null, 2)}\n`);
}

function readJsonRel(cwd: string, relPath: string): Record<string, unknown> {
  return JSON.parse(fs.readFileSync(path.join(cwd, relPath), 'utf8')) as Record<string, unknown>;
}

function commitFile(cwd: string, relPath: string, content: string, message: string): void {
  writeFileRel(cwd, relPath, content);
  runGit(cwd, ['add', '--', relPath]);
  runGit(cwd, ['commit', '-m', message]);
}

function createFixtureRepo(): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'remand-release-test-'));
  tempDirs.push(dir);

  runGit(dir, ['init', '-b', 'release']);
  runGit(dir, ['config', 'user.name', 'Remand Test']);
  runGit(dir, ['config', 'user.email', 'test@example.com']);

  writeFileRel(dir, 'cliff.toml', fs.readFileSync(REAL_CLIFF_CONFIG, 'utf8'));
  writeFileRel(
    dir,
    'Cargo.toml',
    [
      '[workspace]',
      'members = ["crates/remand-core"]',
      '[workspace.package]',
      'version = "0.1.0"',
      '[workspace.dependencies]',
      'remand-core = { version = "0.1.0", path = "crates/remand-core" }',
      'remand-guards = { version = "0.1.0", path = "crates/remand-guards" }',
      'remand-adapters = { version = "0.1.0", path = "crates/remand-adapters" }',
      '',
    ].join('\n'),
  );
  writeFileRel(dir, 'Cargo.lock', 'version = 4\n');
  writeFileRel(dir, 'catalog/rules.json', '[{"id":"RMD-TEST-001"}]\n');
  writeFileRel(dir, 'crates/remand-core/catalog/rules.json', '[{"id":"RMD-TEST-001"}]\n');
  writeFileRel(dir, 'crates/remand-core/src/lib.rs', 'pub fn ok() {}\n');

  for (const rel of [
    'plugins/remand/.antigravity-plugin/plugin.json',
    'plugins/remand/.claude-plugin/plugin.json',
    'plugins/remand/.codex-plugin/plugin.json',
  ]) {
    writeJsonRel(dir, rel, { name: 'remand', version: '0.1.0' });
  }
  for (const rel of ['.agents/plugins/marketplace.json', '.claude-plugin/marketplace.json']) {
    writeJsonRel(dir, rel, {
      name: 'remand',
      version: '0.1.0',
      plugins: [{ name: 'remand', version: '0.1.0' }],
    });
  }
  writeJsonRel(dir, 'packages/remand-lint/package.json', {
    name: '@judexlabs/remand-lint',
    version: '0.1.0',
  });

  runGit(dir, ['add', '--', '.']);
  runGit(dir, ['commit', '-m', 'feat: initial remand release scaffolding']);
  return dir;
}

afterAll(() => {
  for (const dir of tempDirs) {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

describe('runRelease and verifyReleaseTag', () => {
  it('cuts initial 0.1.0 cli and lint releases, verifies tags, and extracts notes', () => {
    const repo = createFixtureRepo();

    const dry = runRelease({
      cwd: repo,
      targetKey: 'cli',
      dryRun: true,
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });
    expect(dry.tag).toBe('remand@0.1.0');
    expect(fs.existsSync(path.join(repo, 'CHANGELOG.md'))).toBe(false);

    const cli = runRelease({
      cwd: repo,
      targetKey: 'cli',
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });
    expect(cli.tag).toBe('remand@0.1.0');
    expect(runGit(repo, ['tag', '--list']).trim()).toBe('remand@0.1.0');

    const outputPath = path.join(repo, 'gh-out.txt');
    const verifiedCli = verifyReleaseTag(repo, 'remand@0.1.0', outputPath);
    expect(verifiedCli).toEqual({
      targetKey: 'cli',
      packageName: 'remand',
      version: '0.1.0',
      isPrerelease: false,
      distTag: 'latest',
      isLatestRelease: true,
    });
    expect(fs.readFileSync(outputPath, 'utf8')).toContain('target_key=cli\n');
    expect(extractReleaseNotes(repo, 'remand@0.1.0')).toContain('Initial remand release');
    fs.rmSync(outputPath);

    const lint = runRelease({
      cwd: repo,
      targetKey: 'lint',
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });
    expect(lint.tag).toBe('@judexlabs/remand-lint@0.1.0');
    expect(verifyReleaseTag(repo, '@judexlabs/remand-lint@0.1.0')).toEqual({
      targetKey: 'lint',
      packageName: '@judexlabs/remand-lint',
      version: '0.1.0',
      isPrerelease: false,
      distTag: 'latest',
      isLatestRelease: false,
    });
  });

  it('handles 0.x auto-bumps, prerelease dist-tags, allow-empty notes, and guards', () => {
    const repo = createFixtureRepo();

    runRelease({
      cwd: repo,
      targetKey: 'cli',
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });

    commitFile(repo, 'crates/remand-core/src/lib.rs', 'pub fn ok() { /* fix */ }\n', 'fix: edge');
    const patchCli = runRelease({
      cwd: repo,
      targetKey: 'cli',
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });
    expect(patchCli.version).toBe('0.1.1');

    const cargoVersions = readCargoWorkspaceVersions(
      fs.readFileSync(path.join(repo, 'Cargo.toml'), 'utf8'),
    );
    expect(cargoVersions.workspaceVersion).toBe('0.1.1');
    expect(cargoVersions.internalDeps['remand-adapters']).toBe('0.1.1');
    for (const entry of RELEASE_TARGETS.cli.jsonManifests) {
      const json = readJsonRel(repo, entry.path);
      const plugins = json['plugins'];
      const firstPlugin = Array.isArray(plugins)
        ? (plugins[0] as Record<string, unknown> | undefined)
        : undefined;
      const ver = entry.jsonPath.length === 1 ? json['version'] : firstPlugin?.['version'];
      expect(ver).toBe('0.1.1');
    }

    commitFile(
      repo,
      'crates/remand-core/src/lib.rs',
      'pub fn breaking() {}\n',
      'feat!: breaking change on 0.x',
    );
    const minorCli = runRelease({
      cwd: repo,
      targetKey: 'cli',
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });
    expect(minorCli.version).toBe('0.2.0');

    expect(() =>
      runRelease({
        cwd: repo,
        targetKey: 'cli',
        verify: false,
        cliffBin: REAL_CLIFF_BIN,
        formatCommand: NOOP_CMD,
        cargoLockCommand: NOOP_CMD,
      }),
    ).toThrow(/No visible commits/);

    const emptyCli = runRelease({
      cwd: repo,
      targetKey: 'cli',
      allowEmpty: true,
      note: 'Manual republish check',
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });
    expect(emptyCli.version).toBe('0.2.1');
    expect(extractReleaseNotes(repo, 'remand@0.2.1')).toContain('Manual republish check');

    commitFile(repo, 'packages/remand-lint/src.ts', 'export const a = 1;\n', 'feat: lint rule');
    const preLint = runRelease({
      cwd: repo,
      targetKey: 'lint',
      bumpOrVersion: 'preminor',
      preid: 'rc',
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });
    expect(preLint.tag).toBe('@judexlabs/remand-lint@0.2.0-rc.0');
    expect(verifyReleaseTag(repo, preLint.tag)).toMatchObject({
      isPrerelease: true,
      distTag: 'rc',
      isLatestRelease: false,
    });
  });

  it('rejects dirty trees, wrong branch, catalog drift, and manifest mismatches', () => {
    const repo = createFixtureRepo();

    writeFileRel(repo, 'untracked.txt', 'dirty\n');
    expect(() =>
      runRelease({
        cwd: repo,
        targetKey: 'cli',
        verify: false,
        cliffBin: REAL_CLIFF_BIN,
        formatCommand: NOOP_CMD,
        cargoLockCommand: NOOP_CMD,
      }),
    ).toThrow(/Working tree is not clean/);
    fs.rmSync(path.join(repo, 'untracked.txt'));

    runGit(repo, ['checkout', '-b', 'feature/test']);
    expect(() =>
      runRelease({
        cwd: repo,
        targetKey: 'cli',
        verify: false,
        cliffBin: REAL_CLIFF_BIN,
        formatCommand: NOOP_CMD,
        cargoLockCommand: NOOP_CMD,
      }),
    ).toThrow(/release/);
    runGit(repo, ['checkout', 'release']);

    runRelease({
      cwd: repo,
      targetKey: 'cli',
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });

    const originalMirror = fs.readFileSync(
      path.join(repo, 'crates/remand-core/catalog/rules.json'),
      'utf8',
    );
    writeFileRel(repo, 'crates/remand-core/catalog/rules.json', '[]\n');
    expect(() => verifyReleaseTag(repo, 'remand@0.1.0')).toThrow(/Catalog parity mismatch/);
    writeFileRel(repo, 'crates/remand-core/catalog/rules.json', originalMirror);

    const brokenCargo = fs
      .readFileSync(path.join(repo, 'Cargo.toml'), 'utf8')
      .replace('remand-guards = { version = "0.1.0"', 'remand-guards = { version = "0.9.9"');
    writeFileRel(repo, 'Cargo.toml', brokenCargo);
    expect(() => verifyReleaseTag(repo, 'remand@0.1.0')).toThrow(/remand-guards/);
  });
});
