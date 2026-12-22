import fs from "node:fs";
import path from "node:path";
import {
  readCargoWorkspaceVersions,
  updateCargoWorkspaceVersions,
  verifyCatalogParity,
} from "./cargo-manifest.ts";
import { injectReleaseNote, renderChangelog } from "./changelog.ts";
import { classifyCommits, type CommitSummary } from "./commits.ts";
import {
  listTags,
  readCommits,
  readPrimaryJsonVersion,
  runCmd,
  runGit,
  syncJsonManifests,
  uniqueJsonManifestPaths,
  writeTextFile,
} from "./release-io.ts";
import {
  extractReleaseNotes,
  sliceChangelogSection as sliceSection,
  verifyReleaseTag,
  type VerifyTagResult,
} from "./release-verify.ts";
import { bumpSemver, parseSemver, type BumpKind } from "./semver.ts";
import { findLatestPackageTag } from "./tags.ts";
import {
  DEFAULT_BRANCH,
  RELEASE_TARGETS,
  resolveReleaseTarget,
  type ReleaseTarget,
  type TargetKey,
} from "./targets.ts";

export { extractReleaseNotes, verifyReleaseTag, type VerifyTagResult };

/** Options accepted by `runRelease`. */
export interface ReleaseOptions {
  cwd: string;
  targetKey: TargetKey;
  bumpOrVersion?: string | undefined;
  preid?: string | undefined;
  dryRun?: boolean | undefined;
  verify?: boolean | undefined;
  allowEmpty?: boolean | undefined;
  allowBranch?: boolean | undefined;
  withLint?: boolean | undefined;
  note?: string | undefined;
  cliffBin?: string | undefined;
  formatCommand?: readonly string[] | undefined;
  cargoLockCommand?: readonly string[] | undefined;
  verifyCommands?: readonly (readonly string[])[] | undefined;
}

/** Structured outcome returned by `runRelease`. */
export interface ReleaseResult {
  packageName: string;
  version: string;
  tag: string;
  changelogPath: string;
  preview: string;
  modifiedFiles: string[];
  catalogChangedReminder: boolean;
  linkedLint?: ReleaseResult | undefined;
}

interface ReleasePlan {
  target: ReleaseTarget;
  currentVersion: string;
  prevTag: string | null;
  summary: CommitSummary;
  nextVersion: string;
  nextTag: string;
  allowEmpty: boolean;
  note: string | undefined;
  heading: "Dependencies" | "Notes";
  catalogChanged: boolean;
}

const BUMP_KINDS = new Set<string>(["patch", "minor", "major", "prepatch", "preminor", "premajor"]);
const DEFAULT_FORMAT_CMD: readonly string[] = ["pnpm", "exec", "vp", "fmt"];
const DEFAULT_CARGO_LOCK_CMD: readonly string[] = ["cargo", "update", "--workspace", "--offline"];
const CLI_VERIFY_CMDS: readonly (readonly string[])[] = [
  ["cargo", "fmt", "--all", "--", "--check"],
  ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
  ["cargo", "test", "--workspace"],
  ["cargo", "package", "-p", "remand-core", "--locked", "--allow-dirty"],
];
const LINT_VERIFY_CMDS: readonly (readonly string[])[] = [
  ["pnpm", "--filter", "@judexlabs/remand-lint", "build"],
  ["pnpm", "--filter", "@judexlabs/remand-lint", "typecheck"],
  ["pnpm", "--filter", "@judexlabs/remand-lint", "test"],
  ["pnpm", "--filter", "@judexlabs/release-tool", "test"],
  ["pnpm", "exec", "vp", "lint"],
];

function readTargetVersion(cwd: string, target: ReleaseTarget): string {
  if (target.cargoManifestPath !== undefined) {
    const cargoText = fs.readFileSync(path.join(cwd, target.cargoManifestPath), "utf8");
    return readCargoWorkspaceVersions(cargoText).workspaceVersion;
  }
  return readPrimaryJsonVersion(cwd, target);
}

function checkPreconditions(cwd: string, dryRun: boolean, allowBranch: boolean): void {
  if (dryRun) {
    return;
  }
  if (runGit(cwd, ["status", "--porcelain"]).trim().length > 0) {
    throw new Error("Working tree is not clean. Commit or stash changes before releasing.");
  }
  if (allowBranch) {
    return;
  }
  const branch = runGit(cwd, ["branch", "--show-current"]).trim();
  if (branch !== DEFAULT_BRANCH) {
    throw new Error(
      `Releases must be run from "${DEFAULT_BRANCH}" (current: "${branch || "detached HEAD"}"). Pass --allow-branch to override.`,
    );
  }
}

function assertExplicitTagFree(
  packageName: string,
  tags: readonly string[],
  bumpOrVersion?: string | undefined,
): void {
  if (bumpOrVersion === undefined || BUMP_KINDS.has(bumpOrVersion)) {
    return;
  }
  parseSemver(bumpOrVersion);
  const tag = `${packageName}@${bumpOrVersion}`;
  if (tags.includes(tag)) {
    throw new Error(`Release tag "${tag}" already exists.`);
  }
}

function checkCommitGate(
  packageName: string,
  prevTag: string | null,
  summary: CommitSummary,
  allowEmpty: boolean,
  note?: string | undefined,
): void {
  if (allowEmpty && (note === undefined || note.length === 0)) {
    throw new Error('--allow-empty requires a non-empty --note "<text>".');
  }
  if (prevTag !== null && summary.visibleCount === 0 && (!allowEmpty || !note)) {
    throw new Error(
      `No visible commits for ${packageName} since ${prevTag}. Skipped commits: ${summary.skippedSubjects.join(", ") || "(none)"}. Pass --allow-empty --note "<text>" to cut an explicit release.`,
    );
  }
}

function pickVersion(
  current: string,
  prevTag: string | null,
  summary: CommitSummary,
  preid: string,
  bumpOrVersion?: string | undefined,
): string {
  if (bumpOrVersion !== undefined) {
    return BUMP_KINDS.has(bumpOrVersion)
      ? bumpSemver(current, bumpOrVersion as BumpKind, preid)
      : bumpOrVersion;
  }
  return prevTag === null
    ? current
    : bumpSemver(current, summary.recommendedBump ?? "patch", preid);
}

function preparePlan(
  cwd: string,
  target: ReleaseTarget,
  tags: readonly string[],
  options: {
    bumpOrVersion?: string | undefined;
    preid: string;
    allowEmpty: boolean;
    note?: string | undefined;
    heading: "Dependencies" | "Notes";
  },
): ReleasePlan {
  if (target.key === "cli") {
    verifyCatalogParity(cwd);
  }

  const currentVersion = readTargetVersion(cwd, target);
  assertExplicitTagFree(target.packageName, tags, options.bumpOrVersion);

  const prevTag = findLatestPackageTag(tags, target.packageName);
  const commits = readCommits(cwd, prevTag, target.includePaths);
  const summary = classifyCommits(commits, currentVersion);

  checkCommitGate(target.packageName, prevTag, summary, options.allowEmpty, options.note);

  const nextVersion = pickVersion(
    currentVersion,
    prevTag,
    summary,
    options.preid,
    options.bumpOrVersion,
  );
  const nextTag = `${target.packageName}@${nextVersion}`;

  if (tags.includes(nextTag)) {
    throw new Error(`Release tag "${nextTag}" already exists.`);
  }

  const catalogChanged = readCommits(cwd, prevTag, ["catalog/rules.json"]).length > 0;

  return {
    target,
    currentVersion,
    prevTag,
    summary,
    nextVersion,
    nextTag,
    allowEmpty: options.allowEmpty,
    note: options.note,
    heading: options.heading,
    catalogChanged,
  };
}

function prepareLinkedLintPlan(
  cwd: string,
  cliPlan: ReleasePlan,
  tags: readonly string[],
  preid: string,
): ReleasePlan {
  const lintTarget = RELEASE_TARGETS.lint;
  const currentLintVersion = readTargetVersion(cwd, lintTarget);
  const prevLintTag = findLatestPackageTag(tags, lintTarget.packageName);
  const lintCommits = readCommits(cwd, prevLintTag, lintTarget.includePaths);
  const lintSummary = classifyCommits(lintCommits, currentLintVersion);
  const cliPre = parseSemver(cliPlan.nextVersion).prerelease;
  const isCliPre = cliPre.length > 0;
  const linkedPreid =
    isCliPre && typeof cliPre[0] === "string" && cliPre[0].length > 0 ? cliPre[0] : preid;
  const linkedBump = isCliPre
    ? lintSummary.hasBreaking || lintSummary.hasFeature
      ? "preminor"
      : "prepatch"
    : undefined;

  return preparePlan(cwd, lintTarget, tags, {
    bumpOrVersion: linkedBump,
    preid: linkedPreid,
    allowEmpty: true,
    note: `Synced with ${cliPlan.nextTag}`,
    heading: "Notes",
  });
}

function renderPlanNotes(opts: ReleaseOptions, plan: ReleasePlan): string {
  const dryRun = opts.dryRun ?? false;
  const fullPath = path.resolve(opts.cwd, plan.target.changelogPath);
  const isInitial = plan.prevTag === null || !fs.existsSync(fullPath);
  const meta = {
    version: plan.nextVersion,
    nextTag: plan.nextTag,
    prevTag: plan.prevTag,
    date: new Date().toISOString().slice(0, 10),
    note: plan.note ?? "",
    heading: plan.heading,
  };

  if (plan.prevTag !== null && plan.summary.visibleCount === 0 && plan.note !== undefined) {
    if (dryRun) {
      return injectReleaseNote("", meta);
    }
    const existing = fs.existsSync(fullPath) ? fs.readFileSync(fullPath, "utf8") : "";
    const updated = injectReleaseNote(existing, meta);
    writeTextFile(opts.cwd, plan.target.changelogPath, updated, false);
    return sliceSection(updated, plan.nextVersion);
  }

  let markdown = renderChangelog({
    cwd: opts.cwd,
    configPath: "cliff.toml",
    packageName: plan.target.packageName,
    includePaths: plan.target.includePaths,
    nextTag: plan.nextTag,
    changelogPath: plan.target.changelogPath,
    isInitial,
    dryRun,
    cliffBin: opts.cliffBin,
  });

  if (plan.note !== undefined && plan.note.length > 0) {
    markdown = injectReleaseNote(markdown, meta);
    if (!dryRun) {
      writeTextFile(opts.cwd, plan.target.changelogPath, markdown, false);
    }
  }

  return dryRun || isInitial ? markdown : sliceSection(markdown, plan.nextVersion);
}

function runVerificationCommands(
  cwd: string,
  commands: readonly (readonly string[])[],
  modifiedFiles: readonly string[],
): void {
  for (const cmd of commands) {
    try {
      runCmd(cwd, cmd);
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      throw new Error(
        `Verification command failed (${cmd.join(" ")}): ${detail}. Release aborted; inspect or revert: ${modifiedFiles.join(", ")}.`,
        { cause: error },
      );
    }
  }
}

function executePlan(
  opts: ReleaseOptions,
  plan: ReleasePlan,
  showCatalogReminder: boolean,
): ReleaseResult {
  const dryRun = opts.dryRun ?? false;
  const target = plan.target;
  const jsonFiles = uniqueJsonManifestPaths(target);
  const cargoFiles: string[] = [];
  if (target.cargoManifestPath !== undefined) {
    cargoFiles.push(target.cargoManifestPath);
    if (fs.existsSync(path.join(opts.cwd, "Cargo.lock"))) {
      cargoFiles.push("Cargo.lock");
    }
  }

  const modifiedFiles = [...cargoFiles, ...jsonFiles, target.changelogPath];
  const preview = renderPlanNotes(opts, plan);

  if (!dryRun) {
    if (target.cargoManifestPath !== undefined) {
      const cargoPath = path.join(opts.cwd, target.cargoManifestPath);
      const nextCargo = updateCargoWorkspaceVersions(
        fs.readFileSync(cargoPath, "utf8"),
        plan.nextVersion,
      );
      writeTextFile(opts.cwd, target.cargoManifestPath, nextCargo, false);
      if (fs.existsSync(path.join(opts.cwd, "Cargo.lock"))) {
        runCmd(opts.cwd, opts.cargoLockCommand ?? DEFAULT_CARGO_LOCK_CMD);
      }
    }

    syncJsonManifests(opts.cwd, target, plan.nextVersion);

    const fmtTargets = [...jsonFiles, target.changelogPath];
    const fmtCmd = opts.formatCommand ?? DEFAULT_FORMAT_CMD;
    if (fmtCmd.length > 0 && fmtTargets.length > 0) {
      runCmd(opts.cwd, fmtCmd, fmtTargets);
    }

    if (opts.verify ?? true) {
      const defaultVerify = target.key === "cli" ? CLI_VERIFY_CMDS : LINT_VERIFY_CMDS;
      runVerificationCommands(opts.cwd, opts.verifyCommands ?? defaultVerify, modifiedFiles);
    }

    runGit(opts.cwd, ["add", "--", ...modifiedFiles]);
    runGit(opts.cwd, ["commit", "-m", `chore(release): ${plan.nextTag}`]);
    runGit(opts.cwd, ["tag", "-a", plan.nextTag, "-m", plan.nextTag]);
  }

  return {
    packageName: target.packageName,
    version: plan.nextVersion,
    tag: plan.nextTag,
    changelogPath: target.changelogPath,
    preview,
    modifiedFiles,
    catalogChangedReminder: showCatalogReminder && plan.catalogChanged,
  };
}

/** Run a release (or dry-run) for `cli` or `lint`, optionally linked via `withLint`. */
export function runRelease(options: ReleaseOptions): ReleaseResult {
  const target = resolveReleaseTarget(options.targetKey);
  const dryRun = options.dryRun ?? false;
  const withLint = options.withLint ?? false;
  const preid = options.preid ?? "rc";
  const note = options.note?.trim() || undefined;

  if (withLint && target.key !== "cli") {
    throw new Error("--with-lint is only supported when releasing cli.");
  }

  checkPreconditions(options.cwd, dryRun, options.allowBranch ?? false);

  const tags = listTags(options.cwd);
  const primaryPlan = preparePlan(options.cwd, target, tags, {
    bumpOrVersion: options.bumpOrVersion,
    preid,
    allowEmpty: options.allowEmpty ?? false,
    note,
    heading: "Notes",
  });

  // INVARIANT: Preflight linked lint release before mutating or tagging cli so failures stay atomic.
  const linkedPlan = withLint
    ? prepareLinkedLintPlan(options.cwd, primaryPlan, tags, preid)
    : undefined;

  const result = executePlan(options, primaryPlan, !withLint);
  if (linkedPlan !== undefined) {
    result.linkedLint = executePlan(options, linkedPlan, false);
  }
  return result;
}
