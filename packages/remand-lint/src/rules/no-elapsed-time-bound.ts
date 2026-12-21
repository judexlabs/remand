import { formatRuleMessage } from "../catalog.js";
import { getMemberChain, unwrapExpression, type EstreeNode } from "../lib/ast.js";
import { createFakeTimerTracker } from "../lib/fake-timers.js";
import {
  getRuleFilename,
  type RuleContext,
  type RuleModule,
  type RuleNode,
  type RuleVisitor,
} from "../lib/rule-utils.js";
import { isTestOrFixtureFile } from "../lib/test-context.js";

const TIME_BOUND_MATCHERS = new Set([
  "toBeLessThan",
  "toBeLessThanOrEqual",
  "toBeGreaterThan",
  "toBeGreaterThanOrEqual",
  "toBeCloseTo",
]);

function isWallClockCall(node: unknown): boolean {
  const target = unwrapExpression(node);
  if (!target || target.type !== "CallExpression") {
    return false;
  }
  const chain = getMemberChain(target["callee"]);
  if (chain !== null) {
    if (
      chain.length === 2 &&
      (chain[0] === "Date" || chain[0] === "performance") &&
      chain[1] === "now"
    ) {
      return true;
    }
    if (chain.length === 2 && chain[0] === "process" && chain[1] === "hrtime") {
      return true;
    }
    if (
      chain.length === 3 &&
      chain[0] === "process" &&
      chain[1] === "hrtime" &&
      chain[2] === "bigint"
    ) {
      return true;
    }
  }
  const callee = unwrapExpression(target["callee"]);
  if (callee?.type === "MemberExpression") {
    const obj = unwrapExpression(callee["object"]);
    const prop = callee["property"] as Record<string, unknown> | undefined;
    if (
      !callee["computed"] &&
      prop?.["type"] === "Identifier" &&
      prop["name"] === "getTime" &&
      obj?.type === "NewExpression" &&
      getMemberChain(obj["callee"])?.join(".") === "Date"
    ) {
      return true;
    }
  }
  return false;
}

function isTimestampExpr(node: unknown, timestampVars: ReadonlySet<string>): boolean {
  const target = unwrapExpression(node);
  if (!target) {
    return false;
  }
  if (isWallClockCall(target)) {
    return true;
  }
  return (
    target.type === "Identifier" &&
    typeof target["name"] === "string" &&
    timestampVars.has(target["name"])
  );
}

function isElapsedExpr(
  node: unknown,
  timestampVars: ReadonlySet<string>,
  elapsedVars: ReadonlySet<string>,
): boolean {
  const target = unwrapExpression(node);
  if (!target) {
    return false;
  }
  if (
    target.type === "Identifier" &&
    typeof target["name"] === "string" &&
    elapsedVars.has(target["name"])
  ) {
    return true;
  }
  if (target.type === "BinaryExpression" && target["operator"] === "-") {
    return (
      isTimestampExpr(target["left"], timestampVars) ||
      isTimestampExpr(target["right"], timestampVars)
    );
  }
  return false;
}

function unwrapExpectCallArg(calleeObject: unknown): unknown | null {
  let current = unwrapExpression(calleeObject);
  while (current?.type === "MemberExpression") {
    const prop = current["property"] as Record<string, unknown> | undefined;
    if (
      !current["computed"] &&
      prop?.["type"] === "Identifier" &&
      (prop["name"] === "not" || prop["name"] === "resolves" || prop["name"] === "rejects")
    ) {
      current = unwrapExpression(current["object"]);
      continue;
    }
    break;
  }
  if (!current || current.type !== "CallExpression") {
    return null;
  }
  const chain = getMemberChain(current["callee"]);
  if (!chain || chain[0] !== "expect") {
    return null;
  }
  const args = Array.isArray(current["arguments"]) ? current["arguments"] : [];
  return args[0] ?? null;
}

function isTimeBoundMatcherCall(node: EstreeNode): unknown | null {
  const callee = unwrapExpression(node["callee"]);
  if (!callee || callee.type !== "MemberExpression") {
    return null;
  }
  const prop = callee["property"] as Record<string, unknown> | undefined;
  const matcher = !callee["computed"] && prop?.["type"] === "Identifier" ? prop["name"] : null;
  if (typeof matcher !== "string" || !TIME_BOUND_MATCHERS.has(matcher)) {
    return null;
  }
  return unwrapExpectCallArg(callee["object"]);
}

const rule: RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description: "Disallow wall-clock elapsed time bound assertions outside fake timers.",
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    if (!isTestOrFixtureFile(getRuleFilename(context))) {
      return {};
    }

    const fakeTimers = createFakeTimerTracker();
    const timestampVars = new Set<string>();
    const elapsedVars = new Set<string>();

    return {
      Program: fakeTimers.visitors.Program,
      FunctionDeclaration: fakeTimers.visitors.FunctionDeclaration,
      FunctionExpression: fakeTimers.visitors.FunctionExpression,
      ArrowFunctionExpression: fakeTimers.visitors.ArrowFunctionExpression,
      "FunctionDeclaration:exit": fakeTimers.visitors["FunctionDeclaration:exit"],
      "FunctionExpression:exit": fakeTimers.visitors["FunctionExpression:exit"],
      "ArrowFunctionExpression:exit": fakeTimers.visitors["ArrowFunctionExpression:exit"],
      VariableDeclarator(node: RuleNode) {
        const id = node["id"] as Record<string, unknown> | undefined;
        if (id?.["type"] !== "Identifier" || typeof id["name"] !== "string") {
          return;
        }
        const name = id["name"];
        const init = node["init"];
        if (isWallClockCall(init)) {
          timestampVars.add(name);
        } else if (isElapsedExpr(init, timestampVars, elapsedVars)) {
          elapsedVars.add(name);
        }
      },
      CallExpression(node: RuleNode) {
        fakeTimers.visitors.CallExpression(node);
        if (fakeTimers.isActive()) {
          return;
        }
        const actual = isTimeBoundMatcherCall(node);
        if (actual !== null && isElapsedExpr(actual, timestampVars, elapsedVars)) {
          context.report({
            node,
            message: formatRuleMessage(
              "no-elapsed-time-bound",
              "Elapsed wall-clock time assertion without fake timers flakes under load.",
            ),
          });
        }
      },
    };
  },
};

export default rule;
