import { mkdtempSync, mkdirSync, realpathSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { clearResolverCache, resolveModulePath, traceExportedHelper } from "../../lib/resolver.js";

const tempDirs: string[] = [];

function makeTempProject(): string {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "remand-lint-resolver-")));
  tempDirs.push(dir);
  return dir;
}

function writeProjectFile(root: string, relPath: string, content: string): string {
  const abs = join(root, relPath);
  mkdirSync(join(abs, ".."), { recursive: true });
  writeFileSync(abs, content, "utf8");
  return abs;
}

function hasSetTimeoutCall(node: unknown): boolean {
  if (!node || typeof node !== "object") {
    return false;
  }
  const record = node as Record<string, unknown>;
  if (
    record["type"] === "CallExpression" &&
    record["callee"] &&
    typeof record["callee"] === "object"
  ) {
    const callee = record["callee"] as Record<string, unknown>;
    if (callee["type"] === "Identifier" && callee["name"] === "setTimeout") {
      return true;
    }
  }
  for (const value of Object.values(record)) {
    if (Array.isArray(value)) {
      if (value.some((item) => hasSetTimeoutCall(item))) {
        return true;
      }
    } else if (hasSetTimeoutCall(value)) {
      return true;
    }
  }
  return false;
}

afterEach(() => {
  clearResolverCache();
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir) {
      rmSync(dir, { recursive: true, force: true });
    }
  }
});

describe("resolver", () => {
  it("resolves_relative_and_tsconfig_paths_aliases", () => {
    const root = makeTempProject();
    writeProjectFile(
      root,
      "tsconfig.json",
      JSON.stringify({
        compilerOptions: {
          baseUrl: ".",
          paths: {
            "@/*": ["./src/*"],
          },
        },
      }),
    );
    const sleepFile = writeProjectFile(
      root,
      "src/test-utils/sleep.ts",
      "export const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));\n",
    );
    const localFile = writeProjectFile(root, "src/features/local.ts", "export const value = 1;\n");
    const testFile = writeProjectFile(
      root,
      "src/features/demo.test.ts",
      "import { sleep } from '@/test-utils/sleep';\nexport { sleep };\n",
    );

    expect(resolveModulePath(testFile, "@/test-utils/sleep")).toBe(sleepFile);
    expect(resolveModulePath(testFile, "./local")).toBe(localFile);
    expect(resolveModulePath(testFile, "./local.js")).toBe(localFile);
    expect(resolveModulePath(testFile, "./missing")).toBeNull();
    expect(resolveModulePath(testFile, "node:fs")).toBeNull();
  });

  it("handles_cycles_and_depth_limit_3_without_hanging", () => {
    const root = makeTempProject();
    writeProjectFile(root, "tsconfig.json", JSON.stringify({ compilerOptions: {} }));
    writeProjectFile(root, "src/a.ts", 'export { delay } from "./b";\n');
    writeProjectFile(
      root,
      "src/b.ts",
      'import { delay as selfDelay } from "./a";\nexport { delay } from "./a";\nexport const alias = selfDelay;\n',
    );
    const entry = writeProjectFile(root, "src/entry.test.ts", 'import { delay } from "./a";\n');

    expect(traceExportedHelper(entry, "./a", "delay", (ast) => hasSetTimeoutCall(ast))).toBe(false);

    writeProjectFile(root, "src/h1.ts", 'export { sleep } from "./h2";\n');
    writeProjectFile(root, "src/h2.ts", 'export { sleep } from "./h3";\n');
    writeProjectFile(root, "src/h3.ts", 'export { sleep } from "./h4";\n');
    writeProjectFile(
      root,
      "src/h4.ts",
      "export function sleep(ms: number) { return new Promise((r) => setTimeout(r, ms)); }\n",
    );

    expect(traceExportedHelper(entry, "./h1", "sleep", (ast) => hasSetTimeoutCall(ast))).toBe(
      false,
    );
    expect(traceExportedHelper(entry, "./h1", "sleep", (ast) => hasSetTimeoutCall(ast), 4)).toBe(
      true,
    );

    writeProjectFile(root, "src/s1.ts", 'export { sleep } from "./s2";\n');
    writeProjectFile(root, "src/s2.ts", 'export { sleep } from "./s3";\n');
    writeProjectFile(
      root,
      "src/s3.ts",
      "export function sleep(ms: number) { return new Promise((r) => setTimeout(r, ms)); }\n",
    );
    expect(traceExportedHelper(entry, "./s1", "sleep", (ast) => hasSetTimeoutCall(ast), 3)).toBe(
      true,
    );
  });

  it("invalidates_cache_when_helper_file_mtime_changes", () => {
    const root = makeTempProject();
    const tsconfig = writeProjectFile(
      root,
      "tsconfig.json",
      JSON.stringify({
        compilerOptions: {
          paths: {
            "@/*": ["./src/*"],
          },
        },
      }),
    );
    const helper = writeProjectFile(
      root,
      "src/wait.ts",
      "export function wait() { return Promise.resolve(); }\n",
    );
    const altHelper = writeProjectFile(
      root,
      "alt/wait.ts",
      "export function wait(ms: number) { return new Promise((r) => setTimeout(r, ms)); }\n",
    );
    const entry = writeProjectFile(root, "src/check.test.ts", 'import { wait } from "@/wait";\n');

    expect(resolveModulePath(entry, "@/wait")).toBe(helper);
    expect(traceExportedHelper(entry, "@/wait", "wait", (ast) => hasSetTimeoutCall(ast))).toBe(
      false,
    );

    const t1 = new Date(Date.now() + 2000);
    writeFileSync(
      helper,
      "export function wait(ms: number) { return new Promise((r) => setTimeout(r, ms)); }\n",
      "utf8",
    );
    utimesSync(helper, t1, t1);

    expect(traceExportedHelper(entry, "@/wait", "wait", (ast) => hasSetTimeoutCall(ast))).toBe(
      true,
    );

    const t2 = new Date(Date.now() + 4000);
    writeFileSync(helper, "export function wait() { return Promise.resolve(); }\n", "utf8");
    utimesSync(helper, t2, t2);

    expect(traceExportedHelper(entry, "@/wait", "wait", (ast) => hasSetTimeoutCall(ast))).toBe(
      false,
    );

    const t3 = new Date(Date.now() + 6000);
    writeFileSync(
      tsconfig,
      JSON.stringify({
        compilerOptions: {
          paths: {
            "@/*": ["./alt/*"],
          },
        },
      }),
      "utf8",
    );
    utimesSync(tsconfig, t3, t3);

    expect(resolveModulePath(entry, "@/wait")).toBe(altHelper);
    expect(traceExportedHelper(entry, "@/wait", "wait", (ast) => hasSetTimeoutCall(ast))).toBe(
      true,
    );
  });
});
