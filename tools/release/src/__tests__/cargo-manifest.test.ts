import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterAll, describe, expect, it } from "vite-plus/test";
import {
  readCargoWorkspaceVersions,
  updateCargoWorkspaceVersions,
  verifyCargoWorkspaceVersions,
  verifyCatalogParity,
} from "../cargo-manifest.ts";

const tempDirs: string[] = [];

function makeTempDir(): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "remand-cargo-test-"));
  tempDirs.push(dir);
  return dir;
}

afterAll(() => {
  for (const dir of tempDirs) {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

describe("Cargo.toml workspace version rewriting", () => {
  it("rewrites only workspace.package and internal crate versions regardless of key order", () => {
    const sample = [
      "[workspace]",
      'resolver = "3"',
      "",
      "[workspace.package]",
      "# keep this comment",
      'version = "0.1.0" # inline comment',
      'edition = "2024"',
      "",
      "[workspace.dependencies]",
      'remand-core = { path = "crates/remand-core", version = "0.1.0" }',
      'remand-guards = { version = "0.1.0", path = "crates/remand-guards" }',
      'remand-adapters = { path = "crates/remand-adapters", version = "0.1.0" }',
      'serde = { version = "1", features = ["derive"] }',
      'clap = { version = "4", features = ["derive"] }',
      "",
    ].join("\n");

    const updated = updateCargoWorkspaceVersions(sample, "0.2.0-rc.1");

    expect(updated).toContain("# keep this comment");
    expect(updated).toContain('version = "0.2.0-rc.1" # inline comment');
    expect(updated).toContain(
      'remand-core = { path = "crates/remand-core", version = "0.2.0-rc.1" }',
    );
    expect(updated).toContain(
      'remand-guards = { version = "0.2.0-rc.1", path = "crates/remand-guards" }',
    );
    expect(updated).toContain(
      'remand-adapters = { path = "crates/remand-adapters", version = "0.2.0-rc.1" }',
    );
    expect(updated).toContain('serde = { version = "1", features = ["derive"] }');
    expect(updated).toContain('clap = { version = "4", features = ["derive"] }');

    expect(readCargoWorkspaceVersions(updated)).toEqual({
      workspaceVersion: "0.2.0-rc.1",
      internalDeps: {
        "remand-core": "0.2.0-rc.1",
        "remand-guards": "0.2.0-rc.1",
        "remand-adapters": "0.2.0-rc.1",
      },
    });
    expect(() => verifyCargoWorkspaceVersions(updated, "0.2.0-rc.1")).not.toThrow();
    expect(() => verifyCargoWorkspaceVersions(updated, "0.2.0")).toThrow();
  });

  it("throws when workspace.package version or internal crate versions are missing", () => {
    const missingDep = [
      "[workspace.package]",
      'version = "0.1.0"',
      "[workspace.dependencies]",
      'remand-core = { version = "0.1.0", path = "crates/remand-core" }',
    ].join("\n");

    expect(() => updateCargoWorkspaceVersions(missingDep, "0.2.0")).toThrow();
    expect(() => readCargoWorkspaceVersions(missingDep)).toThrow();
  });
});

describe("verifyCatalogParity", () => {
  it("passes on byte-identical files and fails on drift or missing mirror", () => {
    const root = makeTempDir();
    fs.mkdirSync(path.join(root, "catalog"), { recursive: true });
    fs.mkdirSync(path.join(root, "crates/remand-core/catalog"), { recursive: true });

    fs.writeFileSync(path.join(root, "catalog/rules.json"), '[{"id":"RMD-1"}]\n', "utf8");
    expect(() => verifyCatalogParity(root)).toThrow();

    fs.writeFileSync(
      path.join(root, "crates/remand-core/catalog/rules.json"),
      '[{"id":"RMD-1"}]\n',
      "utf8",
    );
    expect(() => verifyCatalogParity(root)).not.toThrow();

    fs.writeFileSync(
      path.join(root, "crates/remand-core/catalog/rules.json"),
      '[{"id":"RMD-1"}] \n',
      "utf8",
    );
    expect(() => verifyCatalogParity(root)).toThrow();
  });
});
