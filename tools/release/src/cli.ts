#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import { sha256Hex } from './canonical.ts';
import { writeRemandManifest } from './manifest.ts';
import {
  extractReleaseNotes,
  runRelease,
  verifyReleaseTag,
  type ReleaseResult,
} from './release.ts';

const USAGE = [
  'Usage:',
  '  judex-release <cli|lint> [bump|semver] [--preid <id>] [--dry-run] [--no-verify] [--allow-empty] [--allow-branch] [--with-lint] [--note <text>]',
  '  judex-release verify-tag --tag <git-tag> [--github-output <path>]',
  '  judex-release notes --tag <git-tag> [--output <file>]',
  '  judex-release manifest [--tag <git-tag>] [--output <file>] [--check]',
].join('\n');

function readFlagValue(
  args: readonly string[],
  index: number,
  flagName: string,
): { value: string; consumed: number } {
  const current = args[index];

  if (current !== undefined && current.startsWith(`${flagName}=`)) {
    const value = current.slice(flagName.length + 1);
    if (value.length === 0) {
      throw new Error(`Flag ${flagName} requires a value.`);
    }
    return { value, consumed: 0 };
  }

  const next = args[index + 1];
  if (next === undefined || next.length === 0 || next.startsWith('--')) {
    throw new Error(`Flag ${flagName} requires a value.`);
  }

  return { value: next, consumed: 1 };
}

function printReleaseResult(result: ReleaseResult, dryRun: boolean): void {
  const header = dryRun ? `[dry-run] Planned release ${result.tag}` : `Released ${result.tag}`;
  process.stdout.write(`${header}\n`);
  process.stdout.write(`Modified files: ${result.modifiedFiles.join(', ')}\n`);
  process.stdout.write(`\n${result.preview.trimEnd()}\n`);

  if (result.catalogChangedReminder) {
    const otherTarget = result.packageName === 'remand' ? 'lint' : 'cli';
    process.stdout.write(
      `\nNote: catalog/rules.json changed. Consider releasing ${otherTarget} as well (or passing --with-lint when releasing cli).\n`,
    );
  }

  if (result.linkedLint !== undefined) {
    process.stdout.write('\n');
    printReleaseResult(result.linkedLint, dryRun);
  }
}

function handleVerifyTag(args: readonly string[], cwd: string): void {
  let tag: string | undefined;
  let githubOutput: string | undefined;

  for (let index = 0; index < args.length; index += 1) {
    const token = args[index];
    if (token === undefined) {
      continue;
    }

    if (token === '--tag' || token.startsWith('--tag=')) {
      const parsed = readFlagValue(args, index, '--tag');
      tag = parsed.value;
      index += parsed.consumed;
      continue;
    }

    if (token === '--github-output' || token.startsWith('--github-output=')) {
      const parsed = readFlagValue(args, index, '--github-output');
      githubOutput = parsed.value;
      index += parsed.consumed;
      continue;
    }

    throw new Error(`Unknown flag for verify-tag: ${token}`);
  }

  if (tag === undefined) {
    throw new Error('verify-tag requires --tag <git-tag>.');
  }

  const verified = verifyReleaseTag(cwd, tag, githubOutput);
  process.stdout.write(
    `Verified ${verified.packageName}@${verified.version} (target: ${verified.targetKey}, dist-tag: ${verified.distTag}, latest: ${String(verified.isLatestRelease)})\n`,
  );
}

function handleNotes(args: readonly string[], cwd: string): void {
  let tag: string | undefined;
  let output: string | undefined;

  for (let index = 0; index < args.length; index += 1) {
    const token = args[index];
    if (token === undefined) {
      continue;
    }

    if (token === '--tag' || token.startsWith('--tag=')) {
      const parsed = readFlagValue(args, index, '--tag');
      tag = parsed.value;
      index += parsed.consumed;
      continue;
    }

    if (token === '--output' || token.startsWith('--output=')) {
      const parsed = readFlagValue(args, index, '--output');
      output = parsed.value;
      index += parsed.consumed;
      continue;
    }

    throw new Error(`Unknown flag for notes: ${token}`);
  }

  if (tag === undefined) {
    throw new Error('notes requires --tag <git-tag>.');
  }

  const notes = extractReleaseNotes(cwd, tag, output);
  if (output === undefined) {
    process.stdout.write(`${notes}\n`);
  }
}

function resolveRepoRoot(startDir: string): string {
  let current = path.resolve(startDir);
  while (true) {
    const hasCargo = fs.existsSync(path.join(current, 'Cargo.toml'));
    const hasCatalog = fs.existsSync(path.join(current, 'catalog/rules.json'));
    if (hasCargo && hasCatalog) {
      return current;
    }
    const parent = path.dirname(current);
    if (parent === current) {
      throw new Error(
        'Could not locate Remand repository root (Cargo.toml and catalog/rules.json).',
      );
    }
    current = parent;
  }
}

function handleManifest(args: readonly string[], cwd: string): void {
  let tag: string | undefined;
  let output: string | undefined;
  let check = false;

  for (let index = 0; index < args.length; index += 1) {
    const token = args[index];
    if (token === undefined) {
      continue;
    }

    if (token === '--tag' || token.startsWith('--tag=')) {
      const parsed = readFlagValue(args, index, '--tag');
      tag = parsed.value;
      index += parsed.consumed;
      continue;
    }

    if (token === '--output' || token.startsWith('--output=')) {
      const parsed = readFlagValue(args, index, '--output');
      output = parsed.value;
      index += parsed.consumed;
      continue;
    }

    if (token === '--check') {
      check = true;
      continue;
    }

    throw new Error(`Unknown flag for manifest: ${token}`);
  }

  const repoRoot = resolveRepoRoot(cwd);
  const outputPath = output !== undefined ? path.resolve(cwd, output) : undefined;
  const json = writeRemandManifest({
    repoRoot,
    ...(tag !== undefined ? { tag } : {}),
    ...(outputPath !== undefined ? { outputPath } : {}),
    check,
  });

  if (check) {
    const label = outputPath ?? 'remand manifest';
    process.stdout.write(`Verified ${label} (sha256=${sha256Hex(json)})\n`);
    return;
  }

  if (outputPath === undefined) {
    process.stdout.write(json);
  }
}

function handleRelease(targetArg: string, args: readonly string[], cwd: string): void {
  if (targetArg !== 'cli' && targetArg !== 'lint') {
    throw new Error(`Unknown target "${targetArg}". Expected cli or lint.`);
  }

  let bumpOrVersion: string | undefined;
  let preid: string | undefined;
  let dryRun = false;
  let verify = true;
  let allowEmpty = false;
  let allowBranch = false;
  let withLint = false;
  let note: string | undefined;

  for (let index = 0; index < args.length; index += 1) {
    const token = args[index];
    if (token === undefined) {
      continue;
    }

    if (token === '--preid' || token.startsWith('--preid=')) {
      const parsed = readFlagValue(args, index, '--preid');
      preid = parsed.value;
      index += parsed.consumed;
      continue;
    }

    if (token === '--note' || token.startsWith('--note=')) {
      const parsed = readFlagValue(args, index, '--note');
      note = parsed.value;
      index += parsed.consumed;
      continue;
    }

    if (token === '--dry-run') {
      dryRun = true;
      continue;
    }

    if (token === '--no-verify') {
      verify = false;
      continue;
    }

    if (token === '--allow-empty') {
      allowEmpty = true;
      continue;
    }

    if (token === '--allow-branch') {
      allowBranch = true;
      continue;
    }

    if (token === '--with-lint') {
      withLint = true;
      continue;
    }

    if (token.startsWith('--')) {
      throw new Error(`Unknown flag: ${token}`);
    }

    if (bumpOrVersion !== undefined) {
      throw new Error(`Unexpected positional argument: ${token}`);
    }

    bumpOrVersion = token;
  }

  const result = runRelease({
    cwd,
    targetKey: targetArg,
    bumpOrVersion,
    preid,
    dryRun,
    verify,
    allowEmpty,
    allowBranch,
    withLint,
    note,
  });

  printReleaseResult(result, dryRun);

  if (!dryRun) {
    process.stdout.write('\nNext step: git push origin release --follow-tags\n');
  }
}

function main(): void {
  const argv = process.argv.slice(2);
  const first = argv[0];

  if (first === undefined || first === '--help' || first === '-h') {
    process.stdout.write(`${USAGE}\n`);
    return;
  }

  const rest = argv.slice(1);
  const cwd = process.cwd();

  if (first === 'verify-tag') {
    handleVerifyTag(rest, cwd);
    return;
  }

  if (first === 'notes') {
    handleNotes(rest, cwd);
    return;
  }

  if (first === 'manifest') {
    handleManifest(rest, cwd);
    return;
  }

  handleRelease(first, rest, cwd);
}

try {
  main();
} catch (error) {
  const message = error instanceof Error ? error.message : String(error);
  process.stderr.write(`${message}\n`);
  process.exitCode = 1;
}
