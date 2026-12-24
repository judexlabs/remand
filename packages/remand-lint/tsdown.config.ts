import { defineConfig } from 'tsdown';

export default defineConfig({
  entry: {
    index: 'src/index.ts',
    eslint: 'src/eslint-configs.ts',
  },
  format: ['esm'],
  fixedExtension: false,
  dts: true,
  clean: true,
  target: 'node22',
  deps: {
    neverBundle: ['@babel/parser', '@oxlint/plugins', 'oxc-resolver', 'zod'],
  },
});
