import { SITE_CONFIG } from '@/config/site';
import type { Locale } from '@/i18n/locales';
import { getCanonicalUrl, toSitePath } from '@/i18n/urls';

export function buildRemandSoftwareApplicationJsonLd(locale: Locale): Record<string, unknown> {
  return {
    '@context': 'https://schema.org',
    '@type': 'SoftwareApplication',
    name: 'Remand',
    applicationCategory: 'DeveloperApplication',
    operatingSystem: 'macOS, Linux, Windows',
    softwareVersion: SITE_CONFIG.cliVersion,
    url: getCanonicalUrl(toSitePath('/', locale)),
    offers: {
      '@type': 'Offer',
      price: '0',
      priceCurrency: 'USD',
    },
  };
}
