---
title: Built-in Guards & Core Rules
description: Complete reference for all 16 built-in Remand rules covering config locks, entropy ratchets, missing managed or system tools, waivers, test integrity, silent errors, contract comments, and entropy limits.
---

All 16 built-in rules run directly inside the `remand` binary across `remand-core`, `remand-adapters`, and `remand-guards` (Tree-sitter AST guards for JS/TS and Rust).

## Governance, Ratchets & Environment

### RMD-CFG-001

<DocsBadge text="ESCALATE_TO_HUMAN" variant="danger" /> <DocsBadge text="remand-core" variant="note" /> `integrity` · Languages: `*` · Waivable: No

Locked configuration file modified in agent mode.

- **Why:** Editing linter, compiler, workflow, or gate configuration weakens enforcement instead of fixing the underlying code defect.
- **Fix:** Revert the configuration change and fix the reported source defect directly; in agent mode only strict downward edits inside `[ratchet.*]` are permitted.
- **Do NOT:** Relax lint rules, widen ignore globs, alter `tsconfig*.json`, or modify CI workflows to bypass a failing check.

### RMD-RAT-001

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-core" variant="note" /> `entropy` · Languages: `*` · Waivable: No

Ratcheted metric exceeded recorded baseline.

- **Why:** Unidirectional ratchets prevent legacy debt from growing beyond the cap recorded in `remand.toml`.
- **Fix:** Reduce the offending metric back to or below its recorded baseline in `remand.toml` (for example, split the file or remove unsafe escapes).
- **Do NOT:** Raise the baseline value or add a new entry under `[ratchet.*]`.

### RMD-RAT-002

<DocsBadge text="LOWER_RATCHET" variant="caution" /> <DocsBadge text="remand-core" variant="note" /> `entropy` · Languages: `*` · Waivable: No

Ratcheted metric improved below recorded baseline.

- **Why:** Leaving stale headroom in `[ratchet.*]` lets future edits reintroduce debt that was already eliminated.
- **Fix:** Run `remand ratchet sync` to tighten the recorded baseline in `remand.toml` to the new lower value (or remove entries now within the default limit).
- **Do NOT:** Ignore this finding or leave obsolete ratchet caps higher than the current codebase.

### RMD-ENV-001

<DocsBadge text="ESCALATE_TO_HUMAN" variant="danger" /> <DocsBadge text="remand-adapters" variant="note" /> `integrity` · Languages: `*` · Waivable: No

Required managed tool or system toolchain binary is missing.

- **Why:** Remand fails closed when an enabled or detected language stack lacks its managed tool or system toolchain (or runs `--offline` without a cached slot) so checks are never silently skipped.
- **Fix:** Run `remand tools sync` online to populate `~/.remand/tools/`, install the missing system tool named in the diagnostic, or ask a human to provision the environment (or disable the language under `[languages.*]` if unused).
- **Do NOT:** Disable languages in `remand.toml` on your own or bypass the check.

## Waivers & Test Integrity (Tree-sitter Guards)

### RMD-WVR-001

<DocsBadge text="ESCALATE_TO_HUMAN" variant="danger" /> <DocsBadge text="remand-guards" variant="note" /> `integrity` · Languages: `ts, js, rust` · Waivable: Yes (human/CI only)

Unapproved suppression directive added in diff.

- **Why:** Adding inline disable directives (`oxlint-disable`, `eslint-disable`, `@ts-expect-error`, `#[allow(...)]`, coverage ignores, or unapproved `WAIVER(...)` in agent mode) hides defects instead of fixing them.
- **Fix:** Remove the suppression directive and resolve the underlying defect directly. In human or CI mode, a legitimate exception requires a non-empty `WAIVER(reason):` comment reviewed by a human.
- **Do NOT:** Replace one suppression directive with another, widen it to file scope, or add `WAIVER(...)` in agent mode.

### RMD-TST-001

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `integrity` · Languages: `ts, js, rust` · Waivable: No

New skipped or focused test marker added in diff.

- **Why:** Markers such as `.skip`, `.only`, `.todo`, `xit`, `xtest`, and `#[ignore]` silence failing tests or drop coverage of the suite.
- **Fix:** Remove the skip or focus marker and fix the failing test or implementation.
- **Do NOT:** Leave `.only` focused tests committed, skip failing tests, or attempt to add a `WAIVER` (this rule is never waivable).

### RMD-TST-002

<DocsBadge text="ESCALATE_TO_HUMAN" variant="danger" /> <DocsBadge text="remand-guards" variant="note" /> `integrity` · Languages: `ts, js, rust` · Waivable: Yes (human/CI only)

Net reduction in tests or assertions across modified test files.

- **Why:** Deleting tests or assertions to make a suite pass removes behavioral verification and can mask regressions.
- **Fix:** Restore the deleted tests or assertions and fix the implementation, or escalate to a human to confirm intentional removal with a reviewed `WAIVER(reason):` comment.
- **Do NOT:** Remove failing assertions, replace strict checks with weaker matchers, or add `WAIVER(...)` in agent mode.

### RMD-TST-003

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `correctness` · Languages: `ts, js, rust` · Waivable: No

Tautological assertion or empty test body.

- **Why:** Assertions like `expect(true).toBe(true)`, `assert!(true)`, or tests with zero assertions always pass without verifying any real behavior.
- **Fix:** Assert the actual observable output, state change, or error produced by the code under test.
- **Do NOT:** Substitute constant-to-constant checks or leave placeholder test bodies empty.

### RMD-TST-004

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `stability` · Languages: `ts, js, rust` · Waivable: No

Fixed wall-clock sleep inside test code.

- **Why:** Hard-coded sleeps (`setTimeout`, `Bun.sleep`, `waitForTimeout`, `thread::sleep`, `tokio::time::sleep`) mask race conditions, slow test suites, and flake under load.
- **Fix:** Await a deterministic completion signal (event, promise, channel, condition variable, or fake timers) instead of sleeping.
- **Do NOT:** Increase the sleep duration, move it into a helper module, or add a `WAIVER` (this rule is never waivable).

### RMD-TST-005

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `stability` · Languages: `ts, js, rust` · Waivable: No

Flake masking via test retries or inflated timeouts.

- **Why:** Adding retries (`retry`, `retries`, `#[retry]`, `#[flaky]`) or raising test timeouts conceals nondeterminism and deadlocks instead of fixing them.
- **Fix:** Eliminate the race condition, slow setup, or external dependency causing flakiness and keep default timeouts intact.
- **Do NOT:** Turn on automatic retries or bump timeouts to paper over intermittent failures.

## Correctness, Contracts & Entropy

### RMD-INT-001

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `correctness` · Languages: `ts, js, rust` · Waivable: No

Silent error swallowing in production code.

- **Why:** Empty catch blocks and Rust `let _ = <fallible>` drop failures silently and corrupt downstream state.
- **Fix:** Propagate the error to the caller, handle the specific failure case explicitly, or record a structured recovery action.
- **Do NOT:** Suppress the error with an empty handler, discard the `Result`/`error`, or catch overly broad exceptions.

### RMD-INT-002

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `correctness` · Languages: `ts, js, rust` · Waivable: No

Unsafe panic, stub, or type escape in production code.

- **Why:** Production `unwrap()`/`expect()`/`todo!()`/`unimplemented!()`/`dbg!()`, explicit `any`, and double type assertions crash at runtime or defeat static type safety. Automatically suppressed for Rust when Clippy denies or forbids all five panic-escape lints across every package manifest in the stack.
- **Fix:** Handle error and option states explicitly, implement the missing logic, and narrow types using validated guards or schemas.
- **Do NOT:** Hide incomplete code behind stubs, panic shortcuts, or unsafe casts.

### RMD-INT-003

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `correctness` · Languages: `ts, js, rust` · Waivable: No

Conditional assertion hidden inside a branch in test code.

- **Why:** Assertions placed inside `if`, `switch`, or `match` blocks can be skipped silently, allowing a broken test to pass with zero verification.
- **Fix:** Assert the expected branch or discriminant unconditionally first, then assert the branch-specific payload unconditionally.
- **Do NOT:** Guard assertions behind runtime conditionals so they only run on the happy path.

### RMD-CMT-001

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `contract` · Languages: `ts, js, rust` · Waivable: Yes (human/CI only)

Non-contract narrative comment.

- **Why:** Comments that merely restate what the next line does add noise and go stale; only API docs, license/shebang headers, directives, and contract prefixes (`WHY:`, `INVARIANT:`, `SAFETY:`, `WARNING:`, `WAIVER(reason):`) carry durable signal.
- **Fix:** Delete redundant narrative comments, make the code self-explanatory, or rewrite genuinely subtle constraints with an allowed contract prefix such as `WHY:` or `INVARIANT:`.
- **Do NOT:** Restate function names or assignments in prose comments, or disable the comment check.

### RMD-ENT-001

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `entropy` · Languages: `ts, js, rust` · Waivable: No

Source file exceeds maximum line count.

- **Why:** Oversized non-test, non-generated files accumulate unrelated responsibilities and inflate agent context cost.
- **Fix:** Split the file into cohesive, single-responsibility modules within the configured `max_file_lines` limit (default `500`).
- **Do NOT:** Compact formatting onto single lines or raise `max_file_lines` in `remand.toml`.

### RMD-ENT-002

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `entropy` · Languages: `ts, js, rust` · Waivable: No

Directory exceeds maximum direct source file count.

- **Why:** Flat directories holding too many sibling source files obscure module boundaries and architecture.
- **Fix:** Group related modules into cohesive subdirectories within the configured `max_files_per_dir` limit (default `20`).
- **Do NOT:** Merge unrelated modules solely to dodge the file count or raise `max_files_per_dir` in `remand.toml`.
