import { defineConfig } from "tsdown";

export default defineConfig({
  entry: {
    index: "src/index.ts",
    eslint: "src/eslint-configs.ts",
  },
  format: ["esm"],
  dts: true,
  clean: true,
  target: "node22",
  external: ["@babel/parser", "@oxlint/plugins", "oxc-resolver", "zod"],
});
