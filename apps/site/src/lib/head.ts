import { SITE_CONFIG } from '@/config/site';
import { stripLocalePrefix, type Locale } from '@/i18n/locales';
import { getAlternateUrls, getCanonicalUrl, toSitePath } from '@/i18n/urls';

export interface BuildPageHeadInput {
  readonly title: string;
  readonly description: string;
  readonly enPath: string;
  readonly locale: Locale;
  readonly noindex?: boolean;
  readonly jsonLd?: ReadonlyArray<Record<string, unknown>>;
}

const OG_IMAGE_ALT = 'Remand — Standalone agent-first lint & format gate by Judex Labs';

function serializeJsonLd(entry: Record<string, unknown>): string {
  return JSON.stringify(entry).replace(/</g, '\\u003c');
}

function buildOrganizationJsonLd(): Record<string, unknown> {
  return {
    '@context': 'https://schema.org',
    '@type': 'Organization',
    name: 'Judex Labs',
    url: SITE_CONFIG.orgHomeUrl,
    logo: `${SITE_CONFIG.siteUrl}/icon-512.png`,
    sameAs: [SITE_CONFIG.githubOrgUrl],
    contactPoint: {
      '@type': 'ContactPoint',
      email: SITE_CONFIG.emails.support,
      contactType: 'customer support',
    },
  };
}

export function buildPageHead({
  title,
  description,
  enPath,
  locale,
  noindex = false,
  jsonLd = [],
}: BuildPageHeadInput) {
  const cleanEnPath = stripLocalePrefix(enPath);
  const canonicalUrl = getCanonicalUrl(toSitePath(cleanEnPath, locale));
  const ogImageUrl = `${SITE_CONFIG.siteUrl}/og-image.png`;
  const alternates = getAlternateUrls(cleanEnPath);

  const meta = [
    { title },
    { name: 'description', content: description },
    ...(noindex ? [{ name: 'robots', content: 'noindex' }] : []),
    { property: 'og:type', content: 'website' },
    { property: 'og:site_name', content: 'Remand — Judex Labs' },
    { property: 'og:locale', content: locale === 'zh-cn' ? 'zh_CN' : 'en_US' },
    { property: 'og:title', content: title },
    { property: 'og:description', content: description },
    ...(noindex ? [] : [{ property: 'og:url', content: canonicalUrl }]),
    { property: 'og:image', content: ogImageUrl },
    { property: 'og:image:width', content: '1200' },
    { property: 'og:image:height', content: '630' },
    { property: 'og:image:alt', content: OG_IMAGE_ALT },
    { name: 'twitter:card', content: 'summary_large_image' },
    { name: 'twitter:title', content: title },
    { name: 'twitter:description', content: description },
    { name: 'twitter:image', content: ogImageUrl },
  ];

  const links = noindex
    ? []
    : [
        { rel: 'canonical', href: canonicalUrl },
        { rel: 'alternate', hrefLang: 'en', href: alternates.en },
        { rel: 'alternate', hrefLang: 'zh-Hans', href: alternates.zhHans },
        { rel: 'alternate', hrefLang: 'x-default', href: alternates.xDefault },
      ];

  const scripts = [buildOrganizationJsonLd(), ...jsonLd].map((entry) => ({
    type: 'application/ld+json',
    children: serializeJsonLd(entry),
  }));

  return { meta, links, scripts };
}
