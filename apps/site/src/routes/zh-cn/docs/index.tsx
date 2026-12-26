import { createFileRoute, notFound } from '@tanstack/react-router';
import { DocsArticlePage } from '@/components/pages/docs-article-page';
import { getCommonDictionary } from '@/i18n/dictionaries/common';
import { loadDocEntry } from '@/lib/docs-registry';
import { buildPageHead } from '@/lib/head';

const commonDict = getCommonDictionary('zh-cn');

export const Route = createFileRoute('/zh-cn/docs/')({
  loader: async () => {
    const doc = await loadDocEntry('zh-cn', '');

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
      title: `${loaderData.title} | Remand 文档`,
      description: loaderData.description,
      enPath: '/docs',
      locale: 'zh-cn',
    });
  },
  component: ChineseDocsIndexRoute,
});

function ChineseDocsIndexRoute() {
  return <DocsArticlePage locale="zh-cn" slug="" />;
}
