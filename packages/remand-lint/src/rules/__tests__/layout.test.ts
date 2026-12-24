import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import tsParser from '@typescript-eslint/parser';
import { Linter } from 'eslint';
import { describe, expect, it } from 'vite-plus/test';
import eslintPlugin from '../../plugin.js';
import { assertRuleBothEngines } from './harness.js';

describe('layout rules (dual-engine: Oxlint + ESLint)', () => {
  it('max-exports-per-module', async () => {
    await assertRuleBothEngines('max-exports-per-module', {
      valid: [
        {
          filename: 'src/six.ts',
          code: 'export const a = 1, b = 2, c = 3, d = 4, e = 5, f = 6;\n',
        },
        {
          filename: 'src/custom.ts',
          options: [{ max: 7 }],
          code: 'export const a = 1, b = 2, c = 3, d = 4, e = 5, f = 6, g = 7;\n',
        },
        {
          filename: 'src/overloads.ts',
          code: [
            'export function parse(x: string): string;',
            'export function parse(x: number): number;',
            'export function parse(x: string | number): string | number { return x; }',
            'export const a = 1, b = 2, c = 3, d = 4, e = 5;',
            '',
          ].join('\n'),
        },
      ],
      invalid: [
        {
          filename: 'src/seven.ts',
          code: 'export const a = 1, b = 2, c = 3, d = 4, e = 5, f = 6, g = 7;\n',
          errors: [{ line: 1, messageIncludes: 'remand.toml' }],
        },
        {
          filename: 'src/custom.ts',
          options: [{ max: 3 }],
          code: 'export const a = 1;\nexport const b = 2;\nexport const c = 3;\nexport const d = 4;\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/reexport.ts',
          code: 'export { a, b, c, d, e, f, g } from "./items";\n',
          errors: [{ line: 1, messageIncludes: 'remand.toml' }],
        },
        {
          filename: 'src/default-plus-six.ts',
          code: 'export default 0;\nexport const a = 1, b = 2, c = 3, d = 4, e = 5, f = 6;\n',
          errors: [{ line: 1, messageIncludes: 'Fix:' }],
        },
        {
          filename: 'src/destructured.ts',
          code: 'const obj = { a: 1, b: 2, c: 3, d: 4, e: 5, f: 6, g: 7 };\nexport const { a, b, c, d, e, f, g } = obj;\n',
          errors: [{ line: 1, messageIncludes: 'Do NOT:' }],
        },
      ],
    });
  });

  it('package-exports', async () => {
    await assertRuleBothEngines('package-exports', {
      valid: [
        {
          filename: 'src/index.ts',
          files: {
            'package.json': JSON.stringify({
              name: 'clean-pkg',
              exports: {
                '.': {
                  types: './dist/index.d.ts',
                  import: './dist/index.js',
                },
                './eslint': './dist/eslint.js',
              },
            }),
          },
          code: 'export const ok = 1;\n',
        },
        {
          filename: 'src/index.ts',
          files: {
            'package.json': JSON.stringify({
              name: 'exclusion-pkg',
              exports: {
                '.': './dist/index.js',
                './internal/*': null,
              },
            }),
          },
          code: 'export const ok = 1;\n',
        },
        {
          filename: 'src/index.ts',
          files: {
            'package.json': JSON.stringify({
              name: 'assets-pkg',
              exports: {
                '.': './dist/index.js',
                './styles/*': './dist/styles/*.css',
              },
            }),
          },
          code: 'export const ok = 1;\n',
        },
        {
          filename: 'src/index.ts',
          files: {
            'package.json': JSON.stringify({
              name: 'explicit-src-pkg',
              exports: {
                '.': './src/index.ts',
              },
            }),
          },
          code: 'export const ok = 1;\n',
        },
        {
          filename: 'orphan/index.ts',
          code: 'export const ok = 1;\n',
        },
      ],
      invalid: [
        {
          filename: 'src/index.ts',
          files: {
            'package.json': JSON.stringify({
              name: 'wild-pkg',
              exports: {
                './*': './src/*.ts',
              },
            }),
          },
          code: 'export const ok = 1;\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/index.ts',
          files: {
            'package.json': JSON.stringify({
              name: 'cond-wild-pkg',
              exports: {
                './*': {
                  types: './src/*.d.ts',
                  import: './src/*.ts',
                },
              },
            }),
          },
          code: 'export const ok = 1;\n',
          errors: [{ line: 1, messageIncludes: 'Fix:' }],
        },
        {
          filename: 'src/index.ts',
          files: {
            'package.json': JSON.stringify({
              name: 'nested-wild-pkg',
              exports: {
                './features/*': './src/features/*.js',
              },
            }),
          },
          code: 'export const ok = 1;\n',
          errors: [{ line: 1, messageIncludes: 'Do NOT:' }],
        },
        {
          filename: 'src/index.ts',
          files: {
            'package.json': JSON.stringify({
              name: 'raw-ts-wild-pkg',
              exports: {
                './*': './lib/*.ts',
              },
            }),
          },
          code: 'export const ok = 1;\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/index.ts',
          files: {
            'package.json': JSON.stringify({
              name: 'array-wild-pkg',
              exports: {
                './*': ['./src/*.ts'],
              },
            }),
          },
          code: 'export const ok = 1;\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/index.ts',
          files: {
            'package.json': JSON.stringify({
              name: 'bare-wild-pkg',
              exports: {
                '*': './src/*',
              },
            }),
          },
          code: 'export const ok = 1;\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('package-exports reports deterministically on repeated in-process runs', () => {
    const tempRoot = realpathSync(mkdtempSync(join(tmpdir(), 'remand-pkg-repeat-')));
    try {
      mkdirSync(join(tempRoot, 'src'), { recursive: true });
      writeFileSync(
        join(tempRoot, 'package.json'),
        JSON.stringify({ name: 'repeat-pkg', exports: { './*': './src/*.ts' } }),
        'utf8',
      );
      const fileA = join(tempRoot, 'src', 'index.ts');
      const fileB = join(tempRoot, 'src', 'helper.ts');
      writeFileSync(fileA, 'export const a = 1;\n', 'utf8');
      writeFileSync(fileB, 'export const b = 2;\n', 'utf8');

      const linter = new Linter({ configType: 'flat', cwd: tempRoot });
      const config = [
        {
          files: ['**/*.ts'],
          languageOptions: {
            parser: tsParser,
            ecmaVersion: 'latest' as const,
            sourceType: 'module' as const,
          },
          plugins: { 'remand-lint': eslintPlugin },
          rules: { 'remand-lint/package-exports': 'error' as const },
        },
      ];

      const first = linter.verify('export const a = 1;\n', config, { filename: fileA });
      const second = linter.verify('export const a = 1;\n', config, { filename: fileA });
      const third = linter.verify('export const b = 2;\n', config, { filename: fileB });

      expect(first).toHaveLength(1);
      expect(second).toHaveLength(1);
      expect(third).toHaveLength(1);
    } finally {
      rmSync(tempRoot, { recursive: true, force: true });
    }
  });
});
