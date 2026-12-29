import { describe, expect, it } from 'vite-plus/test';
import {
  ALL_DOC_SLUGS,
  getBreadcrumbs,
  getPagination,
  getSidebarGroups,
} from '../src/config/docs.ts';
import {
  ALL_CANONICAL_ROUTES,
  ALL_PRERENDER_ROUTES,
  EN_CANONICAL_ROUTES,
  STATIC_PAGE_PATHS,
  ZH_CANONICAL_ROUTES,
  isValidDocSlug,
} from '../src/config/routes.ts';
import { SITE_CONFIG } from '../src/config/site.ts';
import { getAlternateUrls, getCanonicalUrl, toDocsPath, toSitePath } from '../src/i18n/urls.ts';

describe('docs sidebar and slugs', () => {
  it('defines 4 sidebar groups with 12 unique product-local slugs', () => {
    expect(getSidebarGroups()).toHaveLength(4);
    expect(ALL_DOC_SLUGS).toHaveLength(12);
    expect(new Set(ALL_DOC_SLUGS).size).toBe(12);

    for (const slug of ALL_DOC_SLUGS) {
      expect(slug.startsWith('/')).toBe(false);
      expect(slug.startsWith('remand/')).toBe(false);
      expect(slug).not.toBe('remand');
      expect(isValidDocSlug(slug)).toBe(true);
    }

    expect(isValidDocSlug('remand/rules')).toBe(false);
    expect(isValidDocSlug('missing')).toBe(false);
  });

  it('computes dynamic rule counts in Rule Reference labels', () => {
    const rulesGroup = getSidebarGroups().find((group) => group.id === 'rules');
    expect(rulesGroup?.items.map((item) => item.label.en)).toEqual([
      'Overview',
      'Built-in Guards (16)',
      '@judexlabs/remand-lint (15)',
    ]);
  });
});

describe('routes and URL helpers', () => {
  it('produces 13 EN, 13 ZH, 26 canonical, and 27 prerender routes ending in /404', () => {
    expect(STATIC_PAGE_PATHS).toEqual(['/']);
    expect(EN_CANONICAL_ROUTES).toHaveLength(13);
    expect(ZH_CANONICAL_ROUTES).toHaveLength(13);
    expect(ALL_CANONICAL_ROUTES).toHaveLength(26);
    expect(ALL_PRERENDER_ROUTES).toHaveLength(27);
    expect(ALL_PRERENDER_ROUTES.at(-1)).toBe('/404');
  });

  it('anchors canonical and alternate URLs on https://remand.judexlabs.com', () => {
    expect(SITE_CONFIG.siteUrl).toBe('https://remand.judexlabs.com');
    expect(toDocsPath('', 'en')).toBe('/docs');
    expect(toDocsPath('rules/built-in', 'zh-cn')).toBe('/zh-cn/docs/rules/built-in');
    expect(toSitePath('/docs/mcp', 'zh-cn')).toBe('/zh-cn/docs/mcp');
    expect(getCanonicalUrl('/docs/rules/')).toBe('https://remand.judexlabs.com/docs/rules');
    expect(getAlternateUrls('/docs/cli-and-modes')).toEqual({
      en: 'https://remand.judexlabs.com/docs/cli-and-modes',
      zhHans: 'https://remand.judexlabs.com/zh-cn/docs/cli-and-modes',
      xDefault: 'https://remand.judexlabs.com/docs/cli-and-modes',
    });
  });
});

describe('getBreadcrumbs', () => {
  it('handles root overview, getting started items, Overview section index, and non-Overview first items', () => {
    expect(getBreadcrumbs('', 'en')).toEqual([{ label: 'Docs', href: null }]);
    expect(getBreadcrumbs('installation', 'en')).toEqual([
      { label: 'Docs', href: '/docs' },
      { label: 'Installation', href: null },
    ]);
    expect(getBreadcrumbs('cli-and-modes', 'en')).toEqual([
      { label: 'Docs', href: '/docs' },
      { label: 'Core Concepts', href: '/docs/cli-and-modes' },
      { label: 'CLI & Modes', href: null },
    ]);
    expect(getBreadcrumbs('rules', 'en')).toEqual([
      { label: 'Docs', href: '/docs' },
      { label: 'Rule Reference', href: null },
    ]);
    expect(getBreadcrumbs('rules/built-in', 'en')).toEqual([
      { label: 'Docs', href: '/docs' },
      { label: 'Rule Reference', href: '/docs/rules' },
      { label: 'Built-in Guards (16)', href: null },
    ]);
    expect(getBreadcrumbs('mcp', 'en')).toEqual([
      { label: 'Docs', href: '/docs' },
      { label: 'Integration & Ops', href: '/docs/mcp' },
      { label: 'MCP & Agent Plugins', href: null },
    ]);
    expect(getBreadcrumbs('unknown', 'en')).toEqual([]);
  });

  it('localizes breadcrumbs for zh-cn', () => {
    expect(getBreadcrumbs('rules', 'zh-cn')).toEqual([
      { label: '文档', href: '/zh-cn/docs' },
      { label: '规则参考', href: null },
    ]);
  });

  it('returns sequential pagination across groups', () => {
    expect(getPagination('', 'en')).toEqual({
      prev: null,
      next: { label: 'Installation', href: '/docs/installation' },
    });
    expect(getPagination('ci-and-troubleshooting', 'en')).toEqual({
      prev: { label: 'MCP & Agent Plugins', href: '/docs/mcp' },
      next: null,
    });
  });
});
