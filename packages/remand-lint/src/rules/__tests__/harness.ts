import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, realpathSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import tsParser from "@typescript-eslint/parser";
import { Linter, type Rule } from "eslint";
import { Rolldown } from "tsdown";
import { expect } from "vitest";

const THIS_DIR = dirname(fileURLToPath(import.meta.url));
const PACKAGE_ROOT = resolve(THIS_DIR, "../../..");
const OXLINT_BIN = resolve(PACKAGE_ROOT, "node_modules/.bin/oxlint");
const bundledRuleCache = new Map<string, { mtimeMs: number; outFile: string }>();
let cleanupRegistered = false;

function registerBundleCleanup(): void {
  if (cleanupRegistered) {
    return;
  }
  cleanupRegistered = true;
  process.on("exit", () => {
    for (const entry of bundledRuleCache.values()) {
      rmSync(entry.outFile, { force: true });
    }
  });
}

async function bundleRuleForOxlint(ruleName: string, entryPath: string): Promise<string> {
  const mtimeMs = statSync(entryPath).mtimeMs;
  const cached = bundledRuleCache.get(entryPath);
  if (cached && cached.mtimeMs === mtimeMs) {
    return cached.outFile;
  }
  registerBundleCleanup();
  const safeName = ruleName.replace(/[^a-zA-Z0-9_-]/g, "_");
  // WHY: Placing the ephemeral bundle directly under node_modules/ preserves both
  // bare-specifier resolution and ../../../catalog/rules.json depth for Oxlint's Node runtime.
  const outFile = join(PACKAGE_ROOT, "node_modules", `.remand-harness-${process.pid}-${safeName}.mjs`);
  const bundle = await Rolldown.rolldown({
    input: entryPath,
    external: (id) => !id.startsWith(".") && !id.startsWith("/") && !id.startsWith("\0"),
  });
  try {
    await bundle.write({ file: outFile, format: "esm" });
  } finally {
    await bundle.close();
  }
  bundledRuleCache.set(entryPath, { mtimeMs, outFile });
  return outFile;
}

export interface ExpectedRuleError {
  line?: number;
  messageIncludes?: string;
}

export interface ValidTestCase {
  code: string;
  filename?: string;
  options?: unknown[];
  files?: Record<string, string>;
}

export interface InvalidTestCase extends ValidTestCase {
  errors?: number | ExpectedRuleError[];
}

export interface RuleTestCases {
  valid: ValidTestCase[];
  invalid: InvalidTestCase[];
}

export interface HarnessOptions {
  /** Inline ESM source exporting a default rule module (used for harness self-tests). */
  ruleSource?: string;
  /** Explicit path to the rule module file to load in both engines. */
  rulePath?: string;
  /** Pre-loaded rule module for ESLint when callers already imported it. */
  rule?: Rule.RuleModule;
}

interface NormalizedDiagnostic {
  ruleId: string;
  message: string;
  line: number;
}

interface OxlintJsonDiagnostic {
  code?: string;
  message?: string;
  labels?: Array<{ span?: { line?: number } }>;
}

function writeTempFile(root: string, relPath: string, content: string): string {
  const abs = join(root, relPath);
  mkdirSync(dirname(abs), { recursive: true });
  writeFileSync(abs, content, "utf8");
  return abs;
}

function ruleMatches(diagRuleId: string, ruleName: string): boolean {
  return (
    diagRuleId === `remand-lint/${ruleName}` ||
    diagRuleId === `@judexlabs/remand-lint/${ruleName}` ||
    diagRuleId === `remand-lint(${ruleName})` ||
    diagRuleId === `@judexlabs/remand-lint(${ruleName})`
  );
}

function parseOxlintOutput(stdout: string, stderr: string, status: number | null): NormalizedDiagnostic[] {
  const trimmed = stdout.trim();
  if (trimmed.length === 0) {
    throw new Error(`oxlint produced empty JSON output (status=${String(status)}): ${stderr}`);
  }
  const parsed = JSON.parse(trimmed) as
    | OxlintJsonDiagnostic[]
    | { diagnostics?: OxlintJsonDiagnostic[] };
  const items = Array.isArray(parsed) ? parsed : (parsed.diagnostics ?? []);
  return items.map((item) => ({
    ruleId: item.code ?? "",
    message: item.message ?? "",
    line: item.labels?.[0]?.span?.line ?? 1,
  }));
}

function runOxlint(
  configPath: string,
  targetFile: string,
  cwd: string,
): NormalizedDiagnostic[] {
  const proc = spawnSync(OXLINT_BIN, ["--format", "json", "-c", configPath, targetFile], {
    cwd,
    encoding: "utf8",
  });
  if (proc.error) {
    throw proc.error;
  }
  if (proc.status !== 0 && proc.status !== 1) {
    throw new Error(`oxlint exited with status ${String(proc.status)}: ${proc.stderr || proc.stdout}`);
  }
  return parseOxlintOutput(proc.stdout, proc.stderr, proc.status);
}

function runEslint(
  linter: Linter,
  ruleName: string,
  ruleModule: Rule.RuleModule,
  targetFile: string,
  code: string,
  ruleOptions: unknown[] | undefined,
): NormalizedDiagnostic[] {
  const fullRuleId = `remand-lint/${ruleName}`;
  const entry: Linter.RuleEntry =
    ruleOptions && ruleOptions.length > 0 ? ["error", ...ruleOptions] : "error";
  const messages = linter.verify(
    code,
    [
      {
        files: ["**/*.{ts,tsx,mts,cts,js,jsx,mjs,cjs,json}"],
        languageOptions: {
          parser: tsParser,
          ecmaVersion: "latest",
          sourceType: "module",
        },
        plugins: {
          "remand-lint": {
            rules: {
              [ruleName]: ruleModule,
            },
          },
        },
        rules: {
          [fullRuleId]: entry,
        },
      },
    ],
    { filename: targetFile },
  );
  return messages.map((msg) => ({
    ruleId: msg.ruleId ?? "",
    message: msg.message,
    line: msg.line,
  }));
}

function assertInvalidDiagnostics(
  engine: "oxlint" | "eslint",
  ruleName: string,
  filename: string,
  diagnostics: NormalizedDiagnostic[],
  expected: number | ExpectedRuleError[] | undefined,
): void {
  const matching = diagnostics.filter((diag) => ruleMatches(diag.ruleId, ruleName));
  if (expected === undefined) {
    expect(
      matching.length,
      `${engine} expected >=1 ${ruleName} diagnostic for ${filename}, got: ${JSON.stringify(diagnostics)}`,
    ).toBeGreaterThanOrEqual(1);
    return;
  }
  if (typeof expected === "number") {
    expect(
      matching.length,
      `${engine} expected ${expected} ${ruleName} diagnostic(s) for ${filename}, got: ${JSON.stringify(diagnostics)}`,
    ).toBe(expected);
    return;
  }
  expect(
    matching.length,
    `${engine} expected ${expected.length} ${ruleName} diagnostic(s) for ${filename}, got: ${JSON.stringify(diagnostics)}`,
  ).toBe(expected.length);
  for (const [idx, exp] of expected.entries()) {
    const actual = matching[idx];
    expect(actual, `${engine} missing diagnostic #${idx} for ${filename}`).toBeDefined();
    if (exp.line !== undefined) {
      expect(actual?.line, `${engine} line mismatch for ${filename}#${idx}`).toBe(exp.line);
    }
    if (exp.messageIncludes !== undefined) {
      expect(
        actual?.message,
        `${engine} message mismatch for ${filename}#${idx}`,
      ).toContain(exp.messageIncludes);
    }
  }
}

async function materializePlugin(
  tempRoot: string,
  ruleName: string,
  options: HarnessOptions | undefined,
): Promise<{ pluginPath: string; bundledRulePath: string }> {
  const ruleModulePath = options?.ruleSource
    ? writeTempFile(tempRoot, "__harness__/rule.mjs", options.ruleSource)
    : resolve(options?.rulePath ?? join(THIS_DIR, "..", `${ruleName}.ts`));
  const bundledRulePath =
    !options?.ruleSource && ruleModulePath.endsWith(".ts")
      ? await bundleRuleForOxlint(ruleName, ruleModulePath)
      : ruleModulePath;
  const pluginWrapper = [
    `import rule from ${JSON.stringify(pathToFileURL(bundledRulePath).href)};`,
    `export default {`,
    `  meta: { name: "remand-lint" },`,
    `  rules: { ${JSON.stringify(ruleName)}: rule },`,
    `};`,
    "",
  ].join("\n");
  const pluginPath = writeTempFile(tempRoot, "__harness__/plugin.mjs", pluginWrapper);
  return { pluginPath, bundledRulePath };
}

function writeOxlintConfig(
  tempRoot: string,
  pluginPath: string,
  ruleName: string,
  ruleOptions: unknown[] | undefined,
): string {
  const setting = ruleOptions && ruleOptions.length > 0 ? ["error", ...ruleOptions] : "error";
  const config = {
    jsPlugins: [pluginPath],
    categories: {
      correctness: "off",
      suspicious: "off",
      perf: "off",
      style: "off",
      pedantic: "off",
      restriction: "off",
      nursery: "off",
    },
    rules: {
      [`remand-lint/${ruleName}`]: setting,
    },
  };
  return writeTempFile(tempRoot, "__harness__/.oxlintrc.json", JSON.stringify(config, null, 2));
}

async function runCaseBothEngines(
  ruleName: string,
  testCase: ValidTestCase,
  options: HarnessOptions | undefined,
  mode: "valid" | "invalid",
  expectedErrors?: number | ExpectedRuleError[],
): Promise<void> {
  const tempRoot = realpathSync(mkdtempSync(join(tmpdir(), "remand-lint-case-")));
  try {
    if (testCase.files) {
      for (const [relPath, content] of Object.entries(testCase.files)) {
        writeTempFile(tempRoot, relPath, content);
      }
    }
    const relFile = testCase.filename ?? "fixture.test.ts";
    const targetFile = writeTempFile(tempRoot, relFile, testCase.code);
    const { pluginPath, bundledRulePath } = await materializePlugin(tempRoot, ruleName, options);
    const configPath = writeOxlintConfig(tempRoot, pluginPath, ruleName, testCase.options);

    const oxlintDiags = runOxlint(configPath, targetFile, tempRoot);
    const ruleModule =
      options?.rule ??
      ((await import(pathToFileURL(bundledRulePath).href)) as { default: Rule.RuleModule }).default;
    const linter = new Linter({ configType: "flat", cwd: tempRoot });
    const eslintDiags = runEslint(
      linter,
      ruleName,
      ruleModule,
      targetFile,
      testCase.code,
      testCase.options,
    );

    if (mode === "valid") {
      expect(
        oxlintDiags,
        `oxlint expected 0 diagnostics for valid case ${relFile}, got: ${JSON.stringify(oxlintDiags)}`,
      ).toHaveLength(0);
      expect(
        eslintDiags,
        `eslint expected 0 diagnostics for valid case ${relFile}, got: ${JSON.stringify(eslintDiags)}`,
      ).toHaveLength(0);
      return;
    }

    assertInvalidDiagnostics("oxlint", ruleName, relFile, oxlintDiags, expectedErrors);
    assertInvalidDiagnostics("eslint", ruleName, relFile, eslintDiags, expectedErrors);
  } finally {
    rmSync(tempRoot, { recursive: true, force: true });
  }
}

/**
 * Run every valid and invalid fixture through both Oxlint (`--format json`)
 * and ESLint v9+ Flat Config with `@typescript-eslint/parser`.
 */
export async function assertRuleBothEngines(
  ruleName: string,
  cases: RuleTestCases,
  options?: HarnessOptions,
): Promise<void> {
  for (const validCase of cases.valid) {
    await runCaseBothEngines(ruleName, validCase, options, "valid");
  }
  for (const invalidCase of cases.invalid) {
    await runCaseBothEngines(ruleName, invalidCase, options, "invalid", invalidCase.errors);
  }
}
