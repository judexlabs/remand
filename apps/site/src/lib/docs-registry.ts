import type { MDXComponents } from 'mdx/types';
import type { ComponentType } from 'react';
import { isValidDocSlug } from '@/config/routes';
import type { Locale } from '@/i18n/locales';
import type { TocEntry } from '@/lib/remark-toc';

export interface DocFrontmatter {
  readonly title: string;
  readonly description: string;
  readonly [key: string]: unknown;
}

export interface DocModule {
  readonly default: ComponentType<{ readonly components?: MDXComponents }>;
  readonly frontmatter: DocFrontmatter;
  readonly toc?: readonly TocEntry[];
}

export interface DocEntry {
  readonly locale: Locale;
  readonly slug: string;
  readonly filePath: string;
  readonly Content: ComponentType<{ readonly components?: MDXComponents }>;
  readonly frontmatter: DocFrontmatter;
  readonly toc: readonly TocEntry[];
}

type DocLoader = () => Promise<DocModule>;
type DocLoaderMap = Readonly<Record<string, DocLoader>>;

interface DocCacheBucket {
  readonly loaded: Map<string, DocEntry>;
  readonly inflight: Map<string, Promise<DocEntry | null>>;
}

const DEFAULT_DOC_LOADERS = import.meta.glob<DocModule>('/src/content/docs/**/*.mdx');

const DEFAULT_CACHE_BUCKET: DocCacheBucket = {
  loaded: new Map<string, DocEntry>(),
  inflight: new Map<string, Promise<DocEntry | null>>(),
};

const CUSTOM_CACHE_BUCKETS = new WeakMap<DocLoaderMap, DocCacheBucket>();

function getCustomCacheBucket(loaders: DocLoaderMap): DocCacheBucket {
  const existing = CUSTOM_CACHE_BUCKETS.get(loaders);

  if (existing !== undefined) {
    return existing;
  }

  const created: DocCacheBucket = {
    loaded: new Map<string, DocEntry>(),
    inflight: new Map<string, Promise<DocEntry | null>>(),
  };

  CUSTOM_CACHE_BUCKETS.set(loaders, created);
  return created;
}

function hasUnsafeSlugSyntax(slug: string): boolean {
  return (
    slug.startsWith('/') ||
    slug.endsWith('/') ||
    slug.includes('//') ||
    slug.includes('\\') ||
    slug.includes('..') ||
    slug.includes('%') ||
    slug.includes('\0')
  );
}

function resolveDocCandidate<T>(
  entries: Readonly<Record<string, T>>,
  locale: Locale,
  slug: string,
): { filePath: string; value: T } | null {
  if (slug === '') {
    const rootIndexPath = `/src/content/docs/${locale}/index.mdx`;
    const rootIndexEntry = entries[rootIndexPath];

    return rootIndexEntry === undefined
      ? null
      : { filePath: rootIndexPath.slice(1), value: rootIndexEntry };
  }

  const leafPath = `/src/content/docs/${locale}/${slug}.mdx`;
  const leafEntry = entries[leafPath];

  if (leafEntry !== undefined) {
    return { filePath: leafPath.slice(1), value: leafEntry };
  }

  const indexPath = `/src/content/docs/${locale}/${slug}/index.mdx`;
  const indexEntry = entries[indexPath];

  if (indexEntry !== undefined) {
    return { filePath: indexPath.slice(1), value: indexEntry };
  }

  return null;
}

function toDocEntry(locale: Locale, slug: string, filePath: string, mod: DocModule): DocEntry {
  return {
    locale,
    slug,
    filePath,
    Content: mod.default,
    frontmatter: mod.frontmatter,
    toc: mod.toc ?? [],
  };
}

export function normalizeDocSplat(rawSplat: string | undefined): string | null {
  if (rawSplat === undefined || rawSplat.length === 0) {
    return null;
  }

  const candidate = rawSplat.replace(/\/+$/, '');

  if (candidate.length === 0 || hasUnsafeSlugSyntax(candidate) || !isValidDocSlug(candidate)) {
    return null;
  }

  return candidate;
}

export function getDocEntry(
  locale: Locale,
  slug: string,
  modules?: Readonly<Record<string, DocModule>>,
): DocEntry | null {
  if (hasUnsafeSlugSyntax(slug) || !isValidDocSlug(slug)) {
    return null;
  }

  if (modules !== undefined) {
    const resolved = resolveDocCandidate(modules, locale, slug);

    return resolved === null ? null : toDocEntry(locale, slug, resolved.filePath, resolved.value);
  }

  return DEFAULT_CACHE_BUCKET.loaded.get(`${locale}:${slug}`) ?? null;
}

export async function loadDocEntry(
  locale: Locale,
  slug: string,
  loaders?: DocLoaderMap,
): Promise<DocEntry | null> {
  if (hasUnsafeSlugSyntax(slug) || !isValidDocSlug(slug)) {
    return null;
  }

  const cacheKey = `${locale}:${slug}`;
  const bucket = loaders === undefined ? DEFAULT_CACHE_BUCKET : getCustomCacheBucket(loaders);
  const cached = bucket.loaded.get(cacheKey);

  if (cached !== undefined) {
    return cached;
  }

  const inflight = bucket.inflight.get(cacheKey);

  if (inflight !== undefined) {
    return inflight;
  }

  const resolved = resolveDocCandidate(loaders ?? DEFAULT_DOC_LOADERS, locale, slug);

  if (resolved === null) {
    return null;
  }

  const loadPromise = resolved
    .value()
    .then((mod) => {
      const entry = toDocEntry(locale, slug, resolved.filePath, mod);

      bucket.loaded.set(cacheKey, entry);
      return entry;
    })
    .finally(() => {
      bucket.inflight.delete(cacheKey);
    });

  bucket.inflight.set(cacheKey, loadPromise);
  return loadPromise;
}
