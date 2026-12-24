import fs from 'node:fs';
import path from 'node:path';
import { parseSemver } from './semver.ts';

/** Internal workspace library crates whose versions stay locked to the CLI workspace version. */
export const INTERNAL_CRATES = ['remand-core', 'remand-guards', 'remand-adapters'] as const;

/** Parsed workspace and internal crate dependency versions from root `Cargo.toml`. */
export interface CargoWorkspaceVersions {
  workspaceVersion: string;
  internalDeps: Record<string, string>;
}

const SECTION_HEADER_PATTERN = /^\s*\[([^\]]+)\]\s*(?:#.*)?$/;
const WORKSPACE_VERSION_PATTERN = /^(\s*version\s*=\s*")([^"]*)(".*)$/;
const INLINE_DEP_PATTERN = /^(\s*)([A-Za-z0-9_-]+)(\s*=\s*\{)([^}]*)(\}.*)$/;
const INLINE_VERSION_FIELD_PATTERN = /(\bversion\s*=\s*")([^"]*)(")/;

function stripLeadingCr(line: string): string {
  return line.endsWith('\r') ? line.slice(0, -1) : line;
}

function getLineEnding(line: string): string {
  return line.endsWith('\r') ? '\r' : '';
}

function isInternalCrate(name: string): boolean {
  return INTERNAL_CRATES.some((crateName) => crateName === name);
}

/** Read `[workspace.package].version` and internal `[workspace.dependencies]` versions. */
export function readCargoWorkspaceVersions(tomlText: string): CargoWorkspaceVersions {
  const lines = tomlText.split('\n');
  let section = '';
  let workspaceVersion: string | undefined;
  const internalDeps: Record<string, string> = {};

  for (const rawLine of lines) {
    const line = stripLeadingCr(rawLine);
    const headerMatch = SECTION_HEADER_PATTERN.exec(line);
    if (headerMatch !== null) {
      section = headerMatch[1]?.trim() ?? '';
      continue;
    }

    if (section === 'workspace.package') {
      const verMatch = WORKSPACE_VERSION_PATTERN.exec(line);
      if (verMatch !== null && verMatch[2] !== undefined) {
        workspaceVersion = verMatch[2];
      }
      continue;
    }

    if (section === 'workspace.dependencies') {
      const depMatch = INLINE_DEP_PATTERN.exec(line);
      const depName = depMatch?.[2];
      const depBody = depMatch?.[4];
      if (depName !== undefined && depBody !== undefined && isInternalCrate(depName)) {
        const verMatch = INLINE_VERSION_FIELD_PATTERN.exec(depBody);
        if (verMatch !== null && verMatch[2] !== undefined) {
          internalDeps[depName] = verMatch[2];
        }
      }
    }
  }

  if (workspaceVersion === undefined) {
    throw new Error('Missing `[workspace.package].version` in Cargo.toml.');
  }

  for (const crateName of INTERNAL_CRATES) {
    if (internalDeps[crateName] === undefined) {
      throw new Error(`Missing version field for internal crate "${crateName}" in Cargo.toml.`);
    }
  }

  parseSemver(workspaceVersion);

  return { workspaceVersion, internalDeps };
}

/** Rewrite only `[workspace.package].version` and internal crate versions in root `Cargo.toml`. */
export function updateCargoWorkspaceVersions(tomlText: string, nextVersion: string): string {
  parseSemver(nextVersion);

  const lines = tomlText.split('\n');
  let section = '';
  let updatedWorkspaceVersion = false;
  const updatedDeps = new Set<string>();

  const rewritten = lines.map((rawLine) => {
    const cr = getLineEnding(rawLine);
    const line = stripLeadingCr(rawLine);
    const headerMatch = SECTION_HEADER_PATTERN.exec(line);
    if (headerMatch !== null) {
      section = headerMatch[1]?.trim() ?? '';
      return rawLine;
    }

    if (section === 'workspace.package') {
      const verMatch = WORKSPACE_VERSION_PATTERN.exec(line);
      if (verMatch !== null && verMatch[1] !== undefined && verMatch[3] !== undefined) {
        updatedWorkspaceVersion = true;
        return `${verMatch[1]}${nextVersion}${verMatch[3]}${cr}`;
      }
      return rawLine;
    }

    if (section === 'workspace.dependencies') {
      const depMatch = INLINE_DEP_PATTERN.exec(line);
      const depName = depMatch?.[2];
      const depBody = depMatch?.[4];
      if (
        depMatch !== null &&
        depName !== undefined &&
        depBody !== undefined &&
        isInternalCrate(depName)
      ) {
        const verMatch = INLINE_VERSION_FIELD_PATTERN.exec(depBody);
        if (verMatch === null) {
          throw new Error(
            `Missing inline version field for internal crate "${depName}" in Cargo.toml.`,
          );
        }
        updatedDeps.add(depName);
        const nextBody = depBody.replace(INLINE_VERSION_FIELD_PATTERN, `$1${nextVersion}$3`);
        return `${depMatch[1]}${depName}${depMatch[3]}${nextBody}${depMatch[5]}${cr}`;
      }
    }

    return rawLine;
  });

  if (!updatedWorkspaceVersion) {
    throw new Error('Missing `[workspace.package].version` in Cargo.toml.');
  }

  for (const crateName of INTERNAL_CRATES) {
    if (!updatedDeps.has(crateName)) {
      throw new Error(`Missing internal workspace dependency "${crateName}" in Cargo.toml.`);
    }
  }

  return rewritten.join('\n');
}

/** Assert that root `Cargo.toml` workspace and internal crate versions all equal `expectedVersion`. */
export function verifyCargoWorkspaceVersions(tomlText: string, expectedVersion: string): void {
  const { workspaceVersion, internalDeps } = readCargoWorkspaceVersions(tomlText);

  if (workspaceVersion !== expectedVersion) {
    throw new Error(
      `Version mismatch in Cargo.toml [workspace.package]: expected ${expectedVersion}, found ${workspaceVersion}.`,
    );
  }

  for (const crateName of INTERNAL_CRATES) {
    const depVersion = internalDeps[crateName];
    if (depVersion !== expectedVersion) {
      throw new Error(
        `Version mismatch in Cargo.toml [workspace.dependencies].${crateName}: expected ${expectedVersion}, found ${depVersion ?? 'missing'}.`,
      );
    }
  }
}

/** Verify that `catalog/rules.json` and `crates/remand-core/catalog/rules.json` are byte-identical. */
export function verifyCatalogParity(cwd: string): void {
  const canonicalPath = path.join(cwd, 'catalog/rules.json');
  const mirrorPath = path.join(cwd, 'crates/remand-core/catalog/rules.json');

  if (!fs.existsSync(canonicalPath)) {
    throw new Error('Missing canonical catalog/rules.json.');
  }

  if (!fs.existsSync(mirrorPath)) {
    throw new Error('Missing mirror crates/remand-core/catalog/rules.json.');
  }

  const canonical = fs.readFileSync(canonicalPath);
  const mirror = fs.readFileSync(mirrorPath);

  if (!canonical.equals(mirror)) {
    throw new Error(
      'Catalog parity mismatch: crates/remand-core/catalog/rules.json differs from catalog/rules.json.',
    );
  }
}
