import { ALL_CANONICAL_ROUTES } from '../../src/config/routes.ts';
import { getAlternateUrls, getCanonicalUrl } from '../../src/i18n/urls.ts';

function escapeXml(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&apos;');
}

export function buildSitemapXml(): string {
  const urlEntries = ALL_CANONICAL_ROUTES.map((route) => {
    const loc = escapeXml(getCanonicalUrl(route));
    const alternates = getAlternateUrls(route);

    return [
      '  <url>',
      `    <loc>${loc}</loc>`,
      `    <xhtml:link rel="alternate" hreflang="en" href="${escapeXml(alternates.en)}" />`,
      `    <xhtml:link rel="alternate" hreflang="zh-Hans" href="${escapeXml(alternates.zhHans)}" />`,
      `    <xhtml:link rel="alternate" hreflang="x-default" href="${escapeXml(alternates.xDefault)}" />`,
      '  </url>',
    ].join('\n');
  });

  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">',
    ...urlEntries,
    '</urlset>',
    '',
  ].join('\n');
}
