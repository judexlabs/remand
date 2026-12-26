import { createFileRoute, notFound } from '@tanstack/react-router';
import { DocsArticlePage } from '@/components/pages/docs-article-page';
import { getCommonDictionary } from '@/i18n/dictionaries/common';
import { loadDocEntry } from '@/lib/docs-registry';
import { buildPageHead } from '@/lib/head';

const commonDict = getCommonDictionary('en');

export const Route = createFileRoute('/docs/')({
  loader: async () => {
    const doc = await loadDocEntry('en', '');

    if (doc === null) {
      throw notFound();
    }

    return {
      title: doc.frontmatter.title,
      description: doc.frontmatter.description,
    };
  },
  head: ({ loaderData }) => {
    if (!loaderData) {
      return {
        meta: [
          { title: commonDict.notFound.metaTitle },
          { name: 'description', content: commonDict.notFound.metaDescription },
          { name: 'robots', content: 'noindex' },
        ],
        links: [],
      };
    }

    return buildPageHead({
      title: `${loaderData.title} | Remand Docs`,
      description: loaderData.description,
      enPath: '/docs',
      locale: 'en',
    });
  },
  component: EnglishDocsIndexRoute,
});

function EnglishDocsIndexRoute() {
  return <DocsArticlePage locale="en" slug="" />;
}
