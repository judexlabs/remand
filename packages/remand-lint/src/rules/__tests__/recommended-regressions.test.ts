import { describe, it } from "vitest";
import { assertRuleBothEngines } from "./harness.js";

describe("recommended rules — fix round 1 regressions (Oxlint + ESLint)", () => {
  it("no-silent-catch allows void <sideEffect()> while still flagging void 0 / void err", async () => {
    await assertRuleBothEngines("no-silent-catch", {
      valid: [
        {
          filename: "src/service.ts",
          code: "try {\n  work();\n} catch (err) {\n  void logger.error(err);\n}\n",
        },
        {
          code: "await task().catch((err) => void reportError(err));\n",
        },
        {
          code: "await task().then(ok, (err) => void reportError(err));\n",
        },
      ],
      invalid: [
        {
          filename: "src/service.ts",
          code: "try {\n  work();\n} catch (err) {\n  void err;\n}\n",
          errors: [{ line: 3, messageIncludes: "Why:" }],
        },
        {
          code: "await task().catch(() => void 0);\n",
          errors: [{ line: 1, messageIncludes: "Fix:" }],
        },
      ],
    });
  });

  it("no-flake-masking deduplicates testTimeout and scopes vite/playwright config sections", async () => {
    await assertRuleBothEngines("no-flake-masking", {
      valid: [
        {
          filename: "vite.config.ts",
          code: 'export default { server: { proxy: { "/api": { timeout: 5000 } } } };\n',
        },
        {
          filename: "playwright.config.ts",
          code: 'export default { webServer: { command: "pnpm dev", timeout: 60000 } };\n',
        },
        {
          filename: "playwright.config.ts",
          code: 'export default { webServer: [{ command: "pnpm dev", timeout: 60000 }] };\n',
        },
      ],
      invalid: [
        {
          code: 'import { it } from "vitest";\nit("single diag", { testTimeout: 30000 }, () => {});\n',
          errors: [{ line: 2, messageIncludes: "Why:" }],
        },
        {
          code: 'import { vi } from "vitest";\nvi.setConfig({ hookTimeout: 20000 });\n',
          errors: [{ line: 2, messageIncludes: "Why:" }],
        },
        {
          filename: "vite.config.ts",
          code: "export default { test: { timeout: 30000 } };\n",
          errors: [{ line: 1, messageIncludes: "Why:" }],
        },
        {
          filename: "playwright.config.ts",
          code: 'export default { webServer: { command: "dev", timeout: 60000 }, retries: 2 };\n',
          errors: [{ line: 1, messageIncludes: "Why:" }],
        },
        {
          filename: "jest.config.ts",
          code: "export default { testTimeout: 30000 };\n",
          errors: [{ line: 1, messageIncludes: "Why:" }],
        },
      ],
    });
  });

  it("no-fixed-sleep resolves default id / local helpers and keeps Bun.sleep & non-timer helpers flagged under fake timers", async () => {
    await assertRuleBothEngines("no-fixed-sleep", {
      valid: [
        {
          filename: "src/features/timer-helper.test.ts",
          files: {
            "src/features/helpers/delay.ts":
              "const raw = (ms: number) => new Promise((r) => setTimeout(r, ms));\nexport default function delay(ms: number) { return raw(ms); }\n",
          },
          code: 'import { vi, it } from "vitest";\nimport delay from "./helpers/delay";\nit("fake timers allow timer helper", async () => {\n  vi.useFakeTimers();\n  await delay(10);\n});\n',
        },
      ],
      invalid: [
        {
          filename: "src/features/default-id.test.ts",
          files: {
            "src/features/helpers/default-sleep.ts":
              "const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));\nexport default sleep;\n",
          },
          code: 'import sleep from "./helpers/default-sleep";\nawait sleep(10);\n',
          errors: [{ line: 2, messageIncludes: "Why:" }],
        },
        {
          filename: "src/features/local-hop.test.ts",
          files: {
            "src/features/helpers/indirect.ts":
              "const raw = (ms: number) => new Promise((r) => setTimeout(r, ms));\nexport const sleep = (ms: number) => raw(ms);\n",
          },
          code: 'import { sleep } from "./helpers/indirect";\nawait sleep(10);\n',
          errors: [{ line: 2, messageIncludes: "Why:" }],
        },
        {
          code: 'import { vi, it } from "vitest";\nit("bun sleep ignores fake timers", async () => {\n  vi.useFakeTimers();\n  await Bun.sleep(10);\n});\n',
          errors: [{ line: 4, messageIncludes: "Why:" }],
        },
        {
          filename: "src/features/pw-helper.test.ts",
          files: {
            "src/features/helpers/pw.ts":
              "export const pause = (page: { waitForTimeout: (n: number) => Promise<void> }) => page.waitForTimeout(50);\n",
          },
          code: 'import { vi, it } from "vitest";\nimport { pause } from "./helpers/pw";\nit("pw wait ignores fake timers", async () => {\n  vi.useFakeTimers();\n  await pause(page);\n});\n',
          errors: [{ line: 5, messageIncludes: "Why:" }],
        },
        {
          filename: "src/features/bun-helper.test.ts",
          files: {
            "src/features/helpers/bun.ts":
              "export const nap = (ms: number) => Bun.sleep(ms);\n",
          },
          code: 'import { vi, it } from "vitest";\nimport { nap } from "./helpers/bun";\nit("bun helper ignores fake timers", async () => {\n  vi.useFakeTimers();\n  await nap(10);\n});\n',
          errors: [{ line: 5, messageIncludes: "Why:" }],
        },
        {
          code: 'import { describe, beforeEach, it, vi } from "vitest";\ndescribe("cleared in setup", () => {\n  beforeEach(() => {\n    vi.useFakeTimers();\n    vi.useRealTimers();\n  });\n  it("runs with real timers", () => {\n    setTimeout(() => {}, 10);\n  });\n});\n',
          errors: [{ line: 8, messageIncludes: "Why:" }],
        },
      ],
    });
  });

  it("no-conditional-expect flags expect after guarded return inside a loop", async () => {
    await assertRuleBothEngines("no-conditional-expect", {
      valid: [
        {
          code: 'it("nested helper return in loop", () => {\n  for (const item of items) {\n    const check = (x: number) => { if (x > 0) return true; return false; };\n    void check(item);\n  }\n  expect(items.length).toBeGreaterThan(0);\n});\n',
        },
      ],
      invalid: [
        {
          code: 'it("return inside loop", () => {\n  for (const x of items) {\n    if (x.ok) return;\n  }\n  expect(found).toBe(true);\n});\n',
          errors: [{ line: 5, messageIncludes: "Why:" }],
        },
        {
          code: 'it("switch return inside loop", () => {\n  for (const x of items) {\n    switch (x.kind) {\n      case "skip":\n        return;\n    }\n  }\n  expect(found).toBe(true);\n});\n',
          errors: [{ line: 8, messageIncludes: "Why:" }],
        },
      ],
    });
  });

  it("strict-msw resolves objectConsts before checking unknown server receiver", async () => {
    await assertRuleBothEngines("strict-msw", {
      valid: [
        {
          code: 'const opts = { onUnhandledRequest: "error" as const };\nserver.listen(opts);\n',
        },
      ],
      invalid: [
        {
          code: 'const opts = { onUnhandledRequest: "warn" as const };\nserver.listen(opts);\n',
          errors: [{ line: 2, messageIncludes: "Why:" }],
        },
        {
          code: 'const opts = { onUnhandledRequest: "error" as const, onUnhandledFrame: "bypass" as const };\nserver.listen(opts);\n',
          errors: [{ line: 2, messageIncludes: "Why:" }],
        },
      ],
    });
  });
});
