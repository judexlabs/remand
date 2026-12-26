import { ChevronLeftIcon, ChevronRightIcon } from 'lucide-react';
import type { ReactElement, ReactNode } from 'react';
import { cn } from '@/lib/utils';

type RenderPaginationLink = (props: {
  readonly href: string;
  readonly rel: 'prev' | 'next';
  readonly className: string;
  readonly children: ReactNode;
}) => ReactElement;

export interface DocsPaginationItem {
  readonly label: string;
  readonly href: string;
}

export interface DocsPaginationLabels {
  readonly nav?: string;
  readonly previous?: string;
  readonly next?: string;
}

export interface DocsPaginationProps {
  readonly prev: DocsPaginationItem | null;
  readonly next: DocsPaginationItem | null;
  readonly labels?: DocsPaginationLabels;
  readonly renderLink?: RenderPaginationLink;
  readonly className?: string;
}

const DEFAULT_LABELS = {
  nav: 'Documentation pagination',
  previous: 'Previous',
  next: 'Next',
} as const;

const PAGINATION_CARD_CLASS = [
  'group flex min-h-16 flex-col justify-center gap-1 rounded-lg border border-border bg-card px-4 py-3.5',
  'transition-[color,background-color,border-color] duration-[var(--duration-fast)] ease-[var(--ease-out)]',
  'hover:border-foreground/25 hover:bg-muted/50',
  'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/45 focus-visible:ring-offset-1 focus-visible:ring-offset-background',
].join(' ');

export function DocsPagination({
  prev,
  next,
  labels,
  renderLink,
  className,
}: DocsPaginationProps): ReactElement | null {
  if (prev === null && next === null) {
    return null;
  }

  const navLabel = labels?.nav ?? DEFAULT_LABELS.nav;
  const previousLabel = labels?.previous ?? DEFAULT_LABELS.previous;
  const nextLabel = labels?.next ?? DEFAULT_LABELS.next;

  const renderCardLink = (
    item: DocsPaginationItem,
    rel: 'prev' | 'next',
    cardClassName: string,
    content: ReactNode,
  ): ReactElement => {
    if (renderLink !== undefined) {
      return renderLink({
        href: item.href,
        rel,
        className: cardClassName,
        children: content,
      });
    }

    return (
      <a href={item.href} rel={rel} className={cardClassName}>
        {content}
      </a>
    );
  };

  return (
    <nav
      aria-label={navLabel}
      data-slot="docs-pagination"
      data-pagefind-ignore
      className={cn(
        'mt-14 grid grid-cols-1 gap-3 border-t border-border pt-8 sm:grid-cols-2',
        className,
      )}
    >
      {prev !== null
        ? renderCardLink(
            prev,
            'prev',
            PAGINATION_CARD_CLASS,
            <>
              <span className="inline-flex items-center gap-1 font-mono text-[0.6875rem] tracking-[0.06em] text-muted-foreground uppercase">
                <ChevronLeftIcon className="size-3" aria-hidden="true" />
                <span>{previousLabel}</span>
              </span>
              <span className="text-[0.9375rem] font-medium text-foreground">{prev.label}</span>
            </>,
          )
        : null}

      {next !== null
        ? renderCardLink(
            next,
            'next',
            cn(PAGINATION_CARD_CLASS, 'sm:col-start-2 sm:items-end sm:text-right'),
            <>
              <span className="inline-flex items-center gap-1 font-mono text-[0.6875rem] tracking-[0.06em] text-muted-foreground uppercase">
                <span>{nextLabel}</span>
                <ChevronRightIcon className="size-3" aria-hidden="true" />
              </span>
              <span className="text-[0.9375rem] font-medium text-foreground">{next.label}</span>
            </>,
          )
        : null}
    </nav>
  );
}
