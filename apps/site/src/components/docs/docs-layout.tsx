import { ArrowUpRightIcon, SquarePenIcon } from 'lucide-react';
import type { ReactNode } from 'react';
import { DocsBreadcrumbs } from '@/components/rubric/docs/docs-breadcrumbs';
import { DocsLayout as RubricDocsLayout } from '@/components/rubric/docs/docs-layout';
import { DocsPagination } from '@/components/rubric/docs/docs-pagination';
import { DocsSidebar, type DocsSidebarGroup } from '@/components/rubric/docs/docs-sidebar';
import { getBreadcrumbs, getPagination, getSidebarGroups } from '@/config/docs';
import { SITE_CONFIG } from '@/config/site';
import { getCommonDictionary } from '@/i18n/dictionaries/common';
import { getDocsDictionary } from '@/i18n/dictionaries/docs';
import type { Locale } from '@/i18n/locales';
import { toDocsPath, toSitePath } from '@/i18n/urls';
import type { TocEntry } from '@/lib/remark-toc';

export interface DocsLayoutProps {
  readonly title: string;
  readonly description: string;
  readonly locale: Locale;
  readonly slug: string;
  readonly toc: readonly TocEntry[];
  readonly filePath?: string;
  readonly editUrl?: boolean;
  readonly children: ReactNode;
}

export function DocsLayout({
  title,
  description,
  locale,
  slug,
  toc,
  filePath,
  editUrl = true,
  children,
}: DocsLayoutProps) {
  const common = getCommonDictionary(locale);
  const dict = getDocsDictionary(locale);
  const resolvedFilePath = filePath
    ? filePath.replace(/^\.?\//, '')
    : slug === ''
      ? `src/content/docs/${locale}/index.mdx`
      : `src/content/docs/${locale}/${slug}.mdx`;
  const editHref = `${SITE_CONFIG.repoUrl}/blob/release/apps/site/${resolvedFilePath}`;
  const orgHomeHref =
    locale === 'zh-cn' ? `${SITE_CONFIG.orgHomeUrl}/zh-cn` : SITE_CONFIG.orgHomeUrl;
  const sidebarGroups: readonly DocsSidebarGroup[] = getSidebarGroups().map((group) => ({
    id: group.id,
    label: group.label[locale],
    items: group.items.map((item) => ({
      label: item.label[locale],
      href: toDocsPath(item.slug, locale),
    })),
  }));
  const crumbs = getBreadcrumbs(slug, locale);
  const { prev, next } = getPagination(slug, locale);

  return (
    <RubricDocsLayout
      title={title}
      description={description}
      toc={toc}
      mobileHeaderTitle={dict.mobileHeaderTitle}
      labels={{
        openNavigation: dict.openNavigation,
        closeNavigation: dict.closeNavigation,
        sidebarTitle: dict.sidebarLabel,
        tocTitle: dict.toc.title,
      }}
      articleMetaProps={{ 'data-pagefind-meta': 'section:Docs' }}
      sidebar={
        <DocsSidebar
          groups={sidebarGroups}
          currentHref={toDocsPath(slug, locale)}
          ariaLabel={dict.sidebarLabel}
        />
      }
      breadcrumbs={<DocsBreadcrumbs items={crumbs} ariaLabel={dict.breadcrumbsLabel} />}
      pagination={
        <DocsPagination
          prev={prev}
          next={next}
          labels={{
            nav: dict.pagination.navLabel,
            previous: dict.pagination.previous,
            next: dict.pagination.next,
          }}
        />
      }
      mobileSheetFooterSlot={
        <div className="flex flex-col gap-1">
          <a
            href={toSitePath('/', locale)}
            className="flex min-h-9 items-center justify-between rounded-md px-3 text-sm font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
          >
            <span>{dict.homeLabel}</span>
          </a>
          <a
            href={orgHomeHref}
            target="_blank"
            rel="noopener noreferrer"
            className="flex min-h-9 items-center justify-between rounded-md px-3 text-sm font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
          >
            <span>{dict.portalLabel}</span>
            <ArrowUpRightIcon className="size-3.5" aria-hidden="true" />
            <span className="sr-only"> {common.nav.externalHint}</span>
          </a>
          <a
            href={SITE_CONFIG.repoUrl}
            target="_blank"
            rel="noopener noreferrer"
            className="flex min-h-9 items-center justify-between rounded-md px-3 text-sm font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
          >
            <span>{dict.githubLabel}</span>
            <ArrowUpRightIcon className="size-3.5" aria-hidden="true" />
            <span className="sr-only"> {common.nav.externalHint}</span>
          </a>
        </div>
      }
      footerSlot={
        editUrl ? (
          <div className="mt-6 flex items-center">
            <a
              href={editHref}
              target="_blank"
              rel="noopener noreferrer"
              className="inline-flex min-h-8 items-center gap-1.5 text-[0.8125rem] text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
            >
              <SquarePenIcon className="size-3.5" aria-hidden="true" />
              <span>{dict.editOnGitHub}</span>
              <span className="sr-only"> {common.nav.externalHint}</span>
            </a>
          </div>
        ) : undefined
      }
    >
      {children}
    </RubricDocsLayout>
  );
}
