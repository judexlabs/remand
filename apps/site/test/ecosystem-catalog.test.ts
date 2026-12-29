import { describe, expect, it } from 'vite-plus/test';
import {
  ECOSYSTEM_CATALOG_URL,
  resolveEcosystemHref,
  resolveOrgHomeHref,
  STATIC_ECOSYSTEM_CATALOG,
  validateEcosystemCatalog,
} from '../src/lib/ecosystem/catalog.ts';
import type { EcosystemCatalog } from '../src/lib/ecosystem/types.ts';

function cloneCatalog(): EcosystemCatalog {
  return structuredClone(STATIC_ECOSYSTEM_CATALOG);
}

function replaceFirstItemHref(href: string): Record<string, unknown> {
  const catalog = cloneCatalog();
  const [first, ...rest] = catalog.items;
  if (!first) {
    throw new Error('Expected at least one item in STATIC_ECOSYSTEM_CATALOG');
  }

  return {
    ...catalog,
    items: [{ ...first, href }, ...rest],
  };
}

describe('ecosystem catalog', () => {
  it('exposes the canonical ecosystem.json URL and 7-product static catalog', () => {
    expect(ECOSYSTEM_CATALOG_URL).toBe('https://judexlabs.com/ecosystem.json');
    expect(STATIC_ECOSYSTEM_CATALOG.schemaVersion).toBe(1);
    expect(STATIC_ECOSYSTEM_CATALOG.orgHomeUrl).toBe('https://judexlabs.com');
    expect(STATIC_ECOSYSTEM_CATALOG.groups.map((group) => group.id)).toEqual([
      'pipeline',
      'foundation',
    ]);

    expect(
      STATIC_ECOSYSTEM_CATALOG.items.map((item) => ({
        id: item.id,
        group: item.group,
        stage: item.stage,
        status: item.status,
        href: item.href,
        docsHref: item.docsHref,
        supportsLocalePrefix: item.supportsLocalePrefix,
      })),
    ).toEqual([
      {
        id: 'docket',
        group: 'pipeline',
        stage: '01',
        status: 'live',
        href: 'https://docket.judexlabs.com',
        docsHref: undefined,
        supportsLocalePrefix: false,
      },
      {
        id: 'remand',
        group: 'pipeline',
        stage: '02',
        status: 'live',
        href: 'https://remand.judexlabs.com',
        docsHref: 'https://remand.judexlabs.com/docs',
        supportsLocalePrefix: true,
      },
      {
        id: 'inquest',
        group: 'pipeline',
        stage: '03',
        status: 'live',
        href: 'https://inquest.judexlabs.com',
        docsHref: 'https://inquest.judexlabs.com/docs',
        supportsLocalePrefix: true,
      },
      {
        id: 'rubric',
        group: 'foundation',
        stage: undefined,
        status: 'live',
        href: 'https://rubric.judexlabs.com',
        docsHref: undefined,
        supportsLocalePrefix: false,
      },
      {
        id: 'miter',
        group: 'foundation',
        stage: undefined,
        status: 'dev',
        href: 'https://github.com/judexlabs/miter',
        docsHref: undefined,
        supportsLocalePrefix: false,
      },
      {
        id: 'assize',
        group: 'foundation',
        stage: undefined,
        status: 'dev',
        href: 'https://github.com/judexlabs/assize',
        docsHref: undefined,
        supportsLocalePrefix: false,
      },
      {
        id: 'rostra',
        group: 'foundation',
        stage: undefined,
        status: 'live',
        href: 'https://rostra.judexlabs.com',
        docsHref: 'https://rostra.judexlabs.com/docs',
        supportsLocalePrefix: true,
      },
    ]);

    expect(validateEcosystemCatalog(STATIC_ECOSYSTEM_CATALOG)).toEqual(STATIC_ECOSYSTEM_CATALOG);
  });

  it('rejects null, wrong schemaVersion, and untrusted or spoofed URLs', () => {
    expect(validateEcosystemCatalog(null)).toBeNull();
    expect(validateEcosystemCatalog(undefined)).toBeNull();
    expect(validateEcosystemCatalog('not-an-object')).toBeNull();
    expect(validateEcosystemCatalog([])).toBeNull();

    expect(validateEcosystemCatalog({ ...cloneCatalog(), schemaVersion: 2 })).toBeNull();
    expect(validateEcosystemCatalog({ ...cloneCatalog(), schemaVersion: '1' })).toBeNull();

    const rejectedUrls = [
      'javascript:alert(1)',
      'data:text/html,<script>alert(1)</script>',
      'https://evil.example/inquest',
      'http://judexlabs.com/inquest',
      'https://judexlabs.com.evil.test/',
      'https://.judexlabs.com/inquest',
      'https://user:pass@judexlabs.com/inquest',
      'https://judexlabs.com:8443/inquest',
      'https://github.com/other-org/miter',
      'https://github.com/judexlabs-evil/miter',
      'https://github.com/judexlabs/../other-org/miter',
      ' https://judexlabs.com/inquest',
    ];

    for (const badUrl of rejectedUrls) {
      expect(validateEcosystemCatalog(replaceFirstItemHref(badUrl))).toBeNull();
      expect(validateEcosystemCatalog({ ...cloneCatalog(), orgHomeUrl: badUrl })).toBeNull();
    }

    const base = cloneCatalog();
    const first = base.items[0];
    if (!first) {
      throw new Error('Expected first item');
    }

    expect(
      validateEcosystemCatalog({
        ...base,
        items: [{ ...first, docsHref: 'https://evil.example/docs' }, ...base.items.slice(1)],
      }),
    ).toBeNull();

    expect(
      validateEcosystemCatalog({
        ...base,
        items: [
          { ...first, repoUrl: 'https://github.com/other-org/docket' },
          ...base.items.slice(1),
        ],
      }),
    ).toBeNull();
  });

  it('rejects malformed groups, duplicate IDs, and invalid item fields', () => {
    const base = cloneCatalog();
    const first = base.items[0];
    if (!first) {
      throw new Error('Expected first item');
    }

    expect(validateEcosystemCatalog({ ...base, groups: [] })).toBeNull();
    expect(validateEcosystemCatalog({ ...base, items: [] })).toBeNull();
    expect(
      validateEcosystemCatalog({
        ...base,
        items: [{ ...first, status: 'beta' }, ...base.items.slice(1)],
      }),
    ).toBeNull();
    expect(
      validateEcosystemCatalog({
        ...base,
        items: [{ ...first, id: 'remand' }, ...base.items.slice(1)],
      }),
    ).toBeNull();
    expect(
      validateEcosystemCatalog({
        ...base,
        groups: [base.groups[0]],
      }),
    ).toBeNull();
    expect(
      validateEcosystemCatalog({
        ...base,
        items: [{ ...first, subtitle: { en: '', 'zh-cn': '案卷' } }, ...base.items.slice(1)],
      }),
    ).toBeNull();
  });

  it('accepts valid custom catalogs including github.com/judexlabs and optional orgHomeUrl', () => {
    const withoutOrgHome: Record<string, unknown> = {
      schemaVersion: 1,
      groups: STATIC_ECOSYSTEM_CATALOG.groups,
      items: [
        {
          id: 'org',
          group: 'foundation',
          name: 'Judex Labs',
          subtitle: { en: 'Org', 'zh-cn': '组织' },
          status: 'live',
          href: 'https://github.com/judexlabs',
          supportsLocalePrefix: false,
        },
      ],
    };

    const validated = validateEcosystemCatalog(withoutOrgHome);
    expect(validated).not.toBeNull();
    expect(validated?.orgHomeUrl).toBe('https://judexlabs.com');
  });

  it('resolves /zh-cn locale prefix only for products with supportsLocalePrefix and orgHomeUrl', () => {
    const byId = new Map(STATIC_ECOSYSTEM_CATALOG.items.map((item) => [item.id, item]));
    const docket = byId.get('docket');
    const remand = byId.get('remand');
    const inquest = byId.get('inquest');
    const rubric = byId.get('rubric');
    const miter = byId.get('miter');
    const assize = byId.get('assize');
    const rostra = byId.get('rostra');

    expect(docket && resolveEcosystemHref(docket, 'en')).toBe('https://docket.judexlabs.com');
    expect(docket && resolveEcosystemHref(docket, 'zh-cn')).toBe('https://docket.judexlabs.com');

    expect(remand && resolveEcosystemHref(remand, 'en')).toBe('https://remand.judexlabs.com');
    expect(remand && resolveEcosystemHref(remand, 'zh-cn')).toBe(
      'https://remand.judexlabs.com/zh-cn',
    );

    expect(inquest && resolveEcosystemHref(inquest, 'en')).toBe('https://inquest.judexlabs.com');
    expect(inquest && resolveEcosystemHref(inquest, 'zh-cn')).toBe(
      'https://inquest.judexlabs.com/zh-cn',
    );

    expect(rubric && resolveEcosystemHref(rubric, 'en')).toBe('https://rubric.judexlabs.com');
    expect(rubric && resolveEcosystemHref(rubric, 'zh-cn')).toBe('https://rubric.judexlabs.com');

    expect(miter && resolveEcosystemHref(miter, 'en')).toBe('https://github.com/judexlabs/miter');
    expect(miter && resolveEcosystemHref(miter, 'zh-cn')).toBe(
      'https://github.com/judexlabs/miter',
    );

    expect(assize && resolveEcosystemHref(assize, 'en')).toBe(
      'https://github.com/judexlabs/assize',
    );
    expect(assize && resolveEcosystemHref(assize, 'zh-cn')).toBe(
      'https://github.com/judexlabs/assize',
    );

    expect(rostra && resolveEcosystemHref(rostra, 'en')).toBe('https://rostra.judexlabs.com');
    expect(rostra && resolveEcosystemHref(rostra, 'zh-cn')).toBe(
      'https://rostra.judexlabs.com/zh-cn',
    );

    expect(resolveOrgHomeHref(STATIC_ECOSYSTEM_CATALOG, 'en')).toBe('https://judexlabs.com');
    expect(resolveOrgHomeHref(STATIC_ECOSYSTEM_CATALOG, 'zh-cn')).toBe(
      'https://judexlabs.com/zh-cn',
    );
  });
});
