---
title: "@judexlabs/remand-lint Rules"
description: Setup guide for Vite+/Oxlint JSON presets and ESLint v9+ flat configs, plus full reference for all 15 JS/TS rules (RMD-TS-001 through RMD-TS-015).
---

`@judexlabs/remand-lint` provides **15 deep JS/TS static rules** for Oxlint, Vite+, and ESLint v9+. `remand` automatically installs and enables it inside its isolated `~/.remand/tools/` bundle via `[languages.ts].preset` and suppresses overlapping Tree-sitter guards to avoid duplicate diagnostics. Standalone installation remains supported for direct Oxlint, Vite+, or ESLint v9+ setups.

## Install & Configure Presets

```bash
pnpm add -D @judexlabs/remand-lint
```

### Vite+ / Oxlint

Available JSON presets:

- `@judexlabs/remand-lint/oxlint/recommended` (`RMD-TS-001`..`010`)
- `@judexlabs/remand-lint/oxlint/strict` (adds `RMD-TS-011`..`013`)
- `@judexlabs/remand-lint/oxlint/layout` (`RMD-TS-014`..`015`)
- `@judexlabs/remand-lint/oxlint/all` (all 15 rules)

```ts
import { defineConfig } from 'vite-plus';
import remandLintStrict from '@judexlabs/remand-lint/oxlint/strict' with { type: 'json' };

export default defineConfig({
  lint: {
    extends: [remandLintStrict],
  },
});
```

### ESLint v9+ Flat Config

```js
import { recommended, strict, layout, all } from '@judexlabs/remand-lint/eslint';

export default [strict];
```

## `recommended` Preset (`RMD-TS-001`..`010`)

### RMD-TS-001

<DocsBadge text="no-test-doubles" variant="note" /> `stability` · Default Action: `FIX` · Waivable: No

Test double, module mock, or global stub used in test.

- **Why:** Module mocks, `vi.fn(impl)`, global stubs, and prototype tampering test fake behavior instead of real collaborators and drift silently from production code.
- **Fix:** Use real collaborators, pure injected fakes, or boundary-level HTTP interception (`strict-msw`), and reserve spies strictly for observation.
- **Do NOT:** Mock internal modules, stub globals, or mutate prototypes to force a test green.

### RMD-TS-002

<DocsBadge text="no-fixed-sleep" variant="note" /> `stability` · Supersedes: `RMD-TST-004` · Waivable: No

Fixed wall-clock sleep in test (including via imported helper).

- **Why:** Wall-clock delays (`setTimeout`, `timers/promises`, `Bun.sleep`, `waitForTimeout`, `networkidle`, or helpers resolved via relative or `tsconfig` path aliases) mask race conditions and flake under load.
- **Fix:** Await the explicit completion signal emitted by the unit under test or use deterministic fake timers.
- **Do NOT:** Move the delay into a helper module, wrap it in a path alias, or raise the test timeout.

### RMD-TS-003

<DocsBadge text="no-flake-masking" variant="note" /> `stability` · Supersedes: `RMD-TST-005` · Waivable: No

Flake masking via retry option or raised timeout.

- **Why:** Configuring retries or inflated timeouts in Vitest, Playwright, Jest, or Bun tests hides nondeterminism and masks regressions.
- **Fix:** Fix the underlying async coordination or slow setup so the test passes reliably within default timeouts on the first attempt.
- **Do NOT:** Add `retry`/`retries` or pass a larger timeout argument to silence intermittent failures.

### RMD-TS-004

<DocsBadge text="no-unsignaled-poll" variant="note" /> `stability` · Default Action: `FIX` · Waivable: No

Unsignaled polling against spy counters or wall-clock deadlines.

- **Why:** Polling spy/recorder counts with `expect.poll`/`waitFor` or wall-clock deadline loops introduces timing sensitivity without synchronizing on the real completion signal.
- **Fix:** Expose and await an explicit event, deferred promise, or state transition instead of polling in a loop.
- **Do NOT:** Replace a fixed sleep with a busy-wait loop or a shorter poll interval.

### RMD-TS-005

<DocsBadge text="no-conditional-expect" variant="note" /> `correctness` · Supersedes: `RMD-INT-003` · Waivable: No

Conditional assertion inside branch or after early return.

- **Why:** Expectations inside `if`, ternary, `&&`, `catch`, or after an early `return` can be skipped silently, yielding a passing test that checked nothing.
- **Fix:** Assert the condition or discriminant unconditionally first, or split each scenario into its own test case.
- **Do NOT:** Wrap `expect(...)` calls in conditionals or silently return early before assertions.

### RMD-TS-006

<DocsBadge text="no-silent-catch" variant="note" /> `correctness` · Supersedes: `RMD-INT-001` · Waivable: No

Empty catch block or discarding promise rejection handler.

- **Why:** Empty `catch {}`, `.catch(() => {})`, and `.then(_, () => {})` silently swallow errors and hide broken execution paths.
- **Fix:** Rethrow, return a typed error result, or handle the specific error condition explicitly with observable behavior.
- **Do NOT:** Add a placeholder comment or no-op callback just to appease an empty-block check.

### RMD-TS-007

<DocsBadge text="no-imported-mutation" variant="note" /> `correctness` · Default Action: `FIX` · Waivable: No

Direct mutation of an imported module object.

- **Why:** Mutating imported namespaces or objects leaks cross-test state and makes execution order affect test outcomes.
- **Fix:** Clone the imported value locally or pass explicit configuration/dependencies into the function under test.
- **Do NOT:** Assign to properties on imported bindings or rely on test execution order to reset them.

### RMD-TS-008

<DocsBadge text="no-elapsed-time-bound" variant="note" /> `stability` · Default Action: `FIX` · Waivable: No

Wall-clock elapsed time assertion without fake timers.

- **Why:** Asserting real elapsed milliseconds (`Date.now()`, `performance.now()`) flakes on busy CI runners and conflates scheduler jitter with logic defects.
- **Fix:** Use deterministic fake timers to advance virtual time, or assert logical ordering/counts instead of wall-clock duration.
- **Do NOT:** Widen the millisecond threshold to make a wall-clock timing assertion pass on slow machines.

### RMD-TS-009

<DocsBadge text="no-cold-start-in-test" variant="note" /> `stability` · Default Action: `FIX` · Waivable: No

Cold-starting a process, browser, or bundler inside a single test.

- **Why:** Spawning heavy runtimes inside each `test()` body amplifies startup jitter, slows the suite, and pushes tests toward artificial timeouts.
- **Fix:** Hoist shared lifecycle setup into `beforeAll`/`afterAll` (with clean per-test state reset) or test the pure unit directly.
- **Do NOT:** Increase the per-test timeout or add retries to absorb cold-start latency.

### RMD-TS-010

<DocsBadge text="strict-msw" variant="note" /> `stability` · Default Action: `FIX` · Waivable: No

MSW started without strict unhandled request/frame errors.

- **Why:** Allowing unhandled requests or WebSocket frames lets tests accidentally hit the live network or silently bypass missing mock handlers.
- **Fix:** Configure `onUnhandledRequest: "error"` (and `onUnhandledFrame: "error"` for WebSocket listeners) when starting MSW.
- **Do NOT:** Set `onUnhandledRequest` to `"bypass"` or `"warn"` to hide missing handlers.

## `strict` Preset Additions (`RMD-TS-011`..`013`)

### RMD-TS-011

<DocsBadge text="no-double-type-assertion" variant="note" /> `correctness` · Supersedes: `RMD-INT-002` · Waivable: No

Double type assertion (`as unknown as T` or `as any as T`).

- **Why:** Chained casts bypass TypeScript's compatibility checks completely, masking contract mismatches until runtime failures occur.
- **Fix:** Narrow the value with a type guard, runtime schema parser, or properly typed helper/overload.
- **Do NOT:** Split the double cast across two variables or cast through `any` to evade detection.

### RMD-TS-012

<DocsBadge text="no-unsafe-type-escape" variant="note" /> `correctness` · Supersedes: `RMD-INT-002` · Waivable: Yes (human/CI only)

Unjustified non-null assertion or explicit `any` in production code.

- **Why:** Non-null assertions (`!`) and explicit `any` silence nullability and type checks without documenting or verifying the runtime invariant.
- **Fix:** Handle `null`/`undefined` explicitly and use `unknown` plus narrowing; if an invariant is externally guaranteed, document it with `// SAFETY: <proof>` (human/CI mode may also use reviewed `// WAIVER(reason):`).
- **Do NOT:** Replace `any` with `as unknown as T` or add unreviewed `WAIVER(...)` comments in agent mode.

### RMD-TS-013

<DocsBadge text="contract-comments" variant="note" /> `contract` · Supersedes: `RMD-CMT-001` · Waivable: Yes (human/CI only)

Non-contract narrative comment in JS/TS source.

- **Why:** Inline prose that narrates obvious code adds maintenance noise; only exported API TSDoc, directives, and contract prefixes (`WHY:`, `INVARIANT:`, `SAFETY:`, `WARNING:`, `WAIVER(reason):`) convey durable invariants.
- **Fix:** Remove redundant narrative comments or rewrite non-obvious rationale using `WHY:`, `INVARIANT:`, `SAFETY:`, or `WARNING:`.
- **Do NOT:** Prefix trivial restatements with `WHY:` just to silence the rule.

## `layout` Preset (`RMD-TS-014`..`015`)

### RMD-TS-014

<DocsBadge text="max-exports-per-module" variant="note" /> `contract` · Default Action: `FIX` · Waivable: No

Module exceeds maximum export count.

- **Why:** Wide export surfaces blur module responsibilities and encourage tight coupling across unrelated callers.
- **Fix:** Split the module into smaller focused modules or make internal helpers private; manage legacy caps in `remand.toml`.
- **Do NOT:** Wrap unrelated exports into a single catch-all object solely to reduce the export count.

### RMD-TS-015

<DocsBadge text="package-exports" variant="note" /> `contract` · Default Action: `FIX` · Waivable: No

Overly broad wildcard entry in `package.json` `exports`.

- **Why:** Wildcard mappings such as `"./*": "./src/*.ts"` expose internal implementation files as public API and prevent safe refactoring.
- **Fix:** Declare explicit named subpath entries in `package.json` `exports` covering only the intended public entry points.
- **Do NOT:** Keep catch-all glob patterns that publish internal helpers or test utilities.
