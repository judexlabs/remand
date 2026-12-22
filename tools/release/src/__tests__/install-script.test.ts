import { execFileSync, spawnSync, type SpawnSyncReturns } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { afterAll, beforeAll, describe, expect, it } from "vite-plus/test";

const REPO_ROOT = path.resolve(import.meta.dirname, "..", "..", "..", "..");
const INSTALL_SCRIPT = path.join(REPO_ROOT, "scripts", "install.sh");

interface InstallTestOutputs {
  syntax: SpawnSyncReturns<string>;
  bareInstall: SpawnSyncReturns<string>;
  bareBinaryVersion: string;
  prefixedInstall: SpawnSyncReturns<string>;
  prefixedBinaryVersion: string;
  mismatchInstall: SpawnSyncReturns<string>;
  mismatchBinaryExists: boolean;
  unsupportedOs: SpawnSyncReturns<string>;
}

const tempDirs: string[] = [];
let outputs: InstallTestOutputs | undefined;

function sha256File(filePath: string): string {
  return crypto.createHash("sha256").update(fs.readFileSync(filePath)).digest("hex");
}

function createReleaseFixture(version: string, target: string, checksumOverride?: string): string {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "remand-install-test-"));
  tempDirs.push(root);

  const releaseDir = path.join(root, `remand@${version}`);
  const archiveDirName = `remand-${version}-${target}`;
  const stageDir = path.join(root, "stage");
  const binDir = path.join(stageDir, archiveDirName);

  fs.mkdirSync(releaseDir, { recursive: true });
  fs.mkdirSync(binDir, { recursive: true });

  const mockBin = path.join(binDir, "remand");
  fs.writeFileSync(mockBin, `#!/usr/bin/env sh\necho "remand ${version}"\n`, { mode: 0o755 });

  const archiveName = `${archiveDirName}.tar.gz`;
  const archivePath = path.join(releaseDir, archiveName);
  execFileSync("tar", ["-czf", archivePath, "-C", stageDir, archiveDirName]);

  const digest = checksumOverride ?? sha256File(archivePath);
  fs.writeFileSync(path.join(releaseDir, "SHA256SUMS.txt"), `${digest}  ${archiveName}\n`, "utf8");

  return root;
}

beforeAll(() => {
  const syntax = spawnSync("sh", ["-n", INSTALL_SCRIPT], { encoding: "utf8" });

  const darwinRoot = createReleaseFixture("0.1.0", "aarch64-apple-darwin");
  const bareDir = path.join(darwinRoot, "bin-bare");
  const prefixedDir = path.join(darwinRoot, "bin-prefixed");

  const bareInstall = spawnSync("sh", [INSTALL_SCRIPT], {
    encoding: "utf8",
    env: {
      ...process.env,
      REMAND_VERSION: "0.1.0",
      REMAND_INSTALL_DIR: bareDir,
      REMAND_RELEASE_BASE_URL: pathToFileURL(darwinRoot).href,
      REMAND_UNAME_S: "Darwin",
      REMAND_UNAME_M: "arm64",
    },
  });
  const bareBinaryVersion =
    bareInstall.status === 0
      ? execFileSync(path.join(bareDir, "remand"), ["--version"], { encoding: "utf8" })
      : "";

  const prefixedInstall = spawnSync("sh", [INSTALL_SCRIPT], {
    encoding: "utf8",
    env: {
      ...process.env,
      REMAND_VERSION: "remand@0.1.0",
      REMAND_INSTALL_DIR: prefixedDir,
      REMAND_RELEASE_BASE_URL: pathToFileURL(darwinRoot).href,
      REMAND_UNAME_S: "Darwin",
      REMAND_UNAME_M: "arm64",
    },
  });
  const prefixedBinaryVersion =
    prefixedInstall.status === 0
      ? execFileSync(path.join(prefixedDir, "remand"), ["--version"], { encoding: "utf8" })
      : "";

  const mismatchRoot = createReleaseFixture("0.1.0", "x86_64-unknown-linux-gnu", "0".repeat(64));
  const mismatchDir = path.join(mismatchRoot, "bin");
  const mismatchInstall = spawnSync("sh", [INSTALL_SCRIPT], {
    encoding: "utf8",
    env: {
      ...process.env,
      REMAND_VERSION: "0.1.0",
      REMAND_INSTALL_DIR: mismatchDir,
      REMAND_RELEASE_BASE_URL: pathToFileURL(mismatchRoot).href,
      REMAND_UNAME_S: "Linux",
      REMAND_UNAME_M: "x86_64",
    },
  });

  const osRoot = fs.mkdtempSync(path.join(os.tmpdir(), "remand-install-os-"));
  tempDirs.push(osRoot);
  const unsupportedOs = spawnSync("sh", [INSTALL_SCRIPT], {
    encoding: "utf8",
    env: {
      ...process.env,
      REMAND_VERSION: "0.1.0",
      REMAND_INSTALL_DIR: path.join(osRoot, "bin"),
      REMAND_UNAME_S: "FreeBSD",
      REMAND_UNAME_M: "amd64",
    },
  });

  outputs = {
    syntax,
    bareInstall,
    bareBinaryVersion,
    prefixedInstall,
    prefixedBinaryVersion,
    mismatchInstall,
    mismatchBinaryExists: fs.existsSync(path.join(mismatchDir, "remand")),
    unsupportedOs,
  };
});

afterAll(() => {
  for (const dir of tempDirs) {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

describe("scripts/install.sh", () => {
  it("passes POSIX shell syntax validation", () => {
    expect(outputs?.syntax.status).toBe(0);
  });

  it("installs remand cleanly for bare and prefixed REMAND_VERSION values", () => {
    expect(outputs?.bareInstall.status).toBe(0);
    expect(outputs?.bareInstall.stdout).toContain("remand 0.1.0");
    expect(outputs?.bareBinaryVersion).toBe("remand 0.1.0\n");

    expect(outputs?.prefixedInstall.status).toBe(0);
    expect(outputs?.prefixedInstall.stdout).toContain("remand 0.1.0");
    expect(outputs?.prefixedBinaryVersion).toBe("remand 0.1.0\n");
  });

  it("rejects SHA-256 mismatch before extraction or installation", () => {
    expect(outputs?.mismatchInstall.status).not.toBe(0);
    expect(outputs?.mismatchInstall.stderr).toContain("SHA-256 mismatch");
    expect(outputs?.mismatchBinaryExists).toBe(false);
  });

  it("fails clearly on unsupported OS/architecture", () => {
    expect(outputs?.unsupportedOs.status).not.toBe(0);
    expect(outputs?.unsupportedOs.stderr).toContain("unsupported platform");
    expect(outputs?.unsupportedOs.stderr).toContain("cargo install remand-cli");
  });
});
