import { describe, expect, it } from 'vite-plus/test';
import {
  bumpSemver,
  compareSemver,
  parseSemver,
  resolveNpmDistTag,
  tryParseSemver,
} from '../semver.ts';

describe('parseSemver and tryParseSemver', () => {
  it('parses stable and prerelease semver strings', () => {
    expect(parseSemver('0.1.0')).toEqual({
      raw: '0.1.0',
      major: 0,
      minor: 1,
      patch: 0,
      prerelease: [],
    });

    expect(parseSemver('1.2.3-rc.10')).toEqual({
      raw: '1.2.3-rc.10',
      major: 1,
      minor: 2,
      patch: 3,
      prerelease: ['rc', 10],
    });

    expect(tryParseSemver('1.2.3-0.alpha.2')).toEqual({
      raw: '1.2.3-0.alpha.2',
      major: 1,
      minor: 2,
      patch: 3,
      prerelease: [0, 'alpha', 2],
    });
  });

  it('rejects invalid semver strings without throwing in tryParseSemver', () => {
    for (const invalid of ['v1.0.0', '1.0', '01.2.3', '1.2.3-01', '1.2.3-rc..1', '']) {
      expect(tryParseSemver(invalid)).toBeNull();
      expect(() => parseSemver(invalid)).toThrow();
    }
  });
});

describe('compareSemver', () => {
  it('orders stable and prerelease versions by SemVer 2.0 precedence', () => {
    expect(compareSemver('0.1.0', '0.1.0')).toBe(0);
    expect(compareSemver('0.1.0-alpha.1', '0.1.0-alpha.2')).toBe(-1);
    expect(compareSemver('0.1.0-alpha.2', '0.1.0-rc.0')).toBe(-1);
    expect(compareSemver('0.1.0-rc.9', '0.1.0')).toBe(-1);
    expect(compareSemver('0.2.0', '0.1.9')).toBe(1);
    expect(compareSemver('1.0.0', '0.9.9')).toBe(1);
  });
});

describe('bumpSemver', () => {
  it('increments stable and prerelease versions accurately', () => {
    expect(bumpSemver('0.1.0', 'patch')).toBe('0.1.1');
    expect(bumpSemver('0.1.0', 'minor')).toBe('0.2.0');
    expect(bumpSemver('0.1.0', 'major')).toBe('1.0.0');
    expect(bumpSemver('0.1.0', 'prepatch', 'rc')).toBe('0.1.1-rc.0');
    expect(bumpSemver('0.1.0', 'preminor', 'alpha')).toBe('0.2.0-alpha.0');
    expect(bumpSemver('0.2.0-rc.0', 'preminor', 'rc')).toBe('0.2.0-rc.1');
    expect(bumpSemver('0.2.0-rc.1', 'prepatch', 'beta')).toBe('0.2.0-beta.0');
    expect(bumpSemver('0.2.0-rc.1', 'minor')).toBe('0.2.0');
    expect(bumpSemver('0.2.0-rc.1', 'patch')).toBe('0.2.0');
    expect(() => bumpSemver('0.1.0', 'prepatch', 'bad_id')).toThrow();
  });
});

describe('resolveNpmDistTag', () => {
  it('maps stable to latest, string preids directly, and numeric prereleases to next', () => {
    expect(resolveNpmDistTag('0.1.0')).toBe('latest');
    expect(resolveNpmDistTag('0.2.0-rc.0')).toBe('rc');
    expect(resolveNpmDistTag('0.2.0-alpha.1')).toBe('alpha');
    expect(resolveNpmDistTag('0.2.0-beta.2')).toBe('beta');
    expect(resolveNpmDistTag('0.2.0-0.1')).toBe('next');
  });
});
