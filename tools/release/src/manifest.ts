import fs from 'node:fs';
import path from 'node:path';
import { canonicalizeJson } from './canonical.ts';
import { readCargoWorkspaceVersions } from './cargo-manifest.ts';
import { getJsonAt, readJsonFile } from './release-io.ts';
import { parseSemver } from './semver.ts';
import { parsePackageTag } from './tags.ts';

const REMAND_REPO = 'judexlabs/remand';
const CLI_NAME = 'remand-cli';
const CLI_BINARY = 'remand';
const LINT_NAME = '@judexlabs/remand-lint';
const INSTALL_SCRIPT_URL =
  'https://github.com/judexlabs/remand/releases/latest/download/install.sh';
const CLI_CHANGELOG_URL = 'https://github.com/judexlabs/remand/blob/release/CHANGELOG.md';
const LINT_CHANGELOG_URL =
  'https://github.com/judexlabs/remand/blob/release/packages/remand-lint/CHANGELOG.md';
const SUPPORTED_STACKS = ['ts-js', 'rust', 'python', 'go'] as const;

const ENUM_COMMANDS_START = /^\s*pub\s+enum\s+Commands\s*\{\s*$/;
const ENUM_VARIANT_PATTERN = /^\s*([A-Z][A-Za-z0-9]*)\s*(?:\([^)]*\)|\{[^}]*\})?\s*,?\s*$/;

/** Public rule summary record exposed in `RemandManifestV1`. */
export interface RemandManifestRuleV1 {
  id: string;
  domain: string;
  engine: string;
  lintRule: string | null;
  languages: string[];
  defaultAction: string;
  waivable: boolean;
  summary: string;
}

/** Public MCP tool descriptor exposed in `RemandManifestV1`. */
export interface RemandManifestToolV1 {
  name: string;
  description: string;
}

/** Machine-readable release manifest contract emitted for `judexlabs/remand`. */
export interface RemandManifestV1 {
  schemaVersion: 1;
  sourceId: 'remand';
  productId: 'remand';
  repo: 'judexlabs/remand';
  tag: string;
  releaseUrl: string;
  changelogUrl: string;
  artifacts: {
    cli: {
      name: 'remand-cli';
      binary: 'remand';
      version: string;
      registry: 'crates.io';
      installScriptUrl: string;
    };
    lint: {
      name: '@judexlabs/remand-lint';
      version: string;
      registry: 'npm';
    };
  };
  rules: RemandManifestRuleV1[];
  cliSubcommands: string[];
  mcpTools: RemandManifestToolV1[];
  supportedStacks: readonly ['ts-js', 'rust', 'python', 'go'];
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function readRequiredString(obj: Record<string, unknown>, key: string, ctx: string): string {
  const value = obj[key];
  if (typeof value !== 'string' || value.trim().length === 0) {
    throw new Error(`Expected non-empty string field "${key}" in ${ctx}.`);
  }
  return value;
}

function readNullableString(obj: Record<string, unknown>, key: string, ctx: string): string | null {
  const value = obj[key];
  if (value === null) {
    return null;
  }
  if (typeof value !== 'string' || value.trim().length === 0) {
    throw new Error(`Expected string or null field "${key}" in ${ctx}.`);
  }
  return value;
}

function readStringArray(obj: Record<string, unknown>, key: string, ctx: string): string[] {
  const value = obj[key];
  if (!Array.isArray(value) || value.length === 0) {
    throw new Error(`Expected non-empty string array field "${key}" in ${ctx}.`);
  }
  return value.map((item, idx) => {
    if (typeof item !== 'string' || item.trim().length === 0) {
      throw new Error(`Expected non-empty string at "${key}[${idx}]" in ${ctx}.`);
    }
    return item;
  });
}

function readRulesCatalog(repoRoot: string): RemandManifestRuleV1[] {
  const raw = readJsonFile(path.join(repoRoot, 'catalog/rules.json'));
  if (!Array.isArray(raw) || raw.length === 0) {
    throw new Error('Expected non-empty array in catalog/rules.json.');
  }

  const seenIds = new Set<string>();
  return raw.map((entry, idx) => {
    const ctx = `catalog/rules.json[${idx}]`;
    if (!isPlainObject(entry)) {
      throw new Error(`Expected object in ${ctx}.`);
    }
    const id = readRequiredString(entry, 'id', ctx);
    if (seenIds.has(id)) {
      throw new Error(`Duplicate rule id "${id}" in catalog/rules.json.`);
    }
    seenIds.add(id);

    const waivable = entry.waivable;
    if (typeof waivable !== 'boolean') {
      throw new Error(`Expected boolean field "waivable" in ${ctx}.`);
    }

    return {
      id,
      domain: readRequiredString(entry, 'domain', ctx),
      engine: readRequiredString(entry, 'engine', ctx),
      lintRule: readNullableString(entry, 'lint_rule', ctx),
      languages: readStringArray(entry, 'languages', ctx),
      defaultAction: readRequiredString(entry, 'default_action', ctx),
      waivable,
      summary: readRequiredString(entry, 'summary', ctx),
    };
  });
}

function toKebabCase(variantName: string): string {
  return variantName.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase();
}

function extractCliSubcommands(repoRoot: string): string[] {
  const cliRsPath = path.join(repoRoot, 'crates/remand-cli/src/cli.rs');
  const lines = fs.readFileSync(cliRsPath, 'utf8').split('\n');
  let inEnum = false;
  const subcommands: string[] = [];

  for (const rawLine of lines) {
    const line = rawLine.trimEnd();
    if (!inEnum) {
      if (ENUM_COMMANDS_START.test(line)) {
        inEnum = true;
      }
      continue;
    }

    const trimmed = line.trim();
    if (trimmed === '}') {
      break;
    }
    if (trimmed.length === 0 || trimmed.startsWith('//') || trimmed.startsWith('#[')) {
      continue;
    }

    const match = ENUM_VARIANT_PATTERN.exec(trimmed);
    const variant = match?.[1];
    if (variant === undefined) {
      throw new Error(`Unrecognized Commands enum entry in cli.rs: ${trimmed}`);
    }
    subcommands.push(toKebabCase(variant));
  }

  if (!inEnum || subcommands.length === 0) {
    throw new Error('Failed to extract CLI subcommands from crates/remand-cli/src/cli.rs.');
  }

  return subcommands;
}

function readJsonStringLiteral(
  source: string,
  startIndex: number,
): { value: string; next: number } {
  let cursor = startIndex + 1;
  while (cursor < source.length) {
    const ch = source[cursor];
    if (ch === '\\') {
      cursor += 2;
      continue;
    }
    if (ch === '"') {
      const literal = source.slice(startIndex, cursor + 1);
      const parsed: unknown = JSON.parse(literal);
      if (typeof parsed !== 'string') {
        throw new Error(`Invalid string literal in cmd_mcp_tools.rs: ${literal}`);
      }
      return { value: parsed, next: cursor + 1 };
    }
    cursor += 1;
  }

  throw new Error('Unterminated string literal in crates/remand-cli/src/cmd_mcp_tools.rs.');
}

function skipWhitespaceAndComments(source: string, startIndex: number): number {
  let cursor = startIndex;
  while (cursor < source.length) {
    const ch = source[cursor];
    if (ch === ' ' || ch === '\t' || ch === '\r' || ch === '\n') {
      cursor += 1;
      continue;
    }
    if (ch === '/' && source[cursor + 1] === '/') {
      const newline = source.indexOf('\n', cursor + 2);
      cursor = newline === -1 ? source.length : newline + 1;
      continue;
    }
    break;
  }
  return cursor;
}

function extractMcpTools(repoRoot: string): RemandManifestToolV1[] {
  const toolsPath = path.join(repoRoot, 'crates/remand-cli/src/cmd_mcp_tools.rs');
  const source = fs.readFileSync(toolsPath, 'utf8');
  const fnIndex = source.indexOf('fn tool_definitions()');
  if (fnIndex === -1) {
    throw new Error('Missing fn tool_definitions() in crates/remand-cli/src/cmd_mcp_tools.rs.');
  }
  const arrayStart = source.indexOf('json!([', fnIndex);
  if (arrayStart === -1) {
    throw new Error('Missing json!([ in tool_definitions().');
  }

  let cursor = arrayStart + 'json!(['.length;
  let arrayDepth = 1;
  let objectDepth = 0;
  let current: { name?: string; description?: string } | null = null;
  const tools: RemandManifestToolV1[] = [];
  const seenNames = new Set<string>();

  while (cursor < source.length && arrayDepth > 0) {
    cursor = skipWhitespaceAndComments(source, cursor);
    const ch = source[cursor];
    if (ch === undefined) {
      break;
    }

    if (ch === '"') {
      const key = readJsonStringLiteral(source, cursor);
      cursor = skipWhitespaceAndComments(source, key.next);
      if (
        arrayDepth === 1 &&
        objectDepth === 1 &&
        current !== null &&
        source[cursor] === ':' &&
        (key.value === 'name' || key.value === 'description')
      ) {
        const valueStart = skipWhitespaceAndComments(source, cursor + 1);
        if (source[valueStart] === '"') {
          const val = readJsonStringLiteral(source, valueStart);
          current[key.value] = val.value;
          cursor = val.next;
        }
      }
      continue;
    }

    if (ch === '[') {
      arrayDepth += 1;
    } else if (ch === ']') {
      arrayDepth -= 1;
    } else if (ch === '{') {
      objectDepth += 1;
      if (arrayDepth === 1 && objectDepth === 1) {
        current = {};
      }
    } else if (ch === '}') {
      if (arrayDepth === 1 && objectDepth === 1 && current !== null) {
        const name = current.name?.trim() ?? '';
        const description = current.description?.trim() ?? '';
        if (name.length === 0 || description.length === 0) {
          throw new Error('MCP tool definition missing non-empty name or description.');
        }
        if (seenNames.has(name)) {
          throw new Error(`Duplicate MCP tool name "${name}" in cmd_mcp_tools.rs.`);
        }
        seenNames.add(name);
        tools.push({ name, description });
        current = null;
      }
      objectDepth -= 1;
    }

    cursor += 1;
  }

  if (tools.length === 0) {
    throw new Error('Failed to extract MCP tool definitions from cmd_mcp_tools.rs.');
  }

  return tools;
}

/** Build a deterministic `RemandManifestV1` payload from repository source files. */
export function buildRemandManifest(options: { repoRoot: string; tag?: string }): RemandManifestV1 {
  const { repoRoot } = options;
  const cargoText = fs.readFileSync(path.join(repoRoot, 'Cargo.toml'), 'utf8');
  const cliVersion = readCargoWorkspaceVersions(cargoText).workspaceVersion;

  const lintPkgPath = path.join(repoRoot, 'packages/remand-lint/package.json');
  const lintVersion = getJsonAt(
    readJsonFile(lintPkgPath),
    ['version'],
    'packages/remand-lint/package.json',
  );
  parseSemver(lintVersion);

  const tag = options.tag ?? `remand@${cliVersion}`;
  if (parsePackageTag(tag) === null) {
    throw new Error(`Invalid release tag "${tag}". Expected <package>@<semver>.`);
  }

  const changelogUrl = tag.startsWith(`${LINT_NAME}@`) ? LINT_CHANGELOG_URL : CLI_CHANGELOG_URL;

  return {
    schemaVersion: 1,
    sourceId: 'remand',
    productId: 'remand',
    repo: REMAND_REPO,
    tag,
    releaseUrl: `https://github.com/${REMAND_REPO}/releases/tag/${tag}`,
    changelogUrl,
    artifacts: {
      cli: {
        name: CLI_NAME,
        binary: CLI_BINARY,
        version: cliVersion,
        registry: 'crates.io',
        installScriptUrl: INSTALL_SCRIPT_URL,
      },
      lint: {
        name: LINT_NAME,
        version: lintVersion,
        registry: 'npm',
      },
    },
    rules: readRulesCatalog(repoRoot),
    cliSubcommands: extractCliSubcommands(repoRoot),
    mcpTools: extractMcpTools(repoRoot),
    supportedStacks: [...SUPPORTED_STACKS],
  };
}

/** Build, serialize, and write or verify a canonical `RemandManifestV1` JSON document. */
export function writeRemandManifest(options: {
  repoRoot: string;
  tag?: string;
  outputPath?: string;
  check?: boolean;
}): string {
  const buildOptions =
    options.tag !== undefined
      ? { repoRoot: options.repoRoot, tag: options.tag }
      : { repoRoot: options.repoRoot };
  const json = canonicalizeJson(buildRemandManifest(buildOptions));

  if (options.check === true) {
    if (options.outputPath !== undefined) {
      const targetPath = path.resolve(options.repoRoot, options.outputPath);
      if (!fs.existsSync(targetPath)) {
        throw new Error(`Manifest file missing: ${targetPath}`);
      }
      const existing = fs.readFileSync(targetPath, 'utf8');
      if (existing !== json) {
        throw new Error(`Manifest out of date: ${targetPath}`);
      }
    } else {
      const rechecked = canonicalizeJson(buildRemandManifest(buildOptions));
      if (rechecked !== json) {
        throw new Error('Manifest generation is not deterministic.');
      }
    }
    return json;
  }

  if (options.outputPath !== undefined) {
    const targetPath = path.resolve(options.repoRoot, options.outputPath);
    fs.mkdirSync(path.dirname(targetPath), { recursive: true });
    fs.writeFileSync(targetPath, json, 'utf8');
  }

  return json;
}
