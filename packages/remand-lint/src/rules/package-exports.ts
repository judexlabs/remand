import { readFileSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { formatRuleMessage } from "../catalog.js";
import { getRuleFilename, type RuleContext, type RuleModule, type RuleNode, type RuleVisitor } from "../lib/rule-utils.js";

interface OffendingExport {
  subpath: string;
  targets: string[];
}

interface CachedPackageCheck {
  mtimeMs: number;
  size: number;
  offending: OffendingExport[];
}

const parsedPackageCache = new Map<string, CachedPackageCheck>();
const reportedPackageKeys = new Set<string>();

function findNearestPackageJson(filename: string): string | null {
  if (filename.length === 0 || filename.startsWith("<")) {
    return null;
  }
  let dir = dirname(resolve(filename));
  while (true) {
    const candidate = join(dir, "package.json");
    try {
      const stat = statSync(candidate);
      if (stat.isFile()) {
        return candidate;
      }
    } catch {
      // WHY: Missing or unreadable package.json in a child directory means keep searching parents.
    }
    const parent = dirname(dir);
    if (parent === dir) {
      return null;
    }
    dir = parent;
  }
}

function isRawSourceTarget(target: string): boolean {
  const normalized = target.replaceAll("\\", "/");
  if (/(?:^|\/)src(?:\/|$)/.test(normalized)) {
    return true;
  }
  if (/(?:^|\/)\*(?:\/|$)/.test(normalized)) {
    return true;
  }
  return /\.(?:[cm]?ts|tsx)(?:$|[?#])/.test(normalized) && !/\.d\.[cm]?ts(?:$|[?#])/.test(normalized);
}

function collectWildcardTargets(value: unknown, out: string[]): void {
  if (typeof value === "string") {
    if (isRawSourceTarget(value)) {
      out.push(value);
    }
    return;
  }
  if (Array.isArray(value)) {
    for (const item of value) {
      collectWildcardTargets(item, out);
    }
    return;
  }
  if (typeof value === "object" && value !== null) {
    for (const nested of Object.values(value as Record<string, unknown>)) {
      collectWildcardTargets(nested, out);
    }
  }
}

function findOffendingExports(exportsField: unknown): OffendingExport[] {
  if (typeof exportsField === "string") {
    return exportsField.includes("*") && isRawSourceTarget(exportsField)
      ? [{ subpath: ".", targets: [exportsField] }]
      : [];
  }
  if (typeof exportsField !== "object" || exportsField === null || Array.isArray(exportsField)) {
    return [];
  }
  const offending: OffendingExport[] = [];
  for (const [subpath, targetValue] of Object.entries(exportsField as Record<string, unknown>)) {
    if (!subpath.includes("*") || targetValue === null) {
      continue;
    }
    const targets: string[] = [];
    collectWildcardTargets(targetValue, targets);
    if (targets.length > 0) {
      offending.push({ subpath, targets: [...new Set(targets)] });
    }
  }
  return offending;
}

function inspectPackageJson(pkgPath: string): { cacheKey: string; offending: OffendingExport[] } | null {
  let stat: { mtimeMs: number; size: number };
  try {
    stat = statSync(pkgPath);
  } catch {
    return null;
  }
  const cacheKey = `${pkgPath}:${String(stat.mtimeMs)}:${String(stat.size)}`;
  const cached = parsedPackageCache.get(pkgPath);
  if (cached && cached.mtimeMs === stat.mtimeMs && cached.size === stat.size) {
    return { cacheKey, offending: cached.offending };
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(readFileSync(pkgPath, "utf8"));
  } catch {
    return null;
  }
  const exportsField =
    typeof parsed === "object" && parsed !== null
      ? (parsed as Record<string, unknown>)["exports"]
      : undefined;
  const offending = findOffendingExports(exportsField);
  parsedPackageCache.set(pkgPath, {
    mtimeMs: stat.mtimeMs,
    size: stat.size,
    offending,
  });
  return { cacheKey, offending };
}

const rule: RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description:
        "Disallow overly broad wildcard entries targeting raw source in the nearest `package.json` `exports` field.",
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    return {
      Program(node: RuleNode) {
        const pkgPath = findNearestPackageJson(getRuleFilename(context));
        if (!pkgPath) {
          return;
        }
        const result = inspectPackageJson(pkgPath);
        if (!result || result.offending.length === 0) {
          return;
        }
        if (reportedPackageKeys.has(result.cacheKey)) {
          return;
        }
        reportedPackageKeys.add(result.cacheKey);
        for (const entry of result.offending) {
          context.report({
            node,
            message: formatRuleMessage(
              "package-exports",
              `Wildcard export "${entry.subpath}" targets raw source (${entry.targets.join(", ")}) in package.json.`,
            ),
          });
        }
      },
    };
  },
};

export default rule;
