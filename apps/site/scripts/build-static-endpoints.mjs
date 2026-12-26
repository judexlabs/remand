import { existsSync, readFileSync } from 'node:fs';
import { copyFile, mkdir, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { parseCargoWorkspaceVersion } from '../src/data/cargo-version.ts';

const CLIENT_DIR = path.resolve(import.meta.dirname, '..', 'dist', 'client');
const CARGO_TOML_PATH = path.resolve(import.meta.dirname, '..', '..', '..', 'Cargo.toml');

async function normalizeNotFoundPage() {
  const nestedDir = path.join(CLIENT_DIR, '404');
  const nestedIndex = path.join(nestedDir, 'index.html');
  const flatTarget = path.join(CLIENT_DIR, '404.html');

  if (existsSync(nestedIndex)) {
    await copyFile(nestedIndex, flatTarget);
    await rm(nestedDir, { recursive: true, force: true });
  }
}

async function writeStaticFile(relativePath, content) {
  const targetPath = path.resolve(CLIENT_DIR, relativePath);

  if (!targetPath.startsWith(`${CLIENT_DIR}${path.sep}`)) {
    throw new Error(`Refusing to write outside dist/client/: ${relativePath}`);
  }

  await mkdir(path.dirname(targetPath), { recursive: true });
  await writeFile(targetPath, content, 'utf8');
}

async function buildStaticEndpoints() {
  if (!existsSync(CLIENT_DIR)) {
    throw new Error(`Missing build output directory: ${CLIENT_DIR}`);
  }

  // INVARIANT: Inject __REMAND_CLI_VERSION__ before dynamically importing llms/sitemap so native Node 24 resolves Cargo.toml.
  const cliVersion = parseCargoWorkspaceVersion(readFileSync(CARGO_TOML_PATH, 'utf8'));
  Reflect.set(globalThis, '__REMAND_CLI_VERSION__', cliVersion);

  const { buildLlmsFull, buildLlmsIndex, loadEnglishLlmsRecords } =
    await import('../src/lib/llms.ts');
  const { buildSitemapXml } = await import('../src/lib/sitemap.ts');

  await normalizeNotFoundPage();

  const records = loadEnglishLlmsRecords();

  await writeStaticFile('llms.txt', buildLlmsIndex(records));
  await writeStaticFile('llms-full.txt', buildLlmsFull(records));
  await writeStaticFile('sitemap.xml', buildSitemapXml());
}

await buildStaticEndpoints();
