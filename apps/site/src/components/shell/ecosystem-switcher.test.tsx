import '@testing-library/jest-dom/vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { renderToString } from 'react-dom/server';
import { afterEach, describe, expect, it } from 'vite-plus/test';
import { ECOSYSTEM_CATALOG_URL, STATIC_ECOSYSTEM_CATALOG } from '@/lib/ecosystem/catalog';
import type { EcosystemCatalog } from '@/lib/ecosystem/types';
import { EcosystemSwitcher, isExternalShellHref } from './ecosystem-switcher';
import {
  ECOSYSTEM_CACHE_KEY,
  ECOSYSTEM_CACHE_TTL_MS,
  type EcosystemFetcher,
  type EcosystemStorage,
} from './use-ecosystem-catalog';

function createMemoryStorage(initial: Record<string, string> = {}): EcosystemStorage & {
  readonly data: Map<string, string>;
} {
  const data = new Map<string, string>(Object.entries(initial));
  return {
    data,
    getItem(key: string): string | null {
      return data.get(key) ?? null;
    },
    setItem(key: string, value: string): void {
      data.set(key, value);
    },
  };
}

function createThrowingStorage(): EcosystemStorage {
  return {
    getItem(): string | null {
      throw new DOMException('Access is denied for this document.', 'SecurityError');
    },
    setItem(): void {
      throw new DOMException('Access is denied for this document.', 'SecurityError');
    },
  };
}

function createLiveCatalogWithMiterLive(): EcosystemCatalog {
  return {
    ...STATIC_ECOSYSTEM_CATALOG,
    items: STATIC_ECOSYSTEM_CATALOG.items.map((item) =>
      item.id === 'miter'
        ? {
            ...item,
            status: 'live',
            href: 'https://miter.judexlabs.com',
            supportsLocalePrefix: true,
          }
        : item,
    ),
  };
}

afterEach(() => {
  cleanup();
});

describe('EcosystemSwitcher', () => {
  it('renders cleanly during SSR with zero network calls', () => {
    let fetchCalls = 0;
    const fetcher: EcosystemFetcher = async () => {
      fetchCalls += 1;
      return new Response(JSON.stringify(STATIC_ECOSYSTEM_CATALOG), { status: 200 });
    };

    const html = renderToString(
      <EcosystemSwitcher
        currentProductId="remand"
        locale="en"
        fetcher={fetcher}
        storage={createMemoryStorage()}
      />,
    );

    expect(html).toContain('Remand');
    expect(html).toContain('aria-label="Remand — Products"');
    expect(fetchCalls).toBe(0);
  });

  it('opens popover with Judex Labs org link, both groups, all 7 products, aria-current, and In Dev badges', async () => {
    render(
      <EcosystemSwitcher
        currentProductId="remand"
        locale="en"
        catalogUrl={null}
        storage={createMemoryStorage()}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Remand — Products' }));

    const orgLink = await screen.findByRole('link', { name: /Judex Labs/i });
    expect(orgLink).toHaveAttribute('href', 'https://judexlabs.com');
    expect(orgLink).toHaveAttribute('target', '_blank');
    expect(orgLink).toHaveAttribute('rel', 'noopener noreferrer');

    expect(screen.getByText('Core Pipeline')).toBeInTheDocument();
    expect(screen.getByText('Craft & Foundation')).toBeInTheDocument();

    const docketLink = screen.getByRole('link', { name: /Docket/i });
    const remandLink = screen.getByRole('link', { name: /Remand/i });
    const inquestLink = screen.getByRole('link', { name: /Inquest/i });
    const rubricLink = screen.getByRole('link', { name: /Rubric/i });
    const miterLink = screen.getByRole('link', { name: /Miter/i });
    const assizeLink = screen.getByRole('link', { name: /Assize/i });
    const rostraLink = screen.getByRole('link', { name: /Rostra/i });

    expect(docketLink).toHaveAttribute('href', 'https://docket.judexlabs.com');
    expect(remandLink).toHaveAttribute('href', 'https://remand.judexlabs.com');
    expect(remandLink).toHaveAttribute('aria-current', 'page');
    expect(remandLink.getAttribute('target')).toBeNull();
    expect(inquestLink).toHaveAttribute('href', 'https://inquest.judexlabs.com');
    expect(inquestLink).toHaveAttribute('target', '_blank');
    expect(inquestLink).toHaveAttribute('rel', 'noopener noreferrer');
    expect(rubricLink).toHaveAttribute('href', 'https://rubric.judexlabs.com');
    expect(miterLink).toHaveAttribute('href', 'https://github.com/judexlabs/miter');
    expect(miterLink).toHaveAttribute('target', '_blank');
    expect(miterLink).toHaveAttribute('rel', 'noopener noreferrer');
    expect(assizeLink).toHaveAttribute('href', 'https://github.com/judexlabs/assize');
    expect(rostraLink).toHaveAttribute('href', 'https://github.com/judexlabs/rostra');

    expect(screen.getAllByText('In Dev')).toHaveLength(3);
    expect(miterLink).toHaveTextContent('In Dev');
    expect(assizeLink).toHaveTextContent('In Dev');
    expect(rostraLink).toHaveTextContent('In Dev');
  });

  it('fetches live catalog with credentials omit, updates status, and keeps hrefOverrides winning', async () => {
    const requests: Array<{ url: string; credentials: RequestCredentials | undefined }> = [];
    const storage = createMemoryStorage();
    const liveCatalog = createLiveCatalogWithMiterLive();

    const fetcher: EcosystemFetcher = async (url, init) => {
      requests.push({ url, credentials: init?.credentials });
      return new Response(JSON.stringify(liveCatalog), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      });
    };

    render(
      <EcosystemSwitcher
        currentProductId="remand"
        locale="zh-cn"
        hrefOverrides={{
          remand: '/zh-cn',
        }}
        fetcher={fetcher}
        storage={storage}
      />,
    );

    await waitFor(() => {
      expect(requests).toEqual([
        { url: 'https://judexlabs.com/ecosystem.json', credentials: 'omit' },
      ]);
    });

    fireEvent.click(screen.getByRole('button', { name: 'Remand — 产品' }));

    const miterLink = await screen.findByRole('link', { name: /Miter/i });
    await waitFor(() => {
      expect(miterLink).toHaveAttribute('href', 'https://miter.judexlabs.com/zh-cn');
    });

    expect(screen.getAllByText('开发中')).toHaveLength(2);
    expect(miterLink).not.toHaveTextContent('开发中');

    const remandLink = screen.getByRole('link', { name: /Remand/i });
    expect(remandLink).toHaveAttribute('href', '/zh-cn');
    expect(remandLink.getAttribute('target')).toBeNull();
    expect(remandLink).toHaveAttribute('aria-current', 'page');

    expect(storage.data.has(ECOSYSTEM_CACHE_KEY)).toBe(true);
  });

  it('uses fresh sessionStorage cache without refetching and ignores expired cache', async () => {
    const liveCatalog = createLiveCatalogWithMiterLive();
    let fetchCalls = 0;
    const fetcher: EcosystemFetcher = async () => {
      fetchCalls += 1;
      return new Response(JSON.stringify(liveCatalog), { status: 200 });
    };

    const freshStorage = createMemoryStorage({
      [ECOSYSTEM_CACHE_KEY]: JSON.stringify({
        url: ECOSYSTEM_CATALOG_URL,
        fetchedAt: Date.now() - 1000,
        catalog: liveCatalog,
      }),
    });

    const { unmount } = render(
      <EcosystemSwitcher
        currentProductId="remand"
        locale="en"
        fetcher={fetcher}
        storage={freshStorage}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Remand — Products' }));
    const cachedMiter = await screen.findByRole('link', { name: /Miter/i });
    expect(cachedMiter).toHaveAttribute('href', 'https://miter.judexlabs.com');
    expect(fetchCalls).toBe(0);
    unmount();

    const expiredStorage = createMemoryStorage({
      [ECOSYSTEM_CACHE_KEY]: JSON.stringify({
        url: ECOSYSTEM_CATALOG_URL,
        fetchedAt: Date.now() - ECOSYSTEM_CACHE_TTL_MS - 1000,
        catalog: STATIC_ECOSYSTEM_CATALOG,
      }),
    });

    render(
      <EcosystemSwitcher
        currentProductId="remand"
        locale="en"
        fetcher={fetcher}
        storage={expiredStorage}
      />,
    );

    await waitFor(() => {
      expect(fetchCalls).toBe(1);
    });
  });

  it('ignores cached entries missing url or with invalid payloads and stays on fallback', async () => {
    const liveCatalog = createLiveCatalogWithMiterLive();
    let fetchCalls = 0;
    const fetcher: EcosystemFetcher = async () => {
      fetchCalls += 1;
      return new Response(JSON.stringify(liveCatalog), { status: 200 });
    };

    const missingUrlStorage = createMemoryStorage({
      [ECOSYSTEM_CACHE_KEY]: JSON.stringify({
        fetchedAt: Date.now() - 1000,
        catalog: liveCatalog,
      }),
    });

    const { unmount } = render(
      <EcosystemSwitcher
        currentProductId="remand"
        locale="en"
        fetcher={fetcher}
        storage={missingUrlStorage}
      />,
    );

    await waitFor(() => {
      expect(fetchCalls).toBe(1);
    });
    unmount();

    let invalidCalls = 0;
    const invalidFetcher: EcosystemFetcher = async () => {
      invalidCalls += 1;
      return new Response(
        JSON.stringify({
          ...STATIC_ECOSYSTEM_CATALOG,
          items: [{ ...STATIC_ECOSYSTEM_CATALOG.items[0], href: 'javascript:alert(1)' }],
        }),
        { status: 200 },
      );
    };

    render(
      <EcosystemSwitcher
        currentProductId="remand"
        locale="en"
        fetcher={invalidFetcher}
        storage={createMemoryStorage()}
      />,
    );

    await waitFor(() => {
      expect(invalidCalls).toBe(1);
    });

    fireEvent.click(screen.getByRole('button', { name: 'Remand — Products' }));
    expect(await screen.findByRole('link', { name: /Docket/i })).toHaveAttribute(
      'href',
      'https://docket.judexlabs.com',
    );
    expect(screen.getAllByText('In Dev')).toHaveLength(3);
  });

  it('treats protocol-relative URLs as external with noopener noreferrer', async () => {
    expect(isExternalShellHref('//example.com')).toBe(true);
    expect(isExternalShellHref('//')).toBe(false);
    expect(isExternalShellHref('/docs')).toBe(false);

    render(
      <EcosystemSwitcher
        currentProductId="remand"
        locale="en"
        catalogUrl={null}
        hrefOverrides={{
          portal: '//example.com/portal',
          docket: '//example.com/docket',
        }}
        storage={createMemoryStorage()}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Remand — Products' }));
    const orgLink = await screen.findByRole('link', { name: /Judex Labs/i });
    const docketLink = screen.getByRole('link', { name: /Docket/i });

    for (const link of [orgLink, docketLink]) {
      expect(link).toHaveAttribute('target', '_blank');
      expect(link).toHaveAttribute('rel', 'noopener noreferrer');
      expect(link.querySelector('.sr-only')?.textContent).toBe(' (opens in a new tab)');
    }
  });

  it('survives throwing SecurityError storage and rejected fetch without crashing', async () => {
    let attempts = 0;
    const fetcher: EcosystemFetcher = async () => {
      attempts += 1;
      throw new TypeError('Failed to fetch');
    };

    render(
      <EcosystemSwitcher
        currentProductId="remand"
        locale="en"
        fetcher={fetcher}
        storage={createThrowingStorage()}
      />,
    );

    await waitFor(() => {
      expect(attempts).toBe(1);
    });

    fireEvent.click(screen.getByRole('button', { name: 'Remand — Products' }));
    expect(await screen.findByRole('link', { name: /Remand/i })).toHaveAttribute(
      'aria-current',
      'page',
    );
    expect(screen.getAllByText('In Dev')).toHaveLength(3);
  });

  it('invokes default globalThis.fetch with globalThis as receiver when fetcher prop is omitted', async () => {
    const originalFetch = globalThis.fetch;
    const receivers: unknown[] = [];
    const liveCatalog = createLiveCatalogWithMiterLive();

    const receiverCheckingFetch = function (
      this: unknown,
      _input: string | URL | Request,
      _init?: RequestInit,
    ): Promise<Response> {
      receivers.push(this);
      if (this !== globalThis) {
        return Promise.reject(
          new TypeError("Failed to execute 'fetch' on 'Window': Illegal invocation"),
        );
      }
      return Promise.resolve(new Response(JSON.stringify(liveCatalog), { status: 200 }));
    };

    globalThis.fetch = receiverCheckingFetch as typeof globalThis.fetch;

    try {
      render(
        <EcosystemSwitcher currentProductId="remand" locale="en" storage={createMemoryStorage()} />,
      );

      await waitFor(() => {
        expect(receivers).toHaveLength(1);
      });
      expect(receivers[0]).toBe(globalThis);

      fireEvent.click(screen.getByRole('button', { name: 'Remand — Products' }));
      expect(await screen.findByRole('link', { name: /Miter/i })).toHaveAttribute(
        'href',
        'https://miter.judexlabs.com',
      );
      expect(screen.getAllByText('In Dev')).toHaveLength(2);
    } finally {
      globalThis.fetch = originalFetch;
    }
  });
});
