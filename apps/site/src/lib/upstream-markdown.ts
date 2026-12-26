import { REMAND_SITE_DATA } from '../data/site-data.ts';
import type { Locale } from '../i18n/locales.ts';
import { toDocsPath } from '../i18n/urls.ts';

type ProductKey = 'remand';
type ProductArtifact = 'cli' | 'lint';
type UpstreamSource = 'remand';
type UpstreamMetric = 'rules' | 'mcpTools' | 'remandBuiltInRules' | 'remandLintRules';

interface RuleIndexRow {
  id: string;
  groupOrDomain: string;
  meta: string;
  badgeOrAction: string;
  scopeOrLanguages: string;
  href: string;
}

function toAnchorId(ruleId: string): string {
  return ruleId.replace(/[^a-z0-9-]/gi, '').toLowerCase();
}

export function resolveProductVersion(product: ProductKey, artifact?: ProductArtifact): string {
  if (product !== 'remand') {
    throw new Error(`Unsupported product "${String(product)}".`);
  }

  switch (artifact ?? 'cli') {
    case 'cli':
      return REMAND_SITE_DATA.cliVersion;
    case 'lint':
      return REMAND_SITE_DATA.lintVersion;
    default:
      throw new Error(`Unsupported artifact "${String(artifact)}" for product "remand".`);
  }
}

export function resolveUpstreamCount(source: UpstreamSource, metric: UpstreamMetric): number {
  if (source !== 'remand') {
    throw new Error(`Unsupported source "${String(source)}".`);
  }

  switch (metric) {
    case 'rules':
      return REMAND_SITE_DATA.rules.length;
    case 'mcpTools':
      return REMAND_SITE_DATA.mcpTools.length;
    case 'remandBuiltInRules':
      return REMAND_SITE_DATA.rules.filter((rule) => rule.engine !== 'remand-lint').length;
    case 'remandLintRules':
      return REMAND_SITE_DATA.rules.filter((rule) => rule.engine === 'remand-lint').length;
    default:
      throw new Error(`Unsupported metric "${String(metric)}" for source "remand".`);
  }
}

export function getRuleIndexHeaders(
  source: UpstreamSource,
  locale: Locale,
): readonly [string, string, string, string, string] {
  if (source !== 'remand') {
    throw new Error(`Unsupported source "${String(source)}".`);
  }

  return locale === 'zh-cn'
    ? ['规则 ID', '域', '引擎', '默认动作', '语言']
    : ['Rule ID', 'Domain', 'Engine', 'Default Action', 'Languages'];
}

export function renderRuleIndexRows(
  source: UpstreamSource,
  locale: Locale,
): ReadonlyArray<RuleIndexRow> {
  if (source !== 'remand') {
    throw new Error(`Unsupported source "${String(source)}".`);
  }

  return REMAND_SITE_DATA.rules.map((rule) => {
    const targetSlug = rule.engine === 'remand-lint' ? 'rules/remand-lint' : 'rules/built-in';

    return {
      id: rule.id,
      groupOrDomain: rule.domain,
      meta: rule.engine,
      badgeOrAction: rule.defaultAction.toUpperCase(),
      scopeOrLanguages: rule.languages.join(', '),
      href: `${toDocsPath(targetSlug, locale)}#${toAnchorId(rule.id)}`,
    };
  });
}

export function renderRuleIndexMarkdown(source: UpstreamSource, locale: Locale): string {
  const headers = getRuleIndexHeaders(source, locale);
  const rows = renderRuleIndexRows(source, locale);

  return [
    `| ${headers.join(' | ')} |`,
    '| --- | --- | --- | --- | --- |',
    ...rows.map(
      (row) =>
        `| [\`${row.id}\`](${row.href}) | \`${row.groupOrDomain}\` | \`${row.meta}\` | \`${row.badgeOrAction}\` | \`${row.scopeOrLanguages}\` |`,
    ),
  ].join('\n');
}
