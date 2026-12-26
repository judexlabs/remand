import { createFileRoute } from '@tanstack/react-router';
import { RemandPage } from '@/components/pages/remand-page';
import { getRemandDictionary } from '@/i18n/dictionaries/remand';
import { buildPageHead } from '@/lib/head';
import { buildRemandSoftwareApplicationJsonLd } from '@/lib/product-jsonld';

const dict = getRemandDictionary('en');

export const Route = createFileRoute('/')({
  head: () =>
    buildPageHead({
      title: dict.metaTitle,
      description: dict.metaDescription,
      enPath: '/',
      locale: 'en',
      jsonLd: [buildRemandSoftwareApplicationJsonLd('en')],
    }),
  component: EnglishIndexRoute,
});

function EnglishIndexRoute() {
  return <RemandPage locale="en" />;
}
