import { createFileRoute } from '@tanstack/react-router';
import { NotFoundView } from '@/components/shell/not-found-view';
import { getCommonDictionary } from '@/i18n/dictionaries/common';
import { buildPageHead } from '@/lib/head';

const dict = getCommonDictionary('en');

export const Route = createFileRoute('/404')({
  head: () =>
    buildPageHead({
      title: dict.notFound.metaTitle,
      description: dict.notFound.metaDescription,
      enPath: '/404',
      locale: 'en',
      noindex: true,
    }),
  component: NotFoundPage,
});

function NotFoundPage() {
  return <NotFoundView locale="en" />;
}
