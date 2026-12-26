import fs from 'node:fs';
import path from 'node:path';
import { defineConfig } from 'vite-plus';
import { parseCargoWorkspaceVersion } from './src/data/cargo-version.ts';

const cliVersion = parseCargoWorkspaceVersion(
  fs.readFileSync(path.resolve(import.meta.dirname, '../../Cargo.toml'), 'utf8'),
);

const sharedDefine = {
  __REMAND_CLI_VERSION__: JSON.stringify(cliVersion),
};

const srcAlias = {
  '@': path.resolve(import.meta.dirname, 'src'),
};

export default defineConfig({
  define: sharedDefine,
  resolve: {
    tsconfigPaths: true,
    alias: srcAlias,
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
});
