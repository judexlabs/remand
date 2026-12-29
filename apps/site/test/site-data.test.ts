import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vite-plus/test';
import { parseCargoWorkspaceVersion } from '../src/data/cargo-version.ts';
import { REMAND_SITE_DATA } from '../src/data/site-data.ts';

const SITE_ROOT = path.resolve(import.meta.dirname, '..');
const SITE_DATA_DIR = path.join(SITE_ROOT, 'src', 'data');
const REPO_ROOT = path.resolve(SITE_ROOT, '../..');

function extractMcpToolsFromRust(source: string): Array<{ name: string; description: string }> {
  const startMarker = 'json!([';
  const startIndex = source.indexOf(startMarker);
  if (startIndex === -1) {
    throw new Error('Could not locate json!([ in cmd_mcp_tools.rs');
  }

  const toolsSection = source.slice(startIndex);
  const pattern = /"name":\s*"([^"]+)",\s*"description":\s*"([^"]+)"/g;
  const results: Array<{ name: string; description: string }> = [];

  for (const match of toolsSection.matchAll(pattern)) {
    const name = match[1];
    const description = match[2];
    if (name !== undefined && description !== undefined) {
      results.push({ name, description });
    }
  }

  return results;
}

describe('parseCargoWorkspaceVersion', () => {
  it('extracts version from [workspace.package] with inline comments and CRLF', () => {
    const toml = [
      '[workspace]',
      'resolver = "3"',
      '',
      '[workspace.package]',
      'version = "1.2.3" # release version',
      'edition = "2024"',
      '',
      '[workspace.dependencies]',
      'version = "9.9.9"',
    ].join('\r\n');

    expect(parseCargoWorkspaceVersion(toml)).toBe('1.2.3');
  });

  it('throws when [workspace.package] section is missing', () => {
    const toml = '[package]\nname = "demo"\nversion = "0.1.0"\n';
    expect(() => parseCargoWorkspaceVersion(toml)).toThrow(/\[workspace\.package\]/);
  });

  it('throws when version is missing inside [workspace.package]', () => {
    const toml = [
      '[workspace.package]',
      'edition = "2024"',
      '',
      '[workspace.dependencies]',
      'remand-core = { version = "0.3.0" }',
      'version = "9.9.9"',
    ].join('\n');

    expect(() => parseCargoWorkspaceVersion(toml)).toThrow(/version/);
  });

  it('throws when version value is empty', () => {
    const toml = '[workspace.package]\nversion = ""\n';
    expect(() => parseCargoWorkspaceVersion(toml)).toThrow(/version/);
  });
});

describe('REMAND_SITE_DATA', () => {
  it('contains zero JSON snapshot files under apps/site/src/data', () => {
    const entries = fs.readdirSync(SITE_DATA_DIR, { recursive: true });
    const jsonFiles = entries.filter((entry) => String(entry).endsWith('.json'));
    expect(jsonFiles).toEqual([]);
  });

  it('loads all 31 rules (16 built-in and 15 remand-lint) from catalog/rules.json', () => {
    const builtIn = REMAND_SITE_DATA.rules.filter((rule) => rule.engine !== 'remand-lint');
    const lint = REMAND_SITE_DATA.rules.filter((rule) => rule.engine === 'remand-lint');

    expect(REMAND_SITE_DATA.rules).toHaveLength(31);
    expect(builtIn).toHaveLength(16);
    expect(lint).toHaveLength(15);

    const sample = REMAND_SITE_DATA.rules.find((rule) => rule.id === 'RMD-TS-002');
    expect(sample).toMatchObject({
      id: 'RMD-TS-002',
      domain: 'stability',
      engine: 'remand-lint',
      lintRule: 'no-fixed-sleep',
      supersedes: ['RMD-TST-004'],
      languages: ['ts', 'js'],
      defaultAction: 'fix',
      waivable: false,
    });
  });

  it('matches cliVersion with Cargo.toml [workspace.package] version', () => {
    const cargoToml = fs.readFileSync(path.join(REPO_ROOT, 'Cargo.toml'), 'utf8');
    expect(REMAND_SITE_DATA.cliVersion).toBe(parseCargoWorkspaceVersion(cargoToml));
  });

  it('matches lintVersion with packages/remand-lint/package.json version', () => {
    const pkgRaw = fs.readFileSync(
      path.join(REPO_ROOT, 'packages/remand-lint/package.json'),
      'utf8',
    );
    const parsed: unknown = JSON.parse(pkgRaw);
    const version =
      typeof parsed === 'object' && parsed !== null ? Reflect.get(parsed, 'version') : undefined;
    expect(REMAND_SITE_DATA.lintVersion).toBe(version);
  });

  it('matches all 8 mcpTools verbatim with crates/remand-cli/src/cmd_mcp_tools.rs', () => {
    const rustSource = fs.readFileSync(
      path.join(REPO_ROOT, 'crates/remand-cli/src/cmd_mcp_tools.rs'),
      'utf8',
    );
    const expected = extractMcpToolsFromRust(rustSource);

    expect(expected).toHaveLength(8);
    expect(REMAND_SITE_DATA.mcpTools).toEqual(expected);
  });

  it('exposes the 8 CLI subcommands, 2 stacks, and release URLs', () => {
    expect(REMAND_SITE_DATA.cliSubcommands).toEqual([
      'check',
      'lint',
      'fmt',
      'tools',
      'init',
      'ratchet',
      'explain',
      'mcp',
    ]);
    expect(REMAND_SITE_DATA.supportedStacks).toEqual(['ts-js', 'rust']);
    expect(REMAND_SITE_DATA.installScriptUrl).toBe(
      'https://github.com/judexlabs/remand/releases/latest/download/install.sh',
    );
    expect(REMAND_SITE_DATA.changelogUrl).toBe(
      'https://github.com/judexlabs/remand/blob/release/CHANGELOG.md',
    );
  });
});
