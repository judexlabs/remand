import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vite-plus/test';

const REPO_ROOT = path.resolve(import.meta.dirname, '..', '..', '..');
const CI_WORKFLOW_PATH = path.join(REPO_ROOT, '.github/workflows/ci.yml');
const RELEASE_WORKFLOW_PATH = path.join(REPO_ROOT, '.github/workflows/release.yml');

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

function assertReleaseJobManifestUpload(jobSection: string): void {
  expect(jobSection).not.toBe('');

  const manifestIndex = jobSection.indexOf(
    'node tools/release/src/cli.ts manifest --tag "${TAG}" --output docs-manifest.json',
  );
  const releaseCreateIndex = jobSection.indexOf('gh release create "${TAG}"');
  const uploadIndex = jobSection.indexOf('gh release upload "${TAG}" docs-manifest.json --clobber');

  expect(manifestIndex).toBeGreaterThan(-1);
  expect(releaseCreateIndex).toBeGreaterThan(-1);
  expect(uploadIndex).toBeGreaterThan(releaseCreateIndex);
  expect(uploadIndex).toBeGreaterThan(manifestIndex);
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

  it('uploads docs-manifest.json and omits retired docs-sync dispatch steps in both release jobs', () => {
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

    assertReleaseJobManifestUpload(githubReleaseLintJob);
    assertReleaseJobManifestUpload(githubReleaseCliJob);

    expect(release).not.toContain('DOCS_SYNC_APP_ID');
    expect(release).not.toContain('DOCS_SYNC_APP_PRIVATE_KEY');
    expect(release).not.toContain('upstream-manifest-updated');
  });
});
