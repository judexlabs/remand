/** Supported semantic version bump increments for automated releases. */
export type BumpKind = 'patch' | 'minor' | 'major' | 'prepatch' | 'preminor' | 'premajor';

/** Structured representation of a strict SemVer string. */
export interface ParsedSemver {
  raw: string;
  major: number;
  minor: number;
  patch: number;
  prerelease: readonly (string | number)[];
}

const SEMVER_PATTERN =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$/;

const DIGITS_ONLY_PATTERN = /^\d+$/;

const PRERELEASE_ID_PATTERN = /^[0-9A-Za-z-]+$/;

function parsePrereleaseIdentifiers(rawPrerelease: string | undefined): (string | number)[] | null {
  if (rawPrerelease === undefined) {
    return [];
  }

  const parts = rawPrerelease.split('.');
  const identifiers: (string | number)[] = [];

  for (const part of parts) {
    if (DIGITS_ONLY_PATTERN.test(part)) {
      if (part.length > 1 && part.startsWith('0')) {
        return null;
      }

      const numericValue = Number(part);

      if (!Number.isSafeInteger(numericValue)) {
        return null;
      }

      identifiers.push(numericValue);
    } else {
      identifiers.push(part);
    }
  }

  return identifiers;
}

/** Parse a strict SemVer string without throwing; returns null on invalid input. */
export function tryParseSemver(input: string): ParsedSemver | null {
  const match = SEMVER_PATTERN.exec(input);

  if (match === null) {
    return null;
  }

  const major = Number(match[1]);
  const minor = Number(match[2]);
  const patch = Number(match[3]);

  if (
    !Number.isSafeInteger(major) ||
    !Number.isSafeInteger(minor) ||
    !Number.isSafeInteger(patch)
  ) {
    return null;
  }

  const prerelease = parsePrereleaseIdentifiers(match[4]);

  if (prerelease === null) {
    return null;
  }

  return {
    raw: input,
    major,
    minor,
    patch,
    prerelease,
  };
}

function compareIdentifiers(left: string | number, right: string | number): number {
  if (left === right) {
    return 0;
  }

  const leftIsNumber = typeof left === 'number';
  const rightIsNumber = typeof right === 'number';

  if (leftIsNumber && rightIsNumber) {
    return left < right ? -1 : 1;
  }

  if (leftIsNumber) {
    return -1;
  }

  if (rightIsNumber) {
    return 1;
  }

  return left < right ? -1 : 1;
}

function comparePrerelease(
  left: readonly (string | number)[],
  right: readonly (string | number)[],
): number {
  if (left.length === 0 && right.length === 0) {
    return 0;
  }

  if (left.length === 0) {
    return 1;
  }

  if (right.length === 0) {
    return -1;
  }

  const sharedLength = Math.min(left.length, right.length);

  for (let index = 0; index < sharedLength; index += 1) {
    const leftPart = left[index];
    const rightPart = right[index];

    if (leftPart === undefined || rightPart === undefined) {
      continue;
    }

    const diff = compareIdentifiers(leftPart, rightPart);

    if (diff !== 0) {
      return diff;
    }
  }

  if (left.length === right.length) {
    return 0;
  }

  return left.length < right.length ? -1 : 1;
}

function validatePreid(preid: string): void {
  if (!PRERELEASE_ID_PATTERN.test(preid)) {
    throw new Error(`Invalid prerelease identifier: "${preid}".`);
  }

  if (DIGITS_ONLY_PATTERN.test(preid) && preid.length > 1 && preid.startsWith('0')) {
    throw new Error(`Invalid numeric prerelease identifier with leading zero: "${preid}".`);
  }
}

function formatNextPrerelease(prerelease: readonly (string | number)[], preid: string): string {
  if (String(prerelease[0]) !== preid) {
    return `${preid}.0`;
  }

  const next = [...prerelease];
  const lastIndex = next.length - 1;
  const last = next[lastIndex];

  if (typeof last === 'number') {
    next[lastIndex] = last + 1;

    return next.join('.');
  }

  next.push(0);

  return next.join('.');
}

/** Parse a strict SemVer string, throwing an error when invalid. */
export function parseSemver(input: string): ParsedSemver {
  const parsed = tryParseSemver(input);

  if (parsed === null) {
    throw new Error(`Invalid strict semver string: "${input}".`);
  }

  return parsed;
}

/** Compare two strict SemVer strings according to SemVer 2.0.0 precedence. */
export function compareSemver(left: string, right: string): number {
  const parsedLeft = parseSemver(left);
  const parsedRight = parseSemver(right);

  if (parsedLeft.major !== parsedRight.major) {
    return parsedLeft.major < parsedRight.major ? -1 : 1;
  }

  if (parsedLeft.minor !== parsedRight.minor) {
    return parsedLeft.minor < parsedRight.minor ? -1 : 1;
  }

  if (parsedLeft.patch !== parsedRight.patch) {
    return parsedLeft.patch < parsedRight.patch ? -1 : 1;
  }

  return comparePrerelease(parsedLeft.prerelease, parsedRight.prerelease);
}

/** Increment a strict SemVer string using the specified bump kind and optional prerelease ID. */
export function bumpSemver(current: string, bump: BumpKind, preid = 'rc'): string {
  const parsed = parseSemver(current);
  const hasPrerelease = parsed.prerelease.length > 0;

  validatePreid(preid);

  switch (bump) {
    case 'patch':
      return hasPrerelease
        ? `${parsed.major}.${parsed.minor}.${parsed.patch}`
        : `${parsed.major}.${parsed.minor}.${parsed.patch + 1}`;
    case 'minor':
      return hasPrerelease && parsed.patch === 0
        ? `${parsed.major}.${parsed.minor}.0`
        : `${parsed.major}.${parsed.minor + 1}.0`;
    case 'major':
      return hasPrerelease && parsed.minor === 0 && parsed.patch === 0
        ? `${parsed.major}.0.0`
        : `${parsed.major + 1}.0.0`;
    case 'prepatch':
      return hasPrerelease
        ? `${parsed.major}.${parsed.minor}.${parsed.patch}-${formatNextPrerelease(parsed.prerelease, preid)}`
        : `${parsed.major}.${parsed.minor}.${parsed.patch + 1}-${preid}.0`;
    case 'preminor':
      return hasPrerelease && parsed.patch === 0
        ? `${parsed.major}.${parsed.minor}.0-${formatNextPrerelease(parsed.prerelease, preid)}`
        : `${parsed.major}.${parsed.minor + 1}.0-${preid}.0`;
    case 'premajor':
      return hasPrerelease && parsed.minor === 0 && parsed.patch === 0
        ? `${parsed.major}.0.0-${formatNextPrerelease(parsed.prerelease, preid)}`
        : `${parsed.major + 1}.0.0-${preid}.0`;
  }
}

/** Resolve the npm dist-tag for a strict SemVer string without overwriting `latest` on prereleases. */
export function resolveNpmDistTag(version: string): string {
  const parsed = parseSemver(version);

  if (parsed.prerelease.length === 0) {
    return 'latest';
  }

  const firstIdentifier = parsed.prerelease[0];

  if (typeof firstIdentifier === 'string' && firstIdentifier.length > 0) {
    return firstIdentifier;
  }

  return 'next';
}
