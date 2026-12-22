import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterAll, describe, expect, it } from "vite-plus/test";
import { extractReleaseNotes, runRelease, verifyReleaseTag } from "../release.ts";

const REPO_ROOT = path.resolve(import.meta.dirname, "..", "..", "..", "..");
const REAL_CLIFF_BIN = path.join(REPO_ROOT, "node_modules", ".bin", "git-cliff");
const REAL_CLIFF_CONFIG = path.join(REPO_ROOT, "cliff.toml");
const NOOP_CMD = [process.execPath, "-e", ""];

const tempDirs: string[] = [];

function runGit(cwd: string, args: readonly string[]): string {
  return execFileSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
}

function writeFileRel(cwd: string, relPath: string, content: string): void {
  const fullPath = path.join(cwd, relPath);
  fs.mkdirSync(path.dirname(fullPath), { recursive: true });
  fs.writeFileSync(fullPath, content, "utf8");
}

function writeJsonRel(cwd: string, relPath: string, data: unknown): void {
  writeFileRel(cwd, relPath, `${JSON.stringify(data, null, 2)}\n`);
}

function commitFile(cwd: string, relPath: string, content: string, message: string): void {
  writeFileRel(cwd, relPath, content);
  runGit(cwd, ["add", "--", relPath]);
  runGit(cwd, ["commit", "-m", message]);
}

function createFixtureRepo(): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "remand-linked-test-"));
  tempDirs.push(dir);

  runGit(dir, ["init", "-b", "release"]);
  runGit(dir, ["config", "user.name", "Remand Test"]);
  runGit(dir, ["config", "user.email", "test@example.com"]);

  writeFileRel(dir, "cliff.toml", fs.readFileSync(REAL_CLIFF_CONFIG, "utf8"));
  writeFileRel(
    dir,
    "Cargo.toml",
    [
      "[workspace]",
      'members = ["crates/remand-core"]',
      "[workspace.package]",
      'version = "0.1.0"',
      "[workspace.dependencies]",
      'remand-core = { version = "0.1.0", path = "crates/remand-core" }',
      'remand-guards = { version = "0.1.0", path = "crates/remand-guards" }',
      'remand-adapters = { version = "0.1.0", path = "crates/remand-adapters" }',
      "",
    ].join("\n"),
  );
  writeFileRel(dir, "Cargo.lock", "version = 4\n");
  writeFileRel(dir, "catalog/rules.json", '[{"id":"RMD-TEST-001"}]\n');
  writeFileRel(dir, "crates/remand-core/catalog/rules.json", '[{"id":"RMD-TEST-001"}]\n');
  writeFileRel(dir, "crates/remand-core/src/lib.rs", "pub fn ok() {}\n");

  for (const rel of [
    "plugins/remand/.antigravity-plugin/plugin.json",
    "plugins/remand/.claude-plugin/plugin.json",
    "plugins/remand/.codex-plugin/plugin.json",
  ]) {
    writeJsonRel(dir, rel, { name: "remand", version: "0.1.0" });
  }
  for (const rel of [".agents/plugins/marketplace.json", ".claude-plugin/marketplace.json"]) {
    writeJsonRel(dir, rel, {
      name: "remand",
      version: "0.1.0",
      plugins: [{ name: "remand", version: "0.1.0" }],
    });
  }
  writeJsonRel(dir, "packages/remand-lint/package.json", {
    name: "@judexlabs/remand-lint",
    version: "0.1.0",
  });

  runGit(dir, ["add", "--", "."]);
  runGit(dir, ["commit", "-m", "feat: initial commit"]);
  return dir;
}

afterAll(() => {
  for (const dir of tempDirs) {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

describe("linked --with-lint releases", () => {
  it("creates two sequential commits and tags and attaches synced note when lint has no commits", () => {
    const repo = createFixtureRepo();

    const initial = runRelease({
      cwd: repo,
      targetKey: "cli",
      withLint: true,
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });
    expect(initial.tag).toBe("remand@0.1.0");
    expect(initial.linkedLint?.tag).toBe("@judexlabs/remand-lint@0.1.0");
    expect(initial.catalogChangedReminder).toBe(false);

    commitFile(repo, "crates/remand-core/src/lib.rs", "pub fn v2() {}\n", "feat: cli update");
    const next = runRelease({
      cwd: repo,
      targetKey: "cli",
      bumpOrVersion: "minor",
      withLint: true,
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });
    expect(next.tag).toBe("remand@0.2.0");
    expect(next.linkedLint?.tag).toBe("@judexlabs/remand-lint@0.1.1");
    expect(extractReleaseNotes(repo, "@judexlabs/remand-lint@0.1.1")).toContain(
      "Synced with remand@0.2.0",
    );
    expect(verifyReleaseTag(repo, "remand@0.2.0").version).toBe("0.2.0");
    expect(verifyReleaseTag(repo, "@judexlabs/remand-lint@0.1.1").version).toBe("0.1.1");

    const subjects = runGit(repo, ["log", "-n", "2", "--format=%s"]).trim().split("\n");
    expect(subjects).toEqual([
      "chore(release): @judexlabs/remand-lint@0.1.1",
      "chore(release): remand@0.2.0",
    ]);
  });

  it("aborts BEFORE committing cli when linked lint release preflight fails", () => {
    const repo = createFixtureRepo();

    runRelease({
      cwd: repo,
      targetKey: "cli",
      withLint: true,
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });

    commitFile(repo, "crates/remand-core/src/lib.rs", "pub fn v2() {}\n", "feat: cli update");
    const headBefore = runGit(repo, ["rev-parse", "HEAD"]).trim();

    // WHY: Pre-create a conflicting future lint tag while leaving lint package version at 0.1.0.
    runGit(repo, ["tag", "-a", "@judexlabs/remand-lint@0.1.1", "-m", "conflict"]);
    const tagsBefore = runGit(repo, ["tag", "--list"]).trim();

    expect(() =>
      runRelease({
        cwd: repo,
        targetKey: "cli",
        bumpOrVersion: "minor",
        withLint: true,
        verify: false,
        cliffBin: REAL_CLIFF_BIN,
        formatCommand: NOOP_CMD,
        cargoLockCommand: NOOP_CMD,
      }),
    ).toThrow(/already exists/);

    expect(runGit(repo, ["rev-parse", "HEAD"]).trim()).toBe(headBefore);
    expect(runGit(repo, ["tag", "--list"]).trim()).toBe(tagsBefore);
    expect(runGit(repo, ["status", "--porcelain"]).trim()).toBe("");
  });

  it("sets catalogChangedReminder when catalog/rules.json changes without --with-lint", () => {
    const repo = createFixtureRepo();

    runRelease({
      cwd: repo,
      targetKey: "cli",
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });

    const nextRules = '[{"id":"RMD-TEST-002"}]\n';
    writeFileRel(repo, "catalog/rules.json", nextRules);
    writeFileRel(repo, "crates/remand-core/catalog/rules.json", nextRules);
    runGit(repo, ["add", "--", "catalog/rules.json", "crates/remand-core/catalog/rules.json"]);
    runGit(repo, ["commit", "-m", "feat: update rules catalog"]);

    const cli = runRelease({
      cwd: repo,
      targetKey: "cli",
      verify: false,
      cliffBin: REAL_CLIFF_BIN,
      formatCommand: NOOP_CMD,
      cargoLockCommand: NOOP_CMD,
    });
    expect(cli.catalogChangedReminder).toBe(true);
  });
});
