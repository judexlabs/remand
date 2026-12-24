import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vite-plus/test';
import { formatRuleMessage } from '../../catalog.js';
import * as eslintConfigs from '../../eslint-configs.js';
import plugin from '../../plugin.js';

const THIS_DIR = dirname(fileURLToPath(import.meta.url));
const PACKAGE_ROOT = resolve(THIS_DIR, '../../..');
const CATALOG_PATH = resolve(PACKAGE_ROOT, '../../catalog/rules.json');

interface CatalogEntry {
  id: string;
  engine: string;
  lint_rule: string | null;
}

interface OxlintPreset {
  jsPlugins: Array<{ name: string; specifier: string }>;
  rules: Record<string, string>;
}

function readJson<T>(filePath: string): T {
  return JSON.parse(readFileSync(filePath, 'utf8')) as T;
}

describe('catalog parity and presets', () => {
  const catalog = readJson<CatalogEntry[]>(CATALOG_PATH);
  const lintEntries = catalog.filter((entry) => entry.engine === 'remand-lint');
  const expectedAll = lintEntries.map((entry) => {
    if (!entry.lint_rule) {
      throw new Error(`Missing lint_rule for ${entry.id}`);
    }
    return entry.lint_rule;
  });

  const recommendedIds = new Set(
    Array.from({ length: 10 }, (_, idx) => `RMD-TS-${String(idx + 1).padStart(3, '0')}`),
  );
  const strictIds = new Set(['RMD-TS-011', 'RMD-TS-012', 'RMD-TS-013']);
  const layoutIds = new Set(['RMD-TS-014', 'RMD-TS-015']);

  const expectedRecommended = lintEntries
    .filter((e) => recommendedIds.has(e.id))
    .map((e) => e.lint_rule as string);
  const expectedStrict = lintEntries
    .filter((e) => recommendedIds.has(e.id) || strictIds.has(e.id))
    .map((e) => e.lint_rule as string);
  const expectedLayout = lintEntries
    .filter((e) => layoutIds.has(e.id))
    .map((e) => e.lint_rule as string);

  it('matches plugin.rules 1:1 with catalog/rules.json remand-lint entries', () => {
    expect(plugin.meta.name).toBe('remand-lint');
    expect(Object.keys(plugin.rules).sort()).toEqual([...expectedAll].sort());
    expect(expectedAll).toHaveLength(15);
  });

  it('keeps all four Oxlint JSON presets aligned with catalog/rules.json', () => {
    const cases: Array<[string, string[]]> = [
      ['recommended.json', expectedRecommended],
      ['strict.json', expectedStrict],
      ['layout.json', expectedLayout],
      ['all.json', expectedAll],
    ];

    for (const [filename, ruleNames] of cases) {
      const preset = readJson<OxlintPreset>(resolve(PACKAGE_ROOT, 'configs', filename));
      expect(preset.jsPlugins).toEqual([
        { name: 'remand-lint', specifier: '@judexlabs/remand-lint' },
      ]);
      const expectedRules = Object.fromEntries(
        [...ruleNames].sort().map((name) => [`remand-lint/${name}`, 'error']),
      );
      const actualRules = Object.fromEntries(
        Object.entries(preset.rules).sort(([a], [b]) => a.localeCompare(b)),
      );
      expect(actualRules, filename).toEqual(expectedRules);
    }
  });

  it('keeps ESLint v9+ flat configs aligned with Oxlint presets and sharing the same plugin', () => {
    const cases = [
      { key: 'recommended', expected: expectedRecommended, config: eslintConfigs.recommended },
      { key: 'strict', expected: expectedStrict, config: eslintConfigs.strict },
      { key: 'layout', expected: expectedLayout, config: eslintConfigs.layout },
      { key: 'all', expected: expectedAll, config: eslintConfigs.all },
    ] as const;

    for (const item of cases) {
      expect(item.config.plugins['remand-lint'], item.key).toBe(plugin);
      const expectedRules = Object.fromEntries(
        [...item.expected].sort().map((name) => [`remand-lint/${name}`, 'error']),
      );
      const actualRules = Object.fromEntries(
        Object.entries(item.config.rules).sort(([a], [b]) => a.localeCompare(b)),
      );
      expect(actualRules, item.key).toEqual(expectedRules);
    }
  });

  it('never points max-exports-per-module guidance at .oxlintrc.jsonc', () => {
    const msg = formatRuleMessage('max-exports-per-module');
    expect(msg).toContain('remand.toml');
    expect(msg).not.toContain('.oxlintrc.jsonc');
  });

  it('bundles catalog data without runtime filesystem reads in src/catalog.ts', () => {
    const catalogSrc = readFileSync(resolve(PACKAGE_ROOT, 'src/catalog.ts'), 'utf8');
    expect(catalogSrc).not.toContain('readFileSync');
    expect(catalogSrc).not.toContain('statSync');
    expect(catalogSrc).toMatch(/with \{ type: ['"]json['"] \}/);
  });
});
