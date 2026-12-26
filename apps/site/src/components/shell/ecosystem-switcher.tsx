'use client';

import { Popover } from '@base-ui/react/popover';
import { ArrowUpRightIcon, CheckIcon, ChevronDownIcon } from 'lucide-react';
import { createContext, useContext, useState, type ReactElement } from 'react';
import { resolveEcosystemHref, resolveOrgHomeHref } from '@/lib/ecosystem/catalog';
import type { EcosystemCatalog, EcosystemLocale } from '@/lib/ecosystem/types';
import { cn } from '@/lib/utils';
import { JudexMark } from './judex-mark';
import {
  useEcosystemCatalog,
  type EcosystemFetcher,
  type EcosystemStorage,
} from './use-ecosystem-catalog';

interface SwitcherCopy {
  readonly brandName: string;
  readonly orgHomeSubtitle: string;
  readonly products: string;
  readonly ecosystemAria: string;
  readonly inDev: string;
  readonly externalHint: string;
}

const SWITCHER_COPY: Readonly<Record<EcosystemLocale, SwitcherCopy>> = {
  en: {
    brandName: 'Judex Labs',
    orgHomeSubtitle: 'Ecosystem portal & charter',
    products: 'Products',
    ecosystemAria: 'Judex Labs ecosystem',
    inDev: 'In Dev',
    externalHint: '(opens in a new tab)',
  },
  'zh-cn': {
    brandName: 'Judex Labs',
    orgHomeSubtitle: '生态门户与组织章程',
    products: '产品',
    ecosystemAria: 'Judex Labs 生态导航',
    inDev: '开发中',
    externalHint: '（在新标签页中打开）',
  },
};

export function isExternalShellHref(href: string): boolean {
  if (
    (href.startsWith('/') && !href.startsWith('//')) ||
    href.startsWith('#') ||
    href.startsWith('?')
  ) {
    return false;
  }

  try {
    const parsed = new URL(href.startsWith('//') ? `https:${href}` : href);
    return (
      (parsed.protocol === 'https:' || parsed.protocol === 'http:') && parsed.hostname.length > 0
    );
  } catch {
    return false;
  }
}

export const EcosystemCatalogContext = createContext<EcosystemCatalog | null>(null);

interface EcosystemCatalogPanelProps {
  readonly catalog: EcosystemCatalog;
  readonly currentProductId?: string | null;
  readonly locale: EcosystemLocale;
  readonly hrefOverrides?: Readonly<Record<string, string>>;
  readonly onNavigate?: () => void;
}

export function EcosystemCatalogPanel({
  catalog,
  currentProductId,
  locale,
  hrefOverrides,
  onNavigate,
}: EcosystemCatalogPanelProps): ReactElement {
  const copy = SWITCHER_COPY[locale];
  const orgHomeHref = hrefOverrides?.['portal'] ?? resolveOrgHomeHref(catalog, locale);
  const isOrgHomeCurrent = currentProductId === 'portal';
  const isOrgHomeExternal = !isOrgHomeCurrent && isExternalShellHref(orgHomeHref);

  return (
    <div className="flex flex-col gap-2">
      <a
        href={orgHomeHref}
        target={isOrgHomeExternal ? '_blank' : undefined}
        rel={isOrgHomeExternal ? 'noopener noreferrer' : undefined}
        aria-current={isOrgHomeCurrent ? 'page' : undefined}
        onClick={onNavigate}
        className={cn(
          'flex items-center justify-between gap-3 rounded-md px-2.5 py-2 transition-colors hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring',
          isOrgHomeCurrent && 'bg-muted/70',
        )}
      >
        <span className="flex min-w-0 items-center gap-2.5">
          <JudexMark size={18} className="shrink-0" />
          <span className="flex min-w-0 flex-col gap-0.5">
            <span className="text-sm leading-tight font-semibold text-popover-foreground">
              {copy.brandName}
            </span>
            <span className="text-xs leading-tight text-muted-foreground">
              {copy.orgHomeSubtitle}
            </span>
          </span>
        </span>
        {isOrgHomeCurrent ? (
          <CheckIcon className="size-4 shrink-0 text-foreground" aria-hidden="true" />
        ) : isOrgHomeExternal ? (
          <>
            <ArrowUpRightIcon
              className="size-3.5 shrink-0 text-muted-foreground"
              aria-hidden="true"
            />
            <span className="sr-only"> {copy.externalHint}</span>
          </>
        ) : null}
      </a>

      <div className="h-px bg-border" role="separator" />

      {catalog.groups.map((group) => {
        const groupItems = catalog.items.filter((item) => item.group === group.id);
        if (groupItems.length === 0) {
          return null;
        }

        return (
          <div key={group.id} className="flex flex-col gap-0.5">
            <p className="px-2.5 pt-1 pb-0.5 font-mono text-[0.6875rem] font-medium tracking-[0.06em] text-muted-foreground uppercase">
              {group.label[locale]}
            </p>
            {groupItems.map((item) => {
              const resolvedHref = hrefOverrides?.[item.id] ?? resolveEcosystemHref(item, locale);
              const isCurrent = currentProductId === item.id;
              const isExternal = !isCurrent && isExternalShellHref(resolvedHref);

              return (
                <a
                  key={item.id}
                  href={resolvedHref}
                  target={isExternal ? '_blank' : undefined}
                  rel={isExternal ? 'noopener noreferrer' : undefined}
                  aria-current={isCurrent ? 'page' : undefined}
                  onClick={onNavigate}
                  className={cn(
                    'flex items-center justify-between gap-3 rounded-md px-2.5 py-2 transition-colors hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring',
                    isCurrent && 'bg-muted/70',
                  )}
                >
                  <span className="flex min-w-0 flex-col gap-0.5">
                    <span className="inline-flex items-center gap-1.5 text-sm leading-tight font-medium text-popover-foreground">
                      {item.stage !== undefined ? (
                        <span className="font-mono text-[0.6875rem] font-normal text-muted-foreground tabular-nums">
                          {item.stage}
                        </span>
                      ) : null}
                      <span>{item.name}</span>
                    </span>
                    <span className="text-xs leading-tight text-muted-foreground">
                      {item.subtitle[locale]}
                    </span>
                  </span>
                  <span className="flex shrink-0 items-center gap-1.5">
                    {item.status === 'dev' ? (
                      <span className="rounded-full border border-border bg-muted px-1.5 py-0.5 font-mono text-[0.625rem] leading-none font-medium whitespace-nowrap text-muted-foreground">
                        {copy.inDev}
                      </span>
                    ) : null}
                    {isCurrent ? (
                      <CheckIcon className="size-4 shrink-0 text-foreground" aria-hidden="true" />
                    ) : isExternal ? (
                      <>
                        <ArrowUpRightIcon
                          className="size-3.5 shrink-0 text-muted-foreground"
                          aria-hidden="true"
                        />
                        <span className="sr-only"> {copy.externalHint}</span>
                      </>
                    ) : null}
                  </span>
                </a>
              );
            })}
          </div>
        );
      })}
    </div>
  );
}

export interface EcosystemSwitcherProps {
  readonly currentProductId?: string | null;
  readonly locale?: EcosystemLocale;
  readonly catalogUrl?: string | null;
  readonly initialCatalog?: EcosystemCatalog;
  readonly hrefOverrides?: Readonly<Record<string, string>>;
  readonly fetcher?: EcosystemFetcher;
  readonly storage?: EcosystemStorage | null;
  readonly className?: string;
}

export function EcosystemSwitcher({
  currentProductId = null,
  locale = 'en',
  catalogUrl,
  initialCatalog,
  hrefOverrides,
  fetcher,
  storage,
  className,
}: EcosystemSwitcherProps): ReactElement {
  const [open, setOpen] = useState(false);
  const contextCatalog = useContext(EcosystemCatalogContext);
  const ownCatalog = useEcosystemCatalog({
    catalogUrl: contextCatalog !== null ? null : catalogUrl,
    initialCatalog: contextCatalog ?? initialCatalog,
    fetcher,
    storage,
  });
  const catalog = contextCatalog ?? ownCatalog;
  const copy = SWITCHER_COPY[locale];

  const activeItem =
    currentProductId !== null
      ? (catalog.items.find((item) => item.id === currentProductId) ?? null)
      : null;
  const triggerLabel = activeItem !== null ? activeItem.name : copy.products;
  const triggerAriaLabel =
    activeItem !== null ? `${activeItem.name} — ${copy.products}` : copy.products;

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger
        aria-label={triggerAriaLabel}
        className={cn(
          'inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-full border border-border bg-background px-3 text-xs font-medium whitespace-nowrap text-foreground transition-colors hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring',
          className,
        )}
      >
        <span>{triggerLabel}</span>
        <ChevronDownIcon className="size-3.5 text-muted-foreground" aria-hidden="true" />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner
          align="start"
          side="bottom"
          sideOffset={6}
          className="z-50 outline-none"
        >
          <Popover.Popup
            aria-label={copy.ecosystemAria}
            className="w-[19rem] max-w-[calc(100vw-2rem)] rounded-lg border border-border bg-popover p-1.5 text-popover-foreground shadow-md outline-none"
          >
            <EcosystemCatalogPanel
              catalog={catalog}
              currentProductId={currentProductId}
              locale={locale}
              hrefOverrides={hrefOverrides}
              onNavigate={() => {
                setOpen(false);
              }}
            />
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
