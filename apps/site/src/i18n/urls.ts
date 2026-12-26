import { SITE_CONFIG } from '../config/site.ts';
import { stripLocalePrefix, type Locale } from './locales.ts';

function splitPathSuffix(rawPath: string) {
  const match = rawPath.match(/^([^?#]*)(.*)$/);
  const pathOnly = match?.[1] ?? rawPath;
  const suffix = match?.[2] ?? '';

  return { pathOnly, suffix };
}

export function toSitePath(path: string, locale: Locale) {
  const clean = stripLocalePrefix(path);

  if (locale === 'en') {
    return clean;
  }

  const { pathOnly, suffix } = splitPathSuffix(clean);
  const localizedPath = pathOnly === '/' ? '/zh-cn' : `/zh-cn${pathOnly}`;

  return `${localizedPath}${suffix}`;
}

export function toDocsPath(slug: string, locale: Locale) {
  const stripped = stripLocalePrefix(slug);
  let cleanSlug = stripped.replace(/^\/+|\/+$/g, '');

  if (cleanSlug === 'docs') {
    cleanSlug = '';
  } else if (cleanSlug.startsWith('docs/')) {
    cleanSlug = cleanSlug.slice('docs/'.length);
  }

  const baseDocsPath = cleanSlug === '' ? '/docs' : `/docs/${cleanSlug}`;

  return toSitePath(baseDocsPath, locale);
}

export function getCanonicalUrl(pathname: string) {
  const { pathOnly } = splitPathSuffix(pathname);
  const withLeadingSlash = pathOnly.startsWith('/') ? pathOnly : `/${pathOnly}`;
  const trimmed = withLeadingSlash.replace(/\/+$/, '');
  const normalized = trimmed === '' ? '/' : trimmed;

  return `${SITE_CONFIG.siteUrl}${normalized}`;
}

export function getAlternateUrls(path: string) {
  const enUrl = getCanonicalUrl(toSitePath(path, 'en'));
  const zhUrl = getCanonicalUrl(toSitePath(path, 'zh-cn'));

  return {
    en: enUrl,
    zhHans: zhUrl,
    xDefault: enUrl,
  } satisfies { en: string; zhHans: string; xDefault: string };
}
