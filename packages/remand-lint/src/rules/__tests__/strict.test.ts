import tsParser from '@typescript-eslint/parser';
import { Linter } from 'eslint';
import { describe, expect, it } from 'vite-plus/test';
import eslintPlugin from '../../plugin.js';
import { assertRuleBothEngines } from './harness.js';

describe('strict rules (dual-engine: Oxlint + ESLint)', () => {
  it('no-double-type-assertion', async () => {
    await assertRuleBothEngines('no-double-type-assertion', {
      valid: [
        {
          filename: 'src/app.ts',
          code: 'export const config = { mode: "strict" } as const;\n',
        },
        {
          filename: 'src/app.ts',
          code: 'export const items = [1, 2, 3] as const;\n',
        },
        {
          filename: 'src/app.ts',
          code: 'export function toStr(x: unknown): string {\n  return x as string;\n}\n',
        },
        {
          filename: 'src/app.ts',
          code: 'export function widen(x: string): unknown {\n  return x as unknown;\n}\n',
        },
        {
          filename: 'src/app.ts',
          code: 'export const narrowed = ({ a: 1 } as const) as { readonly a: 1 };\n',
        },
      ],
      invalid: [
        {
          filename: 'src/app.ts',
          code: 'export const bad = (x as unknown) as string;\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/app.ts',
          code: 'export const bad = x as any as number;\n',
          errors: [{ line: 1, messageIncludes: 'Fix:' }],
        },
        {
          filename: 'src/app.ts',
          code: 'export const bad = <string><unknown>x;\n',
          errors: [{ line: 1, messageIncludes: 'Do NOT:' }],
        },
        {
          filename: 'src/app.ts',
          code: 'export const bad = <number>(x as any);\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/app.test.ts',
          code: 'export const bad = x as unknown as { ok: true };\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('no-unsafe-type-escape', async () => {
    await assertRuleBothEngines('no-unsafe-type-escape', {
      valid: [
        {
          filename: 'src/app.ts',
          code: 'export function safe(x: unknown): string {\n  return typeof x === "string" ? x : "";\n}\n',
        },
        {
          filename: 'src/app.ts',
          code: '// SAFETY: validated by upstream ABI loader\nexport function abi(x: any): unknown {\n  return x;\n}\n',
        },
        {
          filename: 'src/app.ts',
          code: 'export function abi(x: any): unknown { // SAFETY: validated by upstream ABI loader\n  return x;\n}\n',
        },
        {
          filename: 'src/app.ts',
          code: '// SAFETY: map.has(key) verified before lookup\nexport const val = map.get(key)!;\n',
        },
        {
          filename: 'src/app.ts',
          code: 'export const val = map.get(key)!; // WAIVER(legacy-map): key always inserted first\n',
        },
        {
          filename: 'src/app.ts',
          code: '// WAIVER(ticket-42): temporary interop boundary\nexport const val = map.get(key)!;\n',
        },
        {
          filename: 'src/app.test.ts',
          code: 'export const loose: any = (x as any);\nexport const nn = map.get(key)!;\n',
        },
        {
          filename: 'src/__fixtures__/sample.ts',
          code: 'export const loose: any = foo!;\n',
        },
      ],
      invalid: [
        {
          filename: 'src/app.ts',
          code: 'export function loose(x: any): unknown {\n  return x;\n}\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/app.ts',
          code: 'export const casted = value as any;\n',
          errors: [{ line: 1, messageIncludes: 'Fix:' }],
        },
        {
          filename: 'src/app.ts',
          code: 'export const list: Array<any> = [];\n',
          errors: [{ line: 1, messageIncludes: 'Do NOT:' }],
        },
        {
          filename: 'src/app.ts',
          code: 'export const val = foo!;\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/app.ts',
          code: '// SAFETY:\nexport const val = foo!;\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/app.ts',
          code: '// WAIVER(ticket-42):\nexport const val = foo!;\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/app.ts',
          code: '// WAIVER(): missing reason\nexport const val = foo!;\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/app.ts',
          code: 'const a = 1; // SAFETY: applies only to a\nexport const val = foo!;\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/app.ts',
          code: 'export const bad = x as any as number;\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('contract-comments', async () => {
    await assertRuleBothEngines('contract-comments', {
      valid: [
        {
          filename: 'src/app.ts',
          code: '/** Public adder function. */\nexport function add(a: number, b: number): number {\n  return a + b;\n}\n',
        },
        {
          filename: 'src/app.ts',
          code: '/** Public widget contract. */\nexport interface Widget {\n  /** Unique widget identifier. */\n  id: string;\n}\n',
        },
        {
          filename: 'src/app.ts',
          code: '/** Public counter service. */\nexport class Counter {\n  /** Current count. */\n  value = 0;\n}\n',
        },
        {
          filename: 'src/app.ts',
          code: '/** Re-exported helper. */\nfunction helper(): number {\n  return 1;\n}\nexport { helper };\n',
        },
        {
          filename: 'src/default-export.ts',
          code: '/** Default exported handler. */\nfunction handler(): number {\n  return 1;\n}\nexport default handler;\n',
        },
        {
          filename: 'src/decorated.ts',
          code: '/** Decorated exported class. */\nexport @sealed class Service {}\n',
        },
        {
          filename: 'src/decorated-before-export.ts',
          code: '/** Decorated class exported directly. */\n@sealed\nexport class Service {}\n',
        },
        {
          filename: 'src/app.ts',
          code: [
            '#!/usr/bin/env node',
            '// SPDX-License-Identifier: MIT',
            '/// <reference types="node" />',
            '/* @license MIT */',
            '// oxlint-disable-next-line no-console',
            '// eslint-enable no-console',
            '// @ts-expect-error legacy overload',
            '// oxfmt-ignore',
            '// prettier-ignore',
            '/* v8 ignore next */',
            '/* c8 ignore next */',
            '/* istanbul ignore next */',
            '/* @__PURE__ */',
            '/* @vite-ignore */',
            '// @vitest-environment node',
            '// @vitest-environment jsdom',
            '// @jest-environment jsdom',
            '// WHY: preserves deterministic ordering across workers',
            '// INVARIANT: array length matches header count',
            '// SAFETY: index bounded by loop guard',
            '// WARNING: mutates caller buffer in place',
            '// WAIVER(jira-123): temporary compatibility shim',
            'export const ok = 1;',
            '',
          ].join('\n'),
        },
      ],
      invalid: [
        {
          filename: 'src/app.ts',
          code: '// loop through items\nexport const items = [1, 2, 3];\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/app.ts',
          code: '/* calculate total price */\nexport const total = 10;\n',
          errors: [{ line: 1, messageIncludes: 'Fix:' }],
        },
        {
          filename: 'src/app.ts',
          code: '/** Private helper docs. */\nfunction helper(): number {\n  return 1;\n}\nexport const val = helper();\n',
          errors: [{ line: 1, messageIncludes: 'Do NOT:' }],
        },
        {
          filename: 'src/app.ts',
          code: '// WHY:\nexport const ok = 1;\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/app.ts',
          code: '// WAIVER(jira-123):\nexport const ok = 1;\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/app.ts',
          code: '// WAIVER(): missing reason\nexport const ok = 1;\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/app.ts',
          code: '/* WHY: block comment is not single-line contract */\nexport const ok = 1;\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
      ],
    });

    const linter = new Linter({ configType: 'flat' });
    const messages = linter.verify(
      '// eslint-disable-next-line no-console\nexport const ok = 1;\n',
      [
        {
          files: ['**/*.ts'],
          linterOptions: { reportUnusedDisableDirectives: 'off' },
          languageOptions: { parser: tsParser, ecmaVersion: 'latest', sourceType: 'module' },
          plugins: { 'remand-lint': eslintPlugin },
          rules: { 'remand-lint/contract-comments': 'error' },
        },
      ],
      { filename: 'src/app.ts' },
    );
    expect(messages).toHaveLength(0);

    const exportAssignMessages = linter.verify(
      '/** Export assignment handler. */\nfunction handler(): number {\n  return 1;\n}\nexport = handler;\n',
      [
        {
          files: ['**/*.ts'],
          languageOptions: { parser: tsParser, ecmaVersion: 'latest', sourceType: 'module' },
          plugins: { 'remand-lint': eslintPlugin },
          rules: { 'remand-lint/contract-comments': 'error' },
        },
      ],
      { filename: 'src/cjs-export.ts' },
    );
    expect(exportAssignMessages).toHaveLength(0);
  });
});
