import { ChevronRightIcon } from 'lucide-react';
import type { ReactElement, ReactNode } from 'react';
import { cn } from '@/lib/utils';

type RenderBreadcrumbLink = (props: {
  readonly href: string;
  readonly className: string;
  readonly children: ReactNode;
}) => ReactElement;

export interface DocsBreadcrumbItem {
  readonly label: string;
  readonly href: string | null;
}

export interface DocsBreadcrumbsProps {
  readonly items: readonly DocsBreadcrumbItem[];
  readonly ariaLabel?: string;
  readonly renderLink?: RenderBreadcrumbLink;
  readonly className?: string;
}

const BREADCRUMB_LINK_CLASS =
  'rounded-xs transition-colors duration-[var(--duration-fast)] ease-[var(--ease-out)] hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/45 focus-visible:ring-offset-1 focus-visible:ring-offset-background';

export function DocsBreadcrumbs({
  items,
  ariaLabel = 'Breadcrumb',
  renderLink,
  className,
}: DocsBreadcrumbsProps): ReactElement | null {
  if (items.length === 0) {
    return null;
  }

  return (
    <nav
      aria-label={ariaLabel}
      data-slot="docs-breadcrumbs"
      data-pagefind-ignore
      className={cn('mb-5', className)}
    >
      <ol className="flex flex-wrap items-center gap-1.5 text-[0.8125rem] leading-snug text-muted-foreground">
        {items.map((item, index) => (
          <li
            key={item.href ?? `current-${item.label}`}
            className="inline-flex items-center gap-1.5"
          >
            {index > 0 ? (
              <ChevronRightIcon className="size-3 shrink-0 opacity-70" aria-hidden="true" />
            ) : null}
            {item.href !== null ? (
              renderLink !== undefined ? (
                renderLink({
                  href: item.href,
                  className: BREADCRUMB_LINK_CLASS,
                  children: item.label,
                })
              ) : (
                <a href={item.href} className={BREADCRUMB_LINK_CLASS}>
                  {item.label}
                </a>
              )
            ) : (
              <span aria-current="page" className="text-foreground">
                {item.label}
              </span>
            )}
          </li>
        ))}
      </ol>
    </nav>
  );
}
