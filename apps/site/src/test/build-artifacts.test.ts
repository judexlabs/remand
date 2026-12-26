import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vite-plus/test';
import { ALL_CANONICAL_ROUTES, EN_CANONICAL_ROUTES } from '@/config/routes';
import { REMAND_SITE_DATA } from '@/data/site-data';
import { getAlternateUrls, getCanonicalUrl } from '@/i18n/urls';

const SITE_ROOT = path.resolve(import.meta.dirname, '..', '..');
const DIST_DIR = path.join(SITE_ROOT, 'dist', 'client');
const EXPECTED_PER_LOCALE = EN_CANONICAL_ROUTES.length;
const EXPECTED_CANONICAL = ALL_CANONICAL_ROUTES.length;
const EXPECTED_HTML = EXPECTED_CANONICAL + 1;

const PRUNED_PAGEFIND_PATTERNS = [
  /^pagefind-ui\./,
  /^pagefind-modular-ui\./,
  /^pagefind-component-ui\./,
  /^pagefind-highlight\.js$/,
] as const;

function walkFiles(dir: string): string[] {
  if (!fs.existsSync(dir)) {
    return [];
  }

  const results: string[] = [];

  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const fullPath = path.join(dir, entry.name);

    if (entry.isDirectory()) {
      results.push(...walkFiles(fullPath));
    } else if (entry.isFile()) {
      results.push(fullPath);
    }
  }

  return results.toSorted();
}

function readDistFile(relativePath: string): string {
  return fs.readFileSync(path.join(DIST_DIR, relativePath), 'utf8');
}

function resolveHtmlTarget(pathname: string): string {
  const clean = pathname.replace(/^\/+|\/+$/g, '');

  if (clean === '') {
    return path.join(DIST_DIR, 'index.html');
  }

  if (clean === '404') {
    return path.join(DIST_DIR, '404.html');
  }

  return path.join(DIST_DIR, clean, 'index.html');
}

function getIdsFromFile(filePath: string, cache: Map<string, Set<string>>): Set<string> {
  let cached = cache.get(filePath);

  if (cached === undefined) {
    const content = fs.readFileSync(filePath, 'utf8');

    cached = new Set([...content.matchAll(/\bid="([^"]+)"/g)].map((match) => match[1] ?? ''));
    cache.set(filePath, cached);
  }

  return cached;
}

function parseSitemapUrlBlocks(xml: string) {
  return [...xml.matchAll(/<url>([\s\S]*?)<\/url>/g)].map((match) => {
    const block = match[1] ?? '';
    const loc = block.match(/<loc>([^<]+)<\/loc>/)?.[1]?.trim() ?? '';
    const alternates = new Map(
      [...block.matchAll(/<xhtml:link\b[^>]*hreflang="([^"]+)"[^>]*href="([^"]+)"[^>]*\/?>/g)].map(
        (alt) => [alt[1] ?? '', alt[2] ?? ''],
      ),
    );

    return { loc, alternates };
  });
}

function stripFencedCodeBlocks(markdown: string): string {
  const lines = markdown.replaceAll('\r\n', '\n').split('\n');
  const kept: string[] = [];
  let activeFence: { char: '`' | '~'; len: number } | null = null;

  for (const line of lines) {
    if (activeFence === null) {
      const openMatch = line.match(/^[ \t]*(`{3,}|~{3,})(.*)$/);

      if (openMatch !== null) {
        const marker = openMatch[1] ?? '';
        const info = openMatch[2] ?? '';
        const char = marker[0] as '`' | '~';

        if (!(char === '`' && info.includes('`'))) {
          activeFence = { char, len: marker.length };
          continue;
        }
      }

      kept.push(line);
      continue;
    }

    if (new RegExp(`^[ \\t]*${activeFence.char}{${activeFence.len},}[ \\t]*$`).test(line)) {
      activeFence = null;
    }
  }

  return kept.join('\n');
}

describe('built artifacts, sitemap, headers, and Pagefind', () => {
  it('emits exactly 27 HTML files (13 EN + 13 ZH-CN + flat 404.html) and required static endpoints', () => {
    expect(EXPECTED_PER_LOCALE).toBe(13);
    expect(EXPECTED_CANONICAL).toBe(26);
    expect(EXPECTED_HTML).toBe(27);
    expect(fs.existsSync(path.join(DIST_DIR, '404'))).toBe(false);

    const requiredFiles = [
      'index.html',
      'zh-cn/index.html',
      '404.html',
      'llms.txt',
      'llms-full.txt',
      'sitemap.xml',
      'robots.txt',
      '_headers',
      'pagefind/pagefind.js',
    ];

    for (const rel of requiredFiles) {
      expect(fs.existsSync(path.join(DIST_DIR, rel)), `expected dist/client/${rel}`).toBe(true);
    }

    for (const route of ALL_CANONICAL_ROUTES) {
      const target = resolveHtmlTarget(route);

      expect(fs.existsSync(target), `expected ${path.relative(SITE_ROOT, target)}`).toBe(true);
    }

    const htmlFiles = walkFiles(DIST_DIR).filter((file) => file.endsWith('.html'));

    expect(htmlFiles).toHaveLength(EXPECTED_HTML);
  });

  it('emits org security headers in _headers and remand sitemap URL in robots.txt', () => {
    const headers = readDistFile('_headers');

    expect(headers).toContain('X-Content-Type-Options: nosniff');
    expect(headers).toContain('Referrer-Policy: strict-origin-when-cross-origin');
    expect(headers).toContain('X-Frame-Options: DENY');

    const robots = readDistFile('robots.txt');

    expect(robots).toContain('Sitemap: https://remand.judexlabs.com/sitemap.xml');
    expect(robots).not.toContain('sitemap-index.xml');
  });

  it('emits 26 slashless remand.judexlabs.com sitemap.xml entries with hreflang alternates and zero /404', () => {
    const xml = readDistFile('sitemap.xml');

    expect(xml).toContain('xmlns:xhtml="http://www.w3.org/1999/xhtml"');
    const entries = parseSitemapUrlBlocks(xml);

    expect(entries).toHaveLength(EXPECTED_CANONICAL);
    const byLoc = new Map(entries.map((entry) => [entry.loc, entry.alternates]));

    for (const entry of entries) {
      expect(entry.loc).toMatch(/^https:\/\/remand\.judexlabs\.com(\/|$)/);
      expect(entry.loc).not.toContain('/404');
    }

    const trailingSlashLocs = entries
      .map((entry) => entry.loc)
      .filter((loc) => loc !== 'https://remand.judexlabs.com/' && loc.endsWith('/'));

    expect(trailingSlashLocs).toEqual([]);

    for (const route of ALL_CANONICAL_ROUTES) {
      const loc = getCanonicalUrl(route);
      const expected = getAlternateUrls(route);
      const actual = byLoc.get(loc);

      expect(actual, `missing sitemap entry ${loc}`).toBeDefined();
      expect(actual?.get('en'), `${loc} en alternate`).toBe(expected.en);
      expect(actual?.get('zh-Hans'), `${loc} zh-Hans alternate`).toBe(expected.zhHans);
      expect(actual?.get('x-default'), `${loc} x-default alternate`).toBe(expected.xDefault);
    }
  });

  it('indexes 13 en and 13 zh-cn pages in Pagefind with pagefind.js and zero pruned UI assets', () => {
    const pagefindDir = path.join(DIST_DIR, 'pagefind');

    expect(fs.existsSync(path.join(pagefindDir, 'pagefind.js'))).toBe(true);
    const entry = JSON.parse(readDistFile('pagefind/pagefind-entry.json')) as {
      languages: Record<string, { page_count: number }>;
    };

    expect(Object.keys(entry.languages).toSorted()).toEqual(['en', 'zh-cn']);
    expect(entry.languages['en']?.page_count).toBe(EXPECTED_PER_LOCALE);
    expect(entry.languages['zh-cn']?.page_count).toBe(EXPECTED_PER_LOCALE);

    const forbiddenAssets = walkFiles(pagefindDir)
      .map((file) => path.basename(file))
      .filter((name) => PRUNED_PAGEFIND_PATTERNS.some((pattern) => pattern.test(name)));

    expect(forbiddenAssets).toEqual([]);
  });

  it('localizes the docs mobile navigation header title for EN and ZH-CN', () => {
    const enDocsHtml = readDistFile('docs/index.html');
    const zhDocsHtml = readDistFile('zh-cn/docs/index.html');

    expect(enDocsHtml).toContain('aria-label="Open navigation: Remand Docs"');
    expect(zhDocsHtml).toContain('aria-label="打开导航: Remand 文档"');
    expect(zhDocsHtml).not.toContain('aria-label="打开导航: Remand Docs"');
  });
});

describe('llms.txt and llms-full.txt corpora', () => {
  it('expands all custom MDX tags and includes all 31 rule IDs, 8 MCP tools, and clean /docs/rules/ links', () => {
    const llmsIndex = readDistFile('llms.txt');
    const llmsFull = readDistFile('llms-full.txt');
    const combined = `${llmsIndex}\n${llmsFull}`;

    expect(llmsIndex).toContain('# Remand');
    expect(llmsIndex).toContain(REMAND_SITE_DATA.cliVersion);
    expect(llmsIndex).toContain(REMAND_SITE_DATA.lintVersion);
    expect(llmsIndex).toContain('https://remand.judexlabs.com/llms-full.txt');
    expect(llmsIndex).toContain('https://remand.judexlabs.com/');
    expect(llmsIndex).toContain('https://remand.judexlabs.com/docs');
    expect(llmsIndex).toContain('https://judexlabs.com/privacy');
    expect(llmsIndex).toContain('https://judexlabs.com/');
    expect(llmsIndex).toContain('https://inquest.judexlabs.com');
    expect(llmsIndex).toContain('https://docket.judexlabs.com');
    expect(llmsIndex).toContain('https://github.com/judexlabs/remand');

    const leakedTagPattern =
      /<\/?(?:Aside|ProductVersion|UpstreamCount|RuleIndexTable|Tabs|TabItem|Card|CardGrid|Steps|Badge)\b/;

    for (const [label, content] of [
      ['llms.txt', llmsIndex],
      ['llms-full.txt', llmsFull],
    ] as const) {
      const outsideFences = stripFencedCodeBlocks(content);

      expect(outsideFences, `${label} leaked custom MDX tag`).not.toMatch(leakedTagPattern);
    }

    const builtInRules = REMAND_SITE_DATA.rules.filter((rule) => rule.engine !== 'remand-lint');
    const lintRules = REMAND_SITE_DATA.rules.filter((rule) => rule.engine === 'remand-lint');

    expect(REMAND_SITE_DATA.rules).toHaveLength(31);
    expect(builtInRules).toHaveLength(16);
    expect(lintRules).toHaveLength(15);

    for (const rule of REMAND_SITE_DATA.rules) {
      expect(llmsFull, `llms-full.txt missing rule ${rule.id}`).toContain(rule.id);
    }

    expect(REMAND_SITE_DATA.mcpTools).toHaveLength(8);

    for (const tool of REMAND_SITE_DATA.mcpTools) {
      expect(llmsFull, `llms-full.txt missing MCP tool ${tool.name}`).toContain(tool.name);
    }

    expect(combined).toContain('https://remand.judexlabs.com/docs/rules/');
    expect(llmsFull).toContain('](/docs/rules/');
  });
});

describe('link scoping and internal link integrity', () => {
  it('has zero /docs/remand hrefs or links in any HTML file, llms.txt, or llms-full.txt', () => {
    const htmlFiles = walkFiles(DIST_DIR).filter((file) => file.endsWith('.html'));
    const violations: string[] = [];

    for (const file of htmlFiles) {
      const html = fs.readFileSync(file, 'utf8');
      const rel = path.relative(SITE_ROOT, file);

      for (const match of html.matchAll(/\bhref="([^"]*)"/gi)) {
        const href = match[1] ?? '';

        if (href.includes('/docs/remand')) {
          violations.push(`${rel}: forbidden href "${href}"`);
        }
      }
    }

    for (const corpus of ['llms.txt', 'llms-full.txt'] as const) {
      const text = readDistFile(corpus);

      if (text.includes('/docs/remand')) {
        violations.push(`${corpus}: contains "/docs/remand"`);
      }
    }

    expect(violations).toEqual([]);
  });

  it('resolves every internal <a href="/..."> and #fragment across all 26 canonical HTML pages', () => {
    const idCache = new Map<string, Set<string>>();
    const issues: string[] = [];

    for (const route of ALL_CANONICAL_ROUTES) {
      const file = resolveHtmlTarget(route);
      const html = fs.readFileSync(file, 'utf8');

      for (const match of html.matchAll(/<a\b[^>]*\bhref="(#[^"]*)"/gi)) {
        const rawHref = match[1] ?? '';
        const hash = decodeURIComponent(rawHref.slice(1));

        if (hash.length > 0 && !getIdsFromFile(file, idCache).has(hash)) {
          issues.push(`${route}: broken same-page anchor "${rawHref}"`);
        }
      }

      for (const match of html.matchAll(/<a\b[^>]*\bhref="(\/(?!\/)[^"]*)"/gi)) {
        const rawHref = match[1] ?? '';
        const [pathname = '', rawHash] = rawHref.split('#');
        const cleanPath = pathname.split('?')[0] ?? '';

        if (
          cleanPath.endsWith('.txt') ||
          cleanPath.endsWith('.xml') ||
          cleanPath.endsWith('.svg') ||
          cleanPath.endsWith('.png') ||
          cleanPath.startsWith('/assets/') ||
          cleanPath.startsWith('/pagefind/')
        ) {
          const assetFile = path.join(DIST_DIR, cleanPath.replace(/^\/+/, ''));

          if (!fs.existsSync(assetFile)) {
            issues.push(`${route}: missing static target "${rawHref}"`);
          }

          continue;
        }

        const targetFile = resolveHtmlTarget(cleanPath);

        if (!fs.existsSync(targetFile)) {
          issues.push(`${route}: broken internal link "${rawHref}"`);
          continue;
        }

        if (rawHash !== undefined && rawHash.length > 0) {
          const hash = decodeURIComponent(rawHash);

          if (!getIdsFromFile(targetFile, idCache).has(hash)) {
            issues.push(`${route}: broken internal anchor "${rawHref}"`);
          }
        }
      }
    }

    expect(issues).toEqual([]);
  });
});
