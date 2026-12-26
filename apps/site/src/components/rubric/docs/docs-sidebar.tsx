'use client';

import { motion } from 'motion/react';
import { useId, type ReactElement, type ReactNode } from 'react';
import { RUBRIC_MOTION, useRubricTransition } from '@/lib/motion';
import { cn } from '@/lib/utils';

type RenderSidebarLink = (props: {
  readonly href: string;
  readonly className: string;
  readonly children: ReactNode;
  readonly 'aria-current'?: 'page';
  readonly onClick?: () => void;
}) => ReactElement;

export interface DocsSidebarItem {
  readonly label: string;
  readonly href: string;
}

export interface DocsSidebarGroup {
  readonly id: string;
  readonly label: string;
  readonly items: readonly DocsSidebarItem[];
}

export interface DocsSidebarProps {
  readonly groups: readonly DocsSidebarGroup[];
  readonly currentHref: string;
  readonly ariaLabel?: string;
  readonly onNavigate?: () => void;
  readonly renderLink?: RenderSidebarLink;
  readonly className?: string;
}

function normalizeRouteHref(href: string): string {
  const trimmed = href.replace(/\/+$/, '');
  return trimmed === '' ? '/' : trimmed;
}

const SIDEBAR_LINK_BASE_CLASS = [
  'flex min-h-8.5 items-center rounded-r-md py-1.5 pr-2.5 pl-3 text-[0.875rem] leading-snug',
  'transition-[color,background-color] duration-[var(--duration-fast)] ease-[var(--ease-out)]',
  'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/45 focus-visible:ring-inset',
].join(' ');

export function DocsSidebar({
  groups,
  currentHref,
  ariaLabel = 'Documentation navigation',
  onNavigate,
  renderLink,
  className,
}: DocsSidebarProps): ReactElement {
  const railLayoutId = useId();
  const railTransition = useRubricTransition(RUBRIC_MOTION.snappy);
  const normalizedCurrent = normalizeRouteHref(currentHref);

  return (
    <nav
      aria-label={ariaLabel}
      data-slot="docs-sidebar"
      data-pagefind-ignore
      className={cn('flex flex-col gap-7', className)}
    >
      {groups.map((group) => (
        <div key={group.id}>
          <p className="mb-2 px-3 font-mono text-[0.6875rem] font-semibold tracking-[0.08em] text-muted-foreground uppercase">
            {group.label}
          </p>
          <ul className="flex flex-col">
            {group.items.map((item) => {
              const active = normalizeRouteHref(item.href) === normalizedCurrent;
              const linkClassName = cn(
                SIDEBAR_LINK_BASE_CLASS,
                active
                  ? 'bg-muted font-medium text-foreground'
                  : 'text-muted-foreground hover:bg-muted/50 hover:text-foreground',
              );

              return (
                <li key={item.href} className="relative border-l border-border">
                  {active ? (
                    <motion.span
                      layoutId={railLayoutId}
                      transition={railTransition}
                      aria-hidden="true"
                      data-slot="docs-sidebar-active-rail"
                      className="pointer-events-none absolute inset-y-0 -left-px w-0.5 rounded-full bg-foreground"
                    />
                  ) : null}
                  {renderLink !== undefined ? (
                    renderLink({
                      href: item.href,
                      className: linkClassName,
                      children: item.label,
                      'aria-current': active ? 'page' : undefined,
                      onClick: onNavigate,
                    })
                  ) : (
                    <a
                      href={item.href}
                      aria-current={active ? 'page' : undefined}
                      data-active={active ? 'true' : undefined}
                      onClick={onNavigate}
                      className={linkClassName}
                    >
                      {item.label}
                    </a>
                  )}
                </li>
              );
            })}
          </ul>
        </div>
      ))}
    </nav>
  );
}
