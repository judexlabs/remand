export type EstreeNode = Record<string, unknown> & { type: string };

function isEstreeNode(value: unknown): value is EstreeNode {
  return (
    typeof value === 'object' &&
    value !== null &&
    typeof (value as { type?: unknown }).type === 'string'
  );
}

/**
 * Unwrap transparent TypeScript, parenthesized, and optional-chain wrapper expressions.
 */
export function unwrapExpression(node: unknown): EstreeNode | null {
  let current: unknown = node;
  while (isEstreeNode(current)) {
    if (
      current.type === 'TSAsExpression' ||
      current.type === 'TSSatisfiesExpression' ||
      current.type === 'TSNonNullExpression' ||
      current.type === 'TSTypeAssertion' ||
      current.type === 'ParenthesizedExpression' ||
      current.type === 'ChainExpression'
    ) {
      current = current['expression'];
      continue;
    }
    return current;
  }
  return null;
}

/**
 * Extract a static property/identifier chain such as `vi.mock` -> `["vi", "mock"]`.
 */
export function getMemberChain(node: unknown): string[] | null {
  const target = unwrapExpression(node);
  if (!target) {
    return null;
  }
  if (target.type === 'Identifier' && typeof target['name'] === 'string') {
    return [target['name']];
  }
  if (target.type !== 'MemberExpression') {
    return null;
  }
  const objectChain = getMemberChain(target['object']);
  if (!objectChain) {
    return null;
  }
  const prop = target['property'];
  if (target['computed']) {
    const key = getStaticStringValue(prop);
    return key === null ? null : [...objectChain, key];
  }
  if (isEstreeNode(prop) && prop.type === 'Identifier' && typeof prop['name'] === 'string') {
    return [...objectChain, prop['name']];
  }
  return null;
}

/**
 * Extract the static key name from an object `Property` or `MemberExpression` property node.
 */
export function getPropertyKey(node: unknown): string | null {
  const target = isEstreeNode(node) ? node : null;
  if (!target) {
    return null;
  }
  if (target.type === 'Property') {
    if (target['computed']) {
      return getStaticStringValue(target['key']);
    }
    const key = target['key'];
    if (isEstreeNode(key) && key.type === 'Identifier' && typeof key['name'] === 'string') {
      return key['name'];
    }
    return getStaticStringValue(key);
  }
  if (target.type === 'Identifier' && typeof target['name'] === 'string') {
    return target['name'];
  }
  return getStaticStringValue(target);
}

/**
 * Find a named property inside an `ObjectExpression`.
 */
export function getObjectProperty(node: unknown, key: string): EstreeNode | null {
  const target = unwrapExpression(node);
  if (!target || target.type !== 'ObjectExpression' || !Array.isArray(target['properties'])) {
    return null;
  }
  for (const prop of target['properties']) {
    if (isEstreeNode(prop) && prop.type === 'Property' && getPropertyKey(prop) === key) {
      return prop;
    }
  }
  return null;
}

/**
 * Return the string value for a string `Literal` or expressionless `TemplateLiteral`.
 */
export function getStaticStringValue(node: unknown): string | null {
  const target = unwrapExpression(node);
  if (!target) {
    return null;
  }
  if (target.type === 'Literal' && typeof target['value'] === 'string') {
    return target['value'];
  }
  if (
    target.type === 'TemplateLiteral' &&
    Array.isArray(target['expressions']) &&
    target['expressions'].length === 0 &&
    Array.isArray(target['quasis']) &&
    target['quasis'].length === 1
  ) {
    const quasi = target['quasis'][0];
    if (isEstreeNode(quasi) && typeof quasi['value'] === 'object' && quasi['value'] !== null) {
      const cooked = (quasi['value'] as Record<string, unknown>)['cooked'];
      if (typeof cooked === 'string') {
        return cooked;
      }
    }
  }
  return null;
}
