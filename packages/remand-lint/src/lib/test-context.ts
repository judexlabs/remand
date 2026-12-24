import { getMemberChain } from './ast.js';

const TEST_FILE_RE = /(?:^|\/)(?:__tests__|tests|test|e2e)\/|\.(?:test|spec|e2e)\.[cm]?[jt]sx?$/i;
const FIXTURE_FILE_RE = /(?:^|\/)(?:__fixtures__|fixtures)\/|\.fixture\.[cm]?[jt]sx?$/i;

const TEST_ROOT_NAMES = new Set(['test', 'it', 'describe', 'suite', 'bench']);
const TEST_MODIFIERS = new Set([
  'only',
  'skip',
  'todo',
  'each',
  'concurrent',
  'sequential',
  'fails',
  'fixme',
  'slow',
]);
const LIFECYCLE_HOOKS = new Set(['beforeAll', 'afterAll', 'beforeEach', 'afterEach']);

function normalizePath(filename: string): string {
  return filename.replaceAll('\\', '/');
}

/**
 * Return true if the filename belongs to a test, spec, or e2e module.
 */
export function isTestFile(filename: string): boolean {
  return TEST_FILE_RE.test(normalizePath(filename));
}

/**
 * Return true if the filename belongs to a test fixture directory or file.
 */
export function isFixtureFile(filename: string): boolean {
  return FIXTURE_FILE_RE.test(normalizePath(filename));
}

/**
 * Return true if the filename is either a test file or a fixture file.
 */
export function isTestOrFixtureFile(filename: string): boolean {
  const normalized = normalizePath(filename);
  return TEST_FILE_RE.test(normalized) || FIXTURE_FILE_RE.test(normalized);
}

/**
 * Return true if a CallExpression callee starts a test or suite block.
 */
export function isTestBlockCall(node: unknown): boolean {
  if (!node || typeof node !== 'object') {
    return false;
  }
  const rec = node as Record<string, unknown>;
  if (rec['type'] !== 'CallExpression') {
    return false;
  }
  const chain = getMemberChain(rec['callee']);
  if (!chain || chain.length === 0) {
    return false;
  }
  const first = chain[0];
  const second = chain[1];
  if (first !== undefined && TEST_ROOT_NAMES.has(first)) {
    return chain.length === 1 || (second !== undefined && TEST_MODIFIERS.has(second));
  }
  if ((first === 'Bun' || first === 'Deno') && second === 'test') {
    return true;
  }
  return false;
}

/**
 * Return true if a CallExpression invokes a test lifecycle hook (`beforeAll`, `afterAll`, etc.).
 */
export function isLifecycleHookCall(node: unknown): boolean {
  if (!node || typeof node !== 'object') {
    return false;
  }
  const rec = node as Record<string, unknown>;
  if (rec['type'] !== 'CallExpression') {
    return false;
  }
  const chain = getMemberChain(rec['callee']);
  return (
    chain !== null && chain.length === 1 && chain[0] !== undefined && LIFECYCLE_HOOKS.has(chain[0])
  );
}
