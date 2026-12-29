import type { HeadConfig } from 'vitepress';
import { SITE_CONFIG } from '../../src/config/site.ts';
import { getLocaleFromPath, stripLocalePrefix } from '../../src/i18n/locales.ts';
import { toSitePath } from '../../src/i18n/urls.ts';

export interface TransformHeadPageData {
  readonly relativePath: string;
  readonly title: string;
  readonly description: string;
}

function normalizeRelativePath(relativePath: string): string {
  return relativePath.replace(/\\/g, '/').replace(/^\.?\//, '');
}

function relativePathToRoutePath(relativePath: string): string {
  const withoutExt = normalizeRelativePath(relativePath).replace(/\.md$/i, '');

  if (withoutExt === '' || withoutExt === 'index') {
    return '/';
  }

  const withoutIndex = withoutExt.replace(/\/index$/i, '');
  return withoutIndex === '' ? '/' : `/${withoutIndex}`;
}

function formatCanonicalUrl(siteUrl: string, pathname: string): string {
  const origin = siteUrl.replace(/\/+$/, '');
  const withLeadingSlash = pathname.startsWith('/') ? pathname : `/${pathname}`;
  const trimmed = withLeadingSlash.replace(/\/+$/, '');
  const normalized = trimmed === '' ? '/' : trimmed;

  return `${origin}${normalized}`;
}

function serializeJsonLd(entry: Record<string, unknown>): string {
  return JSON.stringify(entry).replace(/</g, '\\u003c');
}

function buildOrganizationJsonLd(origin: string): Record<string, unknown> {
  return {
    '@context': 'https://schema.org',
    '@type': 'Organization',
    name: 'Judex Labs',
    url: SITE_CONFIG.orgHomeUrl,
    logo: `${origin}/icon-512.png`,
    sameAs: [SITE_CONFIG.githubOrgUrl],
    contactPoint: {
      '@type': 'ContactPoint',
      email: SITE_CONFIG.emails.support,
      contactType: 'customer support',
    },
  };
}

export function buildTransformHead(
  pageData: TransformHeadPageData,
  siteUrl: string,
  ogImageAlt: string,
): HeadConfig[] {
  const normalizedRel = normalizeRelativePath(pageData.relativePath);
  const isNotFound = normalizedRel === '404.md';
  const origin = siteUrl.replace(/\/+$/, '');
  const routePath = relativePathToRoutePath(normalizedRel);
  const locale = getLocaleFromPath(routePath);
  const cleanEnPath = stripLocalePrefix(routePath);
  const canonicalUrl = formatCanonicalUrl(origin, toSitePath(cleanEnPath, locale));
  const enUrl = formatCanonicalUrl(origin, toSitePath(cleanEnPath, 'en'));
  const zhUrl = formatCanonicalUrl(origin, toSitePath(cleanEnPath, 'zh-cn'));
  const ogImageUrl = `${origin}/og-image.png`;

  const head: HeadConfig[] = [
    ...(isNotFound ? ([['meta', { name: 'robots', content: 'noindex' }]] as HeadConfig[]) : []),
    ['meta', { property: 'og:type', content: 'website' }],
    ['meta', { property: 'og:site_name', content: 'Remand — Judex Labs' }],
    ['meta', { property: 'og:locale', content: locale === 'zh-cn' ? 'zh_CN' : 'en_US' }],
    ['meta', { property: 'og:title', content: pageData.title }],
    ['meta', { property: 'og:description', content: pageData.description }],
    ...(isNotFound
      ? []
      : ([['meta', { property: 'og:url', content: canonicalUrl }]] as HeadConfig[])),
    ['meta', { property: 'og:image', content: ogImageUrl }],
    ['meta', { property: 'og:image:width', content: '1200' }],
    ['meta', { property: 'og:image:height', content: '630' }],
    ['meta', { property: 'og:image:alt', content: ogImageAlt }],
    ['meta', { name: 'twitter:card', content: 'summary_large_image' }],
    ['meta', { name: 'twitter:title', content: pageData.title }],
    ['meta', { name: 'twitter:description', content: pageData.description }],
    ['meta', { name: 'twitter:image', content: ogImageUrl }],
    ...(isNotFound
      ? []
      : ([
          ['link', { rel: 'canonical', href: canonicalUrl }],
          ['link', { rel: 'alternate', hreflang: 'en', href: enUrl }],
          ['link', { rel: 'alternate', hreflang: 'zh-Hans', href: zhUrl }],
          ['link', { rel: 'alternate', hreflang: 'x-default', href: enUrl }],
        ] as HeadConfig[])),
    ['script', { type: 'application/ld+json' }, serializeJsonLd(buildOrganizationJsonLd(origin))],
  ];

  return head;
}
