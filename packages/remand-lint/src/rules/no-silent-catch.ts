import { formatRuleMessage } from "../catalog.js";
import { unwrapExpression, type EstreeNode } from "../lib/ast.js";
import {
  type RuleContext,
  type RuleModule,
  type RuleNode,
  type RuleVisitor,
} from "../lib/rule-utils.js";

function isDiscardingVoidOperand(node: unknown): boolean {
  const operand = unwrapExpression(node);
  if (!operand) {
    return true;
  }
  if (operand.type === "Identifier" || operand.type === "Literal") {
    return true;
  }
  return (
    operand.type === "UnaryExpression" &&
    operand["operator"] === "void" &&
    isDiscardingVoidOperand(operand["argument"])
  );
}

function isDiscardingExpression(node: unknown): boolean {
  const target = unwrapExpression(node);
  if (!target) {
    return true;
  }
  if (target.type === "Identifier" && target["name"] === "undefined") {
    return true;
  }
  if (target.type === "Literal" && target["value"] === null) {
    return true;
  }
  if (target.type === "UnaryExpression" && target["operator"] === "void") {
    return isDiscardingVoidOperand(target["argument"]);
  }
  return false;
}

function isDiscardingBlock(block: unknown, allowReturnFallback: boolean): boolean {
  const target = unwrapExpression(block);
  if (!target || target.type !== "BlockStatement" || !Array.isArray(target["body"])) {
    return false;
  }
  for (const stmt of target["body"]) {
    if (!stmt || typeof stmt !== "object") {
      continue;
    }
    const rec = stmt as EstreeNode;
    if (rec.type === "EmptyStatement") {
      continue;
    }
    if (rec.type === "ExpressionStatement" && isDiscardingExpression(rec["expression"])) {
      continue;
    }
    if (
      !allowReturnFallback &&
      rec.type === "ReturnStatement" &&
      (rec["argument"] === null || isDiscardingExpression(rec["argument"]))
    ) {
      continue;
    }
    return false;
  }
  return true;
}

const CHAIN_WRAPPER_TYPES = new Set([
  "ChainExpression",
  "AwaitExpression",
  "ParenthesizedExpression",
  "TSAsExpression",
  "TSSatisfiesExpression",
  "TSNonNullExpression",
  "TSTypeAssertion",
]);

const PROMISE_CHAIN_METHODS = new Set(["catch", "finally", "then"]);

function isPromiseResultDiscarded(callNode: RuleNode): boolean {
  let current: Record<string, unknown> = callNode;
  for (;;) {
    const parent = current["parent"] as Record<string, unknown> | undefined;
    if (!parent || typeof parent["type"] !== "string") {
      return false;
    }
    const parentType = parent["type"];
    if (parentType === "ExpressionStatement") {
      return true;
    }
    if (parentType === "UnaryExpression" && parent["operator"] === "void") {
      return true;
    }
    if (parentType === "SequenceExpression" && Array.isArray(parent["expressions"])) {
      const expressions = parent["expressions"];
      const idx = expressions.indexOf(current);
      if (idx !== -1 && idx < expressions.length - 1) {
        return true;
      }
      current = parent;
      continue;
    }
    if (CHAIN_WRAPPER_TYPES.has(parentType)) {
      current = parent;
      continue;
    }
    if (
      (parentType === "MemberExpression" || parentType === "OptionalMemberExpression") &&
      parent["object"] === current &&
      !parent["computed"]
    ) {
      const prop = parent["property"] as Record<string, unknown> | undefined;
      const method =
        prop?.["type"] === "Identifier" && typeof prop["name"] === "string" ? prop["name"] : null;
      const grandParent = parent["parent"] as Record<string, unknown> | undefined;
      if (
        method !== null &&
        PROMISE_CHAIN_METHODS.has(method) &&
        (grandParent?.["type"] === "CallExpression" ||
          grandParent?.["type"] === "OptionalCallExpression") &&
        grandParent["callee"] === parent
      ) {
        current = grandParent;
        continue;
      }
    }
    return false;
  }
}

function isDiscardingCallback(arg: unknown, resultDiscarded: boolean): boolean {
  const target = unwrapExpression(arg);
  if (!target) {
    return false;
  }
  if (target.type !== "ArrowFunctionExpression" && target.type !== "FunctionExpression") {
    return false;
  }
  const body = target["body"] as EstreeNode | undefined;
  if (!body) {
    return false;
  }
  if (body.type === "BlockStatement") {
    if (isDiscardingBlock(body, true)) {
      return true;
    }
    return resultDiscarded && isDiscardingBlock(body, false);
  }
  return resultDiscarded && isDiscardingExpression(body);
}

const rule: RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description:
        "Disallow empty catch blocks and discarding .catch() / .then(_, onRejected) handlers.",
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    return {
      CatchClause(node: RuleNode) {
        if (isDiscardingBlock(node["body"], true)) {
          context.report({
            node,
            message: formatRuleMessage(
              "no-silent-catch",
              "Empty or no-op catch block silently swallows errors.",
            ),
          });
        }
      },
      CallExpression(node: RuleNode) {
        const callee = unwrapExpression(node["callee"]);
        if (!callee || callee.type !== "MemberExpression") {
          return;
        }
        const prop = callee["property"] as Record<string, unknown> | undefined;
        const method = !callee["computed"] && prop?.["type"] === "Identifier" ? prop["name"] : null;
        const args = Array.isArray(node["arguments"]) ? node["arguments"] : [];

        if (
          method === "catch" &&
          args.length >= 1 &&
          isDiscardingCallback(args[0], isPromiseResultDiscarded(node))
        ) {
          context.report({
            node,
            message: formatRuleMessage(
              "no-silent-catch",
              "`.catch()` callback silently discards rejections.",
            ),
          });
          return;
        }
        if (
          method === "then" &&
          args.length >= 2 &&
          isDiscardingCallback(args[1], isPromiseResultDiscarded(node))
        ) {
          context.report({
            node,
            message: formatRuleMessage(
              "no-silent-catch",
              "`.then(_, onRejected)` callback silently discards rejections.",
            ),
          });
        }
      },
    };
  },
};

export default rule;
