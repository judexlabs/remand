import { unwrapExpression, type EstreeNode } from "./ast.js";
import type { ParsedProgram } from "./resolver.js";
import {
  collectImportDeclaration,
  findObjectProperty,
  getAnyPropertyKey,
  getAnyStaticString,
  type ImportBinding,
} from "./rule-utils.js";

const TIMERS_MODULE_RE = /^(?:node:)?timers(?:\/promises)?$/;
const GLOBAL_TIMER_OBJECTS = new Set(["globalThis", "window", "self"]);
const NETWORKIDLE_OPTION_METHODS = new Set(["goto", "reload", "waitForNavigation"]);

export type SleepKind = "timer" | "wallclock" | "playwright" | null;

function getCrossAstMemberChain(node: unknown): string[] | null {
  if (!node || typeof node !== "object") {
    return null;
  }
  const rec = node as Record<string, unknown>;
  const type = rec["type"];
  if (
    type === "TSAsExpression" ||
    type === "TSSatisfiesExpression" ||
    type === "TSNonNullExpression" ||
    type === "TSTypeAssertion" ||
    type === "ParenthesizedExpression" ||
    type === "ChainExpression"
  ) {
    return getCrossAstMemberChain(rec["expression"]);
  }
  if (type === "Identifier" && typeof rec["name"] === "string") {
    return [rec["name"]];
  }
  if (type !== "MemberExpression" && type !== "OptionalMemberExpression") {
    return null;
  }
  const base = getCrossAstMemberChain(rec["object"]);
  if (!base) {
    return null;
  }
  const prop = rec["property"];
  if (rec["computed"]) {
    const key = getAnyStaticString(prop);
    return key === null ? null : [...base, key];
  }
  if (prop && typeof prop === "object") {
    const propRec = prop as Record<string, unknown>;
    if (propRec["type"] === "Identifier" && typeof propRec["name"] === "string") {
      return [...base, propRec["name"]];
    }
  }
  return null;
}

function getCalledMethodName(callee: unknown): string | null {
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

function hasNetworkIdleWaitUntil(arg: unknown): boolean {
  const prop = findObjectProperty(arg, "waitUntil");
  return prop !== null && getAnyStaticString(prop["value"]) === "networkidle";
}

function isTimersModuleNamedImport(
  name: string,
  namedImports?: ReadonlyMap<string, ImportBinding>,
): boolean {
  const binding = namedImports?.get(name);
  return binding !== undefined && TIMERS_MODULE_RE.test(binding.source);
}

function isCallbackStyleSetTimeout(
  node: EstreeNode,
  namedImports?: ReadonlyMap<string, ImportBinding>,
): boolean {
  if (node.type !== "CallExpression" && node.type !== "OptionalCallExpression") {
    return false;
  }
  const chain = getCrossAstMemberChain(node["callee"]);
  if (chain === null) {
    return false;
  }
  const [first, second] = chain;
  if (chain.length === 1 && first === "setTimeout") {
    return !isTimersModuleNamedImport(first, namedImports);
  }
  return (
    chain.length === 2 &&
    first !== undefined &&
    GLOBAL_TIMER_OBJECTS.has(first) &&
    second === "setTimeout"
  );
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

function isFailureDeadlineTimeout(callNode: EstreeNode): boolean {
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

function isPromiseSleepWrapperCall(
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

/**
 * Classify a call node as a timer-based sleep, a Playwright wall-clock wait, or null.
 * Works across both ESLint/Oxlint ESTree and `@babel/parser` AST nodes.
 */
export function classifyDirectSleepCall(
  node: EstreeNode,
  namedImports?: ReadonlyMap<string, ImportBinding>,
  namespaceImports?: ReadonlyMap<string, string>,
): SleepKind {
  if (node.type !== "CallExpression" && node.type !== "OptionalCallExpression") {
    return null;
  }
  const callee = node["callee"];
  const args = Array.isArray(node["arguments"]) ? node["arguments"] : [];
  const chain = getCrossAstMemberChain(callee);

  if (chain !== null) {
    const [first, second, third] = chain;
    if (chain.length === 1 && first === "setTimeout") {
      if (!isTimersModuleNamedImport(first, namedImports)) {
        return isFailureDeadlineTimeout(node) ? null : "timer";
      }
      return "timer";
    }
    if (
      chain.length === 2 &&
      first !== undefined &&
      GLOBAL_TIMER_OBJECTS.has(first) &&
      second === "setTimeout"
    ) {
      return isFailureDeadlineTimeout(node) ? null : "timer";
    }
    if (chain.length === 2 && first === "Bun" && (second === "sleep" || second === "sleepSync")) {
      return "wallclock";
    }
    if (chain.length === 1 && first !== undefined && namedImports) {
      const binding = namedImports.get(first);
      if (
        binding &&
        TIMERS_MODULE_RE.test(binding.source) &&
        binding.importedName === "setTimeout"
      ) {
        return "timer";
      }
    }
    if (first !== undefined && namedImports) {
      const binding = namedImports.get(first);
      if (
        binding &&
        TIMERS_MODULE_RE.test(binding.source) &&
        ((binding.importedName === "default" && second === "setTimeout") ||
          (binding.importedName === "scheduler" && second === "wait"))
      ) {
        return "timer";
      }
    }
    if (first !== undefined && namespaceImports) {
      const source = namespaceImports.get(first);
      if (
        source !== undefined &&
        TIMERS_MODULE_RE.test(source) &&
        ((chain.length === 2 && second === "setTimeout") ||
          (chain.length === 3 && second === "scheduler" && third === "wait"))
      ) {
        return "timer";
      }
    }
  }

  const method = getCalledMethodName(callee);
  if (method === "waitForTimeout") {
    return "playwright";
  }
  if (
    method === "waitForLoadState" &&
    args.length >= 1 &&
    getAnyStaticString(args[0]) === "networkidle"
  ) {
    return "playwright";
  }
  if (method !== null && NETWORKIDLE_OPTION_METHODS.has(method)) {
    const optsIndex = method === "goto" ? 1 : 0;
    if (args[optsIndex] !== undefined && hasNetworkIdleWaitUntil(args[optsIndex])) {
      return "playwright";
    }
  }
  return null;
}

function findExportedSubtree(ast: ParsedProgram, exportName: string): unknown | null {
  if (exportName === "*") {
    return ast.body;
  }
  for (const stmt of ast.body) {
    if (stmt.type === "ExportDefaultDeclaration" && exportName === "default") {
      const decl = unwrapExpression(stmt.declaration);
      if (decl?.type === "Identifier" && typeof decl["name"] === "string") {
        return findLocalDeclaration(ast, decl["name"]);
      }
      return stmt.declaration;
    }
    if (stmt.type !== "ExportNamedDeclaration" || stmt.source) {
      continue;
    }
    if (stmt.declaration) {
      const decl = stmt.declaration;
      if (decl.type === "FunctionDeclaration" && decl.id?.name === exportName) {
        return decl;
      }
      if (decl.type === "VariableDeclaration") {
        for (const declarator of decl.declarations) {
          if (declarator.id.type === "Identifier" && declarator.id.name === exportName) {
            return declarator.init ?? null;
          }
        }
      }
    }
    for (const spec of stmt.specifiers) {
      if (
        spec.type === "ExportSpecifier" &&
        getAnyPropertyKey({ type: "Property", key: spec.exported }) === exportName
      ) {
        const localName = getAnyPropertyKey({ type: "Property", key: spec.local });
        if (localName !== null) {
          return findLocalDeclaration(ast, localName);
        }
      }
    }
  }
  return null;
}

function findLocalDeclaration(ast: ParsedProgram, localName: string): unknown | null {
  for (const stmt of ast.body) {
    if (stmt.type === "FunctionDeclaration" && stmt.id?.name === localName) {
      return stmt;
    }
    if (stmt.type === "VariableDeclaration") {
      for (const declarator of stmt.declarations) {
        if (declarator.id.type === "Identifier" && declarator.id.name === localName) {
          return declarator.init ?? null;
        }
      }
    }
  }
  return null;
}

const SLEEP_WALK_SKIP = new Set([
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

function strongerSleepKind(current: SleepKind, candidate: SleepKind): SleepKind {
  if (candidate === "playwright" || current === "playwright") {
    return "playwright";
  }
  if (candidate === "wallclock" || current === "wallclock") {
    return "wallclock";
  }
  return candidate ?? current;
}

function classifySubtreeSleep(
  ast: ParsedProgram,
  root: unknown,
  named: ReadonlyMap<string, ImportBinding>,
  namespaces: ReadonlyMap<string, string>,
  visitedLocals: Set<string>,
): SleepKind {
  const visit = (value: unknown, resolveNames: ReadonlySet<string>): SleepKind => {
    if (!value || typeof value !== "object") {
      return null;
    }
    if (Array.isArray(value)) {
      let best: SleepKind = null;
      for (const item of value) {
        best = strongerSleepKind(best, visit(item, resolveNames));
        if (best === "playwright") {
          return best;
        }
      }
      return best;
    }
    const rec = value as Record<string, unknown>;
    if (typeof rec["type"] !== "string") {
      return null;
    }
    const node = rec as EstreeNode;
    if (node.type === "NewExpression") {
      const callee = unwrapExpression(node["callee"]);
      const args = Array.isArray(node["arguments"]) ? node["arguments"] : [];
      const executor = unwrapExpression(args[0]);
      if (
        callee?.type === "Identifier" &&
        callee["name"] === "Promise" &&
        executor &&
        (executor.type === "ArrowFunctionExpression" || executor.type === "FunctionExpression") &&
        Array.isArray(executor["params"])
      ) {
        const firstParam = unwrapExpression(executor["params"][0]);
        if (firstParam?.type === "Identifier" && typeof firstParam["name"] === "string") {
          const nextResolveNames = new Set(resolveNames);
          nextResolveNames.add(firstParam["name"]);
          let best = visit(executor["body"], nextResolveNames);
          if (best === "playwright") {
            return best;
          }
          for (const extraArg of args.slice(1)) {
            best = strongerSleepKind(best, visit(extraArg, resolveNames));
            if (best === "playwright") {
              return best;
            }
          }
          return best;
        }
      }
    }
    let best: SleepKind = isCallbackStyleSetTimeout(node, named)
      ? isPromiseSleepWrapperCall(node, resolveNames)
        ? "timer"
        : null
      : classifyDirectSleepCall(node, named, namespaces);
    if (best === "playwright") {
      return best;
    }
    if (node.type === "CallExpression" || node.type === "OptionalCallExpression") {
      const callee = unwrapExpression(node["callee"]);
      if (callee?.type === "Identifier" && typeof callee["name"] === "string") {
        const localName = callee["name"];
        if (!named.has(localName) && !namespaces.has(localName) && !visitedLocals.has(localName)) {
          const localDecl = findLocalDeclaration(ast, localName);
          if (localDecl !== null) {
            visitedLocals.add(localName);
            best = strongerSleepKind(
              best,
              classifySubtreeSleep(ast, localDecl, named, namespaces, visitedLocals),
            );
            if (best === "playwright") {
              return best;
            }
          }
        }
      }
    }
    for (const [key, child] of Object.entries(rec)) {
      if (SLEEP_WALK_SKIP.has(key)) {
        continue;
      }
      best = strongerSleepKind(best, visit(child, resolveNames));
      if (best === "playwright") {
        return best;
      }
    }
    return best;
  };
  return visit(root, new Set());
}

/**
 * Classify the strongest sleep kind inside an exported helper (`playwright` > `wallclock` > `timer`).
 */
export function classifyExportedHelperSleep(ast: ParsedProgram, exportName: string): SleepKind {
  const named = new Map<string, ImportBinding>();
  const namespaces = new Map<string, string>();
  for (const stmt of ast.body) {
    collectImportDeclaration(stmt, named, namespaces);
  }
  const target = findExportedSubtree(ast, exportName);
  if (target === null) {
    return null;
  }
  const visitedLocals = new Set<string>();
  if (exportName !== "*" && exportName !== "default") {
    visitedLocals.add(exportName);
  }
  return classifySubtreeSleep(ast, target, named, namespaces, visitedLocals);
}

/**
 * Predicate for `traceExportedHelper` that detects fixed sleeps inside an exported helper.
 */
export function exportedHelperContainsSleep(ast: ParsedProgram, exportName: string): boolean {
  return classifyExportedHelperSleep(ast, exportName) !== null;
}
