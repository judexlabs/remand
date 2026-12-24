import { describe, expect, it } from 'vite-plus/test';
import { findLatestPackageTag, parsePackageTag } from '../tags.ts';

describe('parsePackageTag', () => {
  it('parses scoped and unscoped package tags', () => {
    expect(parsePackageTag('remand@0.1.0')).toEqual({
      packageName: 'remand',
      version: '0.1.0',
    });
    expect(parsePackageTag('@judexlabs/remand-lint@0.2.0-rc.1')).toEqual({
      packageName: '@judexlabs/remand-lint',
      version: '0.2.0-rc.1',
    });
  });

  it('rejects malformed tags', () => {
    for (const tag of ['v0.1.0', '@0.1.0', 'remand@notsemver', 'Remand@0.1.0', 'remand@v0.1.0']) {
      expect(parsePackageTag(tag)).toBeNull();
    }
  });
});

describe('findLatestPackageTag', () => {
  it('selects the highest semver tag scoped to the requested package', () => {
    const tags = [
      'remand@0.1.0',
      'remand@0.2.0-rc.0',
      'remand@0.2.0-rc.1',
      '@judexlabs/remand-lint@1.0.0',
      'unrelated-tag',
    ];

    expect(findLatestPackageTag(tags, 'remand')).toBe('remand@0.2.0-rc.1');
    expect(findLatestPackageTag(tags, '@judexlabs/remand-lint')).toBe(
      '@judexlabs/remand-lint@1.0.0',
    );
    expect(findLatestPackageTag(tags, 'missing')).toBeNull();
  });
});
