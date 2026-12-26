import path from 'node:path';
import { defineConfig } from 'vite-plus';

const srcAlias = {
  '@': path.resolve(import.meta.dirname, 'src'),
};

export default defineConfig({
  resolve: {
    tsconfigPaths: true,
    alias: srcAlias,
  },
  test: {
    passWithNoTests: true,
    projects: [
      {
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
