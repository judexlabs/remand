import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vite-plus/test';
import { formatRuleMessage } from '../../catalog.js';
import { assertRuleBothEngines } from './harness.js';

describe('catalog and dual-engine harness', () => {
  it('formats rule messages from catalog/rules.json without hardcoding .oxlintrc.jsonc', () => {
    const msg = formatRuleMessage('no-fixed-sleep');
    expect(msg).toContain('Why:');
    expect(msg).toContain('Fix:');
    expect(msg).toContain('Do NOT:');
    expect(msg).not.toContain('.oxlintrc.jsonc');

    const custom = formatRuleMessage('max-exports-per-module', 'Too many exports (7 > 6)');
    expect(custom.startsWith('Too many exports (7 > 6)\nWhy:')).toBe(true);
    expect(custom).toContain('remand.toml');
    expect(custom).not.toContain('.oxlintrc.jsonc');

    expect(() => formatRuleMessage('does-not-exist')).toThrow(/does-not-exist/);
  });

  it('runs fixtures through both Oxlint and ESLint flat config', async () => {
    const probeRuleModule = `
      export default {
        meta: {
          type: "problem",
          docs: { description: "Probe rule for dual-engine harness verification" },
          schema: [],
        },
        create(context) {
          return {
            DebuggerStatement(node) {
              context.report({
                node,
                message: "Avoid debugger statements.\\nWhy: test\\nFix: remove\\nDo NOT: ignore",
              });
            },
          };
        },
      };
    `;

    await assertRuleBothEngines(
      'harness-probe',
      {
        valid: [{ code: 'const count: number = 1;\nexport { count };\n', filename: 'ok.ts' }],
        invalid: [
          {
            code: 'const count: number = 1;\ndebugger;\nexport { count };\n',
            filename: 'bad.ts',
            errors: [{ line: 2, messageIncludes: 'Avoid debugger statements.' }],
          },
        ],
      },
      { ruleSource: probeRuleModule },
    );
  });

  it('loads a .ts rule importing a sibling .js helper in both Oxlint and ESLint', async () => {
    const dir = mkdtempSync(join(tmpdir(), 'remand-lint-ts-rule-'));
    try {
      writeFileSync(
        join(dir, 'helper.ts'),
        'export const RULE_MSG: string = "Avoid debugger (ts helper).";\n',
        'utf8',
      );
      const rulePath = join(dir, 'ts-helper-probe.ts');
      writeFileSync(
        rulePath,
        [
          'import { RULE_MSG } from "./helper.js";',
          'export default {',
          '  meta: { type: "problem", schema: [] },',
          '  create(context: { report: (arg: { node: unknown; message: string }) => void }) {',
          '    return {',
          '      DebuggerStatement(node: unknown) {',
          '        context.report({ node, message: RULE_MSG });',
          '      },',
          '    };',
          '  },',
          '};',
          '',
        ].join('\n'),
        'utf8',
      );

      await assertRuleBothEngines(
        'ts-helper-probe',
        {
          valid: [{ code: 'export const ok: number = 1;\n', filename: 'ok.ts' }],
          invalid: [
            {
              code: 'debugger;\n',
              filename: 'bad.ts',
              errors: [{ line: 1, messageIncludes: 'Avoid debugger (ts helper).' }],
            },
          ],
        },
        { rulePath },
      );
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});
