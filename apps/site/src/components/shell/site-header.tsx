import { ArrowUpRightIcon, MenuIcon, SearchIcon } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Button, buttonVariants } from '@/components/ui/button';
import { Separator } from '@/components/ui/separator';
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from '@/components/ui/sheet';
import { SITE_CONFIG } from '@/config/site';
import { getCommonDictionary } from '@/i18n/dictionaries/common';
import { stripLocalePrefix, type Locale } from '@/i18n/locales';
import { toDocsPath, toSitePath } from '@/i18n/urls';
import { cn } from '@/lib/utils';
import {
  EcosystemCatalogContext,
  EcosystemCatalogPanel,
  EcosystemSwitcher,
} from './ecosystem-switcher';
import { JudexMark } from './judex-mark';
import { LocaleSwitcher } from './locale-switcher';
import { ThemeSwitcher } from './theme-switcher';
import { useEcosystemCatalog } from './use-ecosystem-catalog';

export interface SiteHeaderProps {
  readonly locale: Locale;
  readonly pathname: string;
  readonly onOpenSearch?: () => void;
}

function GitHubIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M12 2C6.48 2 2 6.58 2 12.26c0 4.54 2.87 8.39 6.84 9.75.5.1.68-.22.68-.49 0-.24-.01-.88-.01-1.72-2.78.62-3.37-1.37-3.37-1.37-.45-1.18-1.11-1.5-1.11-1.5-.91-.64.07-.62.07-.62 1 .07 1.53 1.06 1.53 1.06.89 1.56 2.34 1.11 2.91.85.09-.66.35-1.11.63-1.37-2.22-.26-4.55-1.14-4.55-5.06 0-1.12.39-2.03 1.03-2.75-.1-.26-.45-1.3.1-2.71 0 0 .84-.27 2.75 1.05A9.36 9.36 0 0 1 12 6.8c.85 0 1.71.12 2.51.34 1.91-1.32 2.75-1.05 2.75-1.05.55 1.41.2 2.45.1 2.71.64.72 1.03 1.63 1.03 2.75 0 3.93-2.34 4.8-4.57 5.05.36.32.68.94.68 1.9 0 1.37-.01 2.48-.01 2.81 0 .27.18.6.69.49A10.22 10.22 0 0 0 22 12.26C22 6.58 17.52 2 12 2Z" />
    </svg>
  );
}

export function SiteHeader({ locale, pathname, onOpenSearch }: SiteHeaderProps) {
  const [menuOpen, setMenuOpen] = useState(false);
  const catalog = useEcosystemCatalog();
  const dict = getCommonDictionary(locale);
  const cleanPath = stripLocalePrefix(pathname);
  const docsHref = toDocsPath('', locale);
  const isDocsActive = cleanPath === '/docs' || cleanPath.startsWith('/docs/');
  const isLandingPage = cleanPath === '/';
  const githubHref = SITE_CONFIG.repoUrl;
  const hrefOverrides = {
    remand: toSitePath('/', locale),
  };

  useEffect(() => {
    if (!onOpenSearch) {
      return;
    }

    const handleKeyDown = (event: KeyboardEvent) => {
      if (
        !event.altKey &&
        !event.shiftKey &&
        (event.metaKey || event.ctrlKey) &&
        event.key.toLowerCase() === 'k'
      ) {
        event.preventDefault();
        onOpenSearch();
      }
    };

    window.addEventListener('keydown', handleKeyDown);

    return () => {
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, [onOpenSearch]);

  return (
    <EcosystemCatalogContext.Provider value={catalog}>
      <header
        data-pagefind-ignore
        className="sticky top-0 z-40 border-b border-border bg-background/90 backdrop-blur-md"
      >
        <div className="mx-auto flex h-14 w-full max-w-6xl items-center justify-between gap-2 px-4 sm:gap-3 sm:px-6">
          <div className="flex min-w-0 items-center gap-3 sm:gap-5">
            <a
              href={toSitePath('/', locale)}
              className="inline-flex min-h-9 min-w-0 shrink-0 items-center gap-2 rounded-md transition-opacity hover:opacity-85 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring sm:gap-2.5"
            >
              <JudexMark size={20} className="shrink-0" />
              <span className="hidden truncate font-mono text-[0.8125rem] font-semibold tracking-[0.09em] whitespace-nowrap text-foreground uppercase sm:inline">
                {dict.brandName}
              </span>
              <span className="sr-only sm:hidden">{dict.brandName}</span>
            </a>

            <nav aria-label={dict.nav.primaryAria} className="hidden items-center gap-1 md:flex">
              <EcosystemSwitcher
                currentProductId="remand"
                locale={locale}
                hrefOverrides={hrefOverrides}
              />

              <a
                href={docsHref}
                aria-current={isDocsActive ? 'page' : undefined}
                className={cn(
                  buttonVariants({ variant: 'ghost', size: 'sm' }),
                  isDocsActive ? 'text-foreground' : 'text-muted-foreground hover:text-foreground',
                )}
              >
                {dict.nav.docs}
              </a>
            </nav>
          </div>

          <div className="flex shrink-0 items-center gap-1 sm:gap-1.5">
            <Button
              type="button"
              variant="outline"
              size="sm"
              aria-label={dict.search.ariaLabel}
              onClick={() => {
                onOpenSearch?.();
              }}
              className="gap-1.5 px-2 text-muted-foreground hover:text-foreground sm:px-2.5"
            >
              <SearchIcon className="size-3.5" aria-hidden="true" />
              <span className="hidden text-xs sm:inline">{dict.search.label}</span>
              <kbd className="hidden rounded border border-border bg-muted px-1 py-0.5 font-mono text-[0.6875rem] leading-none text-muted-foreground tabular-nums lg:inline-flex">
                {dict.search.shortcut}
              </kbd>
            </Button>

            <LocaleSwitcher locale={locale} pathname={pathname} />
            <ThemeSwitcher locale={locale} />

            <Separator orientation="vertical" className="mx-1 hidden h-4 sm:block" />

            <a
              href={githubHref}
              target="_blank"
              rel="noopener noreferrer"
              aria-label={`${dict.nav.github} ${dict.nav.externalHint}`}
              title={dict.nav.github}
              className={cn(
                buttonVariants({ variant: 'ghost', size: 'icon-sm' }),
                'hidden text-muted-foreground hover:text-foreground sm:inline-flex',
              )}
            >
              <GitHubIcon />
            </a>

            {isLandingPage && (
              <a
                href="#install"
                className={cn(
                  buttonVariants({ variant: 'default', size: 'sm' }),
                  'hidden sm:inline-flex',
                )}
              >
                {dict.nav.install}
              </a>
            )}

            <div className="md:hidden">
              <Sheet open={menuOpen} onOpenChange={setMenuOpen}>
                <SheetTrigger
                  render={
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      aria-label={dict.nav.openMenu}
                    />
                  }
                >
                  <MenuIcon className="size-4" aria-hidden="true" />
                </SheetTrigger>
                <SheetContent side="right" className="w-72">
                  <SheetHeader className="border-b border-border">
                    <SheetTitle className="flex items-center gap-2 font-mono text-xs font-semibold tracking-[0.09em] uppercase">
                      <JudexMark size={18} />
                      <span>{dict.nav.menuTitle}</span>
                    </SheetTitle>
                  </SheetHeader>
                  <nav
                    aria-label={dict.nav.primaryAria}
                    className="flex flex-1 flex-col gap-2 overflow-y-auto px-3 pb-4"
                  >
                    <EcosystemCatalogPanel
                      catalog={catalog}
                      currentProductId="remand"
                      locale={locale}
                      hrefOverrides={hrefOverrides}
                      onNavigate={() => {
                        setMenuOpen(false);
                      }}
                    />

                    <Separator className="my-1" />

                    <div className="flex flex-col gap-0.5">
                      <a
                        href={docsHref}
                        aria-current={isDocsActive ? 'page' : undefined}
                        onClick={() => {
                          setMenuOpen(false);
                        }}
                        className="rounded-md px-2.5 py-2 text-sm font-medium text-foreground hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
                      >
                        {dict.nav.docs}
                      </a>

                      <a
                        href={githubHref}
                        target="_blank"
                        rel="noopener noreferrer"
                        onClick={() => {
                          setMenuOpen(false);
                        }}
                        className="flex items-center justify-between rounded-md px-2.5 py-2 text-sm font-medium text-foreground hover:bg-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
                      >
                        <span>{dict.nav.github}</span>
                        <span className="flex shrink-0 items-center">
                          <ArrowUpRightIcon
                            className="size-3.5 text-muted-foreground"
                            aria-hidden="true"
                          />
                          <span className="sr-only"> {dict.nav.externalHint}</span>
                        </span>
                      </a>
                    </div>

                    {isLandingPage && (
                      <a
                        href="#install"
                        onClick={() => {
                          setMenuOpen(false);
                        }}
                        className={cn(
                          buttonVariants({ variant: 'default', size: 'sm' }),
                          'mt-2 w-full justify-center',
                        )}
                      >
                        {dict.nav.install}
                      </a>
                    )}
                  </nav>
                </SheetContent>
              </Sheet>
            </div>
          </div>
        </div>
      </header>
    </EcosystemCatalogContext.Provider>
  );
}
