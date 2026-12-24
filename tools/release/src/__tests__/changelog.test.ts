import { describe, expect, it } from 'vite-plus/test';
import { buildTagPattern, extractVersionNotes, injectReleaseNote } from '../changelog.ts';

describe('buildTagPattern', () => {
  it('escapes package names cleanly for scoped and unscoped targets', () => {
    const cliRegex = new RegExp(buildTagPattern('remand'));
    expect(cliRegex.test('remand@0.1.0')).toBe(true);
    expect(cliRegex.test('remand@0.2.0-rc.1')).toBe(true);
    expect(cliRegex.test('@judexlabs/remand-lint@0.1.0')).toBe(false);

    const lintRegex = new RegExp(buildTagPattern('@judexlabs/remand-lint'));
    expect(lintRegex.test('@judexlabs/remand-lint@0.1.0')).toBe(true);
    expect(lintRegex.test('remand@0.1.0')).toBe(false);
  });
});

describe('injectReleaseNote and extractVersionNotes', () => {
  it('creates a new version section when changelog is empty or missing version', () => {
    const created = injectReleaseNote('', {
      version: '0.1.0',
      nextTag: 'remand@0.1.0',
      prevTag: null,
      date: '2026-12-23',
      note: 'Initial release',
      heading: 'Notes',
    });

    expect(created).toContain('## [0.1.0] - 2026-12-23');
    expect(extractVersionNotes(created, '0.1.0')).toBe('### Notes\n\n- Initial release');
  });

  it('prepends compare-linked sections and appends into existing headings', () => {
    const initial = '# Changelog\n\n## [0.1.0] - 2026-12-22\n\n### Features\n\n- First\n';
    const prepended = injectReleaseNote(initial, {
      version: '0.1.1',
      nextTag: 'remand@0.1.1',
      prevTag: 'remand@0.1.0',
      date: '2026-12-23',
      note: 'Synced note',
      heading: 'Notes',
    });

    expect(prepended).toContain(
      '## [0.1.1](https://github.com/judexlabs/remand/compare/remand@0.1.0...remand@0.1.1) - 2026-12-23',
    );

    const appended = injectReleaseNote(prepended, {
      version: '0.1.1',
      nextTag: 'remand@0.1.1',
      prevTag: 'remand@0.1.0',
      date: '2026-12-23',
      note: 'Second note',
      heading: 'Notes',
    });

    expect(extractVersionNotes(appended, '0.1.1')).toBe(
      '### Notes\n\n- Synced note\n- Second note',
    );
    expect(() => extractVersionNotes(appended, '9.9.9')).toThrow();
  });
});
