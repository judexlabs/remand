'use client';

import { useEffect, useRef, useState } from 'react';
import {
  ECOSYSTEM_CATALOG_URL,
  STATIC_ECOSYSTEM_CATALOG,
  validateEcosystemCatalog,
} from '@/lib/ecosystem/catalog';
import type { EcosystemCatalog } from '@/lib/ecosystem/types';

export const ECOSYSTEM_CACHE_KEY = 'judex-ecosystem-catalog:v1';
export const ECOSYSTEM_CACHE_TTL_MS = 10 * 60 * 1000;

export type EcosystemFetcher = (input: string, init?: RequestInit) => Promise<Response>;

export interface EcosystemStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export interface UseEcosystemCatalogOptions {
  readonly catalogUrl?: string | null;
  readonly initialCatalog?: EcosystemCatalog;
  readonly fetcher?: EcosystemFetcher;
  readonly storage?: EcosystemStorage | null;
}

function getDefaultStorage(): EcosystemStorage | null {
  if (typeof window === 'undefined') {
    return null;
  }

  try {
    return window.sessionStorage;
  } catch {
    return null;
  }
}

function readCachedCatalog(
  storage: EcosystemStorage | null,
  expectedUrl: string,
): EcosystemCatalog | null {
  if (storage === null) {
    return null;
  }

  try {
    const raw = storage.getItem(ECOSYSTEM_CACHE_KEY);
    if (raw === null) {
      return null;
    }

    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
      return null;
    }

    const record = parsed as Record<string, unknown>;
    const fetchedAt = record['fetchedAt'];
    const cachedUrl = record['url'];

    if (
      typeof fetchedAt !== 'number' ||
      !Number.isFinite(fetchedAt) ||
      fetchedAt > Date.now() ||
      Date.now() - fetchedAt >= ECOSYSTEM_CACHE_TTL_MS
    ) {
      return null;
    }

    if (cachedUrl !== expectedUrl) {
      return null;
    }

    return validateEcosystemCatalog(record['catalog']);
  } catch {
    return null;
  }
}

function writeCachedCatalog(
  storage: EcosystemStorage | null,
  url: string,
  catalog: EcosystemCatalog,
): boolean {
  if (storage === null) {
    return false;
  }

  try {
    storage.setItem(
      ECOSYSTEM_CACHE_KEY,
      JSON.stringify({
        url,
        fetchedAt: Date.now(),
        catalog,
      }),
    );
    return true;
  } catch {
    return false;
  }
}

async function fetchValidatedCatalog(
  fetcher: EcosystemFetcher,
  catalogUrl: string,
  signal: AbortSignal,
): Promise<EcosystemCatalog | null> {
  try {
    const response = await fetcher(catalogUrl, {
      credentials: 'omit',
      signal,
    });
    if (!response.ok || signal.aborted) {
      return null;
    }

    const payload: unknown = await response.json();
    if (signal.aborted) {
      return null;
    }

    return validateEcosystemCatalog(payload);
  } catch {
    return null;
  }
}

export function useEcosystemCatalog(options: UseEcosystemCatalogOptions = {}): EcosystemCatalog {
  const { catalogUrl = ECOSYSTEM_CATALOG_URL, initialCatalog, fetcher, storage } = options;
  const fallbackCatalog = initialCatalog ?? STATIC_ECOSYSTEM_CATALOG;
  const [catalog, setCatalog] = useState<EcosystemCatalog>(fallbackCatalog);

  const fetcherRef = useRef(fetcher);
  fetcherRef.current = fetcher;
  const storageRef = useRef(storage);
  storageRef.current = storage;

  useEffect(() => {
    if (catalogUrl === null || catalogUrl.trim().length === 0) {
      return;
    }

    const resolvedStorage =
      storageRef.current === undefined ? getDefaultStorage() : storageRef.current;
    const cached = readCachedCatalog(resolvedStorage, catalogUrl);
    if (cached !== null) {
      setCatalog(cached);
      return;
    }

    const activeFetcher: EcosystemFetcher | null =
      fetcherRef.current ??
      (typeof globalThis.fetch === 'function'
        ? (input, init) => globalThis.fetch(input, init)
        : null);
    if (activeFetcher === null) {
      return;
    }

    const controller = new AbortController();

    const load = async (): Promise<void> => {
      const validated = await fetchValidatedCatalog(activeFetcher, catalogUrl, controller.signal);
      if (validated === null || controller.signal.aborted) {
        return;
      }

      writeCachedCatalog(resolvedStorage, catalogUrl, validated);
      setCatalog(validated);
    };

    void load();

    return () => {
      controller.abort();
    };
  }, [catalogUrl]);

  return catalog;
}
