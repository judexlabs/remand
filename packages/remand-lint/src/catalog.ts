import { readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { z } from "zod";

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

const CATALOG_PATH = fileURLToPath(new URL("../../../catalog/rules.json", import.meta.url));

let cachedMtimeMs: number | null = null;
let cachedRules: readonly CatalogRule[] | null = null;

/**
 * Load and validate Remand's canonical rule catalog from `catalog/rules.json`.
 */
export function loadRuleCatalog(): readonly CatalogRule[] {
  const mtimeMs = statSync(CATALOG_PATH).mtimeMs;
  if (cachedRules !== null && cachedMtimeMs === mtimeMs) {
    return cachedRules;
  }
  const raw = readFileSync(CATALOG_PATH, "utf8");
  const parsed = CatalogSchema.parse(JSON.parse(raw));
  cachedMtimeMs = mtimeMs;
  cachedRules = parsed;
  return parsed;
}

/**
 * Look up a `remand-lint` catalog entry by its unprefixed lint rule name.
 */
export function getLintRuleEntry(lintRuleName: string): CatalogRule | undefined {
  return loadRuleCatalog().find(
    (entry) => entry.engine === "remand-lint" && entry.lint_rule === lintRuleName,
  );
}

/**
 * Format a compact AX diagnostic message directly from `catalog/rules.json`.
 */
export function formatRuleMessage(lintRuleName: string, summary?: string): string {
  const rule = getLintRuleEntry(lintRuleName);
  if (!rule) {
    throw new Error(`Unknown remand-lint rule in catalog/rules.json: ${lintRuleName}`);
  }
  const headline = summary !== undefined && summary.trim().length > 0 ? summary.trim() : rule.summary;
  return `${headline}\nWhy: ${rule.why}\nFix: ${rule.fix}\nDo NOT: ${rule.do_not}`;
}
