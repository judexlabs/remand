import { unwrapExpression, type EstreeNode } from "./ast.js";
import { getAnyStaticString } from "./rule-utils.js";

export const SLEEP_WALK_SKIP = new Set([
  "loc",
  "range",
  "start",
  "end",
  "parent",
  "tokens",
  "comments",
  "typeAnnotation",
  "typeParameters",
  "typeArguments",
  "superTypeParameters",
  "superTypeArguments",
  "returnType",
  "implements",
]);

/**
 * Extract the statically known method name from a member-expression callee.
 */
export function getCalledMethodName(callee: unknown): string | null {
  if (!callee || typeof callee !== "object") {
    return null;
  }
  const rec = callee as Record<string, unknown>;
  if (rec["type"] !== "MemberExpression" && rec["type"] !== "OptionalMemberExpression") {
    return null;
  }
  if (rec["computed"]) {
    return getAnyStaticString(rec["property"]);
  }
  const prop = rec["property"] as Record<string, unknown> | undefined;
  return prop?.["type"] === "Identifier" && typeof prop["name"] === "string" ? prop["name"] : null;
}

function walkSubtreeNodes(value: unknown, visitor: (node: EstreeNode) => void): void {
  if (!value || typeof value !== "object") {
    return;
  }
  if (Array.isArray(value)) {
    for (const item of value) {
      walkSubtreeNodes(item, visitor);
    }
    return;
  }
  const rec = value as Record<string, unknown>;
  if (typeof rec["type"] !== "string") {
    return;
  }
  visitor(rec as EstreeNode);
  for (const [key, child] of Object.entries(rec)) {
    if (SLEEP_WALK_SKIP.has(key)) {
      continue;
    }
    walkSubtreeNodes(child, visitor);
  }
}

/**
 * Return true for callback-style `setTimeout(cb, ms)` guards that only reject/abort/kill.
 */
export function isFailureDeadlineTimeout(callNode: EstreeNode): boolean {
  const args = Array.isArray(callNode["arguments"]) ? callNode["arguments"] : [];
  const callback = unwrapExpression(args[0]);
  if (
    !callback ||
    (callback.type !== "ArrowFunctionExpression" && callback.type !== "FunctionExpression")
  ) {
    return false;
  }
  let hasFailure = false;
  let hasResolve = false;
  walkSubtreeNodes(callback["body"], (node) => {
    if (node.type !== "CallExpression" && node.type !== "OptionalCallExpression") {
      return;
    }
    const callee = unwrapExpression(node["callee"]);
    if (callee?.type === "Identifier") {
      if (callee["name"] === "resolve") {
        hasResolve = true;
      } else if (callee["name"] === "reject") {
        hasFailure = true;
      }
      return;
    }
    const method = getCalledMethodName(callee);
    if (method === "abort" || method === "kill") {
      hasFailure = true;
    }
  });
  return hasFailure && !hasResolve;
}

/**
 * Return true when a callback-style `setTimeout` resolves an enclosing `new Promise` executor.
 */
export function isPromiseSleepWrapperCall(
  callNode: EstreeNode,
  enclosingPromiseResolveNames: ReadonlySet<string>,
): boolean {
  if (enclosingPromiseResolveNames.size === 0) {
    return false;
  }
  const args = Array.isArray(callNode["arguments"]) ? callNode["arguments"] : [];
  const firstArg = unwrapExpression(args[0]);
  if (!firstArg) {
    return false;
  }
  if (firstArg.type === "Identifier" && typeof firstArg["name"] === "string") {
    return enclosingPromiseResolveNames.has(firstArg["name"]);
  }
  if (firstArg.type !== "ArrowFunctionExpression" && firstArg.type !== "FunctionExpression") {
    return false;
  }
  let callsResolve = false;
  walkSubtreeNodes(firstArg["body"], (node) => {
    if (callsResolve) {
      return;
    }
    if (node.type !== "CallExpression" && node.type !== "OptionalCallExpression") {
      return;
    }
    const callee = unwrapExpression(node["callee"]);
    if (
      callee?.type === "Identifier" &&
      typeof callee["name"] === "string" &&
      enclosingPromiseResolveNames.has(callee["name"])
    ) {
      callsResolve = true;
    }
  });
  return callsResolve;
}
