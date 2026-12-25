import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vite-plus/test';

const REPO_ROOT = path.resolve(import.meta.dirname, '..', '..', '..');
const CI_WORKFLOW_PATH = path.join(REPO_ROOT, '.github/workflows/ci.yml');
const RELEASE_WORKFLOW_PATH = path.join(REPO_ROOT, '.github/workflows/release.yml');
const TOKEN_ACTION_PIN = 'actions/create-github-app-token@acaece7d8da19e4b5d04e168913c70a76932682e';

function readWorkflow(filePath: string): string {
  return fs.readFileSync(filePath, 'utf8');
}

function extractJobSection(yaml: string, jobId: string): string {
  const lines = yaml.split('\n');
  const targetHeader = `  ${jobId}:`;
  const startIndex = lines.indexOf(targetHeader);
  if (startIndex === -1) {
    return '';
  }

  let endIndex = lines.length;
  for (let index = startIndex + 1; index < lines.length; index += 1) {
    const line = lines[index] ?? '';
    if (/^ {2}[A-Za-z0-9_-]+:$/.test(line) || /^\S/.test(line)) {
      endIndex = index;
      break;
    }
  }

  return lines.slice(startIndex, endIndex).join('\n');
}

function extractStepSection(jobYaml: string, stepName: string): string {
  const lines = jobYaml.split('\n');
  const targetHeader = `      - name: ${stepName}`;
  const startIndex = lines.indexOf(targetHeader);
  if (startIndex === -1) {
    return '';
  }

  let endIndex = lines.length;
  for (let index = startIndex + 1; index < lines.length; index += 1) {
    const line = lines[index] ?? '';
    if (/^ {6}-\s/.test(line)) {
      endIndex = index;
      break;
    }
  }

  return lines.slice(startIndex, endIndex).join('\n');
}

function extractRunBlocks(yaml: string): string[] {
  const lines = yaml.split('\n');
  const blocks: string[] = [];

  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index] ?? '';
    const match = /^(\s*)(?:-\s+)?run:\s*(.*)$/.exec(line);
    if (match === null) {
      continue;
    }

    const baseIndent = (match[1] ?? '').length;
    const inlineValue = (match[2] ?? '').trim();
    if (inlineValue.length > 0 && !/^[|>][+-]?$/.test(inlineValue)) {
      blocks.push(inlineValue);
      continue;
    }

    const blockLines: string[] = [];
    for (let cursor = index + 1; cursor < lines.length; cursor += 1) {
      const nextLine = lines[cursor] ?? '';
      if (nextLine.trim().length === 0) {
        blockLines.push(nextLine);
        continue;
      }

      const nextIndent = nextLine.match(/^\s*/)?.[0].length ?? 0;
      if (nextIndent <= baseIndent) {
        index = cursor - 1;
        break;
      }

      blockLines.push(nextLine);
      if (cursor === lines.length - 1) {
        index = cursor;
      }
    }

    blocks.push(blockLines.join('\n'));
  }

  return blocks;
}

function assertReleaseJobSync(options: {
  jobSection: string;
  needsJob: string;
  changelogUrl: string;
}): void {
  const { jobSection, needsJob, changelogUrl } = options;
  expect(jobSection).not.toBe('');

  const manifestIndex = jobSection.indexOf(
    'node tools/release/src/cli.ts manifest --tag "${TAG}" --output docs-manifest.json',
  );
  const releaseCreateIndex = jobSection.indexOf('gh release create "${TAG}"');
  const uploadIndex = jobSection.indexOf('gh release upload "${TAG}" docs-manifest.json --clobber');
  const tokenActionIndex = jobSection.indexOf(`uses: ${TOKEN_ACTION_PIN}`);
  const dispatchIndex = jobSection.indexOf('upstream-manifest-updated');

  expect(manifestIndex).toBeGreaterThan(-1);
  expect(releaseCreateIndex).toBeGreaterThan(-1);
  expect(uploadIndex).toBeGreaterThan(releaseCreateIndex);
  expect(uploadIndex).toBeGreaterThan(manifestIndex);
  expect(tokenActionIndex).toBeGreaterThan(uploadIndex);
  expect(dispatchIndex).toBeGreaterThan(tokenActionIndex);

  const mintStep = extractStepSection(jobSection, 'Mint GitHub App token for downstream docs sync');
  const dispatchStep = extractStepSection(jobSection, 'Dispatch downstream docs sync');

  expect(mintStep).not.toBe('');
  expect(dispatchStep).not.toBe('');
  expect(mintStep).toMatch(
    new RegExp(
      `^ {8}if: needs\\.${needsJob}\\.outputs\\.is_prerelease == 'false' && vars\\.DOCS_SYNC_APP_ID != ''$`,
      'm',
    ),
  );
  expect(mintStep).toContain('continue-on-error: true');
  expect(mintStep).toContain('app-id: ${{ vars.DOCS_SYNC_APP_ID }}');
  expect(mintStep).toContain('private-key: ${{ secrets.DOCS_SYNC_APP_PRIVATE_KEY }}');
  expect(mintStep).toContain('owner: judexlabs');
  expect(mintStep).toMatch(/repositories:\s*['"]website['"]/);
  expect(mintStep).not.toContain('docs,website');
  expect(mintStep).toContain('permission-contents: write');

  expect(dispatchStep).toMatch(
    new RegExp(`^ {8}if: needs\\.${needsJob}\\.outputs\\.is_prerelease == 'false'$`, 'm'),
  );
  expect(dispatchStep).toContain('SOURCE_ID: remand');
  expect(dispatchStep).toContain('REPO: judexlabs/remand');
  expect(dispatchStep).toContain('ASSET_NAME: docs-manifest.json');
  expect(dispatchStep).toContain(`CHANGELOG_URL: ${changelogUrl}`);
  expect(dispatchStep).toContain(
    'RELEASE_URL: https://github.com/judexlabs/remand/releases/tag/${{ github.ref_name }}',
  );
  expect(dispatchStep).not.toContain('for TARGET_REPO');
  expect(dispatchStep).toContain('https://api.github.com/repos/judexlabs/website/dispatches');
  expect(dispatchStep).toContain('::warning::');
}

describe('GitHub Actions workflows (remand)', () => {
  it('checks docs manifest generation in ci.yml node job without run interpolation', () => {
    const ci = readWorkflow(CI_WORKFLOW_PATH);
    const nodeJob = extractJobSection(ci, 'node-and-self-dogfood');
    const buildIndex = nodeJob.indexOf('pnpm --filter @judexlabs/remand-lint build');
    const manifestCheckIndex = nodeJob.indexOf('pnpm exec judex-release manifest --check');

    expect(nodeJob).not.toBe('');
    expect(buildIndex).toBeGreaterThan(-1);
    expect(manifestCheckIndex).toBeGreaterThan(buildIndex);

    for (const block of extractRunBlocks(ci)) {
      expect(block).not.toContain('${{');
    }
  });

  it('uploads docs-manifest.json and dispatches downstream sync in both lint and cli release jobs', () => {
    const release = readWorkflow(RELEASE_WORKFLOW_PATH);
    const publishLintJob = extractJobSection(release, 'publish-lint');
    const githubReleaseLintJob = extractJobSection(release, 'github-release-lint');
    const githubReleaseCliJob = extractJobSection(release, 'github-release-cli');

    expect(release).toMatch(/['"]remand@\*['"]/);
    expect(release).toMatch(/['"]@judexlabs\/remand-lint@\*['"]/);
    expect(publishLintJob).toMatch(/NODE_AUTH_TOKEN:\s*(?:""|'')/);

    const allRunBlocks = extractRunBlocks(release);
    expect(allRunBlocks.length).toBeGreaterThan(0);
    for (const block of allRunBlocks) {
      expect(block).not.toMatch(/\$\{\{\s*(github\.event|inputs|steps|github\.ref_name)/);
    }

    for (const jobSection of [githubReleaseLintJob, githubReleaseCliJob]) {
      for (const block of extractRunBlocks(jobSection)) {
        expect(block).not.toContain('${{');
      }
    }

    assertReleaseJobSync({
      jobSection: githubReleaseLintJob,
      needsJob: 'publish-lint',
      changelogUrl:
        'https://github.com/judexlabs/remand/blob/release/packages/remand-lint/CHANGELOG.md',
    });

    assertReleaseJobSync({
      jobSection: githubReleaseCliJob,
      needsJob: 'verify-cli',
      changelogUrl: 'https://github.com/judexlabs/remand/blob/release/CHANGELOG.md',
    });
  });
});
