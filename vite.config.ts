import remandLintAll from '@judexlabs/remand-lint/oxlint/all' with { type: 'json' };
import { defineConfig, type UserConfig } from 'vite-plus';

export default defineConfig({
  fmt: {
    singleQuote: true,
    semi: true,
    sortPackageJson: true,
    ignorePatterns: [
      '**/dist/**',
      '**/target/**',
      '**/node_modules/**',
      'Cargo.toml',
      'apps/site/dist/**',
      'apps/site/.tanstack/**',
      'apps/site/.wrangler/**',
      'apps/site/src/routeTree.gen.ts',
      'apps/site/src/components/ui/**',
      'apps/site/components.json',
      'apps/site/src/content/docs/**/*.mdx',
    ],
  },
  lint: {
    ignorePatterns: [
      '**/dist/**',
      '**/target/**',
      '**/node_modules/**',
      'apps/site/dist/**',
      'apps/site/.tanstack/**',
      'apps/site/.wrangler/**',
      'apps/site/src/routeTree.gen.ts',
      'apps/site/src/components/ui/**',
      'apps/site/components.json',
      'apps/site/src/content/docs/**/*.mdx',
    ],
    extends: [remandLintAll as NonNullable<UserConfig['lint']>],
    jsPlugins: [{ name: 'vite-plus', specifier: 'vite-plus/oxlint-plugin' }],
    options: {
      typeAware: true,
      typeCheck: true,
    },
    rules: {
      'vite-plus/prefer-vite-plus-imports': 'error',
    },
    overrides: [
      {
        files: ['packages/remand-lint/src/index.ts'],
        rules: {
          'remand-lint/max-exports-per-module': ['error', { max: 7 }],
        },
      },
      {
        files: ['packages/remand-lint/src/lib/comments.ts'],
        rules: {
          'remand-lint/max-exports-per-module': ['error', { max: 11 }],
        },
      },
      {
        files: ['packages/remand-lint/src/lib/rule-utils.ts'],
        rules: {
          'remand-lint/max-exports-per-module': ['error', { max: 24 }],
        },
      },
      {
        files: ['tools/release/src/release-io.ts'],
        rules: {
          'remand-lint/max-exports-per-module': ['error', { max: 11 }],
        },
      },
      {
        files: ['tools/release/src/semver.ts'],
        rules: {
          'remand-lint/max-exports-per-module': ['error', { max: 7 }],
        },
      },
    ],
  },
  staged: {
    '*.{ts,tsx,js,jsx,mjs,json}': 'vp check --fix',
  },
});
