# `@judexlabs/remand-lint`

Zero-compromise honesty, test-integrity, type-safety, and layout lint rules for Oxlint, Vite+, and ESLint v9+.

Part of [Remand](https://github.com/judexlabs/remand) — the agent-first verification gate that wraps native linters, formatters, and test runners.

## Install

```bash
pnpm add -D @judexlabs/remand-lint
```

## Usage

### Vite+ / Oxlint

Available JSON presets:

- `@judexlabs/remand-lint/oxlint/recommended`
- `@judexlabs/remand-lint/oxlint/strict`
- `@judexlabs/remand-lint/oxlint/layout`
- `@judexlabs/remand-lint/oxlint/all`

```ts
import { defineConfig } from "vite-plus";
import remandLintStrict from "@judexlabs/remand-lint/oxlint/strict" with { type: "json" };

export default defineConfig({
  lint: {
    extends: [remandLintStrict],
  },
});
```

### ESLint v9+ Flat Config

```js
import { recommended, strict, layout, all } from "@judexlabs/remand-lint/eslint";

export default [strict];
```

## Presets & Rules (15)

- **`recommended` (`RMD-TS-001`..`010`):** `no-test-doubles`, `no-fixed-sleep`, `no-flake-masking`, `no-unsignaled-poll`, `no-conditional-expect`, `no-silent-catch`, `no-imported-mutation`, `no-elapsed-time-bound`, `no-cold-start-in-test`, `strict-msw`.
- **`strict` (adds `RMD-TS-011`..`013`):** `no-double-type-assertion`, `no-unsafe-type-escape`, `contract-comments`.
- **`layout` (`RMD-TS-014`..`015`):** `max-exports-per-module`, `package-exports`.
- **`all`:** all 15 rules.

## License

MIT — see [LICENSE](./LICENSE).
