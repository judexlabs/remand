import fs from 'node:fs';
import path from 'node:path';
import { cloudflare } from '@cloudflare/vite-plugin';
import remandLintAll from '@judexlabs/remand-lint/oxlint/all' with { type: 'json' };
import mdx from '@mdx-js/rollup';
import tailwindcss from '@tailwindcss/vite';
import { tanstackStart } from '@tanstack/react-start/plugin/vite';
import viteReact from '@vitejs/plugin-react';
import { defineConfig, type PluginOption, type UserConfig } from 'vite-plus';
import { parseCargoWorkspaceVersion } from './src/data/cargo-version.ts';
import { createMdxOptions } from './src/lib/remark-toc.ts';

const cliVersion = parseCargoWorkspaceVersion(
  fs.readFileSync(path.resolve(import.meta.dirname, '../../Cargo.toml'), 'utf8'),
);
Reflect.set(globalThis, '__REMAND_CLI_VERSION__', cliVersion);

const sharedDefine = {
  __REMAND_CLI_VERSION__: JSON.stringify(cliVersion),
};

const sharedIgnorePatterns = [
  'dist/**',
  '.tanstack/**',
  '.wrangler/**',
  'src/routeTree.gen.ts',
  'src/components/ui/**',
  'components.json',
  'src/content/docs/**/*.mdx',
];

const srcAlias = {
  '@': path.resolve(import.meta.dirname, 'src'),
};

const isVitest = process.env['VITEST'] === 'true';

const mdxPlugin = {
  enforce: 'pre',
  ...mdx(createMdxOptions()),
} as PluginOption;

export default defineConfig(async () => {
  const { ALL_PRERENDER_ROUTES } = await import('./src/config/routes.ts');

  return {
    define: sharedDefine,
    plugins: isVitest
      ? [mdxPlugin, viteReact()]
      : [
          cloudflare({ viteEnvironment: { name: 'ssr' } }),
          tanstackStart({
            prerender: {
              enabled: true,
              crawlLinks: false,
              failOnError: true,
              autoStaticPathsDiscovery: false,
            },
            pages: ALL_PRERENDER_ROUTES.map((routePath) =>
              routePath === '/404'
                ? { path: routePath, prerender: { outputPath: '/404.html' } }
                : { path: routePath },
            ),
          }),
          mdxPlugin,
          viteReact(),
          tailwindcss(),
        ],
    resolve: {
      tsconfigPaths: true,
      alias: srcAlias,
    },
    fmt: {
      singleQuote: true,
      semi: true,
      sortPackageJson: true,
      ignorePatterns: sharedIgnorePatterns,
    },
    lint: {
      extends: [remandLintAll as NonNullable<UserConfig['lint']>],
      jsPlugins: [{ name: 'vite-plus', specifier: 'vite-plus/oxlint-plugin' }],
      options: {
        typeAware: true,
        typeCheck: true,
      },
      rules: {
        'vite-plus/prefer-vite-plus-imports': 'error',
      },
      ignorePatterns: sharedIgnorePatterns,
    },
    staged: {
      '*.{ts,tsx,js,jsx,mjs,json}': 'vp check --fix',
    },
    test: {
      passWithNoTests: true,
      projects: [
        {
          define: sharedDefine,
          resolve: {
            alias: srcAlias,
          },
          test: {
            name: 'unit',
            environment: 'jsdom',
            include: ['src/**/*.test.{ts,tsx}'],
            exclude: ['src/test/**', 'node_modules/**'],
          },
        },
        {
          define: sharedDefine,
          resolve: {
            alias: srcAlias,
          },
          test: {
            name: 'contracts',
            environment: 'node',
            include: ['src/test/**/*.test.ts'],
          },
        },
      ],
    },
  };
});
