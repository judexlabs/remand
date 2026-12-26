import { createMemoryHistory, createRouter, RouterProvider } from '@tanstack/react-router';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { renderToString } from 'react-dom/server';
import { afterEach, beforeEach, describe, expect, it } from 'vite-plus/test';
import { SITE_CONFIG } from '@/config/site';
import { ECOSYSTEM_CATALOG_URL, STATIC_ECOSYSTEM_CATALOG } from '@/lib/ecosystem/catalog';
import { buildPageHead } from '@/lib/head';
import { THEME_STORAGE_KEY } from '@/lib/theme-state';
import { routeTree } from '@/routeTree.gen';
import { CopyButton } from './copy-button';
import { JudexMark } from './judex-mark';
import { LocaleSwitcher } from './locale-switcher';
import { NotFoundView } from './not-found-view';
import { SiteFooter } from './site-footer';
import { SiteHeader } from './site-header';
import { ThemeProvider } from './theme-provider';
import { ThemeSwitcher } from './theme-switcher';

function createMemoryStorage(initialEntries: Record<string, string> = {}) {
  const store = new Map<string, string>(Object.entries(initialEntries));

  return {
    getItem(key: string) {
      return store.get(key) ?? null;
    },
    setItem(key: string, value: string) {
      store.set(key, value);
    },
    removeItem(key: string) {
      store.delete(key);
    },
  };
}

beforeEach(() => {
  document.documentElement.classList.remove('dark');
  document.documentElement.style.colorScheme = '';
  window.sessionStorage.clear();
});

afterEach(() => {
  cleanup();
});

describe('buildPageHead', () => {
  it('emits slashless canonical URLs anchored on remand.judexlabs.com and escaped JSON-LD', () => {
    const head = buildPageHead({
      title: 'Remand',
      description: 'Standalone agent-first lint & format gate.',
      enPath: '/',
      locale: 'en',
      jsonLd: [{ '@type': 'SoftwareApplication', name: '<Remand>' }],
    });

    const canonical = head.links.find((link) => link.rel === 'canonical');
    const alternates = head.links.filter((link) => link.rel === 'alternate');

    expect(canonical?.href).toBe('https://remand.judexlabs.com/');
    expect(alternates).toEqual([
      { rel: 'alternate', hrefLang: 'en', href: 'https://remand.judexlabs.com/' },
      { rel: 'alternate', hrefLang: 'zh-Hans', href: 'https://remand.judexlabs.com/zh-cn' },
      { rel: 'alternate', hrefLang: 'x-default', href: 'https://remand.judexlabs.com/' },
    ]);

    expect(head.scripts).toHaveLength(2);
    expect(head.scripts[1]?.children).toContain('\\u003cRemand>');
    expect(head.scripts[1]?.children).not.toContain('<Remand>');
  });

  it('normalizes zh-cn canonical URLs without double-prefixing or trailing slashes', () => {
    const head = buildPageHead({
      title: 'Rules | Remand Docs',
      description: 'Canonical Remand rules.',
      enPath: '/zh-cn/docs/rules/',
      locale: 'zh-cn',
    });

    const canonical = head.links.find((link) => link.rel === 'canonical');
    const alternates = head.links.filter((link) => link.rel === 'alternate');

    expect(canonical?.href).toBe('https://remand.judexlabs.com/zh-cn/docs/rules');
    expect(alternates).toEqual([
      { rel: 'alternate', hrefLang: 'en', href: 'https://remand.judexlabs.com/docs/rules' },
      {
        rel: 'alternate',
        hrefLang: 'zh-Hans',
        href: 'https://remand.judexlabs.com/zh-cn/docs/rules',
      },
      { rel: 'alternate', hrefLang: 'x-default', href: 'https://remand.judexlabs.com/docs/rules' },
    ]);
  });

  it('adds robots noindex and omits canonical and hreflang alternates on 404', () => {
    const head = buildPageHead({
      title: '404 — Page Not Found | Remand',
      description: 'Page not found.',
      enPath: '/404',
      locale: 'en',
      noindex: true,
    });

    const robots = head.meta.find((entry) => 'name' in entry && entry.name === 'robots');
    const ogUrl = head.meta.find((entry) => 'property' in entry && entry.property === 'og:url');

    expect(robots && 'content' in robots ? robots.content : undefined).toBe('noindex');
    expect(ogUrl).toBeUndefined();
    expect(head.links).toEqual([]);
  });
});

describe('JudexMark', () => {
  it('renders the 06B meridian split SVG geometry with dual-theme fills', () => {
    const { container } = render(<JudexMark size={20} label="Judex Labs" />);
    const svg = container.querySelector('svg');
    const paths = container.querySelectorAll('path');

    expect(svg?.getAttribute('viewBox')).toBe('0 0 100 100');
    expect(svg?.getAttribute('role')).toBe('img');
    expect(paths).toHaveLength(2);
  });
});

describe('CopyButton', () => {
  it('copies text and announces copied status outside the button', async () => {
    const copied: string[] = [];
    render(
      <CopyButton
        text="cargo install remand-cli"
        label="Copy command"
        copiedLabel="Copied"
        writeText={async (value) => {
          copied.push(value);
        }}
      />,
    );

    const button = screen.getByRole('button', { name: 'Copy command' });
    const status = screen.getByRole('status');

    expect(button.contains(status)).toBe(false);
    fireEvent.click(button);

    await waitFor(() => {
      expect(copied).toEqual(['cargo install remand-cli']);
      expect(status.textContent?.trim()).toBe('Copied');
    });
  });

  it('announces error state when clipboard rejects', async () => {
    render(
      <CopyButton
        text="https://remand.judexlabs.com"
        label="Copy URL"
        errorLabel="Copy failed"
        writeText={async () => {
          throw new Error('denied');
        }}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Copy URL' }));

    await waitFor(() => {
      expect(screen.getByRole('status').textContent?.trim()).toBe('Copy failed');
    });
  });
});

describe('LocaleSwitcher', () => {
  it('links to the exact opposite locale path with matching hreflang', () => {
    const { rerender } = render(<LocaleSwitcher locale="en" pathname="/docs/rules" />);
    const toZh = screen.getByRole('link', { name: /Switch language/i });

    expect(toZh.getAttribute('href')).toBe('/zh-cn/docs/rules');
    expect(toZh.getAttribute('hreflang')).toBe('zh-Hans');

    rerender(<LocaleSwitcher locale="zh-cn" pathname="/zh-cn/docs/rules" />);
    const toEn = screen.getByRole('link', { name: /切换语言/i });

    expect(toEn.getAttribute('href')).toBe('/docs/rules');
    expect(toEn.getAttribute('hreflang')).toBe('en');

    rerender(<LocaleSwitcher locale="en" pathname="/" />);
    expect(screen.getByRole('link', { name: /Switch language/i }).getAttribute('href')).toBe(
      '/zh-cn',
    );
  });
});

describe('ThemeSwitcher', () => {
  it('toggles .dark on documentElement and persists theme choice in judex-theme', async () => {
    const storage = createMemoryStorage();

    render(
      <ThemeProvider storage={storage}>
        <ThemeSwitcher locale="en" />
      </ThemeProvider>,
    );

    const trigger = screen.getByRole('button', { name: 'Theme' });

    fireEvent.click(trigger);
    fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Dark' }));

    await waitFor(() => {
      expect(document.documentElement.classList.contains('dark')).toBe(true);
      expect(storage.getItem(THEME_STORAGE_KEY)).toBe('dark');
    });

    fireEvent.click(trigger);
    fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Light' }));

    await waitFor(() => {
      expect(document.documentElement.classList.contains('dark')).toBe(false);
      expect(storage.getItem(THEME_STORAGE_KEY)).toBe('light');
    });

    fireEvent.click(trigger);
    fireEvent.click(await screen.findByRole('menuitemradio', { name: 'System' }));

    await waitFor(() => {
      expect(storage.getItem(THEME_STORAGE_KEY)).toBeNull();
    });
  });
});

describe('SiteHeader', () => {
  it('fetches live ecosystem.json once, never calls api/versions, uses remand active product override, and shows #install CTA only on landing', async () => {
    const originalFetch = globalThis.fetch;
    const requestedUrls: string[] = [];
    const liveCatalog = {
      ...STATIC_ECOSYSTEM_CATALOG,
      items: STATIC_ECOSYSTEM_CATALOG.items.map((item) =>
        item.id === 'miter'
          ? {
              ...item,
              status: 'live' as const,
              href: 'https://miter.judexlabs.com',
              supportsLocalePrefix: true,
            }
          : item,
      ),
    };

    globalThis.fetch = (async (input: string | URL | Request) => {
      const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
      requestedUrls.push(url);
      return new Response(JSON.stringify(liveCatalog), { status: 200 });
    }) as typeof globalThis.fetch;

    try {
      let searchOpens = 0;

      const { container, rerender } = render(
        <ThemeProvider storage={createMemoryStorage()}>
          <SiteHeader
            locale="en"
            pathname="/"
            onOpenSearch={() => {
              searchOpens += 1;
            }}
          />
        </ThemeProvider>,
      );

      await waitFor(() => {
        expect(requestedUrls).toEqual([ECOSYSTEM_CATALOG_URL]);
      });
      expect(requestedUrls.some((url) => url.includes('api/versions'))).toBe(false);

      expect(container.querySelector('header')?.hasAttribute('data-pagefind-ignore')).toBe(true);
      expect(container.querySelectorAll('select')).toHaveLength(0);
      expect(screen.getByRole('link', { name: 'Docs' }).getAttribute('href')).toBe('/docs');
      expect(screen.getByRole('link', { name: 'Install' }).getAttribute('href')).toBe('#install');

      fireEvent.click(screen.getByRole('button', { name: 'Search documentation and site' }));
      expect(searchOpens).toBe(1);

      fireEvent.click(screen.getByRole('button', { name: 'Remand — Products' }));
      const popup = await screen.findByLabelText('Judex Labs ecosystem');
      const panel = within(popup);

      expect(panel.getByRole('link', { name: /Judex Labs/i }).getAttribute('href')).toBe(
        'https://judexlabs.com',
      );
      expect(panel.getByRole('link', { name: /Remand/i }).getAttribute('href')).toBe('/');
      expect(panel.getByRole('link', { name: /Remand/i }).getAttribute('aria-current')).toBe(
        'page',
      );
      await waitFor(() => {
        expect(panel.getByRole('link', { name: /Miter/i }).getAttribute('href')).toBe(
          'https://miter.judexlabs.com',
        );
      });
      expect(panel.getAllByText('In Dev')).toHaveLength(1);
      expect(requestedUrls).toHaveLength(1);

      rerender(
        <ThemeProvider storage={createMemoryStorage()}>
          <SiteHeader locale="zh-cn" pathname="/zh-cn/docs/rules" />
        </ThemeProvider>,
      );

      expect(screen.getByRole('link', { name: '文档' }).getAttribute('aria-current')).toBe('page');
      expect(screen.queryByRole('link', { name: '安装' })).toBeNull();
    } finally {
      globalThis.fetch = originalFetch;
    }
  });
});

describe('SiteFooter', () => {
  it('marks data-pagefind-ignore and renders cross-origin org, product, docs, privacy, and support links', () => {
    const { container } = render(<SiteFooter locale="zh-cn" />);
    const footer = container.querySelector('footer');

    expect(footer?.hasAttribute('data-pagefind-ignore')).toBe(true);
    expect(screen.getByRole('link', { name: /Judex Labs/ }).getAttribute('href')).toBe(
      'https://judexlabs.com/zh-cn',
    );
    expect(screen.getByRole('link', { name: /Inquest（/ }).getAttribute('href')).toBe(
      'https://inquest.judexlabs.com/zh-cn',
    );
    expect(screen.getByRole('link', { name: /Docket/ }).getAttribute('href')).toBe(
      'https://docket.judexlabs.com',
    );
    expect(screen.getByRole('link', { name: '文档' }).getAttribute('href')).toBe('/zh-cn/docs');
    expect(screen.getByRole('link', { name: 'llms.txt' }).getAttribute('href')).toBe('/llms.txt');
    expect(screen.getByRole('link', { name: /GitHub/ }).getAttribute('href')).toBe(
      SITE_CONFIG.repoUrl,
    );
    expect(screen.getByRole('link', { name: /隐私政策/ }).getAttribute('href')).toBe(
      'https://judexlabs.com/zh-cn/privacy',
    );
    expect(screen.getByRole('link', { name: /Inquest 隐私/ }).getAttribute('href')).toBe(
      'https://judexlabs.com/zh-cn/privacy/inquest',
    );
    expect(
      screen.getByRole('link', { name: SITE_CONFIG.emails.support }).getAttribute('href'),
    ).toBe(`mailto:${SITE_CONFIG.emails.support}`);
  });
});

describe('NotFoundView', () => {
  it('renders locale-aware recovery links with data-pagefind-ignore', () => {
    const { container, rerender } = render(<NotFoundView locale="en" />);
    const section = container.querySelector('section');

    expect(section?.hasAttribute('data-pagefind-ignore')).toBe(true);
    expect(screen.getByRole('link', { name: 'Return Home' }).getAttribute('href')).toBe('/');
    expect(screen.getByRole('link', { name: 'Docs' }).getAttribute('href')).toBe('/docs');
    expect(screen.getByRole('link', { name: /Judex Labs/ }).getAttribute('href')).toBe(
      'https://judexlabs.com',
    );
    expect(screen.getByRole('link', { name: /GitHub/ }).getAttribute('href')).toBe(
      'https://github.com/judexlabs/remand',
    );

    rerender(<NotFoundView locale="zh-cn" />);
    expect(screen.getByRole('link', { name: '返回首页' }).getAttribute('href')).toBe('/zh-cn');
    expect(screen.getByRole('link', { name: '文档' }).getAttribute('href')).toBe('/zh-cn/docs');
    expect(screen.getByRole('link', { name: /Judex Labs/ }).getAttribute('href')).toBe(
      'https://judexlabs.com/zh-cn',
    );
  });

  it('emits noindex and localized 404 title without canonical or hreflang for unmatched routes', async () => {
    for (const [path, expectedTitle] of [
      ['/missing', '404 — Page Not Found | Remand'],
      ['/zh-cn/missing', '404 — 页面未找到 | Remand'],
    ] as const) {
      const router = createRouter({
        routeTree,
        history: createMemoryHistory({ initialEntries: [path] }),
      });

      await router.load();

      const html = renderToString(<RouterProvider router={router} />);
      const head = html.match(/<head>[\s\S]*?<\/head>/)?.[0] ?? '';

      expect(head).toContain(`<title>${expectedTitle}</title>`);
      expect(head.match(/<title[^>]*>/g)).toHaveLength(1);
      expect(head).toContain('<meta name="robots" content="noindex"/>');
      expect(head).not.toContain('rel="canonical"');
      expect(head).not.toContain('rel="alternate"');
    }
  });
});
