import { describe, it } from 'vite-plus/test';
import { assertRuleBothEngines } from './harness.js';

describe('recommended rules — fix round 1 regressions (Oxlint + ESLint)', () => {
  it('no-silent-catch allows void <sideEffect()> while still flagging void 0 / void err', async () => {
    await assertRuleBothEngines('no-silent-catch', {
      valid: [
        {
          filename: 'src/service.ts',
          code: 'try {\n  work();\n} catch (err) {\n  void logger.error(err);\n}\n',
        },
        {
          code: 'await task().catch((err) => void reportError(err));\n',
        },
        {
          code: 'await task().then(ok, (err) => void reportError(err));\n',
        },
      ],
      invalid: [
        {
          filename: 'src/service.ts',
          code: 'try {\n  work();\n} catch (err) {\n  void err;\n}\n',
          errors: [{ line: 3, messageIncludes: 'Why:' }],
        },
        {
          code: 'await task().catch(() => void 0);\n',
          errors: [{ line: 1, messageIncludes: 'Fix:' }],
        },
      ],
    });
  });

  it('no-silent-catch allows return fallbacks and value-used .catch() while flagging discarded rejections', async () => {
    await assertRuleBothEngines('no-silent-catch', {
      valid: [
        {
          filename: 'src/service.ts',
          code: 'try {\n  return JSON.parse(raw);\n} catch {\n  return null;\n}\n',
        },
        {
          filename: 'src/service.ts',
          code: 'try {\n  storage.setItem("k", "v");\n} catch {\n  return;\n}\n',
        },
        {
          filename: 'src/service.ts',
          code: 'try {\n  return getValue();\n} catch {\n  return undefined;\n}\n',
        },
        {
          filename: 'src/service.ts',
          code: 'const body = await res.json().catch(() => null);\nexport { body };\n',
        },
        {
          filename: 'src/service.ts',
          code: 'writeQueue = run.catch(() => undefined);\n',
        },
        {
          filename: 'src/service.ts',
          code: 'export const load = () => fetchData().catch(() => null);\n',
        },
      ],
      invalid: [
        {
          filename: 'src/service.ts',
          code: 'try {\n  work();\n} catch {}\n',
          errors: [{ line: 3, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/service.ts',
          code: 'try {\n  work();\n} catch (err) {\n  void err;\n}\n',
          errors: [{ line: 3, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/service.ts',
          code: 'await task().catch(() => {});\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/service.ts',
          code: 'task().catch(() => null);\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/service.ts',
          code: 'void task().catch(() => undefined);\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/service.ts',
          code: 'await task().then(ok, () => undefined);\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('no-flake-masking deduplicates testTimeout and scopes vite/playwright config sections', async () => {
    await assertRuleBothEngines('no-flake-masking', {
      valid: [
        {
          filename: 'vite.config.ts',
          code: 'export default { server: { proxy: { "/api": { timeout: 5000 } } } };\n',
        },
        {
          filename: 'playwright.config.ts',
          code: 'export default { webServer: { command: "pnpm dev", timeout: 60000 } };\n',
        },
        {
          filename: 'playwright.config.ts',
          code: 'export default { webServer: [{ command: "pnpm dev", timeout: 60000 }] };\n',
        },
      ],
      invalid: [
        {
          code: 'import { it } from "vitest";\nit("single diag", { testTimeout: 30000 }, () => {});\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          code: 'import { vi } from "vitest";\nvi.setConfig({ hookTimeout: 20000 });\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'vite.config.ts',
          code: 'export default { test: { timeout: 30000 } };\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'playwright.config.ts',
          code: 'export default { webServer: { command: "dev", timeout: 60000 }, retries: 2 };\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'jest.config.ts',
          code: 'export default { testTimeout: 30000 };\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('no-fixed-sleep resolves default id / local helpers and keeps Bun.sleep & non-timer helpers flagged under fake timers', async () => {
    await assertRuleBothEngines('no-fixed-sleep', {
      valid: [
        {
          filename: 'src/features/timer-helper.test.ts',
          files: {
            'src/features/helpers/delay.ts':
              'const raw = (ms: number) => new Promise((r) => setTimeout(r, ms));\nexport default function delay(ms: number) { return raw(ms); }\n',
          },
          code: 'import { vi, it } from "vitest";\nimport delay from "./helpers/delay";\nit("fake timers allow timer helper", async () => {\n  vi.useFakeTimers();\n  await delay(10);\n});\n',
        },
      ],
      invalid: [
        {
          filename: 'src/features/default-id.test.ts',
          files: {
            'src/features/helpers/default-sleep.ts':
              'const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));\nexport default sleep;\n',
          },
          code: 'import sleep from "./helpers/default-sleep";\nawait sleep(10);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/local-hop.test.ts',
          files: {
            'src/features/helpers/indirect.ts':
              'const raw = (ms: number) => new Promise((r) => setTimeout(r, ms));\nexport const sleep = (ms: number) => raw(ms);\n',
          },
          code: 'import { sleep } from "./helpers/indirect";\nawait sleep(10);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          code: 'import { vi, it } from "vitest";\nit("bun sleep ignores fake timers", async () => {\n  vi.useFakeTimers();\n  await Bun.sleep(10);\n});\n',
          errors: [{ line: 4, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/pw-helper.test.ts',
          files: {
            'src/features/helpers/pw.ts':
              'export const pause = (page: { waitForTimeout: (n: number) => Promise<void> }) => page.waitForTimeout(50);\n',
          },
          code: 'import { vi, it } from "vitest";\nimport { pause } from "./helpers/pw";\nit("pw wait ignores fake timers", async () => {\n  vi.useFakeTimers();\n  await pause(page);\n});\n',
          errors: [{ line: 5, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/bun-helper.test.ts',
          files: {
            'src/features/helpers/bun.ts': 'export const nap = (ms: number) => Bun.sleep(ms);\n',
          },
          code: 'import { vi, it } from "vitest";\nimport { nap } from "./helpers/bun";\nit("bun helper ignores fake timers", async () => {\n  vi.useFakeTimers();\n  await nap(10);\n});\n',
          errors: [{ line: 5, messageIncludes: 'Why:' }],
        },
        {
          code: 'import { describe, beforeEach, it, vi } from "vitest";\ndescribe("cleared in setup", () => {\n  beforeEach(() => {\n    vi.useFakeTimers();\n    vi.useRealTimers();\n  });\n  it("runs with real timers", () => {\n    setTimeout(() => {}, 10);\n  });\n});\n',
          errors: [{ line: 8, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('no-fixed-sleep ignores production timer factories and failure deadline guards while flagging sleep wrappers', async () => {
    const tsconfigAlias = JSON.stringify({
      compilerOptions: {
        baseUrl: '.',
        paths: {
          '@/*': ['./src/*'],
        },
      },
    });
    await assertRuleBothEngines('no-fixed-sleep', {
      valid: [
        {
          filename: 'src/features/client-abort.test.ts',
          files: {
            'src/features/client.ts':
              'export function createClient() {\n  const controller = new AbortController();\n  const timer = setTimeout(() => controller.abort(), 5000);\n  return { controller, timer };\n}\n',
          },
          code: 'import { createClient } from "./client";\nconst client = createClient();\nvoid client;\n',
        },
        {
          filename: 'src/features/client-heartbeat.test.ts',
          files: {
            'src/features/heartbeat.ts':
              'export function createClient(ping: () => void) {\n  return setTimeout(() => ping(), 1000);\n}\n',
          },
          code: 'import { createClient } from "./heartbeat";\ncreateClient(() => {});\n',
        },
        {
          filename: 'src/features/deadline-guard.test.ts',
          code: 'await new Promise((resolve, reject) => {\n  const timer = setTimeout(() => {\n    cleanup();\n    reject(new Error("timeout"));\n  }, 5000);\n  onEvent(resolve);\n  void timer;\n});\n',
        },
        {
          filename: 'src/features/node-timers-named-factory.test.ts',
          files: {
            'src/features/node-timers-client.ts':
              'import { setTimeout } from "node:timers";\nexport function createClient() {\n  const controller = new AbortController();\n  const timer = setTimeout(() => controller.abort(), 5000);\n  return { controller, timer };\n}\n',
          },
          code: 'import { createClient } from "./node-timers-client";\nconst client = createClient();\nvoid client;\n',
        },
        {
          filename: 'src/features/node-timers-default-factory.test.ts',
          files: {
            'src/features/node-timers-default.ts':
              'import timers from "node:timers";\nexport function createClient(ping: () => void) {\n  return timers.setTimeout(() => ping(), 1000);\n}\n',
          },
          code: 'import { createClient } from "./node-timers-default";\ncreateClient(() => {});\n',
        },
        {
          filename: 'src/features/node-timers-ns-factory.test.ts',
          files: {
            'src/features/node-timers-ns.ts':
              'import * as timers from "node:timers";\nexport function createClient() {\n  const controller = new AbortController();\n  return timers.setTimeout(() => controller.abort(), 5000);\n}\n',
          },
          code: 'import { createClient } from "./node-timers-ns";\ncreateClient();\n',
        },
        {
          filename: 'src/features/node-timers-deadline-guard.test.ts',
          code: 'import { setTimeout } from "node:timers";\nawait new Promise((resolve, reject) => {\n  const timer = setTimeout(() => {\n    cleanup();\n    reject(new Error("timeout"));\n  }, 5000);\n  onEvent(resolve);\n  void timer;\n});\n',
        },
        {
          filename: 'src/features/node-timers-default-deadline-guard.test.ts',
          code: 'import timers from "node:timers";\nconst controller = new AbortController();\ntimers.setTimeout(() => controller.abort(), 5000);\n',
        },
      ],
      invalid: [
        {
          filename: 'src/features/direct-promise-sleep.test.ts',
          code: 'await new Promise((resolve) => setTimeout(resolve, 15));\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/direct-callback-timer.test.ts',
          code: 'setTimeout(() => done(), 10);\n',
          errors: [{ line: 1, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/node-timers-direct-callback.test.ts',
          code: 'import { setTimeout } from "node:timers";\nsetTimeout(() => done(), 10);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/node-timers-sleep-wrapper.test.ts',
          files: {
            'src/features/helpers/node-timers-sleep.ts':
              'import { setTimeout as schedule } from "node:timers";\nexport const sleep = (ms: number) => new Promise((resolve) => schedule(resolve, ms));\n',
          },
          code: 'import { sleep } from "./helpers/node-timers-sleep";\nawait sleep(10);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/timers-promises-helper.test.ts',
          files: {
            'src/features/helpers/timers-promises.ts':
              'import { setTimeout as delay } from "node:timers/promises";\nexport const wait = (ms: number) => delay(ms);\n',
          },
          code: 'import { wait } from "./helpers/timers-promises";\nawait wait(10);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/timers-promises-direct.test.ts',
          code: 'import { setTimeout } from "node:timers/promises";\nawait setTimeout(10);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/rel-sleep-wrapper.test.ts',
          files: {
            'src/features/helpers/sleep.ts':
              'export const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));\n',
          },
          code: 'import { sleep } from "./helpers/sleep";\nawait sleep(10);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/alias-pause-wrapper.test.ts',
          files: {
            'tsconfig.json': tsconfigAlias,
            'src/test-utils/pause.ts':
              'export const pause = (ms: number) => new Promise((r) => {\n  setTimeout(() => r(undefined), ms);\n});\n',
          },
          code: 'import { pause } from "@/test-utils/pause";\nawait pause(10);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('no-fixed-sleep ignores cancellable clearTimeout guards and DI default sleep params while flagging unguarded sleeps', async () => {
    await assertRuleBothEngines('no-fixed-sleep', {
      valid: [
        {
          filename: 'src/features/with-timeout.test.ts',
          files: {
            'src/features/with-timeout.ts':
              'export async function withTimeout<T>(work: Promise<T>, ms: number): Promise<T | null> {\n  let timer: ReturnType<typeof setTimeout> | undefined;\n  try {\n    return await Promise.race([\n      work,\n      new Promise<null>((resolve) => {\n        timer = setTimeout(() => resolve(null), ms);\n      }),\n    ]);\n  } finally {\n    if (timer !== undefined) clearTimeout(timer);\n  }\n}\n',
          },
          code: 'import { withTimeout } from "./with-timeout";\nconst result = await withTimeout(Promise.resolve("ok"), 50);\nvoid result;\n',
        },
        {
          filename: 'src/features/close-socket.test.ts',
          files: {
            'src/features/close-socket.ts':
              'export function closeSocketGracefully(ws: { terminate: () => void; once: (ev: string, cb: () => void) => void }, ms: number): Promise<void> {\n  return new Promise((resolve) => {\n    const timer = setTimeout(() => {\n      ws.terminate();\n      resolve();\n    }, ms);\n    ws.once("close", () => {\n      clearTimeout(timer);\n      resolve();\n    });\n  });\n}\n',
          },
          code: 'import { closeSocketGracefully } from "./close-socket";\nawait closeSocketGracefully({ terminate: () => {}, once: (_ev, cb) => cb() }, 100);\n',
        },
        {
          filename: 'src/features/di-sleep-factory.test.ts',
          files: {
            'src/features/manager.ts':
              'export function createManager(\n  sleep = (ms: number) => new Promise<void>((resolve) => { setTimeout(resolve, ms); }),\n) {\n  return async (ms: number) => { await sleep(ms); };\n}\n',
          },
          code: 'import { createManager } from "./manager";\nconst custom = createManager(async () => {});\nconst defaulted = createManager();\nvoid custom;\nvoid defaulted;\n',
        },
      ],
      invalid: [
        {
          filename: 'src/features/unguarded-sleep-wrapper.test.ts',
          files: {
            'src/features/helpers/unguarded-sleep.ts':
              'export const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));\n',
          },
          code: 'import { sleep } from "./helpers/unguarded-sleep";\nawait sleep(10);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/clear-timeout-scope.test.ts',
          files: {
            'src/features/helpers/scoped-guard.ts':
              'const delay = (ms: number) => new Promise((r) => setTimeout(r, ms));\nexport async function guardedWithUnscopedDelay(abort: () => void) {\n  const timer = setTimeout(() => abort(), 1000);\n  try {\n    await delay(10);\n  } finally {\n    clearTimeout(timer);\n  }\n}\n',
          },
          code: 'import { guardedWithUnscopedDelay } from "./helpers/scoped-guard";\nawait guardedWithUnscopedDelay(() => {});\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/timers-promises-with-clear.test.ts',
          files: {
            'src/features/helpers/tp-with-clear.ts':
              'import { setTimeout as delay } from "node:timers/promises";\nexport async function pauseWithClear(ms: number) {\n  const timer = setTimeout(() => {}, ms);\n  try {\n    await delay(ms);\n  } finally {\n    clearTimeout(timer);\n  }\n}\n',
          },
          code: 'import { pauseWithClear } from "./helpers/tp-with-clear";\nawait pauseWithClear(10);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          filename: 'src/features/bun-sleep-with-clear.test.ts',
          files: {
            'src/features/helpers/bun-with-clear.ts':
              'export async function bunPauseWithClear(ms: number) {\n  const timer = setTimeout(() => {}, ms);\n  try {\n    await Bun.sleep(ms);\n  } finally {\n    clearTimeout(timer);\n  }\n}\n',
          },
          code: 'import { bunPauseWithClear } from "./helpers/bun-with-clear";\nawait bunPauseWithClear(10);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('no-conditional-expect flags expect after guarded return inside a loop', async () => {
    await assertRuleBothEngines('no-conditional-expect', {
      valid: [
        {
          code: 'it("nested helper return in loop", () => {\n  for (const item of items) {\n    const check = (x: number) => { if (x > 0) return true; return false; };\n    void check(item);\n  }\n  expect(items.length).toBeGreaterThan(0);\n});\n',
        },
      ],
      invalid: [
        {
          code: 'it("return inside loop", () => {\n  for (const x of items) {\n    if (x.ok) return;\n  }\n  expect(found).toBe(true);\n});\n',
          errors: [{ line: 5, messageIncludes: 'Why:' }],
        },
        {
          code: 'it("switch return inside loop", () => {\n  for (const x of items) {\n    switch (x.kind) {\n      case "skip":\n        return;\n    }\n  }\n  expect(found).toBe(true);\n});\n',
          errors: [{ line: 8, messageIncludes: 'Why:' }],
        },
      ],
    });
  });

  it('strict-msw resolves objectConsts before checking unknown server receiver', async () => {
    await assertRuleBothEngines('strict-msw', {
      valid: [
        {
          code: 'const opts = { onUnhandledRequest: "error" as const };\nserver.listen(opts);\n',
        },
      ],
      invalid: [
        {
          code: 'const opts = { onUnhandledRequest: "warn" as const };\nserver.listen(opts);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
        {
          code: 'const opts = { onUnhandledRequest: "error" as const, onUnhandledFrame: "bypass" as const };\nserver.listen(opts);\n',
          errors: [{ line: 2, messageIncludes: 'Why:' }],
        },
      ],
    });
  });
});
