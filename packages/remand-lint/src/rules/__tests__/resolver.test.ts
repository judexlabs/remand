import { mkdtempSync, mkdirSync, realpathSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vite-plus/test';
import { clearResolverCache, resolveModulePath, traceExportedHelper } from '../../lib/resolver.js';

const tempDirs: string[] = [];

function makeTempProject(): string {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), 'remand-lint-resolver-')));
  tempDirs.push(dir);
  return dir;
}

function writeProjectFile(root: string, relPath: string, content: string): string {
  const abs = join(root, relPath);
  mkdirSync(join(abs, '..'), { recursive: true });
  writeFileSync(abs, content, 'utf8');
  return abs;
}

function hasSetTimeoutCall(node: unknown): boolean {
  if (!node || typeof node !== 'object') {
    return false;
  }
  const record = node as Record<string, unknown>;
  if (
    record['type'] === 'CallExpression' &&
    record['callee'] &&
    typeof record['callee'] === 'object'
  ) {
    const callee = record['callee'] as Record<string, unknown>;
    if (callee['type'] === 'Identifier' && callee['name'] === 'setTimeout') {
      return true;
    }
  }
  for (const value of Object.values(record)) {
    if (Array.isArray(value)) {
      if (value.some((item) => hasSetTimeoutCall(item))) {
        return true;
      }
    } else if (hasSetTimeoutCall(value)) {
      return true;
    }
  }
  return false;
}

afterEach(() => {
  clearResolverCache();
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir) {
      rmSync(dir, { recursive: true, force: true });
    }
  }
});

describe('resolver', () => {
  it('resolves_relative_and_tsconfig_paths_aliases', () => {
    const root = makeTempProject();
    writeProjectFile(
      root,
      'tsconfig.json',
      JSON.stringify({
        compilerOptions: {
          baseUrl: '.',
          paths: {
            '@/*': ['./src/*'],
          },
        },
      }),
    );
    const sleepFile = writeProjectFile(
      root,
      'src/test-utils/sleep.ts',
      'export const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));\n',
    );
    const localFile = writeProjectFile(root, 'src/features/local.ts', 'export const value = 1;\n');
    const testFile = writeProjectFile(
      root,
      'src/features/demo.test.ts',
      "import { sleep } from '@/test-utils/sleep';\nexport { sleep };\n",
    );

    expect(resolveModulePath(testFile, '@/test-utils/sleep')).toBe(sleepFile);
    expect(resolveModulePath(testFile, './local')).toBe(localFile);
    expect(resolveModulePath(testFile, './local.js')).toBe(localFile);
    expect(resolveModulePath(testFile, './missing')).toBeNull();
    expect(resolveModulePath(testFile, 'node:fs')).toBeNull();
  });

  it('handles_cycles_and_depth_limit_3_without_hanging', () => {
    const root = makeTempProject();
    writeProjectFile(root, 'tsconfig.json', JSON.stringify({ compilerOptions: {} }));
    writeProjectFile(root, 'src/a.ts', 'export { delay } from "./b";\n');
    writeProjectFile(
      root,
      'src/b.ts',
      'import { delay as selfDelay } from "./a";\nexport { delay } from "./a";\nexport const alias = selfDelay;\n',
    );
    const entry = writeProjectFile(root, 'src/entry.test.ts', 'import { delay } from "./a";\n');

    expect(traceExportedHelper(entry, './a', 'delay', (ast) => hasSetTimeoutCall(ast))).toBe(false);

    writeProjectFile(root, 'src/h1.ts', 'export { sleep } from "./h2";\n');
    writeProjectFile(root, 'src/h2.ts', 'export { sleep } from "./h3";\n');
    writeProjectFile(root, 'src/h3.ts', 'export { sleep } from "./h4";\n');
    writeProjectFile(
      root,
      'src/h4.ts',
      'export function sleep(ms: number) { return new Promise((r) => setTimeout(r, ms)); }\n',
    );

    expect(traceExportedHelper(entry, './h1', 'sleep', (ast) => hasSetTimeoutCall(ast))).toBe(
      false,
    );
    expect(traceExportedHelper(entry, './h1', 'sleep', (ast) => hasSetTimeoutCall(ast), 4)).toBe(
      true,
    );

    writeProjectFile(root, 'src/s1.ts', 'export { sleep } from "./s2";\n');
    writeProjectFile(root, 'src/s2.ts', 'export { sleep } from "./s3";\n');
    writeProjectFile(
      root,
      'src/s3.ts',
      'export function sleep(ms: number) { return new Promise((r) => setTimeout(r, ms)); }\n',
    );
    expect(traceExportedHelper(entry, './s1', 'sleep', (ast) => hasSetTimeoutCall(ast), 3)).toBe(
      true,
    );
  });

  it('invalidates_cache_when_helper_file_mtime_changes', () => {
    const root = makeTempProject();
    const tsconfig = writeProjectFile(
      root,
      'tsconfig.json',
      JSON.stringify({
        compilerOptions: {
          paths: {
            '@/*': ['./src/*'],
          },
        },
      }),
    );
    const helper = writeProjectFile(
      root,
      'src/wait.ts',
      'export function wait() { return Promise.resolve(); }\n',
    );
    const altHelper = writeProjectFile(
      root,
      'alt/wait.ts',
      'export function wait(ms: number) { return new Promise((r) => setTimeout(r, ms)); }\n',
    );
    const entry = writeProjectFile(root, 'src/check.test.ts', 'import { wait } from "@/wait";\n');

    expect(resolveModulePath(entry, '@/wait')).toBe(helper);
    expect(traceExportedHelper(entry, '@/wait', 'wait', (ast) => hasSetTimeoutCall(ast))).toBe(
      false,
    );

    const t1 = new Date(Date.now() + 2000);
    writeFileSync(
      helper,
      'export function wait(ms: number) { return new Promise((r) => setTimeout(r, ms)); }\n',
      'utf8',
    );
    utimesSync(helper, t1, t1);

    expect(traceExportedHelper(entry, '@/wait', 'wait', (ast) => hasSetTimeoutCall(ast))).toBe(
      true,
    );

    const t2 = new Date(Date.now() + 4000);
    writeFileSync(helper, 'export function wait() { return Promise.resolve(); }\n', 'utf8');
    utimesSync(helper, t2, t2);

    expect(traceExportedHelper(entry, '@/wait', 'wait', (ast) => hasSetTimeoutCall(ast))).toBe(
      false,
    );

    const t3 = new Date(Date.now() + 6000);
    writeFileSync(
      tsconfig,
      JSON.stringify({
        compilerOptions: {
          paths: {
            '@/*': ['./alt/*'],
          },
        },
      }),
      'utf8',
    );
    utimesSync(tsconfig, t3, t3);

    expect(resolveModulePath(entry, '@/wait')).toBe(altHelper);
    expect(traceExportedHelper(entry, '@/wait', 'wait', (ast) => hasSetTimeoutCall(ast))).toBe(
      true,
    );
  });

  it('does_not_cache_missing_resolutions', () => {
    const root = makeTempProject();
    writeProjectFile(
      root,
      'tsconfig.json',
      JSON.stringify({ compilerOptions: { paths: { '@/*': ['./src/*'] } } }),
    );
    const entry = writeProjectFile(root, 'src/entry.test.ts', 'import { late } from "@/late";\n');

    expect(resolveModulePath(entry, '@/late')).toBeNull();
    const lateFile = writeProjectFile(root, 'src/late.ts', 'export const late = () => 1;\n');
    expect(resolveModulePath(entry, '@/late')).toBe(lateFile);
  });

  it('traces_shorter_path_in_diamond_graph_under_max_depth', () => {
    const root = makeTempProject();
    writeProjectFile(root, 'tsconfig.json', JSON.stringify({ compilerOptions: {} }));
    const entry = writeProjectFile(root, 'src/entry.test.ts', 'import { run } from "./a";\n');
    writeProjectFile(
      root,
      'src/a.ts',
      'import { viaB } from "./b";\nimport { hop } from "./c";\nexport function run() { viaB(); hop(); }\n',
    );
    writeProjectFile(root, 'src/b.ts', 'export { hop as viaB } from "./c";\n');
    writeProjectFile(root, 'src/c.ts', 'export { hop } from "./d";\n');
    writeProjectFile(
      root,
      'src/d.ts',
      'export function hop(ms = 10) { return new Promise((r) => setTimeout(r, ms)); }\n',
    );

    expect(traceExportedHelper(entry, './a', 'run', (ast) => hasSetTimeoutCall(ast), 3)).toBe(true);
  });

  it('traces_namespace_imports_and_skips_non_computed_property_names', () => {
    const root = makeTempProject();
    writeProjectFile(root, 'tsconfig.json', JSON.stringify({ compilerOptions: {} }));
    const entry = writeProjectFile(root, 'src/entry.test.ts', 'import { run } from "./wrapper";\n');
    writeProjectFile(
      root,
      'src/wrapper.ts',
      [
        'import * as u from "./u";',
        'import { decoy } from "./decoy";',
        'export type Unused = typeof decoy;',
        'export function run(obj: { decoy: number }) {',
        '  const cfg = { decoy: 1 };',
        '  void obj.decoy;',
        '  void cfg;',
        '  return u.wait(10);',
        '}',
        '',
      ].join('\n'),
    );
    writeProjectFile(
      root,
      'src/decoy.ts',
      'export function decoy() { return setTimeout(() => {}, 10); }\n',
    );
    writeProjectFile(
      root,
      'src/u.ts',
      'export function wait(ms: number) { return new Promise((r) => setTimeout(r, ms)); }\nexport function safe() { return 1; }\n',
    );
    writeProjectFile(
      root,
      'src/safe-wrapper.ts',
      [
        'import { decoy } from "./decoy";',
        'export function run(obj: { decoy: number }) {',
        '  const cfg = { decoy: 1 };',
        '  const typed: typeof decoy | undefined = undefined;',
        '  void obj.decoy;',
        '  void cfg;',
        '  return typed;',
        '}',
        '',
      ].join('\n'),
    );
    writeProjectFile(
      root,
      'src/ns-safe.ts',
      ['import * as u from "./u";', 'export function run() { return u.safe(); }', ''].join('\n'),
    );

    const exportedFnHasSetTimeout = (ast: { body: unknown[] }, name: string): boolean => {
      for (const stmt of ast.body) {
        const rec = stmt as Record<string, unknown>;
        if (rec['type'] !== 'ExportNamedDeclaration' || !rec['declaration']) continue;
        const decl = rec['declaration'] as Record<string, unknown>;
        const id = decl['id'] as Record<string, unknown> | undefined;
        if (decl['type'] === 'FunctionDeclaration' && id?.['name'] === name) {
          return hasSetTimeoutCall(decl);
        }
      }
      return false;
    };

    expect(traceExportedHelper(entry, './wrapper', 'run', exportedFnHasSetTimeout)).toBe(true);
    expect(traceExportedHelper(entry, './safe-wrapper', 'run', exportedFnHasSetTimeout)).toBe(
      false,
    );
    expect(traceExportedHelper(entry, './ns-safe', 'run', exportedFnHasSetTimeout)).toBe(false);
  });
});
