import { useCallback, useEffect, useRef, useState } from 'react';
import {
  DocsSearchDialog,
  type DocsSearchResult,
} from '@/components/rubric/docs/docs-search-dialog';
import {
  normalizeSafeDocsUrl,
  renderSafeMarkedExcerpt,
} from '@/components/rubric/docs/search-helpers';
import { getDocsDictionary } from '@/i18n/dictionaries/docs';
import { getLocaleFromPath, type Locale } from '@/i18n/locales';

export interface PagefindResultItem {
  readonly url: string;
  readonly excerpt?: string;
  readonly meta?: {
    readonly title?: string;
    readonly section?: string;
    readonly product?: string;
  };
}

export interface PagefindSearchResult {
  readonly id: string;
  readonly data: () => Promise<PagefindResultItem>;
}

export interface PagefindModule {
  readonly init?: () => Promise<void> | void;
  readonly search: (query: string) => Promise<{
    readonly results: readonly PagefindSearchResult[];
  }>;
}

export interface SearchDialogProps {
  readonly open: boolean;
  readonly onOpenChange: (open: boolean) => void;
  readonly locale: Locale;
  /** Must be referentially stable; changing identity resets cache/failure state and re-preloads when open. */
  readonly loadPagefind?: () => Promise<PagefindModule>;
  readonly onNavigate?: (url: string) => void;
}

const MAX_RESULTS = 10;
const SCAN_BATCH_SIZE = 12;

async function loadBrowserPagefind(): Promise<PagefindModule> {
  // WHY: Resolve against location.origin so bundlers do not constant-fold into a static import literal.
  const pagefindUrl = new URL('/pagefind/pagefind.js', globalThis.location.origin).href;
  const loaded: unknown = await import(/* @vite-ignore */ pagefindUrl);

  if (typeof loaded !== 'object' || loaded === null || !('search' in loaded)) {
    throw new Error('Invalid Pagefind module');
  }

  return loaded as PagefindModule;
}

export function SearchDialog({
  open,
  onOpenChange,
  locale,
  loadPagefind = loadBrowserPagefind,
  onNavigate,
}: SearchDialogProps) {
  const dict = getDocsDictionary(locale).search;
  const [unavailable, setUnavailable] = useState(false);

  const pagefindRef = useRef<PagefindModule | null>(null);
  const loaderRef = useRef(loadPagefind);
  const loadPromiseRef = useRef<Promise<PagefindModule> | null>(null);
  const sessionFailedRef = useRef(false);

  useEffect(() => {
    if (loaderRef.current !== loadPagefind) {
      loaderRef.current = loadPagefind;
      pagefindRef.current = null;
      loadPromiseRef.current = null;
      sessionFailedRef.current = false;
      setUnavailable(false);
    }
  }, [loadPagefind]);

  const ensurePagefind = useCallback(async (): Promise<PagefindModule> => {
    if (pagefindRef.current !== null) {
      return pagefindRef.current;
    }

    if (sessionFailedRef.current) {
      throw new Error('Pagefind unavailable in current session');
    }

    const activeLoader = loaderRef.current;
    let pendingPromise = loadPromiseRef.current;

    if (pendingPromise === null) {
      pendingPromise = (async () => {
        const mod = await activeLoader();

        await mod.init?.();
        if (loaderRef.current === activeLoader) {
          pagefindRef.current = mod;
        }
        return mod;
      })();
      loadPromiseRef.current = pendingPromise;
    }

    try {
      return await pendingPromise;
    } catch (error) {
      if (loaderRef.current === activeLoader && loadPromiseRef.current === pendingPromise) {
        loadPromiseRef.current = null;
        sessionFailedRef.current = true;
        setUnavailable(true);
      }
      throw error;
    }
  }, []);

  useEffect(() => {
    if (!open) {
      return;
    }

    let cancelled = false;
    const activeLoader = loadPagefind;

    void ensurePagefind().catch(() => {
      if (!cancelled && loaderRef.current === activeLoader) {
        setUnavailable(true);
      }
    });

    return () => {
      cancelled = true;
    };
  }, [open, ensurePagefind, loadPagefind]);

  const handleSearch = useCallback(
    async (query: string): Promise<readonly DocsSearchResult[]> => {
      const pagefind = await ensurePagefind();
      const searchResponse = await pagefind.search(query);
      const matched: DocsSearchResult[] = [];
      const allResults = searchResponse.results;

      for (
        let offset = 0;
        offset < allResults.length && matched.length < MAX_RESULTS;
        offset += SCAN_BATCH_SIZE
      ) {
        const batch = allResults.slice(offset, offset + SCAN_BATCH_SIZE);
        const resolvedBatch = await Promise.all(
          batch.map(async (entry) => ({
            entry,
            item: await entry.data(),
          })),
        );

        for (const { entry, item } of resolvedBatch) {
          const url = normalizeSafeDocsUrl(item.url);

          if (getLocaleFromPath(url) !== locale) {
            continue;
          }

          matched.push({
            id: entry.id,
            url,
            title: item.meta?.title ?? url,
            badge: item.meta?.section ?? item.meta?.product,
            excerpt: item.excerpt !== undefined ? renderSafeMarkedExcerpt(item.excerpt) : undefined,
          });

          if (matched.length >= MAX_RESULTS) {
            break;
          }
        }
      }

      return matched;
    },
    [ensurePagefind, locale],
  );

  return (
    <DocsSearchDialog
      open={open}
      onOpenChange={onOpenChange}
      onSearch={handleSearch}
      onNavigate={onNavigate}
      labels={{
        title: dict.title,
        placeholder: dict.placeholder,
        emptyPrompt: unavailable ? dict.devUnavailable : dict.emptyPrompt,
        loading: dict.loading,
        noResults: dict.noResults,
        unavailable: dict.devUnavailable,
        closeLabel: dict.closeLabel,
        navigateHint: dict.keyboardHints.navigate,
        selectHint: dict.keyboardHints.select,
        closeHint: dict.keyboardHints.close,
      }}
    />
  );
}
