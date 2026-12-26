'use client';

import { ChevronDownIcon } from 'lucide-react';
import { motion } from 'motion/react';
import { useEffect, useId, useState, type ReactElement } from 'react';
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible';
import { RUBRIC_MOTION, useRubricTransition } from '@/lib/motion';
import { cn } from '@/lib/utils';

export interface DocsTocEntry {
  readonly id: string;
  readonly text: string;
  readonly depth: 2 | 3;
}

export interface DocsTocProps {
  readonly entries: readonly DocsTocEntry[];
  readonly variant?: 'desktop' | 'mobile';
  readonly title?: string;
  readonly className?: string;
}

export function DocsToc({
  entries,
  variant = 'desktop',
  title = 'On this page',
  className,
}: DocsTocProps): ReactElement | null {
  const railLayoutId = useId();
  const railTransition = useRubricTransition(RUBRIC_MOTION.snappy);
  const entryIdsKey = entries.map((entry) => entry.id).join('\0');
  const [activeId, setActiveId] = useState<string | null>(entries[0]?.id ?? null);
  const [mobileOpen, setMobileOpen] = useState(false);

  useEffect(() => {
    const firstId = entryIdsKey.length > 0 ? (entryIdsKey.split('\0')[0] ?? null) : null;
    setActiveId(firstId);
  }, [entryIdsKey]);

  useEffect(() => {
    if (
      variant !== 'desktop' ||
      entryIdsKey.length === 0 ||
      typeof IntersectionObserver !== 'function'
    ) {
      return;
    }

    const orderedIds = entryIdsKey.split('\0');
    const targets = orderedIds
      .map((id) => document.getElementById(id))
      .filter((element): element is HTMLElement => element !== null);

    if (targets.length === 0) {
      return;
    }

    const intersectingIds = new Set<string>();
    const observer = new IntersectionObserver(
      (records) => {
        for (const record of records) {
          const id = record.target.id;
          if (id.length === 0) {
            continue;
          }
          if (record.isIntersecting) {
            intersectingIds.add(id);
          } else {
            intersectingIds.delete(id);
          }
        }

        const firstVisible = orderedIds.find((id) => intersectingIds.has(id));
        if (firstVisible !== undefined) {
          setActiveId(firstVisible);
        }
      },
      { rootMargin: '-80px 0px -65% 0px', threshold: 0 },
    );

    for (const target of targets) {
      observer.observe(target);
    }

    return () => {
      observer.disconnect();
    };
  }, [entryIdsKey, variant]);

  if (entries.length === 0) {
    return null;
  }

  if (variant === 'mobile') {
    return (
      <Collapsible
        open={mobileOpen}
        onOpenChange={setMobileOpen}
        data-slot="docs-toc-mobile"
        data-pagefind-ignore
        className={cn('mb-6 rounded-lg border border-border bg-card xl:hidden', className)}
      >
        <CollapsibleTrigger className="flex min-h-10 w-full cursor-pointer items-center justify-between gap-2 px-3.5 py-2 text-start text-[0.8125rem] font-medium text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/45 focus-visible:ring-inset">
          <span>{title}</span>
          <ChevronDownIcon
            className={cn(
              'size-4 shrink-0 text-muted-foreground transition-transform duration-[var(--duration-fast)] ease-[var(--ease-out)]',
              mobileOpen && 'rotate-180',
            )}
            aria-hidden="true"
          />
        </CollapsibleTrigger>
        <CollapsibleContent className="border-t border-border px-3.5 py-2.5">
          <nav aria-label={title} data-pagefind-ignore>
            <ul className="flex flex-col gap-0.5">
              {entries.map((item) => (
                <li key={item.id}>
                  <a
                    href={`#${item.id}`}
                    onClick={() => {
                      setMobileOpen(false);
                    }}
                    className={cn(
                      'flex min-h-8 items-center rounded-sm py-1 text-[0.8125rem] leading-snug text-muted-foreground transition-colors duration-[var(--duration-fast)] ease-[var(--ease-out)] hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/45',
                      item.depth === 3 && 'pl-3',
                    )}
                  >
                    {item.text}
                  </a>
                </li>
              ))}
            </ul>
          </nav>
        </CollapsibleContent>
      </Collapsible>
    );
  }

  return (
    <nav
      aria-label={title}
      data-slot="docs-toc"
      data-pagefind-ignore
      className={cn('border-l border-border pl-4', className)}
    >
      <p className="mb-3 font-mono text-[0.6875rem] font-semibold tracking-[0.08em] text-muted-foreground uppercase">
        {title}
      </p>
      <ul className="flex flex-col gap-0.5">
        {entries.map((item) => {
          const active = activeId === item.id;

          return (
            <li key={item.id}>
              <a
                href={`#${item.id}`}
                data-active={active ? 'true' : undefined}
                aria-current={active ? 'location' : undefined}
                className={cn(
                  'relative block rounded-xs py-1 text-[0.8125rem] leading-snug transition-colors duration-[var(--duration-fast)] ease-[var(--ease-out)] hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/45 focus-visible:ring-offset-1 focus-visible:ring-offset-background',
                  item.depth === 3 && 'pl-3',
                  active ? 'font-medium text-foreground' : 'text-muted-foreground',
                )}
              >
                {active ? (
                  <motion.span
                    layoutId={railLayoutId}
                    transition={railTransition}
                    aria-hidden="true"
                    data-slot="docs-toc-active-rail"
                    className="pointer-events-none absolute inset-y-1 -left-[calc(1rem+1px)] w-0.5 rounded-full bg-foreground"
                  />
                ) : null}
                {item.text}
              </a>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
