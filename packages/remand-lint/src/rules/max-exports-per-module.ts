import { formatRuleMessage } from "../catalog.js";
import type { RuleContext, RuleModule, RuleNode, RuleVisitor } from "../lib/rule-utils.js";

const DEFAULT_MAX_EXPORTS = 6;

function resolveMaxExports(options: readonly unknown[] | undefined): number {
  const first = options?.[0];
  if (typeof first === "object" && first !== null) {
    const rawMax = (first as Record<string, unknown>)["max"];
    if (typeof rawMax === "number" && Number.isInteger(rawMax) && rawMax >= 1) {
      return rawMax;
    }
  }
  return DEFAULT_MAX_EXPORTS;
}

function collectPatternNames(pattern: unknown, names: Set<string>): void {
  if (typeof pattern !== "object" || pattern === null) {
    return;
  }
  const rec = pattern as Record<string, unknown>;
  if (rec["type"] === "Identifier" && typeof rec["name"] === "string") {
    names.add(rec["name"]);
  } else if (rec["type"] === "ObjectPattern" && Array.isArray(rec["properties"])) {
    for (const prop of rec["properties"]) {
      const p = prop as Record<string, unknown> | undefined;
      collectPatternNames(p?.["type"] === "RestElement" ? p["argument"] : p?.["value"], names);
    }
  } else if (rec["type"] === "ArrayPattern" && Array.isArray(rec["elements"])) {
    for (const el of rec["elements"]) {
      const e = el as Record<string, unknown> | undefined;
      collectPatternNames(e?.["type"] === "RestElement" ? e["argument"] : e, names);
    }
  } else if (rec["type"] === "AssignmentPattern") {
    collectPatternNames(rec["left"], names);
  }
}

function getExportedName(node: unknown): string | null {
  if (typeof node !== "object" || node === null) {
    return null;
  }
  const rec = node as Record<string, unknown>;
  if (rec["type"] === "Identifier" && typeof rec["name"] === "string") {
    return rec["name"];
  }
  if (rec["type"] === "Literal" && typeof rec["value"] === "string") {
    return rec["value"];
  }
  return null;
}

function countModuleExports(program: RuleNode): number {
  const exportedNames = new Set<string>();
  let exportAllCount = 0;
  const body = Array.isArray(program["body"]) ? program["body"] : [];

  for (const stmt of body) {
    if (typeof stmt !== "object" || stmt === null) {
      continue;
    }
    const rec = stmt as Record<string, unknown>;
    const type = rec["type"];
    if (type === "ExportDefaultDeclaration" || type === "TSExportAssignment") {
      exportedNames.add("default");
      continue;
    }
    if (type === "ExportAllDeclaration") {
      const exported = getExportedName(rec["exported"]);
      if (exported !== null) {
        exportedNames.add(exported);
      } else {
        exportAllCount += 1;
      }
      continue;
    }
    if (type !== "ExportNamedDeclaration") {
      continue;
    }
    const decl = rec["declaration"] as Record<string, unknown> | null | undefined;
    if (decl) {
      if (decl["type"] === "VariableDeclaration" && Array.isArray(decl["declarations"])) {
        for (const declarator of decl["declarations"]) {
          collectPatternNames(
            (declarator as Record<string, unknown> | undefined)?.["id"],
            exportedNames,
          );
        }
      } else {
        const idName = getExportedName(decl["id"]);
        if (idName !== null) {
          exportedNames.add(idName);
        }
      }
    }
    const specifiers = rec["specifiers"];
    if (Array.isArray(specifiers)) {
      for (const spec of specifiers) {
        const exported = getExportedName(
          (spec as Record<string, unknown> | undefined)?.["exported"],
        );
        if (exported !== null) {
          exportedNames.add(exported);
        }
      }
    }
  }

  return exportedNames.size + exportAllCount;
}

const rule: RuleModule = {
  meta: {
    type: "suggestion",
    docs: {
      description:
        "Limit exported symbols per module (default 6). Manage legacy caps in `remand.toml`.",
    },
    schema: [
      {
        type: "object",
        properties: {
          max: { type: "integer", minimum: 1 },
        },
        additionalProperties: false,
      },
    ],
  },
  create(context: RuleContext): RuleVisitor {
    const max = resolveMaxExports(context.options);
    return {
      Program(node: RuleNode) {
        const count = countModuleExports(node);
        if (count > max) {
          context.report({
            node,
            message: formatRuleMessage(
              "max-exports-per-module",
              `Module exports ${String(count)} symbols (max ${String(max)}). Record legacy caps in \`remand.toml\` or split the module.`,
            ),
          });
        }
      },
    };
  },
};

export default rule;
