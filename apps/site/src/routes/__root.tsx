import {
  HeadContent,
  Outlet,
  Scripts,
  createRootRoute,
  useNavigate,
  useRouterState,
} from '@tanstack/react-router';
import { useCallback, useEffect, useState, type ReactNode } from 'react';
import { NotFoundView } from '@/components/shell/not-found-view';
import { SearchDialog } from '@/components/shell/search-dialog';
import { SiteFooter } from '@/components/shell/site-footer';
import { SiteHeader } from '@/components/shell/site-header';
import { ThemeProvider } from '@/components/shell/theme-provider';
import { getCommonDictionary } from '@/i18n/dictionaries/common';
import { getHtmlLang, getLocaleFromPath } from '@/i18n/locales';
import { THEME_INIT_SCRIPT } from '@/lib/theme-state';
import appCss from '../styles/global.css?url';

export const Route = createRootRoute({
  head: () => ({
    meta: [
      { charSet: 'utf-8' },
      { name: 'viewport', content: 'width=device-width, initial-scale=1' },
      { name: 'color-scheme', content: 'light dark' },
    ],
    links: [
      { rel: 'icon', type: 'image/svg+xml', href: '/favicon.svg' },
      { rel: 'apple-touch-icon', href: '/apple-touch-icon.png' },
      { rel: 'stylesheet', href: appCss },
    ],
  }),
  shellComponent: RootShell,
  component: RootOutlet,
  notFoundComponent: RootNotFound,
});

function RootShell({ children }: { readonly children: ReactNode }) {
  const { pathname, isNotFound, hasRouteTitle, hasRobotsMeta } = useRouterState({
    select: (state) => {
      const matches = state.matches;
      const notFound = matches.some(
        (match) => match.status === 'notFound' || match._notFound === true,
      );
      const routeHasTitle = matches.some(
        (match) =>
          match.routeId !== '__root__' &&
          (match.meta?.some((entry) => Boolean(entry && 'title' in entry && entry.title)) ?? false),
      );
      const routeHasRobots = matches.some(
        (match) =>
          match.meta?.some((entry) =>
            Boolean(entry && 'name' in entry && entry.name === 'robots'),
          ) ?? false,
      );

      return {
        pathname: state.location.pathname,
        isNotFound: notFound,
        hasRouteTitle: routeHasTitle,
        hasRobotsMeta: routeHasRobots,
      };
    },
  });
  const navigate = useNavigate();
  const locale = getLocaleFromPath(pathname);
  const htmlLang = getHtmlLang(locale);
  const dict = getCommonDictionary(locale);
  const [searchOpen, setSearchOpen] = useState(false);

  const handleOpenSearch = useCallback(() => {
    setSearchOpen(true);
  }, []);

  const handleSearchNavigate = useCallback(
    (url: string) => {
      void navigate({ href: url });
    },
    [navigate],
  );

  useEffect(() => {
    document.documentElement.lang = htmlLang;
  }, [htmlLang]);

  return (
    <html lang={htmlLang} suppressHydrationWarning>
      <head>
        <script suppressHydrationWarning dangerouslySetInnerHTML={{ __html: THEME_INIT_SCRIPT }} />
        <HeadContent />
        {isNotFound && !hasRobotsMeta && <meta name="robots" content="noindex" />}
        {isNotFound && !hasRouteTitle && <title>{dict.notFound.metaTitle}</title>}
        {!isNotFound && !hasRouteTitle && <title>Remand</title>}
      </head>
      <body className="flex min-h-svh flex-col bg-background text-foreground antialiased">
        <ThemeProvider>
          <a
            href="#main"
            className="sr-only focus:not-sr-only focus:fixed focus:top-3 focus:left-3 focus:z-50 focus:rounded-md focus:border focus:border-border focus:bg-background focus:px-3.5 focus:py-2 focus:text-sm focus:font-medium focus:text-foreground focus:shadow-lg focus:outline-2 focus:outline-offset-2 focus:outline-ring"
          >
            {dict.skipToContent}
          </a>
          <SiteHeader locale={locale} pathname={pathname} onOpenSearch={handleOpenSearch} />
          <main id="main" className="flex flex-1 flex-col">
            {children}
          </main>
          <SiteFooter locale={locale} />
          <SearchDialog
            open={searchOpen}
            onOpenChange={setSearchOpen}
            locale={locale}
            onNavigate={handleSearchNavigate}
          />
        </ThemeProvider>
        <Scripts />
      </body>
    </html>
  );
}

function RootOutlet() {
  return <Outlet />;
}

function RootNotFound() {
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const locale = getLocaleFromPath(pathname);

  return <NotFoundView locale={locale} />;
}
