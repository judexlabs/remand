import { formatRuleMessage } from "../catalog.js";
import { getMemberChain, unwrapExpression } from "../lib/ast.js";
import { createFakeTimerTracker } from "../lib/fake-timers.js";
import { traceExportedHelper } from "../lib/resolver.js";
import {
  collectImportDeclaration,
  getRuleFilename,
  type ImportBinding,
  type RuleContext,
  type RuleModule,
  type RuleNode,
  type RuleVisitor,
} from "../lib/rule-utils.js";
import { classifyDirectSleepCall, classifyExportedHelperSleep } from "../lib/sleep.js";
import { isTestOrFixtureFile } from "../lib/test-context.js";

const TIMERS_MODULE_RE = /^(?:node:)?timers(?:\/promises)?$/;

function isNonTimerSleepKind(kind: ReturnType<typeof classifyExportedHelperSleep>): boolean {
  return kind === "playwright" || kind === "wallclock";
}

const rule: RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description:
        "Disallow fixed wall-clock sleeps in tests, including helpers imported via relative paths or tsconfig aliases.",
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    const filename = getRuleFilename(context);
    if (!isTestOrFixtureFile(filename)) {
      return {};
    }

    const fakeTimers = createFakeTimerTracker();
    const namedImports = new Map<string, ImportBinding>();
    const namespaceImports = new Map<string, string>();
    const traceCache = new Map<string, boolean>();

    const isSleepHelper = (source: string, exportName: string, nonTimerOnly: boolean): boolean => {
      if (source.startsWith("node:") || TIMERS_MODULE_RE.test(source)) {
        return false;
      }
      const key = `${nonTimerOnly ? "nontimer" : "any"}\0${source}\0${exportName}`;
      const cached = traceCache.get(key);
      if (cached !== undefined) {
        return cached;
      }
      const found = traceExportedHelper(
        filename,
        source,
        exportName,
        (ast, name) => {
          const kind = classifyExportedHelperSleep(ast, name);
          return nonTimerOnly ? isNonTimerSleepKind(kind) : kind !== null;
        },
        3,
      );
      traceCache.set(key, found);
      return found;
    };

    return {
      Program: fakeTimers.visitors.Program,
      ImportDeclaration(node: RuleNode) {
        collectImportDeclaration(node, namedImports, namespaceImports);
      },
      FunctionDeclaration: fakeTimers.visitors.FunctionDeclaration,
      FunctionExpression: fakeTimers.visitors.FunctionExpression,
      ArrowFunctionExpression: fakeTimers.visitors.ArrowFunctionExpression,
      "FunctionDeclaration:exit": fakeTimers.visitors["FunctionDeclaration:exit"],
      "FunctionExpression:exit": fakeTimers.visitors["FunctionExpression:exit"],
      "ArrowFunctionExpression:exit": fakeTimers.visitors["ArrowFunctionExpression:exit"],
      CallExpression(node: RuleNode) {
        fakeTimers.visitors.CallExpression(node);

        const directKind = classifyDirectSleepCall(node, namedImports, namespaceImports);
        if (directKind === "playwright") {
          context.report({
            node,
            message: formatRuleMessage(
              "no-fixed-sleep",
              "Avoid fixed Playwright wait or networkidle delay in tests.",
            ),
          });
          return;
        }
        if (directKind === "wallclock") {
          context.report({
            node,
            message: formatRuleMessage(
              "no-fixed-sleep",
              "Avoid fixed wall-clock sleep (not controlled by fake timers).",
            ),
          });
          return;
        }
        if (directKind === "timer") {
          if (!fakeTimers.isActive()) {
            context.report({
              node,
              message: formatRuleMessage(
                "no-fixed-sleep",
                "Avoid fixed wall-clock sleep outside fake timers.",
              ),
            });
          }
          return;
        }

        if (filename.length === 0) {
          return;
        }

        const callee = unwrapExpression(node["callee"]);
        const chain = getMemberChain(callee);
        if (!chain || chain.length === 0) {
          return;
        }
        const first = chain[0];
        if (first === undefined) {
          return;
        }
        const nonTimerOnly = fakeTimers.isActive();

        if (chain.length === 1) {
          const binding = namedImports.get(first);
          if (binding && isSleepHelper(binding.source, binding.importedName, nonTimerOnly)) {
            context.report({
              node,
              message: formatRuleMessage(
                "no-fixed-sleep",
                `Imported helper \`${first}()\` performs a fixed sleep (${binding.source}).`,
              ),
            });
          }
          return;
        }

        if (chain.length === 2 && chain[1] !== undefined) {
          const nsSource = namespaceImports.get(first);
          if (nsSource !== undefined && isSleepHelper(nsSource, chain[1], nonTimerOnly)) {
            context.report({
              node,
              message: formatRuleMessage(
                "no-fixed-sleep",
                `Imported helper \`${first}.${chain[1]}()\` performs a fixed sleep (${nsSource}).`,
              ),
            });
          }
        }
      },
    };
  },
};

export default rule;
