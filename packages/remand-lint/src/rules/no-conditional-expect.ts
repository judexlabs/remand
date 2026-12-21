import { formatRuleMessage } from "../catalog.js";
import { getMemberChain, unwrapExpression, type EstreeNode } from "../lib/ast.js";
import {
  getCallbackArg,
  getHookKind,
  getRuleFilename,
  isSingleTestCall,
  subtreeContains,
  type RuleContext,
  type RuleModule,
  type RuleNode,
  type RuleVisitor,
} from "../lib/rule-utils.js";
import { isTestOrFixtureFile } from "../lib/test-context.js";

const EXPECT_MODIFIERS = new Set(["soft", "poll", "element"]);

interface FnScope {
  isTestBody: boolean;
  hasGuardedReturn: boolean;
  loopDepth: number;
}

function isExpectCall(node: EstreeNode): boolean {
  if (node.type !== "CallExpression") {
    return false;
  }
  const chain = getMemberChain(node["callee"]);
  if (!chain || chain[0] !== "expect") {
    return false;
  }
  if (chain.length === 1) {
    return true;
  }
  return chain.length === 2 && chain[1] !== undefined && EXPECT_MODIFIERS.has(chain[1]);
}

function containsReturnInCurrentFn(node: unknown): boolean {
  return subtreeContains(node, (child) => child.type === "ReturnStatement", true);
}

const rule: RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description: "Disallow expect() assertions inside conditional branches, catch blocks, or after early returns.",
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    if (!isTestOrFixtureFile(getRuleFilename(context))) {
      return {};
    }

    const testCallbacks = new WeakSet<object>();
    const conditionalNodes = new WeakSet<object>();
    const fnScopes: FnScope[] = [];
    let branchDepth = 0;

    const currentFn = (): FnScope | undefined => fnScopes[fnScopes.length - 1];

    const markConditional = (node: unknown): void => {
      const target = unwrapExpression(node);
      if (target) {
        conditionalNodes.add(target);
      }
    };

    const enterNode = (node: RuleNode): void => {
      if (conditionalNodes.has(node)) {
        branchDepth += 1;
      }
    };

    const exitNode = (node: RuleNode): void => {
      if (conditionalNodes.has(node)) {
        branchDepth = Math.max(0, branchDepth - 1);
      }
    };

    const enterFn = (node: RuleNode): void => {
      fnScopes.push({
        isTestBody: testCallbacks.has(node),
        hasGuardedReturn: false,
        loopDepth: 0,
      });
    };

    const exitFn = (): void => {
      fnScopes.pop();
    };

    const enterLoop = (): void => {
      const scope = currentFn();
      if (scope) {
        scope.loopDepth += 1;
      }
    };

    const exitLoop = (): void => {
      const scope = currentFn();
      if (scope) {
        scope.loopDepth = Math.max(0, scope.loopDepth - 1);
      }
    };

    return {
      IfStatement(node: RuleNode) {
        markConditional(node["consequent"]);
        markConditional(node["alternate"]);
      },
      "IfStatement:exit"(node: RuleNode) {
        const scope = currentFn();
        if (
          scope &&
          scope.isTestBody &&
          scope.loopDepth === 0 &&
          (containsReturnInCurrentFn(node["consequent"]) || containsReturnInCurrentFn(node["alternate"]))
        ) {
          scope.hasGuardedReturn = true;
        }
      },
      SwitchCase() {
        branchDepth += 1;
      },
      "SwitchCase:exit"() {
        branchDepth = Math.max(0, branchDepth - 1);
      },
      "SwitchStatement:exit"(node: RuleNode) {
        const scope = currentFn();
        if (scope && scope.isTestBody && scope.loopDepth === 0 && containsReturnInCurrentFn(node["cases"])) {
          scope.hasGuardedReturn = true;
        }
      },
      ConditionalExpression(node: RuleNode) {
        markConditional(node["consequent"]);
        markConditional(node["alternate"]);
      },
      LogicalExpression(node: RuleNode) {
        markConditional(node["right"]);
      },
      CatchClause() {
        branchDepth += 1;
      },
      "CatchClause:exit"() {
        branchDepth = Math.max(0, branchDepth - 1);
      },
      ForStatement: enterLoop,
      "ForStatement:exit": exitLoop,
      ForInStatement: enterLoop,
      "ForInStatement:exit": exitLoop,
      ForOfStatement: enterLoop,
      "ForOfStatement:exit": exitLoop,
      WhileStatement: enterLoop,
      "WhileStatement:exit": exitLoop,
      DoWhileStatement: enterLoop,
      "DoWhileStatement:exit": exitLoop,
      FunctionDeclaration: enterFn,
      FunctionExpression: enterFn,
      ArrowFunctionExpression: enterFn,
      "FunctionDeclaration:exit": exitFn,
      "FunctionExpression:exit": exitFn,
      "ArrowFunctionExpression:exit": exitFn,
      "*": enterNode,
      "*:exit": exitNode,
      CallExpression(node: RuleNode) {
        if (isSingleTestCall(node) || getHookKind(node) !== null) {
          const cb = getCallbackArg(node);
          if (cb) {
            testCallbacks.add(cb);
          }
          return;
        }
        if (!isExpectCall(node)) {
          return;
        }
        const scope = currentFn();
        if (branchDepth > 0) {
          context.report({
            node,
            message: formatRuleMessage("no-conditional-expect", "Assertion executes conditionally inside a branch or catch block."),
          });
        } else if (scope?.isTestBody && scope.hasGuardedReturn) {
          context.report({
            node,
            message: formatRuleMessage("no-conditional-expect", "Assertion follows a guarded early return and may be skipped."),
          });
        }
      },
    };
  },
};

export default rule;
