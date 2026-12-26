import { DocsLayout } from '@/components/docs/docs-layout';
import { MDX_COMPONENTS } from '@/components/mdx';
import { NotFoundView } from '@/components/shell/not-found-view';
import type { Locale } from '@/i18n/locales';
import { getDocEntry, type DocModule } from '@/lib/docs-registry';

export interface DocsArticlePageProps {
  readonly locale: Locale;
  readonly slug: string;
  readonly modules?: Readonly<Record<string, DocModule>>;
}

export function DocsArticlePage({ locale, slug, modules }: DocsArticlePageProps) {
  const doc = getDocEntry(locale, slug, modules);

  if (doc === null) {
    return <NotFoundView locale={locale} />;
  }

  const Content = doc.Content;

  return (
    <DocsLayout
      title={doc.frontmatter.title}
      description={doc.frontmatter.description}
      locale={locale}
      slug={slug}
      toc={doc.toc}
      filePath={doc.filePath}
    >
      <Content components={MDX_COMPONENTS} />
    </DocsLayout>
  );
}
