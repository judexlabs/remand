import { describe, expect, it } from 'vite-plus/test';
import { RELEASE_TARGETS, resolveReleaseTarget } from '../targets.ts';

describe('resolveReleaseTarget', () => {
  it('resolves cli and lint by key or package name', () => {
    expect(resolveReleaseTarget('cli')).toBe(RELEASE_TARGETS.cli);
    expect(resolveReleaseTarget('remand')).toBe(RELEASE_TARGETS.cli);
    expect(resolveReleaseTarget('lint')).toBe(RELEASE_TARGETS.lint);
    expect(resolveReleaseTarget('@judexlabs/remand-lint')).toBe(RELEASE_TARGETS.lint);
  });

  it('includes all 7 JSON manifest version fields for cli and rejects unknown targets', () => {
    expect(RELEASE_TARGETS.cli.jsonManifests).toHaveLength(7);
    expect(RELEASE_TARGETS.cli.isLatestGithubRelease).toBe(true);
    expect(RELEASE_TARGETS.lint.isLatestGithubRelease).toBe(false);
    expect(() => resolveReleaseTarget('unknown')).toThrow();
  });
});
