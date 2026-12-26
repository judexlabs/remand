'use client';

import { MenuIcon, XIcon } from 'lucide-react';
import {
  useState,
  type HTMLAttributes,
  type MouseEvent,
  type ReactElement,
  type ReactNode,
} from 'react';
import { DocsToc, type DocsTocEntry } from '@/components/rubric/docs/docs-toc';
import { Button } from '@/components/ui/button';
import { ScrollArea } from '@/components/ui/scroll-area';
import { Separator } from '@/components/ui/separator';
import {
  Sheet,
  SheetClose,
  SheetContent,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from '@/components/ui/sheet';

export interface DocsLayoutLabels {
  readonly openNavigation?: string;
  readonly closeNavigation?: string;
  readonly sidebarTitle?: string;
  readonly tocTitle?: string;
}

export interface DocsLayoutProps {
  readonly title: string;
  readonly description?: string;
  readonly toc: readonly DocsTocEntry[];
  readonly sidebar: ReactNode;
  readonly breadcrumbs?: ReactNode;
  readonly pagination?: ReactNode;
  readonly mobileHeaderTitle?: string;
  readonly mobileSheetTopSlot?: ReactNode;
  readonly mobileSheetFooterSlot?: ReactNode;
  readonly articleMetaProps?: HTMLAttributes<HTMLElement> &
    Readonly<Record<`data-${string}`, string | undefined>>;
  readonly footerSlot?: ReactNode;
  readonly labels?: DocsLayoutLabels;
  readonly children: ReactNode;
}

const DEFAULT_LABELS = {
  openNavigation: 'Open navigation',
  closeNavigation: 'Close navigation',
  sidebarTitle: 'Documentation navigation',
  tocTitle: 'On this page',
} as const;

export function DocsLayout({
  title,
  description,
  toc,
  sidebar,
  breadcrumbs,
  pagination,
  mobileHeaderTitle,
  mobileSheetTopSlot,
  mobileSheetFooterSlot,
  articleMetaProps,
  footerSlot,
  labels,
  children,
}: DocsLayoutProps): ReactElement {
  const [mobileNavOpen, setMobileNavOpen] = useState(false);
  const openNavigationLabel = labels?.openNavigation ?? DEFAULT_LABELS.openNavigation;
  const closeNavigationLabel = labels?.closeNavigation ?? DEFAULT_LABELS.closeNavigation;
  const sidebarTitle = labels?.sidebarTitle ?? DEFAULT_LABELS.sidebarTitle;
  const tocTitle = labels?.tocTitle ?? DEFAULT_LABELS.tocTitle;

  const handleMobileSheetClick = (event: MouseEvent<HTMLDivElement>): void => {
    if (event.target instanceof Element && event.target.closest('a') !== null) {
      setMobileNavOpen(false);
    }
  };

  return (
    <div
      data-slot="docs-layout"
      className="mx-auto w-full max-w-[88rem] flex-1 px-4 sm:px-6 lg:grid lg:grid-cols-[240px_minmax(0,1fr)] lg:gap-10 xl:grid-cols-[240px_minmax(0,1fr)_220px] xl:gap-12"
    >
      <div
        data-pagefind-ignore
        className="flex items-center justify-between gap-2 border-b border-border py-2.5 lg:hidden"
      >
        <Sheet open={mobileNavOpen} onOpenChange={setMobileNavOpen}>
          <SheetTrigger
            render={
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-label={`${openNavigationLabel}: ${mobileHeaderTitle ?? sidebarTitle}`}
                className="gap-2"
              />
            }
          >
            <MenuIcon className="size-4" aria-hidden="true" />
            <span>{mobileHeaderTitle ?? sidebarTitle}</span>
          </SheetTrigger>
          <SheetContent
            side="left"
            showCloseButton={false}
            swipeToDismiss
            data-pagefind-ignore
            className="w-[min(86vw,19rem)] max-w-[19rem] gap-0 p-0"
          >
            <SheetHeader className="flex-row items-center justify-between gap-2 border-b border-border px-4 py-3">
              <SheetTitle className="font-mono text-[0.6875rem] font-semibold tracking-[0.08em] text-muted-foreground uppercase">
                {sidebarTitle}
              </SheetTitle>
              <SheetClose
                render={
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-sm"
                    aria-label={closeNavigationLabel}
                  />
                }
              >
                <XIcon className="size-4" aria-hidden="true" />
              </SheetClose>
            </SheetHeader>

            {mobileSheetTopSlot !== undefined ? (
              <div className="border-b border-border px-4 py-3" onClick={handleMobileSheetClick}>
                {mobileSheetTopSlot}
              </div>
            ) : null}

            <ScrollArea className="min-h-0 flex-1">
              <div className="px-4 py-5" onClick={handleMobileSheetClick}>
                {sidebar}
              </div>
            </ScrollArea>

            {mobileSheetFooterSlot !== undefined ? (
              <>
                <Separator />
                <div className="px-4 py-3" onClick={handleMobileSheetClick}>
                  {mobileSheetFooterSlot}
                </div>
              </>
            ) : null}
          </SheetContent>
        </Sheet>
      </div>

      <aside data-pagefind-ignore className="hidden lg:block">
        <div className="sticky top-14 h-[calc(100vh-3.5rem)]">
          <ScrollArea className="h-full">
            <div className="py-10 pr-3">{sidebar}</div>
          </ScrollArea>
        </div>
      </aside>

      <div className="min-w-0 py-8 sm:py-10 lg:py-12">
        <div className="mx-auto w-full max-w-[68ch]">
          {breadcrumbs}
          <DocsToc entries={toc} variant="mobile" title={tocTitle} />

          <article data-pagefind-body {...articleMetaProps}>
            <header className="mb-8 border-b border-border pb-6">
              <h1 className="text-[clamp(1.75rem,3vw,2.25rem)] leading-[1.2] font-semibold tracking-[-0.025em] text-foreground text-balance">
                {title}
              </h1>
              {description !== undefined && description.length > 0 ? (
                <p className="mt-3 text-[1.0625rem] leading-[1.65] text-muted-foreground text-pretty">
                  {description}
                </p>
              ) : null}
            </header>

            <div className="rubric-prose">{children}</div>
          </article>

          <div data-pagefind-ignore>
            {pagination}
            {footerSlot}
          </div>
        </div>
      </div>

      <aside data-pagefind-ignore className="hidden xl:block">
        <div className="sticky top-14 h-[calc(100vh-3.5rem)]">
          <ScrollArea className="h-full">
            <div className="py-12 pr-2">
              <DocsToc entries={toc} variant="desktop" title={tocTitle} />
            </div>
          </ScrollArea>
        </div>
      </aside>
    </div>
  );
}
