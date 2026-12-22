import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import type { CommitRecord } from "./commits.ts";
import { parseSemver } from "./semver.ts";
import type { ReleaseTarget } from "./targets.ts";

const DIGITS_PATTERN = /^\d+$/;

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function jsonStep(obj: unknown, key: string, fullPath: readonly string[], file: string): unknown {
  if (Array.isArray(obj) && DIGITS_PATTERN.test(key)) {
    return obj[Number(key)];
  }

  if (isPlainObject(obj) && Object.hasOwn(obj, key)) {
    return obj[key];
  }

  throw new Error(`Missing JSON path "${fullPath.join(".")}" in ${file}.`);
}

/** Run a Git command in `cwd` and return its UTF-8 stdout. */
export function runGit(cwd: string, args: readonly string[]): string {
  return execFileSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
}

/** Run an external command in `cwd` inheriting stdio so verification output streams live. */
export function runCmd(cwd: string, cmd: readonly string[], extra: readonly string[] = []): void {
  const [bin, ...baseArgs] = cmd;

  if (bin === undefined || bin.length === 0) {
    throw new Error("Release command binary must not be empty.");
  }

  execFileSync(bin, [...baseArgs, ...extra], { cwd, stdio: ["ignore", "inherit", "inherit"] });
}

/** Read and parse a JSON file from disk. */
export function readJsonFile(filePath: string): unknown {
  return JSON.parse(fs.readFileSync(filePath, "utf8"));
}

/** Write or append UTF-8 text to a path relative to `cwd`, creating parent directories. */
export function writeTextFile(cwd: string, relOrAbs: string, text: string, append: boolean): void {
  const outPath = path.resolve(cwd, relOrAbs);
  fs.mkdirSync(path.dirname(outPath), { recursive: true });

  if (append) {
    fs.appendFileSync(outPath, text, "utf8");
  } else {
    fs.writeFileSync(outPath, text, "utf8");
  }
}

/** Read a string property along a nested JSON key path. */
export function getJsonAt(root: unknown, keys: readonly string[], file: string): string {
  const value = keys.reduce<unknown>((acc, key) => jsonStep(acc, key, keys, file), root);

  if (typeof value !== "string") {
    throw new Error(`Expected string at "${keys.join(".")}" in ${file}.`);
  }

  return value;
}

/** Set a string property along a nested JSON key path in place. */
export function setJsonAt(
  root: unknown,
  keys: readonly string[],
  value: string,
  file: string,
): void {
  const parent = keys
    .slice(0, -1)
    .reduce<unknown>((acc, key) => jsonStep(acc, key, keys, file), root);
  const leaf = keys.at(-1) ?? "";

  if (Array.isArray(parent) && DIGITS_PATTERN.test(leaf)) {
    parent[Number(leaf)] = value;
    return;
  }

  if (isPlainObject(parent) && Object.hasOwn(parent, leaf)) {
    parent[leaf] = value;
    return;
  }

  throw new Error(`Missing JSON path "${keys.join(".")}" in ${file}.`);
}

/** List all Git tag names in `cwd`. */
export function listTags(cwd: string): string[] {
  const out = runGit(cwd, ["tag", "--list"]).trim();

  return out.length === 0
    ? []
    : out
        .split("\n")
        .map((tag) => tag.trim())
        .filter((tag) => tag.length > 0);
}

/** Read Git commits affecting `paths` since `prevTag` (or full history when null). */
export function readCommits(
  cwd: string,
  prevTag: string | null,
  paths: readonly string[],
): CommitRecord[] {
  const range = prevTag === null ? "HEAD" : `${prevTag}..HEAD`;
  const raw = runGit(cwd, ["log", range, "--format=%H%x1f%s%x1f%b%x1e", "--", ...paths]);
  const records: CommitRecord[] = [];

  for (const chunk of raw.split("\x1e")) {
    const [sha = "", subject = "", ...bodyParts] = chunk
      .replace(/^\r?\n+|\r?\n+$/g, "")
      .split("\x1f");

    if (sha.length > 0 && subject.length > 0) {
      records.push({ sha, subject, body: bodyParts.join("\x1f") });
    }
  }

  return records;
}

/** Deduplicate relative JSON manifest file paths configured on a release target. */
export function uniqueJsonManifestPaths(target: ReleaseTarget): string[] {
  const seen = new Set<string>();
  const paths: string[] = [];

  for (const entry of target.jsonManifests) {
    if (!seen.has(entry.path)) {
      seen.add(entry.path);
      paths.push(entry.path);
    }
  }

  return paths;
}

/** Read and validate the primary JSON manifest version for a release target. */
export function readPrimaryJsonVersion(cwd: string, target: ReleaseTarget): string {
  const first = target.jsonManifests[0];
  if (first === undefined) {
    throw new Error(`Target "${target.key}" has no JSON manifests configured.`);
  }
  const version = getJsonAt(readJsonFile(path.join(cwd, first.path)), first.jsonPath, first.path);
  parseSemver(version);
  return version;
}

/** Sync every configured JSON manifest version field for `target` to `version`. */
export function syncJsonManifests(cwd: string, target: ReleaseTarget, version: string): string[] {
  const uniquePaths = uniqueJsonManifestPaths(target);

  for (const relPath of uniquePaths) {
    const absPath = path.join(cwd, relPath);
    const data = readJsonFile(absPath);

    for (const entry of target.jsonManifests) {
      if (entry.path === relPath) {
        setJsonAt(data, entry.jsonPath, version, relPath);
      }
    }

    writeTextFile(cwd, relPath, `${JSON.stringify(data, null, 2)}\n`, false);
  }

  return uniquePaths;
}
