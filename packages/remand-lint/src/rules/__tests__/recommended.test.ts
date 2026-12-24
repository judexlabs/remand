import { describe, it } from 'vite-plus/test';
import { assertRuleBothEngines } from './harness.js';

const TSCONFIG_ALIAS = JSON.stringify({
  compilerOptions: {
    baseUrl: '.',
    paths: {
      '@/*': ['./src/*'],
    },
  },
});

describe('recommended rules (dual-engine: Oxlint + ESLint)', () => {
  it('no-test-doubles', async () => {
    await assertRuleBothEngines('no-test-doubles', {
      valid: [
        {
          code: 'import { vi, it, expect } from "vitest";\nit("observes", () => {\n  const obj = { fn: (x: number) => x + 1 };\n  const spy = vi.spyOn(obj, "fn");\n  expect(obj.fn(1)).toBe(2);\n  expect(spy).toHaveBeenCalledWith(1);\n});\n',
        },
        {
          code: 'const app = createApp();\nexport const run = () => app.start();\n',
          options: [{ appFactories: ['createApp'] }],
        },
        {
          filename: 'src/poly.ts',
          code: 'Object.defineProperty(Array.prototype, "custom", { value: 1 });\n',
        },
      ],
      invalid: [
        {
          code: 'import { vi } from "vitest";\nvi.mock("./dep");\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          code: 'import { vi } from "vitest";\nconst stub = vi.fn(() => 1);\nexport { stub };\n',
          errors: [{ line: 2, messageIncludes: 'Do NOT:' }],
        },
        {
          code: 'import { vi } from "vitest";\nvi.stubGlobal("fetch", () => new Response("ok"));\n',
          errors: [{ line: 2, messageIncludes: 'Fix:' }],
        },
        {
          code: 'jest.mock("./service");\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          code: 'Object.defineProperty(Fetch.prototype, "send", { value: () => null });\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          code: 'import { vi } from "vitest";\nconst obj = { fn: () => 1 };\nvi.spyOn(obj, "fn").mockReturnValue(2);\n',
          errors: [{ line: 3, messageIncludes: 'Why:' }],
        },
        {
          code: 'import { vi } from "vitest";\nconst obj = { fn: () => 1 };\nconst spy = vi.spyOn(obj, "fn");\nspy.mockImplementation(() => 2);\n',
          errors: [{ line: 4, messageIncludes: 'Why:' }],
        },
        {
          code: 'const app = createCustomApp();\nawait app.request("/health");\n',
          options: [{ appFactories: ['createCustomApp'] }],
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('no-fixed-sleep', async () => {
    await assertRuleBothEngines('no-fixed-sleep', {
      valid: [
        {
          code: 'import { vi, it } from "vitest";\nit("uses fake timers", () => {\n  vi.useFakeTimers();\n  setTimeout(() => {}, 50);\n  vi.advanceTimersByTime(50);\n});\n',
        },
        {
          code: 'import { describe, beforeEach, afterEach, it, vi } from "vitest";\ndescribe("t", () => {\n  beforeEach(() => { vi.useFakeTimers(); });\n  afterEach(() => { vi.useRealTimers(); });\n  it("ok", () => { setTimeout(() => {}, 10); });\n});\n',
        },
        {
          filename: 'src/features/ok.test.ts',
          files: {
            'tsconfig.json': TSCONFIG_ALIAS,
            'src/test-utils/signal.ts': 'export const ready = () => Promise.resolve(true);\n',
          },
          code: 'import { ready } from "@/test-utils/signal";\nawait ready();\n',
        },
        {
          filename: 'src/runtime.ts',
          code: 'setTimeout(() => {}, 50);\n',
        },
      ],
      invalid: [
        {
          code: 'setTimeout(() => {}, 50);\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          code: 'import { setTimeout as delay } from "node:timers/promises";\nawait delay(25);\n',
          errors: [{ line: 2, messageIncludes: 'Fix:' }],
        },
        {
          code: 'await Bun.sleep(20);\n',
          errors: [{ line: 1, messageIncludes: 'Do NOT:' }],
        },
        {
          code: 'await page.waitForTimeout(100);\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          code: 'await page.waitForLoadState("networkidle");\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          code: 'await page.goto("https://example.com", { waitUntil: "networkidle" });\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/rel.test.ts',
          files: {
            'src/features/helpers/sleep.ts':
              'export const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));\n',
          },
          code: 'import { sleep } from "./helpers/sleep";\nawait sleep(20);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/alias.test.ts',
          files: {
            'tsconfig.json': TSCONFIG_ALIAS,
            'src/test-utils/sleep.ts':
              'export const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));\n',
          },
          code: 'import { sleep } from "@/test-utils/sleep";\nawait sleep(20);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          code: 'import { vi, it } from "vitest";\nit("restored real timers", () => {\n  vi.useFakeTimers();\n  vi.useRealTimers();\n  setTimeout(() => {}, 10);\n});\n',
          errors: [{ line: 5, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('no-flake-masking', async () => {
    await assertRuleBothEngines('no-flake-masking', {
      valid: [
        {
          code: 'import { it, expect } from "vitest";\nit("clean", () => { expect(1).toBe(1); });\n',
        },
        {
          code: 'import { it } from "vitest";\nit("no retries", { retry: 0 }, () => {});\n',
        },
        {
          filename: 'src/http.ts',
          code: 'export const defaults = { retry: 2, timeout: 30000 };\n',
        },
      ],
      invalid: [
        {
          code: 'import { it } from "vitest";\nit("retried", { retry: 2 }, () => {});\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          code: 'import { it } from "vitest";\nit("slow", { timeout: 30000 }, () => {});\n',
          errors: [{ line: 2, messageIncludes: 'Fix:' }],
        },
        {
          filename: 'vitest.config.ts',
          code: 'export default { test: { testTimeout: 30000 } };\n',
          errors: [{ line: 1, messageIncludes: 'Do NOT:' }],
        },
        {
          code: 'jest.retryTimes(2);\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'playwright.config.ts',
          code: 'export default { retries: 2 };\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          code: 'test.slow();\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('no-unsignaled-poll', async () => {
    await assertRuleBothEngines('no-unsignaled-poll', {
      valid: [
        {
          code: 'import { it, expect } from "vitest";\nit("signals", async () => {\n  const ready = Promise.resolve(1);\n  expect(await ready).toBe(1);\n});\n',
        },
        {
          code: 'await expect.poll(() => state.status).toBe("ready");\n',
        },
        {
          code: 'while (queue.length > 0) {\n  await process(queue.pop());\n}\n',
        },
      ],
      invalid: [
        {
          code: 'await expect.poll(() => spy.mock.calls.length).toBe(1);\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          code: 'await vi.waitFor(() => expect(spy).toHaveBeenCalled());\n',
          errors: [{ line: 1, messageIncludes: 'Fix:' }],
        },
        {
          code: 'while (Date.now() < deadline) {\n  await tick();\n}\n',
          errors: [{ line: 1, messageIncludes: 'Do NOT:' }],
        },
      ],
    });
  });

  it('no-conditional-expect', async () => {
    await assertRuleBothEngines('no-conditional-expect', {
      valid: [
        {
          code: 'import { it, expect } from "vitest";\nit("flat", () => {\n  const val = 1 + 1;\n  expect(val).toBe(2);\n});\n',
        },
        {
          code: 'import { it, expect } from "vitest";\nit("helper return", () => {\n  const norm = (x: number) => { if (x < 0) return 0; return x; };\n  expect(norm(-1)).toBe(0);\n});\n',
        },
        {
          code: 'import { it, expect } from "vitest";\nit("throws", () => {\n  expect(() => { throw new Error("boom"); }).toThrow("boom");\n});\n',
        },
      ],
      invalid: [
        {
          code: 'it("if", () => {\n  if (cond) {\n    expect(val).toBe(1);\n  }\n});\n',
          errors: [{ line: 3, messageIncludes: 'Why:' }],
        },
        {
          code: 'it("ternary", () => {\n  cond ? expect(a).toBe(1) : undefined;\n});\n',
          errors: [{ line: 2, messageIncludes: 'Fix:' }],
        },
        {
          code: 'it("and", () => {\n  cond && expect(a).toBe(1);\n});\n',
          errors: [{ line: 2, messageIncludes: 'Do NOT:' }],
        },
        {
          code: 'it("catch", () => {\n  try {\n    run();\n  } catch (err) {\n    expect(err).toBeDefined();\n  }\n});\n',
          errors: [{ line: 5, messageIncludes: 'Why:' }],
        },
        {
          code: 'it("early return", () => {\n  if (!ready) {\n    return;\n  }\n  expect(ready.value).toBe(1);\n});\n',
          errors: [{ line: 5, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('no-silent-catch', async () => {
    await assertRuleBothEngines('no-silent-catch', {
      valid: [
        {
          code: 'try {\n  work();\n} catch (err) {\n  throw new Error("wrapped", { cause: err });\n}\n',
        },
        {
          code: 'await task().catch((err) => handle(err));\n',
        },
        {
          code: 'await task().then(ok, (err) => handle(err));\n',
        },
      ],
      invalid: [
        {
          code: 'try {\n  work();\n} catch {}\n',
          errors: [{ line: 3, messageIncludes: 'Why:' }],
        },
        {
          code: 'await task().catch(() => {});\n',
          errors: [{ line: 1, messageIncludes: 'Fix:' }],
        },
        {
          code: 'await task().then(ok, () => undefined);\n',
          errors: [{ line: 1, messageIncludes: 'Do NOT:' }],
        },
        {
          filename: 'src/service.ts',
          code: 'try {\n  work();\n} catch (err) { /* ignore */ }\n',
          errors: [{ line: 3, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('no-imported-mutation', async () => {
    await assertRuleBothEngines('no-imported-mutation', {
      valid: [
        {
          code: 'import { baseConfig } from "./config";\nconst local = { ...baseConfig };\nlocal.foo = 1;\nexport { local };\n',
        },
        {
          code: 'import { baseConfig } from "./config";\nconst merged = Object.assign({}, baseConfig, { foo: 1 });\nexport { merged };\n',
        },
        {
          code: 'import { baseConfig } from "./config";\nfunction run(baseConfig: { foo: number }) { baseConfig.foo = 2; }\nexport { run };\n',
        },
        {
          filename: 'src/init.ts',
          code: 'import { state } from "./state";\nstate.ready = true;\n',
        },
      ],
      invalid: [
        {
          code: 'import { importedObj } from "./shared";\nimportedObj.foo = 1;\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          code: 'import { importedObj } from "./shared";\nObject.assign(importedObj, { foo: 1 });\n',
          errors: [{ line: 2, messageIncludes: 'Fix:' }],
        },
        {
          filename: 'fixtures/data.fixture.ts',
          code: 'import { list } from "./list";\nlist.push("x");\n',
          errors: [{ line: 2, messageIncludes: 'Do NOT:' }],
        },
      ],
    });
  });

  it('no-elapsed-time-bound', async () => {
    await assertRuleBothEngines('no-elapsed-time-bound', {
      valid: [
        {
          code: 'import { vi, it, expect } from "vitest";\nit("virtual time", () => {\n  vi.useFakeTimers();\n  const start = Date.now();\n  vi.advanceTimersByTime(100);\n  expect(Date.now() - start).toBeLessThan(200);\n});\n',
        },
        {
          code: 'expect(items.length).toBeLessThan(5);\n',
        },
      ],
      invalid: [
        {
          code: 'const start = Date.now();\nexpect(Date.now() - start).toBeLessThan(100);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          code: 'const t0 = performance.now();\nconst elapsed = performance.now() - t0;\nexpect(elapsed).toBeGreaterThanOrEqual(10);\n',
          errors: [{ line: 3, messageIncludes: 'Fix:' }],
        },
      ],
    });
  });

  it('no-cold-start-in-test', async () => {
    await assertRuleBothEngines('no-cold-start-in-test', {
      valid: [
        {
          code: 'import { spawn } from "node:child_process";\nbeforeAll(() => {\n  spawn("node", ["--version"]);\n});\n',
        },
        {
          code: 'import { chromium } from "@playwright/test";\nbeforeAll(async () => {\n  await chromium.launch();\n});\n',
        },
        {
          code: 'it("regex exec", () => {\n  const m = /a/.exec("ab");\n  expect(m?.[0]).toBe("a");\n});\n',
        },
      ],
      invalid: [
        {
          code: 'import { spawn } from "node:child_process";\ntest("spawns", () => {\n  spawn("node", ["--version"]);\n});\n',
          errors: [{ line: 3, messageIncludes: 'Why:' }],
        },
        {
          code: 'import { execFile } from "node:child_process";\nit("execs", () => {\n  execFile("echo", ["hi"]);\n});\n',
          errors: [{ line: 3, messageIncludes: 'Fix:' }],
        },
        {
          code: 'import { chromium } from "@playwright/test";\nit("launches", async () => {\n  await chromium.launch();\n});\n',
          errors: [{ line: 3, messageIncludes: 'Do NOT:' }],
        },
        {
          code: 'import * as vite from "vite";\nit("builds", async () => {\n  await vite.build({});\n});\n',
          errors: [{ line: 3, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('strict-msw', async () => {
    await assertRuleBothEngines('strict-msw', {
      valid: [
        {
          code: 'import { setupServer } from "msw/node";\nconst server = setupServer();\nserver.listen({ onUnhandledRequest: "error" });\n',
        },
        {
          code: 'import { setupServer } from "msw/node";\nconst server = setupServer();\nserver.listen({ onUnhandledRequest: "error", onUnhandledFrame: "error" });\n',
        },
        {
          code: 'import { createServer } from "node:http";\nconst server = createServer();\nserver.listen(0);\n',
        },
        {
          code: 'import { setupServer } from "msw/node";\nconst server = setupServer();\nconst opts = { onUnhandledRequest: "error" as const };\nserver.listen(opts);\n',
        },
      ],
      invalid: [
        {
          code: 'import { setupServer } from "msw/node";\nconst server = setupServer();\nserver.listen();\n',
          errors: [{ line: 3, messageIncludes: 'Why:' }],
        },
        {
          code: 'import { setupServer } from "msw/node";\nconst server = setupServer();\nserver.listen({ onUnhandledRequest: "warn" });\n',
          errors: [{ line: 3, messageIncludes: 'Fix:' }],
        },
        {
          code: 'import { setupServer } from "msw/node";\nconst server = setupServer();\nserver.listen({ onUnhandledRequest: "error", onUnhandledFrame: "bypass" });\n',
          errors: [{ line: 3, messageIncludes: 'Do NOT:' }],
        },
        {
          filename: 'mocks/server.ts',
          code: 'server.listen();\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
      ],
    });
  });
});
