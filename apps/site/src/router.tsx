import { createRouter } from '@tanstack/react-router';
import { getLocaleFromPath, stripLocalePrefix } from '@/i18n/locales';
import { loadDocEntry, normalizeDocSplat } from '@/lib/docs-registry';
import { routeTree } from './routeTree.gen.ts';

async function hydrateDocChunk() {
  if (typeof window === 'undefined') {
    return;
  }

  const { pathname } = window.location;
  const locale = getLocaleFromPath(pathname);
  const stripped = stripLocalePrefix(pathname);

  let slug: string | null = null;
  if (stripped === '/docs') {
    slug = '';
  } else if (stripped.startsWith('/docs/')) {
    slug = normalizeDocSplat(stripped.slice('/docs/'.length));
  } else {
    return;
  }

  if (slug === null) {
    return;
  }

  try {
    await loadDocEntry(locale, slug);
  } catch (error) {
    // WHY: Keep hydration alive so DocsArticlePage renders <NotFoundView /> on chunk failure.
    console.error(`[docs] Failed to hydrate "${locale}:${slug}":`, error);
  }
}

export function getRouter() {
  return createRouter({
    routeTree,
    scrollRestoration: true,
    defaultPreload: 'intent',
    hydrate: async () => {
      await hydrateDocChunk();
    },
  });
}

declare module '@tanstack/react-router' {
  interface Register {
    router: ReturnType<typeof getRouter>;
  }
}
