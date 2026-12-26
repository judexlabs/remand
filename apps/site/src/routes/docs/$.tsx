import { createFileRoute, notFound } from '@tanstack/react-router';
import { DocsArticlePage } from '@/components/pages/docs-article-page';
import { getCommonDictionary } from '@/i18n/dictionaries/common';
import { loadDocEntry, normalizeDocSplat } from '@/lib/docs-registry';
import { buildPageHead } from '@/lib/head';

const commonDict = getCommonDictionary('en');

export const Route = createFileRoute('/docs/$')({
  loader: async ({ params }) => {
    const slug = normalizeDocSplat(params._splat);

    if (slug === null) {
      throw notFound();
    }

    const doc = await loadDocEntry('en', slug);

    if (doc === null) {
      throw notFound();
    }

    return {
      slug,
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
      enPath: `/docs/${loaderData.slug}`,
      locale: 'en',
    });
  },
  component: EnglishDocArticleRoute,
});

function EnglishDocArticleRoute() {
  const { slug } = Route.useLoaderData();

  return <DocsArticlePage locale="en" slug={slug} />;
}
