import { createHash } from 'node:crypto';

function compareCodeUnits(a: string, b: string): number {
  if (a < b) {
    return -1;
  }
  if (a > b) {
    return 1;
  }
  return 0;
}

function normalizeForCanonicalJson(value: unknown): unknown {
  if (value === undefined || value === null) {
    return null;
  }

  if (Array.isArray(value)) {
    return value.map((item) => normalizeForCanonicalJson(item));
  }

  if (typeof value === 'object') {
    const entries = Object.entries(value)
      .filter(([, propValue]) => propValue !== undefined)
      .sort(([keyA], [keyB]) => compareCodeUnits(keyA, keyB));

    const sorted: Record<string, unknown> = {};
    for (const [key, propValue] of entries) {
      Object.defineProperty(sorted, key, {
        value: normalizeForCanonicalJson(propValue),
        enumerable: true,
        configurable: true,
        writable: true,
      });
    }
    return sorted;
  }

  return value;
}

/** Serialize a value as canonical UTF-8 JSON with sorted keys, 2-space indent, and trailing newline. */
export function canonicalizeJson(value: unknown): string {
  return `${JSON.stringify(normalizeForCanonicalJson(value), null, 2)}\n`;
}

/** Compute the lowercase hex SHA-256 digest of a UTF-8 string. */
export function sha256Hex(content: string): string {
  return createHash('sha256').update(content, 'utf8').digest('hex');
}
