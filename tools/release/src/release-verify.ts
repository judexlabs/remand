import fs from "node:fs";
import path from "node:path";
import { verifyCargoWorkspaceVersions, verifyCatalogParity } from "./cargo-manifest.ts";
import { extractVersionNotes } from "./changelog.ts";
import { getJsonAt, readJsonFile, writeTextFile } from "./release-io.ts";
import { parseSemver, resolveNpmDistTag } from "./semver.ts";
import { parsePackageTag } from "./tags.ts";
import { resolveReleaseTarget, type ReleaseTarget, type TargetKey } from "./targets.ts";

/** Verified metadata emitted by `verifyReleaseTag` for CI workflows. */
export interface VerifyTagResult {
  targetKey: TargetKey;
  packageName: string;
  version: string;
  isPrerelease: boolean;
  distTag: string;
  isLatestRelease: boolean;
}

const NEXT_SECTION_RE = /^## \[/;

function resolveTagTarget(tag: string): {
  parsed: { packageName: string; version: string };
  target: ReleaseTarget;
} {
  const parsed = parsePackageTag(tag);
  if (parsed === null) {
    throw new Error(`Invalid package release tag: "${tag}". Expected "<package>@<semver>".`);
  }
  return { parsed, target: resolveReleaseTarget(parsed.packageName) };
}

function readChangelog(cwd: string, target: ReleaseTarget): string {
  const fullPath = path.resolve(cwd, target.changelogPath);
  if (!fs.existsSync(fullPath)) {
    throw new Error(`Changelog file "${target.changelogPath}" does not exist.`);
  }
  return fs.readFileSync(fullPath, "utf8");
}

/** Extract a single version section including its heading line from a changelog. */
export function sliceChangelogSection(markdown: string, version: string): string {
  const escaped = version.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const heading = new RegExp(`^## \\[${escaped}\\](?:\\([^)]+\\))? - \\d{4}-\\d{2}-\\d{2}$`);
  const lines = markdown.replace(/\r\n/g, "\n").split("\n");
  const start = lines.findIndex((line) => heading.test(line));
  if (start === -1) {
    throw new Error(`Version ${version} not found in changelog.`);
  }
  const next = lines.findIndex((line, i) => i > start && NEXT_SECTION_RE.test(line));
  let end = next === -1 ? lines.length : next;
  while (end > start + 1 && lines[end - 1]?.trim() === "") {
    end -= 1;
  }
  return `${lines.slice(start, end).join("\n")}\n`;
}

/** Verify tag syntax, manifest versions, catalog parity, and changelog presence for CI. */
export function verifyReleaseTag(
  cwd: string,
  tag: string,
  githubOutputPath?: string | undefined,
): VerifyTagResult {
  const { parsed, target } = resolveTagTarget(tag);
  const semver = parseSemver(parsed.version);

  if (target.cargoManifestPath !== undefined) {
    const cargoText = fs.readFileSync(path.join(cwd, target.cargoManifestPath), "utf8");
    verifyCargoWorkspaceVersions(cargoText, parsed.version);
    verifyCatalogParity(cwd);
  }

  for (const entry of target.jsonManifests) {
    const version = getJsonAt(readJsonFile(path.join(cwd, entry.path)), entry.jsonPath, entry.path);
    if (version !== parsed.version) {
      throw new Error(
        `Version mismatch in ${entry.path} (${entry.jsonPath.join(".")}): expected ${parsed.version}, found ${version}.`,
      );
    }
  }

  extractVersionNotes(readChangelog(cwd, target), parsed.version);

  const isPrerelease = semver.prerelease.length > 0;
  const distTag = resolveNpmDistTag(parsed.version);
  const isLatestRelease = target.isLatestGithubRelease && !isPrerelease;
  const outputLines = [
    `target_key=${target.key}`,
    `package_name=${target.packageName}`,
    `version=${parsed.version}`,
    `is_prerelease=${String(isPrerelease)}`,
    `dist_tag=${distTag}`,
    `is_latest_release=${String(isLatestRelease)}`,
    "",
  ].join("\n");

  if (githubOutputPath !== undefined && githubOutputPath.length > 0) {
    writeTextFile(cwd, githubOutputPath, outputLines, true);
  }

  return {
    targetKey: target.key,
    packageName: target.packageName,
    version: parsed.version,
    isPrerelease,
    distTag,
    isLatestRelease,
  };
}

/** Extract the Markdown release notes for a `<package>@<semver>` tag. */
export function extractReleaseNotes(
  cwd: string,
  tag: string,
  outputPath?: string | undefined,
): string {
  const { parsed, target } = resolveTagTarget(tag);
  const notes = extractVersionNotes(readChangelog(cwd, target), parsed.version);

  if (outputPath !== undefined && outputPath.length > 0) {
    writeTextFile(cwd, outputPath, `${notes}\n`, false);
  }

  return notes;
}
