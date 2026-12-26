import { createFileRoute, notFound } from '@tanstack/react-router';
import { DocsArticlePage } from '@/components/pages/docs-article-page';
import { getCommonDictionary } from '@/i18n/dictionaries/common';
import { loadDocEntry, normalizeDocSplat } from '@/lib/docs-registry';
import { buildPageHead } from '@/lib/head';

const commonDict = getCommonDictionary('zh-cn');

export const Route = createFileRoute('/zh-cn/docs/$')({
  loader: async ({ params }) => {
    const slug = normalizeDocSplat(params._splat);

    if (slug === null) {
      throw notFound();
    }

    const doc = await loadDocEntry('zh-cn', slug);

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
      title: `${loaderData.title} | Remand 文档`,
      description: loaderData.description,
      enPath: `/docs/${loaderData.slug}`,
      locale: 'zh-cn',
    });
  },
  component: ChineseDocArticleRoute,
});

function ChineseDocArticleRoute() {
  const { slug } = Route.useLoaderData();

  return <DocsArticlePage locale="zh-cn" slug={slug} />;
}
