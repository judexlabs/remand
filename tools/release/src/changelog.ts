import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { parseSemver } from "./semver.ts";

/** Default GitHub compare base URL for synthesized Remand changelog sections. */
export const DEFAULT_COMPARE_BASE_URL = "https://github.com/judexlabs/remand/compare";

const NEXT_SECTION_PATTERN = /^## \[/;

const SUBSECTION_PATTERN = /^### /;

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function buildVersionHeadingPattern(version: string): RegExp {
  return new RegExp(`^## \\[${escapeRegExp(version)}\\](?:\\([^)]+\\))? - \\d{4}-\\d{2}-\\d{2}$`);
}

function resolveCliffBin(cwd: string, cliffBin?: string | undefined): string {
  if (cliffBin !== undefined && cliffBin.length > 0) {
    return cliffBin;
  }

  const localBin = path.join(cwd, "node_modules", ".bin", "git-cliff");

  if (fs.existsSync(localBin)) {
    return localBin;
  }

  return "git-cliff";
}

function formatBulletLine(note: string): string {
  const trimmed = note.trim();

  return trimmed.startsWith("- ") ? trimmed : `- ${trimmed}`;
}

function formatVersionHeading(options: {
  version: string;
  nextTag: string;
  prevTag: string | null;
  date: string;
  compareBaseUrl?: string | undefined;
}): string {
  if (options.prevTag !== null && options.prevTag.length > 0) {
    const baseUrl = (options.compareBaseUrl ?? DEFAULT_COMPARE_BASE_URL).replace(/\/+$/, "");

    return `## [${options.version}](${baseUrl}/${options.prevTag}...${options.nextTag}) - ${options.date}`;
  }

  return `## [${options.version}] - ${options.date}`;
}

function trimTrailingEmptyLines(lines: readonly string[]): string[] {
  let end = lines.length;

  while (end > 0 && lines[end - 1]?.trim() === "") {
    end -= 1;
  }

  return lines.slice(0, end);
}

function findSectionEnd(lines: readonly string[], sectionStart: number): number {
  for (let index = sectionStart + 1; index < lines.length; index += 1) {
    const line = lines[index];

    if (line !== undefined && NEXT_SECTION_PATTERN.test(line)) {
      return index;
    }
  }

  return lines.length;
}

function findLastContentIndex(lines: readonly string[], start: number, end: number): number {
  let index = end - 1;

  while (index > start && lines[index]?.trim() === "") {
    index -= 1;
  }

  return index;
}

function injectIntoExistingSection(
  lines: readonly string[],
  sectionStart: number,
  heading: string,
  bulletLine: string,
): string {
  const sectionEnd = findSectionEnd(lines, sectionStart);
  const subheading = `### ${heading}`;
  let subStart = -1;

  for (let index = sectionStart + 1; index < sectionEnd; index += 1) {
    if (lines[index] === subheading) {
      subStart = index;
      break;
    }
  }

  if (subStart !== -1) {
    let subEnd = sectionEnd;

    for (let index = subStart + 1; index < sectionEnd; index += 1) {
      const line = lines[index];

      if (line !== undefined && SUBSECTION_PATTERN.test(line)) {
        subEnd = index;
        break;
      }
    }

    const insertAfter = findLastContentIndex(lines, subStart, subEnd);
    const insertion = insertAfter === subStart ? ["", bulletLine] : [bulletLine];

    return [...lines.slice(0, insertAfter + 1), ...insertion, ...lines.slice(insertAfter + 1)].join(
      "\n",
    );
  }

  const insertAfter = findLastContentIndex(lines, sectionStart, sectionEnd);
  const hasFollowingSection = sectionEnd < lines.length;
  const trailing = hasFollowingSection || lines[lines.length - 1] === "" ? [""] : [];

  return [
    ...lines.slice(0, insertAfter + 1),
    "",
    subheading,
    "",
    bulletLine,
    ...trailing,
    ...lines.slice(sectionEnd),
  ].join("\n");
}

/** Build the git-cliff `--tag-pattern` regex matching `<packageName>@<semver>`. */
export function buildTagPattern(packageName: string): string {
  const escaped = escapeRegExp(packageName);

  return `^${escaped}@(?:0|[1-9][0-9]*)\\.(?:0|[1-9][0-9]*)\\.(?:0|[1-9][0-9]*)(?:-[0-9A-Za-z-]+(?:\\.[0-9A-Za-z-]+)*)?$`;
}

/** Run `git-cliff` to generate or prepend changelog entries for a release target. */
export function renderChangelog(options: {
  cwd: string;
  configPath: string;
  packageName: string;
  includePaths: readonly string[];
  nextTag: string;
  changelogPath: string;
  isInitial: boolean;
  dryRun: boolean;
  cliffBin?: string | undefined;
}): string {
  const bin = resolveCliffBin(options.cwd, options.cliffBin);

  const args = [
    "--config",
    options.configPath,
    "--tag-pattern",
    buildTagPattern(options.packageName),
  ];

  for (const includePath of options.includePaths) {
    args.push("--include-path", includePath);
  }

  if (options.isInitial) {
    args.push("--tag", options.nextTag);

    if (!options.dryRun) {
      args.push("--output", options.changelogPath);
    }
  } else {
    args.push("--unreleased", "--tag", options.nextTag);

    if (options.dryRun) {
      args.push("--strip", "header");
    } else {
      args.push("--prepend", options.changelogPath);
    }
  }

  const resolvedChangelogPath = path.resolve(options.cwd, options.changelogPath);

  if (!options.dryRun && options.isInitial) {
    fs.mkdirSync(path.dirname(resolvedChangelogPath), { recursive: true });
  }

  const stdout = execFileSync(bin, args, {
    cwd: options.cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  });

  if (options.dryRun) {
    return stdout;
  }

  return fs.readFileSync(resolvedChangelogPath, "utf8");
}

/** Insert or append a release note bullet under the given version section of a changelog. */
export function injectReleaseNote(
  markdown: string,
  options: {
    version: string;
    nextTag: string;
    prevTag: string | null;
    date: string;
    note: string;
    heading?: "Dependencies" | "Notes" | undefined;
    compareBaseUrl?: string | undefined;
  },
): string {
  const heading = options.heading ?? "Notes";
  const bulletLine = formatBulletLine(options.note);
  const normalized = markdown.replace(/\r\n/g, "\n");

  if (normalized.trim().length === 0) {
    return `${[formatVersionHeading(options), "", `### ${heading}`, "", bulletLine].join("\n")}\n`;
  }

  const lines = normalized.split("\n");
  const headingPattern = buildVersionHeadingPattern(options.version);
  const existingIndex = lines.findIndex((line) => headingPattern.test(line));

  if (existingIndex !== -1) {
    return injectIntoExistingSection(lines, existingIndex, heading, bulletLine);
  }

  const synthesized = [formatVersionHeading(options), "", `### ${heading}`, "", bulletLine];
  const firstSectionIndex = lines.findIndex((line) => NEXT_SECTION_PATTERN.test(line));

  if (firstSectionIndex !== -1) {
    const before = trimTrailingEmptyLines(lines.slice(0, firstSectionIndex));
    const after = lines.slice(firstSectionIndex);
    const prefix = before.length > 0 ? [...before, ""] : [];

    return [...prefix, ...synthesized, "", ...after].join("\n");
  }

  const before = trimTrailingEmptyLines(lines);

  return `${[...before, "", ...synthesized].join("\n")}\n`;
}

/** Extract the non-empty Markdown body for a specific version heading from a changelog. */
export function extractVersionNotes(changelogContent: string, version: string): string {
  parseSemver(version);

  const lines = changelogContent.replace(/\r\n/g, "\n").split("\n");
  const headingPattern = buildVersionHeadingPattern(version);
  const startIndex = lines.findIndex((line) => headingPattern.test(line));

  if (startIndex === -1) {
    throw new Error(`Version ${version} not found in changelog.`);
  }

  const sectionEnd = findSectionEnd(lines, startIndex);

  const body = lines
    .slice(startIndex + 1, sectionEnd)
    .join("\n")
    .trim();

  if (body.length === 0) {
    throw new Error(`Release notes for version ${version} are empty.`);
  }

  return body;
}
