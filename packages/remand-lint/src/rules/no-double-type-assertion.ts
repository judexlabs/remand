import { formatRuleMessage } from "../catalog.js";
import type { EstreeNode } from "../lib/ast.js";
import type { RuleContext, RuleModule, RuleNode, RuleVisitor } from "../lib/rule-utils.js";

function unwrapParens(node: unknown): EstreeNode | null {
  let current: unknown = node;
  while (typeof current === "object" && current !== null) {
    const rec = current as EstreeNode;
    if (rec.type === "ParenthesizedExpression" || rec.type === "ChainExpression") {
      current = rec["expression"];
      continue;
    }
    return typeof rec.type === "string" ? rec : null;
  }
  return null;
}

function isConstTypeAnnotation(typeNode: unknown): boolean {
  if (typeof typeNode !== "object" || typeNode === null) {
    return false;
  }
  const rec = typeNode as Record<string, unknown>;
  if (rec["type"] !== "TSTypeReference") {
    return false;
  }
  const typeName = rec["typeName"] as Record<string, unknown> | undefined;
  return typeName?.["type"] === "Identifier" && typeName["name"] === "const";
}

function isChainedTypeAssertion(node: RuleNode): boolean {
  const inner = unwrapParens(node["expression"]);
  if (!inner) {
    return false;
  }
  if (inner.type !== "TSAsExpression" && inner.type !== "TSTypeAssertion") {
    return false;
  }
  // WHY: `({ a: 1 } as const) as T` uses `as const` for literal inference, not a widening escape hatch.
  return !isConstTypeAnnotation(inner["typeAnnotation"]);
}

const rule: RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description:
        "Disallow chained/double type assertions such as `as unknown as T` or `as any as T`.",
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    const check = (node: RuleNode): void => {
      if (isChainedTypeAssertion(node)) {
        context.report({
          node,
          message: formatRuleMessage("no-double-type-assertion"),
        });
      }
    };
    return {
      TSAsExpression: check,
      TSTypeAssertion: check,
    };
  },
};

export default rule;
