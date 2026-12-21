import { defineConfig } from "vite-plus";
import remandLintStrict from "@judexlabs/remand-lint/oxlint/strict" with { type: "json" };

export default defineConfig({
  fmt: {
    ignorePatterns: ["**/dist/**", "**/target/**", "**/node_modules/**", "Cargo.toml"],
  },
  lint: {
    ignorePatterns: ["**/dist/**", "**/target/**", "**/node_modules/**"],
    extends: [remandLintStrict],
  },
});
