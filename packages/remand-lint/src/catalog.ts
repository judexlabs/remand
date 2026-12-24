import { z } from 'zod';
import rawCatalog from '../../../catalog/rules.json' with { type: 'json' };

const CatalogRuleSchema = z.object({
  id: z.string().min(1),
  domain: z.string().min(1),
  engine: z.string().min(1),
  lint_rule: z.string().min(1).nullable(),
  supersedes: z.array(z.string()),
  languages: z.array(z.string()),
  default_action: z.string().min(1),
  waivable: z.boolean(),
  summary: z.string().min(1),
  why: z.string().min(1),
  fix: z.string().min(1),
  do_not: z.string().min(1),
});

const CatalogSchema = z.array(CatalogRuleSchema);

export type CatalogRule = z.infer<typeof CatalogRuleSchema>;

let cachedRules: readonly CatalogRule[] | null = null;

/**
 * Return Remand's canonical bundled rule catalog validated against the schema.
 */
export function loadRuleCatalog(): readonly CatalogRule[] {
  if (cachedRules !== null) {
    return cachedRules;
  }
  cachedRules = CatalogSchema.parse(rawCatalog);
  return cachedRules;
}

/**
 * Look up a `remand-lint` catalog entry by its unprefixed lint rule name.
 */
export function getLintRuleEntry(lintRuleName: string): CatalogRule | undefined {
  return loadRuleCatalog().find(
    (entry) => entry.engine === 'remand-lint' && entry.lint_rule === lintRuleName,
  );
}

/**
 * Format a compact AX diagnostic message directly from the bundled rule catalog.
 */
export function formatRuleMessage(lintRuleName: string, summary?: string): string {
  const rule = getLintRuleEntry(lintRuleName);
  if (!rule) {
    throw new Error(`Unknown remand-lint rule in catalog/rules.json: ${lintRuleName}`);
  }
  const headline =
    summary !== undefined && summary.trim().length > 0 ? summary.trim() : rule.summary;
  return `${headline}\nWhy: ${rule.why}\nFix: ${rule.fix}\nDo NOT: ${rule.do_not}`;
}
