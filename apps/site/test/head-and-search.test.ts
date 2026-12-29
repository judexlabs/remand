import { runInNewContext } from 'node:vm';
import { describe, expect, it } from 'vite-plus/test';
import { buildTransformHead } from '../.vitepress/lib/head.ts';
import { tokenizeCjkAndLatin } from '../.vitepress/lib/search-tokenize.ts';

const SITE_URL = 'https://remand.judexlabs.com';
const OG_IMAGE_ALT = 'Remand — Standalone agent-first lint & format gate by Judex Labs';

type HeadEntry = readonly [string, Record<string, string>, string?];

function findMetaContent(
  head: readonly HeadEntry[],
  key: 'name' | 'property',
  value: string,
): string | undefined {
  const entry = head.find(([tag, attrs]) => tag === 'meta' && attrs[key] === value);
  return entry?.[1]?.['content'];
}

function findLinks(head: readonly HeadEntry[], rel: string): Array<Record<string, string>> {
  return head
    .filter(([tag, attrs]) => tag === 'link' && attrs['rel'] === rel)
    .map(([, attrs]) => attrs);
}

function findJsonLd(head: readonly HeadEntry[]): Array<Record<string, unknown>> {
  return head
    .filter(([tag, attrs]) => tag === 'script' && attrs['type'] === 'application/ld+json')
    .map(([, , content]) => JSON.parse(content ?? '{}') as Record<string, unknown>);
}

describe('tokenizeCjkAndLatin', () => {
  it('emits CJK unigrams and bigrams plus lowercased ASCII tokens', () => {
    const tokens = tokenizeCjkAndLatin('单向棘轮 RMD-RAT-001 ratchet');

    for (const expected of ['单向', '向棘', '棘轮', '单', 'rmd', 'rat', '001', 'ratchet']) {
      expect(tokens).toContain(expected);
    }
  });

  it('ignores punctuation and handles empty input', () => {
    expect(tokenizeCjkAndLatin('')).toEqual([]);
    expect(tokenizeCjkAndLatin('  — ，。（） ')).toEqual([]);
    expect(tokenizeCjkAndLatin('单')).toEqual(['单']);
  });

  it('remains self-contained after VitePress function serialization', () => {
    const input = '单向棘轮 RMD-RAT-001 ratchet';
    const deserialized = runInNewContext(`(${tokenizeCjkAndLatin.toString()})`) as (
      value: string,
    ) => string[];

    expect(deserialized(input)).toEqual(tokenizeCjkAndLatin(input));
  });
});

describe('buildTransformHead', () => {
  it('emits slashless canonical, hreflang alternates, og:image, and Organization JSON-LD for English docs page', () => {
    const head = buildTransformHead(
      {
        relativePath: 'docs/rules/built-in.md',
        title: 'Built-in Guards',
        description: 'Diff-aware Tree-sitter and governance guard reference.',
      },
      SITE_URL,
      OG_IMAGE_ALT,
    );

    expect(findMetaContent(head, 'name', 'robots')).toBeUndefined();
    expect(findMetaContent(head, 'property', 'og:locale')).toBe('en_US');
    expect(findMetaContent(head, 'property', 'og:url')).toBe(
      'https://remand.judexlabs.com/docs/rules/built-in',
    );
    expect(findMetaContent(head, 'property', 'og:image')).toBe(
      'https://remand.judexlabs.com/og-image.png',
    );
    expect(findMetaContent(head, 'property', 'og:image:alt')).toBe(OG_IMAGE_ALT);

    const canonical = findLinks(head, 'canonical');
    expect(canonical).toEqual([
      { rel: 'canonical', href: 'https://remand.judexlabs.com/docs/rules/built-in' },
    ]);

    const alternates = findLinks(head, 'alternate');
    expect(alternates).toEqual([
      {
        rel: 'alternate',
        hreflang: 'en',
        href: 'https://remand.judexlabs.com/docs/rules/built-in',
      },
      {
        rel: 'alternate',
        hreflang: 'zh-Hans',
        href: 'https://remand.judexlabs.com/zh-cn/docs/rules/built-in',
      },
      {
        rel: 'alternate',
        hreflang: 'x-default',
        href: 'https://remand.judexlabs.com/docs/rules/built-in',
      },
    ]);

    const jsonLd = findJsonLd(head);
    const org = jsonLd.find((entry) => entry['@type'] === 'Organization');
    expect(org).toMatchObject({
      '@context': 'https://schema.org',
      '@type': 'Organization',
      name: 'Judex Labs',
      url: 'https://judexlabs.com',
      logo: 'https://remand.judexlabs.com/icon-512.png',
    });
  });

  it('emits slashless zh-cn canonical, hreflang alternates, og:image, and Organization JSON-LD for zh-cn/index.md', () => {
    const head = buildTransformHead(
      {
        relativePath: 'zh-cn/index.md',
        title: 'Remand',
        description: '独立运行的 Agent 优先静态校验与格式化门禁。',
      },
      SITE_URL,
      OG_IMAGE_ALT,
    );

    expect(findMetaContent(head, 'name', 'robots')).toBeUndefined();
    expect(findMetaContent(head, 'property', 'og:locale')).toBe('zh_CN');
    expect(findMetaContent(head, 'property', 'og:url')).toBe('https://remand.judexlabs.com/zh-cn');
    expect(findMetaContent(head, 'property', 'og:image')).toBe(
      'https://remand.judexlabs.com/og-image.png',
    );

    expect(findLinks(head, 'canonical')).toEqual([
      { rel: 'canonical', href: 'https://remand.judexlabs.com/zh-cn' },
    ]);
    expect(findLinks(head, 'alternate')).toEqual([
      { rel: 'alternate', hreflang: 'en', href: 'https://remand.judexlabs.com/' },
      { rel: 'alternate', hreflang: 'zh-Hans', href: 'https://remand.judexlabs.com/zh-cn' },
      { rel: 'alternate', hreflang: 'x-default', href: 'https://remand.judexlabs.com/' },
    ]);

    const org = findJsonLd(head).find((entry) => entry['@type'] === 'Organization');
    expect(org).toBeDefined();
    expect(org?.['@type']).toBe('Organization');
  });

  it('emits noindex with zero canonical or alternate links for 404.md', () => {
    const head = buildTransformHead(
      {
        relativePath: '404.md',
        title: '404 — Page Not Found',
        description: 'The requested page could not be found.',
      },
      SITE_URL,
      OG_IMAGE_ALT,
    );

    expect(findMetaContent(head, 'name', 'robots')).toBe('noindex');
    expect(findMetaContent(head, 'property', 'og:url')).toBeUndefined();
    expect(findLinks(head, 'canonical')).toEqual([]);
    expect(findLinks(head, 'alternate')).toEqual([]);
  });
});
