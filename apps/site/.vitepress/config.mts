import fs from 'node:fs';
import path from 'node:path';
import { defineConfig, type DefaultTheme } from 'vitepress';
import { parseCargoWorkspaceVersion } from '../src/data/cargo-version.ts';
import { tokenizeCjkAndLatin } from './lib/search-tokenize.ts';

const siteRoot = path.resolve(import.meta.dirname, '..');
const cliVersion = parseCargoWorkspaceVersion(
  fs.readFileSync(path.resolve(siteRoot, '../../Cargo.toml'), 'utf8'),
);

// WHY: site-data.ts reads __REMAND_CLI_VERSION__ from globalThis when loaded in Node before Vite define applies.
Reflect.set(globalThis, '__REMAND_CLI_VERSION__', cliVersion);

const [{ getSidebarGroups }, { SITE_CONFIG }, { toDocsPath }, { buildTransformHead }] =
  await Promise.all([
    import('../src/config/docs.ts'),
    import('../src/config/site.ts'),
    import('../src/i18n/urls.ts'),
    import('./lib/head.ts'),
  ]);

const OG_IMAGE_ALT = 'Remand — Standalone agent-first lint & format gate by Judex Labs';

// WHY: VitePress isActive() normalizes */index.md to a trailing slash; match directory-index sidebar links so aria-current and usePrevNext stay accurate.
function toSidebarLink(slug: string, locale: 'en' | 'zh-cn'): string {
  const base = toDocsPath(slug, locale);
  const indexCandidate = path.resolve(siteRoot, base.slice(1), 'index.md');
  return indexCandidate.startsWith(`${siteRoot}${path.sep}`) && fs.existsSync(indexCandidate)
    ? `${base}/`
    : base;
}

function buildSidebar(locale: 'en' | 'zh-cn'): DefaultTheme.SidebarItem[] {
  return getSidebarGroups().map((group) => ({
    text: group.label[locale],
    collapsed: false,
    items: group.items.map((item) => ({
      text: item.label[locale],
      link: toSidebarLink(item.slug, locale),
    })),
  }));
}

export default defineConfig({
  srcDir: '.',
  outDir: 'dist',
  cacheDir: '.vitepress/cache',
  cleanUrls: true,
  lastUpdated: false,
  // WHY: VitePress client pathToFile resolves slashless dir links via *_index.md; build dead-link checker skips /index.
  ignoreDeadLinks: [
    (url) => {
      if (!url.startsWith('/') || url.endsWith('/')) {
        return false;
      }
      const candidate = path.resolve(siteRoot, url.slice(1), 'index.md');
      return candidate.startsWith(`${siteRoot}${path.sep}`) && fs.existsSync(candidate);
    },
  ],
  srcExclude: ['src/**', 'test/**', 'scripts/**', 'public/**', 'README.md', 'AGENTS.md'],
  head: [
    ['link', { rel: 'icon', type: 'image/svg+xml', href: '/favicon.svg' }],
    ['link', { rel: 'apple-touch-icon', href: '/apple-touch-icon.png' }],
  ],
  transformHead(context) {
    return buildTransformHead(
      {
        relativePath: context.pageData.relativePath,
        title: context.title || context.pageData.title,
        description: context.description || context.pageData.description,
      },
      SITE_CONFIG.siteUrl,
      OG_IMAGE_ALT,
    );
  },
  async buildEnd(siteConfig) {
    const { emitStaticEndpoints } = await import('./lib/llms.ts');
    await emitStaticEndpoints(siteConfig.outDir, siteConfig.root);
  },
  locales: {
    root: {
      label: 'English',
      lang: 'en',
      title: 'Remand',
      description: 'Standalone agent-first lint & format gate by Judex Labs.',
      themeConfig: {
        nav: [
          { text: 'Docs', link: '/docs' },
          { text: 'Judex Labs', link: SITE_CONFIG.orgHomeUrl },
          { text: 'GitHub', link: SITE_CONFIG.repoUrl },
        ],
        sidebar: {
          '/docs': buildSidebar('en'),
        },
        outline: { level: [2, 3], label: 'On this page' },
        socialLinks: [{ icon: 'github', link: SITE_CONFIG.repoUrl }],
      },
    },
    'zh-cn': {
      label: '简体中文',
      lang: 'zh-CN',
      link: '/zh-cn',
      title: 'Remand',
      description: '独立运行的 Agent 优先静态校验与格式化门禁。',
      themeConfig: {
        nav: [
          { text: '文档', link: '/zh-cn/docs' },
          { text: 'Judex Labs', link: `${SITE_CONFIG.orgHomeUrl}/zh-cn` },
          { text: 'GitHub', link: SITE_CONFIG.repoUrl },
        ],
        sidebar: {
          '/zh-cn/docs': buildSidebar('zh-cn'),
        },
        outline: { level: [2, 3], label: '本页目录' },
        docFooter: { prev: '上一页', next: '下一页' },
        returnToTopLabel: '返回顶部',
        sidebarMenuLabel: '菜单',
        darkModeSwitchLabel: '外观',
        langMenuLabel: '切换语言',
        socialLinks: [{ icon: 'github', link: SITE_CONFIG.repoUrl }],
      },
    },
  },
  themeConfig: {
    search: {
      provider: 'local',
      options: {
        miniSearch: {
          options: {
            tokenize: tokenizeCjkAndLatin,
          },
          searchOptions: {
            fuzzy: 0.2,
            prefix: true,
            boost: { title: 4, text: 2, titles: 1 },
          },
        },
        locales: {
          'zh-cn': {
            translations: {
              button: { buttonText: '搜索文档', buttonAriaLabel: '搜索文档' },
              modal: {
                displayDetails: '显示详细列表',
                resetButtonTitle: '清除查询条件',
                backButtonTitle: '关闭搜索',
                noResultsText: '未找到相关结果',
                footer: {
                  selectText: '选择',
                  navigateText: '切换',
                  closeText: '关闭',
                },
              },
            },
          },
        },
      },
    },
  },
  vite: {
    define: {
      __REMAND_CLI_VERSION__: JSON.stringify(cliVersion),
    },
    resolve: {
      alias: {
        '@': path.resolve(siteRoot, 'src'),
      },
    },
  },
});
