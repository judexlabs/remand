import { unwrapExpression, type EstreeNode } from './ast.js';
import { getAnyStaticString, type ImportBinding } from './rule-utils.js';

const TIMERS_CALLBACK_MODULE_RE = /^(?:node:)?timers$/;
const GLOBAL_TIMER_OBJECTS = new Set(['globalThis', 'window', 'self']);
const FUNCTION_NODE_TYPES = new Set([
  'FunctionDeclaration',
  'FunctionExpression',
  'ArrowFunctionExpression',
  'ObjectMethod',
  'ClassMethod',
]);

export const SLEEP_WALK_SKIP = new Set([
  'loc',
  'range',
  'start',
  'end',
  'parent',
  'tokens',
  'comments',
  'typeAnnotation',
  'typeParameters',
  'typeArguments',
  'superTypeParameters',
  'superTypeArguments',
  'returnType',
  'implements',
]);

/**
 * Extract the statically known method name from a member-expression callee.
 */
export function getCalledMethodName(callee: unknown): string | null {
  if (!callee || typeof callee !== 'object') {
    return null;
  }
  const rec = callee as Record<string, unknown>;
  if (rec['type'] !== 'MemberExpression' && rec['type'] !== 'OptionalMemberExpression') {
    return null;
  }
  if (rec['computed']) {
    return getAnyStaticString(rec['property']);
  }
  const prop = rec['property'] as Record<string, unknown> | undefined;
  return prop?.['type'] === 'Identifier' && typeof prop['name'] === 'string' ? prop['name'] : null;
}

/**
 * Resolve a static member-expression chain across ESTree and `@babel/parser` nodes.
 */
export function getCrossAstMemberChain(node: unknown): string[] | null {
  if (!node || typeof node !== 'object') {
    return null;
  }
  const rec = node as Record<string, unknown>;
  const type = rec['type'];
  if (
    type === 'TSAsExpression' ||
    type === 'TSSatisfiesExpression' ||
    type === 'TSNonNullExpression' ||
    type === 'TSTypeAssertion' ||
    type === 'ParenthesizedExpression' ||
    type === 'ChainExpression'
  ) {
    return getCrossAstMemberChain(rec['expression']);
  }
  if (type === 'Identifier' && typeof rec['name'] === 'string') {
    return [rec['name']];
  }
  if (type !== 'MemberExpression' && type !== 'OptionalMemberExpression') {
    return null;
  }
  const base = getCrossAstMemberChain(rec['object']);
  if (!base) {
    return null;
  }
  const prop = rec['property'];
  if (rec['computed']) {
    const key = getAnyStaticString(prop);
    return key === null ? null : [...base, key];
  }
  if (prop && typeof prop === 'object') {
    const propRec = prop as Record<string, unknown>;
    if (propRec['type'] === 'Identifier' && typeof propRec['name'] === 'string') {
      return [...base, propRec['name']];
    }
  }
  return null;
}

function walkSubtreeNodes(
  value: unknown,
  visitor: (node: EstreeNode) => void,
  skipParams = false,
): void {
  if (!value || typeof value !== 'object') {
    return;
  }
  if (Array.isArray(value)) {
    for (const item of value) {
      walkSubtreeNodes(item, visitor, skipParams);
    }
    return;
  }
  const rec = value as Record<string, unknown>;
  if (typeof rec['type'] !== 'string') {
    return;
  }
  const node = rec as EstreeNode;
  const isFunctionNode = skipParams && FUNCTION_NODE_TYPES.has(node.type);
  visitor(node);
  for (const [key, child] of Object.entries(rec)) {
    if (SLEEP_WALK_SKIP.has(key) || (isFunctionNode && key === 'params')) {
      continue;
    }
    walkSubtreeNodes(child, visitor, skipParams);
  }
}

function isClearTimeoutCall(
  node: EstreeNode,
  namedImports?: ReadonlyMap<string, ImportBinding>,
  namespaceImports?: ReadonlyMap<string, string>,
): boolean {
  if (node.type !== 'CallExpression' && node.type !== 'OptionalCallExpression') {
    return false;
  }
  const chain = getCrossAstMemberChain(node['callee']);
  if (chain === null) {
    return false;
  }
  const [first, second] = chain;
  if (chain.length === 1 && first === 'clearTimeout') {
    const binding = namedImports?.get(first);
    return (
      binding === undefined ||
      (TIMERS_CALLBACK_MODULE_RE.test(binding.source) && binding.importedName === 'clearTimeout')
    );
  }
  if (
    chain.length === 2 &&
    first !== undefined &&
    GLOBAL_TIMER_OBJECTS.has(first) &&
    second === 'clearTimeout'
  ) {
    return true;
  }
  if (chain.length === 1 && first !== undefined && namedImports) {
    const binding = namedImports.get(first);
    return (
      binding !== undefined &&
      TIMERS_CALLBACK_MODULE_RE.test(binding.source) &&
      binding.importedName === 'clearTimeout'
    );
  }
  if (chain.length === 2 && first !== undefined && second === 'clearTimeout') {
    const binding = namedImports?.get(first);
    if (
      binding !== undefined &&
      TIMERS_CALLBACK_MODULE_RE.test(binding.source) &&
      binding.importedName === 'default'
    ) {
      return true;
    }
    const source = namespaceImports?.get(first);
    return source !== undefined && TIMERS_CALLBACK_MODULE_RE.test(source);
  }
  return false;
}

/**
 * Return true if the subtree invokes `clearTimeout(...)` directly, via a global, or via `node:timers`.
 */
export function containsClearTimeout(
  node: unknown,
  named?: ReadonlyMap<string, ImportBinding>,
  namespaces?: ReadonlyMap<string, string>,
): boolean {
  let found = false;
  walkSubtreeNodes(
    node,
    (current) => {
      if (!found && isClearTimeoutCall(current, named, namespaces)) {
        found = true;
      }
    },
    true,
  );
  return found;
}

/**
 * Return true for callback-style `setTimeout(cb, ms)` guards that only reject/abort/kill.
 */
export function isFailureDeadlineTimeout(callNode: EstreeNode): boolean {
  const args = Array.isArray(callNode['arguments']) ? callNode['arguments'] : [];
  const callback = unwrapExpression(args[0]);
  if (
    !callback ||
    (callback.type !== 'ArrowFunctionExpression' && callback.type !== 'FunctionExpression')
  ) {
    return false;
  }
  let hasFailure = false;
  let hasResolve = false;
  walkSubtreeNodes(callback['body'], (node) => {
    if (node.type !== 'CallExpression' && node.type !== 'OptionalCallExpression') {
      return;
    }
    const callee = unwrapExpression(node['callee']);
    if (callee?.type === 'Identifier') {
      if (callee['name'] === 'resolve') {
        hasResolve = true;
      } else if (callee['name'] === 'reject') {
        hasFailure = true;
      }
      return;
    }
    const method = getCalledMethodName(callee);
    if (method === 'abort' || method === 'kill') {
      hasFailure = true;
    }
  });
  return hasFailure && !hasResolve;
}

/**
 * Return true when a callback-style `setTimeout` resolves an enclosing `new Promise` executor.
 */
export function isPromiseSleepWrapperCall(
  callNode: EstreeNode,
  enclosingPromiseResolveNames: ReadonlySet<string>,
): boolean {
  if (enclosingPromiseResolveNames.size === 0) {
    return false;
  }
  const args = Array.isArray(callNode['arguments']) ? callNode['arguments'] : [];
  const firstArg = unwrapExpression(args[0]);
  if (!firstArg) {
    return false;
  }
  if (firstArg.type === 'Identifier' && typeof firstArg['name'] === 'string') {
    return enclosingPromiseResolveNames.has(firstArg['name']);
  }
  if (firstArg.type !== 'ArrowFunctionExpression' && firstArg.type !== 'FunctionExpression') {
    return false;
  }
  let callsResolve = false;
  walkSubtreeNodes(firstArg['body'], (node) => {
    if (callsResolve) {
      return;
    }
    if (node.type !== 'CallExpression' && node.type !== 'OptionalCallExpression') {
      return;
    }
    const callee = unwrapExpression(node['callee']);
    if (
      callee?.type === 'Identifier' &&
      typeof callee['name'] === 'string' &&
      enclosingPromiseResolveNames.has(callee['name'])
    ) {
      callsResolve = true;
    }
  });
  return callsResolve;
}
