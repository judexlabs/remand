import { formatRuleMessage } from "../catalog.js";
import { getMemberChain, unwrapExpression, type EstreeNode } from "../lib/ast.js";
import {
  collectImportDeclaration,
  getRuleFilename,
  type ImportBinding,
  type RuleContext,
  type RuleModule,
  type RuleNode,
  type RuleVisitor,
} from "../lib/rule-utils.js";
import { isTestOrFixtureFile } from "../lib/test-context.js";

const MOCK_FRAMEWORK_ROOTS = new Set(["vi", "jest"]);
const MOCK_FRAMEWORK_METHODS = new Set([
  "mock",
  "doMock",
  "importMock",
  "setMock",
  "createMockFromModule",
  "fn",
  "stubGlobal",
  "stubEnv",
  "replaceProperty",
]);
const SINON_METHODS = new Set(["stub", "mock", "fake"]);
const RUNTIME_MOCK_MODULES = new Set(["bun:test", "node:test"]);
const RUNTIME_MOCK_METHODS = new Set(["module", "fn", "method"]);
const SPY_REPLACEMENT_METHODS = new Set([
  "mockImplementation",
  "mockImplementationOnce",
  "mockReturnValue",
  "mockReturnValueOnce",
  "mockResolvedValue",
  "mockResolvedValueOnce",
  "mockRejectedValue",
  "mockRejectedValueOnce",
]);
const PROTO_DEFINE_OWNERS = new Set(["Object", "Reflect"]);
const PROTO_DEFINE_METHODS = new Set(["defineProperty", "defineProperties"]);

function parseAppFactories(options: readonly unknown[] | undefined): Set<string> {
  const first = options?.[0];
  if (!first || typeof first !== "object") {
    return new Set();
  }
  const factories = (first as Record<string, unknown>)["appFactories"];
  if (!Array.isArray(factories)) {
    return new Set();
  }
  return new Set(
    factories.filter((item): item is string => typeof item === "string" && item.length > 0),
  );
}

function isPrototypeMember(node: unknown): boolean {
  const target = unwrapExpression(node);
  if (!target || target.type !== "MemberExpression") {
    return false;
  }
  const chain = getMemberChain(target);
  return chain !== null && chain.includes("prototype");
}

function isSpyOnCall(node: unknown): boolean {
  const target = unwrapExpression(node);
  if (!target || target.type !== "CallExpression") {
    return false;
  }
  const chain = getMemberChain(target["callee"]);
  return (
    chain !== null &&
    chain.length === 2 &&
    chain[0] !== undefined &&
    MOCK_FRAMEWORK_ROOTS.has(chain[0]) &&
    chain[1] === "spyOn"
  );
}

function isAppFactoryCall(node: unknown, appFactories: ReadonlySet<string>): boolean {
  if (appFactories.size === 0) {
    return false;
  }
  const target = unwrapExpression(node);
  if (!target || (target.type !== "CallExpression" && target.type !== "NewExpression")) {
    return false;
  }
  const chain = getMemberChain(target["callee"]);
  const name = chain?.length === 1 ? chain[0] : undefined;
  return name !== undefined && appFactories.has(name);
}

function isMockFrameworkCall(
  chain: readonly string[],
  namedImports: ReadonlyMap<string, ImportBinding>,
): string | null {
  const [first, second] = chain;
  if (chain.length !== 2 || first === undefined || second === undefined) {
    return null;
  }
  if (MOCK_FRAMEWORK_ROOTS.has(first) && MOCK_FRAMEWORK_METHODS.has(second)) {
    return `${first}.${second}()`;
  }
  if (first === "sinon" && SINON_METHODS.has(second)) {
    return `sinon.${second}()`;
  }
  if (first === "mock" && RUNTIME_MOCK_METHODS.has(second)) {
    const binding = namedImports.get(first);
    if (binding && RUNTIME_MOCK_MODULES.has(binding.source) && binding.importedName === "mock") {
      return `mock.${second}()`;
    }
  }
  return null;
}

const rule: RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description:
        "Disallow module mocks, function stubs, global stubs, replacement spies, and prototype patching in tests.",
    },
    schema: [
      {
        type: "object",
        properties: {
          appFactories: {
            type: "array",
            items: { type: "string" },
          },
        },
        additionalProperties: false,
      },
    ],
  },
  create(context: RuleContext): RuleVisitor {
    if (!isTestOrFixtureFile(getRuleFilename(context))) {
      return {};
    }

    const appFactories = parseAppFactories(context.options);
    const namedImports = new Map<string, ImportBinding>();
    const namespaces = new Map<string, string>();
    const spyVars = new Set<string>();
    const appVars = new Set<string>();

    const report = (node: EstreeNode, detail: string): void => {
      context.report({
        node,
        message: formatRuleMessage("no-test-doubles", `Avoid test double or stub (${detail}).`),
      });
    };

    return {
      ImportDeclaration(node: RuleNode) {
        collectImportDeclaration(node, namedImports, namespaces);
      },
      VariableDeclarator(node: RuleNode) {
        const id = node["id"] as Record<string, unknown> | undefined;
        if (id?.["type"] !== "Identifier" || typeof id["name"] !== "string") {
          return;
        }
        const varName = id["name"];
        if (isSpyOnCall(node["init"])) {
          spyVars.add(varName);
        } else if (isAppFactoryCall(node["init"], appFactories)) {
          appVars.add(varName);
        }
      },
      AssignmentExpression(node: RuleNode) {
        const left = unwrapExpression(node["left"]);
        if (left?.type === "MemberExpression" && isPrototypeMember(left["object"])) {
          report(node, "prototype assignment");
        }
      },
      CallExpression(node: RuleNode) {
        const callee = unwrapExpression(node["callee"]);
        const args = Array.isArray(node["arguments"]) ? node["arguments"] : [];
        const chain = getMemberChain(callee);

        if (chain !== null) {
          const mockCall = isMockFrameworkCall(chain, namedImports);
          if (mockCall !== null) {
            report(node, mockCall);
            return;
          }
          if (
            chain.length === 2 &&
            chain[0] !== undefined &&
            PROTO_DEFINE_OWNERS.has(chain[0]) &&
            chain[1] !== undefined &&
            PROTO_DEFINE_METHODS.has(chain[1]) &&
            isPrototypeMember(args[0])
          ) {
            report(node, `${chain[0]}.${chain[1]}(*.prototype, ...)`);
            return;
          }
          if (chain.length === 2 && chain[0] === "Object" && chain[1] === "setPrototypeOf") {
            report(node, "Object.setPrototypeOf()");
            return;
          }
        }

        if (callee?.type === "MemberExpression") {
          const prop = callee["property"] as Record<string, unknown> | undefined;
          const method =
            !callee["computed"] && prop?.["type"] === "Identifier" ? prop["name"] : null;
          const obj = unwrapExpression(callee["object"]);

          if (typeof method === "string" && SPY_REPLACEMENT_METHODS.has(method)) {
            if (
              isSpyOnCall(obj) ||
              (obj?.type === "Identifier" &&
                typeof obj["name"] === "string" &&
                spyVars.has(obj["name"]))
            ) {
              report(node, `spy.${method}()`);
              return;
            }
          }

          if (method === "request" && appFactories.size > 0) {
            if (
              isAppFactoryCall(obj, appFactories) ||
              (obj?.type === "Identifier" &&
                typeof obj["name"] === "string" &&
                appVars.has(obj["name"]))
            ) {
              report(node, "in-process app.request() call");
            }
          }
        }
      },
    };
  },
};

export default rule;
