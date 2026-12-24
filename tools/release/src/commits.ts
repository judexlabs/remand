import { parseSemver } from './semver.ts';

/** Raw Git commit metadata extracted for Conventional Commits classification. */
export interface CommitRecord {
  sha: string;
  subject: string;
  body: string;
}

/** Aggregated visibility and SemVer bump recommendation for a commit range. */
export interface CommitSummary {
  visibleCount: number;
  skippedSubjects: string[];
  recommendedBump: 'patch' | 'minor' | 'major' | null;
  hasBreaking: boolean;
  hasFeature: boolean;
}

const CONVENTIONAL_SUBJECT_PATTERN = /^([a-z][a-z0-9-]*)(?:\(([^)]*)\))?(!)?:\s*(.+)$/;

const BREAKING_FOOTER_PATTERN = /^(?:BREAKING CHANGE|BREAKING-CHANGE):\s*/m;

const VISIBLE_TYPES = new Set(['feat', 'fix', 'perf', 'refactor', 'docs']);

function isVisibleCommit(type: string, scope: string | undefined, isBreaking: boolean): boolean {
  if (isBreaking) {
    return true;
  }

  if (VISIBLE_TYPES.has(type)) {
    return true;
  }

  return type === 'chore' && scope === 'deps';
}

function resolveRecommendedBump(
  visibleCount: number,
  hasBreaking: boolean,
  hasFeature: boolean,
  majorVersion: number,
): 'patch' | 'minor' | 'major' | null {
  if (visibleCount === 0) {
    return null;
  }

  if (hasBreaking) {
    return majorVersion === 0 ? 'minor' : 'major';
  }

  if (hasFeature) {
    return 'minor';
  }

  return 'patch';
}

/** Classify Conventional Commits and recommend the next SemVer bump (`0.x` breaking bumps `minor`). */
export function classifyCommits(
  commits: readonly CommitRecord[],
  currentVersion: string,
): CommitSummary {
  const parsedVersion = parseSemver(currentVersion);
  const skippedSubjects: string[] = [];
  let visibleCount = 0;
  let hasBreaking = false;
  let hasFeature = false;

  for (const commit of commits) {
    const match = CONVENTIONAL_SUBJECT_PATTERN.exec(commit.subject.trim());

    if (match === null) {
      skippedSubjects.push(commit.subject);
      continue;
    }

    const commitType = match[1];
    const commitScope = match[2];
    const hasBang = match[3] === '!';
    const isBreaking = hasBang || BREAKING_FOOTER_PATTERN.test(commit.body);

    if (commitType === undefined || !isVisibleCommit(commitType, commitScope, isBreaking)) {
      skippedSubjects.push(commit.subject);
      continue;
    }

    visibleCount += 1;

    if (isBreaking) {
      hasBreaking = true;
    }

    if (commitType === 'feat') {
      hasFeature = true;
    }
  }

  const recommendedBump = resolveRecommendedBump(
    visibleCount,
    hasBreaking,
    hasFeature,
    parsedVersion.major,
  );

  return {
    visibleCount,
    skippedSubjects,
    recommendedBump,
    hasBreaking,
    hasFeature,
  };
}
