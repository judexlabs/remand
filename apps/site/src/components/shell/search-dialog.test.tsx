import '@testing-library/jest-dom/vitest';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vite-plus/test';
import { normalizeSafeDocsUrl } from '@/components/rubric/docs/search-helpers';
import { SearchDialog, type PagefindModule } from './search-dialog';

afterEach(() => {
  cleanup();
});

function createFakePagefind(
  items: ReadonlyArray<{
    readonly id: string;
    readonly url: string;
    readonly title: string;
    readonly section?: string;
    readonly product?: string;
    readonly excerpt?: string;
  }>,
  calls?: { init: number; queries: string[] },
): PagefindModule {
  return {
    init: () => {
      if (calls) {
        calls.init += 1;
      }
    },
    search: async (query: string) => {
      if (calls) {
        calls.queries.push(query);
      }

      return {
        results: items.map((item) => ({
          id: item.id,
          data: async () => ({
            url: item.url,
            excerpt: item.excerpt,
            meta: {
              title: item.title,
              section: item.section,
              product: item.product,
            },
          }),
        })),
      };
    },
  };
}

describe('SearchDialog', () => {
  it('does not load Pagefind while closed', () => {
    let loads = 0;

    render(
      <SearchDialog
        open={false}
        onOpenChange={() => {}}
        locale="en"
        loadPagefind={async () => {
          loads += 1;
          return createFakePagefind([]);
        }}
      />,
    );

    expect(loads).toBe(0);
  });

  it('filters results to active locale, prefers meta.section over product, highlights safely, and navigates via keyboard', async () => {
    const calls = { init: 0, queries: [] as string[] };
    const navigated: string[] = [];
    const openStates: boolean[] = [];

    const fakePagefind = createFakePagefind(
      [
        {
          id: 'zh-1',
          url: '/zh-cn/docs/rules/index.html',
          title: '规则参考',
          section: 'Docs',
          excerpt: '确定性 <mark>ratchet</mark> 规则',
        },
        {
          id: 'en-1',
          url: '/docs/index.html',
          title: 'Remand Overview',
          section: 'Docs',
          product: 'Remand',
          excerpt: 'Run <mark>ratchet</mark> audit without <img src=x onerror=alert(1)> tokens.',
        },
        {
          id: 'en-2',
          url: '/docs/rules/built-in/',
          title: 'Built-in Guards',
          product: 'Remand',
          excerpt: 'Deterministic <mark>ratchet</mark> checks.',
        },
      ],
      calls,
    );

    render(
      <SearchDialog
        open={true}
        onOpenChange={(next) => {
          openStates.push(next);
        }}
        locale="en"
        loadPagefind={async () => fakePagefind}
        onNavigate={(url) => {
          navigated.push(url);
        }}
      />,
    );

    const input = await screen.findByRole('combobox', { name: 'Search documentation' });

    expect(input.getAttribute('aria-controls')).toBeNull();

    await waitFor(() => {
      expect(calls.init).toBe(1);
    });

    fireEvent.change(input, { target: { value: 'ratchet' } });

    const firstOption = await screen.findByRole('option', { name: /Remand Overview/i });
    const secondOption = await screen.findByRole('option', { name: /Built-in Guards/i });
    const listbox = screen.getByRole('listbox', { name: 'Search documentation' });

    expect(input.getAttribute('aria-controls')).toBe(listbox.id);

    expect(screen.queryByRole('option', { name: /规则参考/i })).toBeNull();
    expect(firstOption).toHaveTextContent('Docs');
    expect(secondOption).toHaveTextContent('Remand');
    expect(firstOption.getAttribute('aria-selected')).toBe('true');
    expect(secondOption.getAttribute('aria-selected')).toBe('false');
    expect(firstOption.querySelector('mark')?.textContent).toBe('ratchet');
    expect(firstOption.querySelector('img')).toBeNull();

    fireEvent.keyDown(input, { key: 'ArrowDown' });
    expect(secondOption.getAttribute('aria-selected')).toBe('true');

    fireEvent.keyDown(input, { key: 'Enter' });

    expect(navigated).toEqual(['/docs/rules/built-in']);
    expect(openStates).toEqual([false]);
  });

  it('shows localized unavailable message without retrying after close/reopen when loadPagefind rejects', async () => {
    let attempts = 0;
    const failingLoader = async () => {
      attempts += 1;
      throw new Error('404 /pagefind/pagefind.js');
    };

    const { rerender } = render(
      <SearchDialog
        open={true}
        onOpenChange={() => {}}
        locale="zh-cn"
        loadPagefind={failingLoader}
      />,
    );

    expect(await screen.findByRole('status')).toHaveTextContent('当前环境暂无可用搜索索引。');

    const input = screen.getByRole('combobox', { name: '搜索文档' });

    fireEvent.change(input, { target: { value: 'ratchet' } });
    expect(await screen.findByRole('status')).toHaveTextContent('当前环境暂无可用搜索索引。');
    expect(attempts).toBe(1);

    rerender(
      <SearchDialog
        open={false}
        onOpenChange={() => {}}
        locale="zh-cn"
        loadPagefind={failingLoader}
      />,
    );
    rerender(
      <SearchDialog
        open={true}
        onOpenChange={() => {}}
        locale="zh-cn"
        loadPagefind={failingLoader}
      />,
    );

    expect(await screen.findByRole('status')).toHaveTextContent('当前环境暂无可用搜索索引。');
    expect(attempts).toBe(1);
  });

  it('collapses protocol-relative leading slashes in normalizeSafeDocsUrl', () => {
    expect(normalizeSafeDocsUrl('//evil.example/foo')).toBe('/evil.example/foo');
    expect(normalizeSafeDocsUrl('///docs/rules/index.html#intro')).toBe('/docs/rules#intro');
  });

  it('shows localized empty-results status when no documents match the active locale', async () => {
    const fakePagefind = createFakePagefind([
      {
        id: 'en-only',
        url: '/docs/rules/',
        title: 'Rule Reference',
      },
    ]);

    render(
      <SearchDialog
        open={true}
        onOpenChange={() => {}}
        locale="zh-cn"
        loadPagefind={async () => fakePagefind}
      />,
    );

    const input = await screen.findByRole('combobox', { name: '搜索文档' });

    fireEvent.change(input, { target: { value: 'rules' } });

    expect(await screen.findByRole('status')).toHaveTextContent('未找到匹配的文档页面。');
  });

  it('scans past more than 40 other-locale results to surface matching active-locale pages', async () => {
    const enItems = Array.from({ length: 45 }, (_, index) => ({
      id: `en-${index}`,
      url: `/docs/page-${index}`,
      title: `English Result ${index}`,
    }));
    const zhItems = [
      {
        id: 'zh-1',
        url: '/zh-cn/docs/quick-start',
        title: 'Remand 快速开始',
        section: 'Docs',
        excerpt: '启动 <mark>check</mark>',
      },
    ];

    render(
      <SearchDialog
        open={true}
        onOpenChange={() => {}}
        locale="zh-cn"
        loadPagefind={async () => createFakePagefind([...enItems, ...zhItems])}
      />,
    );

    const input = await screen.findByRole('combobox', { name: '搜索文档' });

    fireEvent.change(input, { target: { value: 'check' } });

    expect(await screen.findByRole('option', { name: /Remand 快速开始/i })).toBeInTheDocument();
    expect(screen.queryByRole('option', { name: /English Result/i })).toBeNull();
  });

  it('ignores stale loader rejection and resolution after loadPagefind swaps', async () => {
    function createDeferred<T>() {
      let resolve!: (value: T) => void;
      let reject!: (reason?: unknown) => void;
      const promise = new Promise<T>((res, rej) => {
        resolve = res;
        reject = rej;
      });
      return { promise, resolve, reject };
    }

    const firstRejectDeferred = createDeferred<PagefindModule>();
    const secondLoaderDeferred = createDeferred<PagefindModule>();
    const staleLoaderA = () => firstRejectDeferred.promise;
    const replacementLoaderB = () => secondLoaderDeferred.promise;

    const { rerender } = render(
      <SearchDialog open={true} onOpenChange={() => {}} locale="en" loadPagefind={staleLoaderA} />,
    );

    rerender(
      <SearchDialog
        open={true}
        onOpenChange={() => {}}
        locale="en"
        loadPagefind={replacementLoaderB}
      />,
    );

    const input = await screen.findByRole('combobox', { name: 'Search documentation' });
    fireEvent.change(input, { target: { value: 'fresh' } });

    await act(async () => {
      firstRejectDeferred.reject(new Error('stale failure'));
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(screen.queryByText('Search index is unavailable in this environment.')).toBeNull();

    secondLoaderDeferred.resolve(
      createFakePagefind([
        {
          id: 'en-fresh',
          url: '/docs/quick-start',
          title: 'Fresh Index Result',
          section: 'Docs',
          excerpt: 'Loaded from <mark>fresh</mark> loader.',
        },
      ]),
    );

    expect(await screen.findByRole('option', { name: /Fresh Index Result/i })).toBeInTheDocument();
    expect(screen.queryByText('Search index is unavailable in this environment.')).toBeNull();
  });
});
