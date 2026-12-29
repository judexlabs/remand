import fs from 'node:fs';
import path from 'node:path';
import remandLintAll from '@judexlabs/remand-lint/oxlint/all' with { type: 'json' };
import { defineConfig, type UserConfig } from 'vite-plus';
import { parseCargoWorkspaceVersion } from './src/data/cargo-version.ts';

const cliVersion = parseCargoWorkspaceVersion(
  fs.readFileSync(path.resolve(import.meta.dirname, '../../Cargo.toml'), 'utf8'),
);
Reflect.set(globalThis, '__REMAND_CLI_VERSION__', cliVersion);

const sharedDefine = {
  __REMAND_CLI_VERSION__: JSON.stringify(cliVersion),
};

const sharedIgnorePatterns = [
  'dist/**',
  '.vitepress/cache/**',
  '.vitepress/dist/**',
  '.tanstack/**',
  '.wrangler/**',
  'src/routeTree.gen.ts',
  'src/components/ui/**',
  'components.json',
  'src/content/docs/**/*.mdx',
  'docs/**/*.md',
  'zh-cn/**/*.md',
];

const srcAlias = {
  '@': path.resolve(import.meta.dirname, 'src'),
};

export default defineConfig({
  define: sharedDefine,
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
    environment: 'node',
    include: ['test/**/*.test.ts'],
  },
});
