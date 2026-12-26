export type Locale = 'en' | 'zh-cn';

export const LOCALES: readonly Locale[] = ['en', 'zh-cn'] as const;

const HTML_LANG_MAP = {
  en: 'en',
  'zh-cn': 'zh-CN',
} as const satisfies Record<Locale, 'en' | 'zh-CN'>;

function splitPathSuffix(rawPath: string) {
  const match = rawPath.match(/^([^?#]*)(.*)$/);
  const pathOnly = match?.[1] ?? rawPath;
  const suffix = match?.[2] ?? '';

  return { pathOnly, suffix };
}

function normalizeSlashlessPath(rawPath: string) {
  const withLeadingSlash = rawPath.startsWith('/') ? rawPath : `/${rawPath}`;
  const trimmed = withLeadingSlash.replace(/\/+$/, '');

  return trimmed === '' ? '/' : trimmed;
}

export function getHtmlLang(locale: Locale) {
  return HTML_LANG_MAP[locale];
}

export function getLocaleFromPath(pathname: string): Locale {
  const { pathOnly } = splitPathSuffix(pathname);
  const normalized = normalizeSlashlessPath(pathOnly);

  if (normalized === '/zh-cn' || normalized.startsWith('/zh-cn/')) {
    return 'zh-cn';
  }

  return 'en';
}

export function stripLocalePrefix(pathname: string) {
  const { pathOnly, suffix } = splitPathSuffix(pathname);
  let normalized = normalizeSlashlessPath(pathOnly);

  while (normalized === '/zh-cn' || normalized.startsWith('/zh-cn/')) {
    normalized = normalized === '/zh-cn' ? '/' : normalized.slice('/zh-cn'.length) || '/';
  }

  return `${normalized}${suffix}`;
}
