import rawCatalog from '../../../../catalog/rules.json' with { type: 'json' };
import lintPackageJson from '../../../../packages/remand-lint/package.json' with { type: 'json' };

type RemandRuleDomain = 'integrity' | 'correctness' | 'stability' | 'contract' | 'entropy';
type RemandRuleEngine = 'remand-core' | 'remand-guards' | 'remand-adapters' | 'remand-lint';
type RemandRuleAction = 'fix' | 'lower_ratchet' | 'escalate_to_human';

export interface RemandRule {
  readonly id: string;
  readonly domain: RemandRuleDomain;
  readonly engine: RemandRuleEngine;
  readonly lintRule: string | null;
  readonly supersedes: readonly string[];
  readonly languages: readonly string[];
  readonly defaultAction: RemandRuleAction;
  readonly waivable: boolean;
  readonly summary: string;
  readonly why: string;
  readonly fix: string;
  readonly doNot: string;
}

export interface RemandMcpTool {
  readonly name: string;
  readonly description: string;
}

function asDomain(value: string): RemandRuleDomain {
  switch (value) {
    case 'integrity':
    case 'correctness':
    case 'stability':
    case 'contract':
    case 'entropy':
      return value;
    default:
      throw new Error(`Unsupported rule domain "${value}" in catalog/rules.json.`);
  }
}

function asEngine(value: string): RemandRuleEngine {
  switch (value) {
    case 'remand-core':
    case 'remand-guards':
    case 'remand-adapters':
    case 'remand-lint':
      return value;
    default:
      throw new Error(`Unsupported rule engine "${value}" in catalog/rules.json.`);
  }
}

function asAction(value: string): RemandRuleAction {
  switch (value) {
    case 'fix':
    case 'lower_ratchet':
    case 'escalate_to_human':
      return value;
    default:
      throw new Error(`Unsupported default_action "${value}" in catalog/rules.json.`);
  }
}

function resolveCliVersion(): string {
  // WHY: Vite replaces __REMAND_CLI_VERSION__ at build/test time while native Node 24 scripts set it on globalThis.
  if (typeof __REMAND_CLI_VERSION__ !== 'undefined' && __REMAND_CLI_VERSION__.trim().length > 0) {
    return __REMAND_CLI_VERSION__;
  }

  const fallback: unknown = Reflect.get(globalThis, '__REMAND_CLI_VERSION__');
  if (typeof fallback === 'string' && fallback.trim().length > 0) {
    return fallback;
  }

  throw new Error(
    'Missing __REMAND_CLI_VERSION__. Inject it via Vite define or globalThis before loading site-data.ts.',
  );
}

function resolveLintVersion(): string {
  const version = lintPackageJson.version.trim();
  if (version.length === 0) {
    throw new Error('Missing version in packages/remand-lint/package.json.');
  }
  return version;
}

const RULES: readonly RemandRule[] = rawCatalog.map((entry) => ({
  id: entry.id,
  domain: asDomain(entry.domain),
  engine: asEngine(entry.engine),
  lintRule: entry.lint_rule,
  supersedes: entry.supersedes,
  languages: entry.languages,
  defaultAction: asAction(entry.default_action),
  waivable: entry.waivable,
  summary: entry.summary,
  why: entry.why,
  fix: entry.fix,
  doNot: entry.do_not,
}));

const CLI_SUBCOMMANDS = [
  'check',
  'lint',
  'fmt',
  'tools',
  'init',
  'ratchet',
  'explain',
  'mcp',
] as const;

const MCP_TOOLS: readonly RemandMcpTool[] = [
  {
    name: 'remand_check',
    description:
      'Run the read-only remand verification gate (governance, guards, lint, format check, and ratchets) and return a schema-v2 JSON verdict.',
  },
  {
    name: 'remand_lint',
    description:
      'Run governance, tree-sitter guards, lint, and ratchets without formatting checks and return a schema-v2 JSON verdict.',
  },
  {
    name: 'remand_diff_audit',
    description:
      'Run diff collection, config-lock governance, and Tree-sitter guards only (no native adapters or ratchets).',
  },
  {
    name: 'remand_ratchet_status',
    description:
      'Inspect unidirectional ratchet baselines and entropy metrics without modifying remand.toml.',
  },
  {
    name: 'remand_tools_status',
    description:
      'Inspect managed tool cache status and resolved cache root for detected repository stacks.',
  },
  {
    name: 'remand_explain_rule',
    description:
      'Return full built-in rule catalog metadata and remediation guidance for a rule ID.',
  },
  {
    name: 'remand_fmt',
    description:
      'Format repository files using configured language formatters and return a schema-v2 JSON verdict.',
  },
  {
    name: 'remand_fix',
    description:
      'Apply safe auto-fixes and formatting, then run a verification pass returning a schema-v2 JSON verdict.',
  },
] as const;

const SUPPORTED_STACKS = ['ts-js', 'rust', 'python', 'go'] as const;

export const REMAND_SITE_DATA = {
  cliVersion: resolveCliVersion(),
  lintVersion: resolveLintVersion(),
  rules: RULES,
  cliSubcommands: CLI_SUBCOMMANDS,
  mcpTools: MCP_TOOLS,
  supportedStacks: SUPPORTED_STACKS,
  installScriptUrl: 'https://github.com/judexlabs/remand/releases/latest/download/install.sh',
  changelogUrl: 'https://github.com/judexlabs/remand/blob/release/CHANGELOG.md',
} as const;
