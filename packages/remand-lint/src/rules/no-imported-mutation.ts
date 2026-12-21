import { formatRuleMessage } from "../catalog.js";
import { getMemberChain, unwrapExpression, type EstreeNode } from "../lib/ast.js";
import {
  collectImportDeclaration,
  getRootIdentifierName,
  getRuleFilename,
  type ImportBinding,
  type RuleContext,
  type RuleModule,
  type RuleNode,
  type RuleVisitor,
} from "../lib/rule-utils.js";
import { isTestOrFixtureFile } from "../lib/test-context.js";

const MUTATING_METHODS = new Set([
  "push",
  "pop",
  "shift",
  "unshift",
  "splice",
  "sort",
  "reverse",
  "fill",
  "copyWithin",
  "set",
  "delete",
  "clear",
  "add",
]);

const OBJECT_MUTATORS = new Set(["assign", "defineProperty", "defineProperties", "setPrototypeOf"]);
const REFLECT_MUTATORS = new Set(["defineProperty", "set", "deleteProperty"]);

function collectPatternNames(pattern: unknown, target: Set<string>): void {
  if (!pattern || typeof pattern !== "object") {
    return;
  }
  const rec = pattern as EstreeNode;
  if (rec.type === "Identifier" && typeof rec["name"] === "string") {
    target.add(rec["name"]);
  } else if (rec.type === "AssignmentPattern") {
    collectPatternNames(rec["left"], target);
  } else if (rec.type === "RestElement") {
    collectPatternNames(rec["argument"], target);
  } else if (rec.type === "ArrayPattern" && Array.isArray(rec["elements"])) {
    for (const el of rec["elements"]) {
      collectPatternNames(el, target);
    }
  } else if (rec.type === "ObjectPattern" && Array.isArray(rec["properties"])) {
    for (const prop of rec["properties"]) {
      if (prop && typeof prop === "object") {
        const p = prop as EstreeNode;
        collectPatternNames(p.type === "RestElement" ? p["argument"] : p["value"], target);
      }
    }
  }
}

function isRequireCall(node: unknown): boolean {
  const target = unwrapExpression(node);
  return (
    target?.type === "CallExpression" && getMemberChain(target["callee"])?.join(".") === "require"
  );
}

const rule: RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description:
        "Disallow mutating imported module bindings or objects inside test and fixture files.",
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    if (!isTestOrFixtureFile(getRuleFilename(context))) {
      return {};
    }

    const importedNames = new Set<string>();
    const namedImports = new Map<string, ImportBinding>();
    const namespaces = new Map<string, string>();
    const localScopes: Set<string>[] = [];

    const isShadowed = (name: string): boolean => localScopes.some((scope) => scope.has(name));
    const isImportedRoot = (node: unknown): string | null => {
      const root = getRootIdentifierName(node);
      if (root === null || !importedNames.has(root) || isShadowed(root)) {
        return null;
      }
      return root;
    };

    const pushScope = (): void => {
      localScopes.push(new Set());
    };
    const popScope = (): void => {
      localScopes.pop();
    };
    const addLocal = (pattern: unknown): void => {
      const top = localScopes[localScopes.length - 1];
      if (top) {
        collectPatternNames(pattern, top);
      }
    };

    const enterFn = (node: RuleNode): void => {
      pushScope();
      if (Array.isArray(node["params"])) {
        for (const param of node["params"]) {
          addLocal(param);
        }
      }
    };

    const report = (node: unknown, rootName: string): void => {
      context.report({
        node,
        message: formatRuleMessage(
          "no-imported-mutation",
          `Mutating imported binding \`${rootName}\` leaks cross-test state.`,
        ),
      });
    };

    return {
      ImportDeclaration(node: RuleNode) {
        const beforeNamed = namedImports.size;
        const beforeNs = namespaces.size;
        collectImportDeclaration(node, namedImports, namespaces);
        if (namedImports.size !== beforeNamed) {
          for (const key of namedImports.keys()) {
            importedNames.add(key);
          }
        }
        if (namespaces.size !== beforeNs) {
          for (const key of namespaces.keys()) {
            importedNames.add(key);
          }
        }
      },
      FunctionDeclaration: enterFn,
      FunctionExpression: enterFn,
      ArrowFunctionExpression: enterFn,
      "FunctionDeclaration:exit": popScope,
      "FunctionExpression:exit": popScope,
      "ArrowFunctionExpression:exit": popScope,
      BlockStatement: pushScope,
      "BlockStatement:exit": popScope,
      CatchClause(node: RuleNode) {
        pushScope();
        addLocal(node["param"]);
      },
      "CatchClause:exit": popScope,
      VariableDeclarator(node: RuleNode) {
        if (localScopes.length === 0 && isRequireCall(node["init"])) {
          collectPatternNames(node["id"], importedNames);
          return;
        }
        addLocal(node["id"]);
      },
      AssignmentExpression(node: RuleNode) {
        const left = unwrapExpression(node["left"]);
        if (left?.type === "MemberExpression") {
          const root = isImportedRoot(left["object"]);
          if (root !== null) {
            report(node, root);
          }
        }
      },
      UpdateExpression(node: RuleNode) {
        const arg = unwrapExpression(node["argument"]);
        if (arg?.type === "MemberExpression") {
          const root = isImportedRoot(arg["object"]);
          if (root !== null) {
            report(node, root);
          }
        }
      },
      UnaryExpression(node: RuleNode) {
        if (node["operator"] !== "delete") {
          return;
        }
        const arg = unwrapExpression(node["argument"]);
        if (arg?.type === "MemberExpression") {
          const root = isImportedRoot(arg["object"]);
          if (root !== null) {
            report(node, root);
          }
        }
      },
      CallExpression(node: RuleNode) {
        const callee = unwrapExpression(node["callee"]);
        const args = Array.isArray(node["arguments"]) ? node["arguments"] : [];
        const chain = getMemberChain(callee);

        if (
          chain !== null &&
          chain.length === 2 &&
          ((chain[0] === "Object" && chain[1] !== undefined && OBJECT_MUTATORS.has(chain[1])) ||
            (chain[0] === "Reflect" && chain[1] !== undefined && REFLECT_MUTATORS.has(chain[1])))
        ) {
          const root = args[0] !== undefined ? isImportedRoot(args[0]) : null;
          if (root !== null) {
            report(node, root);
          }
          return;
        }

        if (callee?.type === "MemberExpression") {
          const prop = callee["property"] as Record<string, unknown> | undefined;
          const method =
            !callee["computed"] && prop?.["type"] === "Identifier" ? prop["name"] : null;
          if (typeof method === "string" && MUTATING_METHODS.has(method)) {
            const root = isImportedRoot(callee["object"]);
            if (root !== null) {
              report(node, root);
            }
          }
        }
      },
    };
  },
};

export default rule;
