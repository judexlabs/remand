import {
  getMemberChain,
  getPropertyKey,
  getStaticStringValue,
  unwrapExpression,
  type EstreeNode,
} from "./ast.js";

export interface SourceLocation {
  start: { line: number; column: number };
  end: { line: number; column: number };
}

export interface RuleNode extends EstreeNode {
  loc?: SourceLocation;
  range?: [number, number];
}

export interface SourceComment {
  type: "Line" | "Block" | "Shebang" | "Hashbang";
  value: string;
  loc?: SourceLocation;
  range?: [number, number];
}

export interface RuleSourceCode {
  ast?: unknown;
  text?: string;
  lines?: readonly string[];
  getAllComments?: () => SourceComment[];
  getLines?: () => readonly string[];
  getText?: (node?: unknown) => string;
  getCommentsBefore?: (node: unknown) => SourceComment[];
}

export type ReportDescriptor =
  | { node: unknown; message: string }
  | { loc: SourceLocation; message: string };

export interface RuleContext {
  filename?: string;
  physicalFilename?: string;
  options?: readonly unknown[];
  sourceCode?: RuleSourceCode;
  report: (descriptor: ReportDescriptor) => void;
}

export type RuleVisitor = Record<string, (node: RuleNode) => void>;

export type JsonSchemaTypeName =
  | "string"
  | "number"
  | "integer"
  | "boolean"
  | "object"
  | "array"
  | "null";

export interface RuleSchemaObject {
  type?: JsonSchemaTypeName | JsonSchemaTypeName[] | undefined;
  properties?: Record<string, RuleSchemaObject> | undefined;
  items?: RuleSchemaObject | RuleSchemaObject[] | undefined;
  additionalProperties?: boolean | RuleSchemaObject | undefined;
  enum?: Array<string | number | boolean | null> | undefined;
  required?: string[] | undefined;
  minimum?: number | undefined;
  maximum?: number | undefined;
}

export interface RuleModule {
  meta: {
    type: "problem" | "suggestion";
    docs?: { description?: string | undefined } | undefined;
    schema?: false | RuleSchemaObject | RuleSchemaObject[] | undefined;
  };
  create: (context: RuleContext) => RuleVisitor;
}

const SINGLE_TEST_ROOTS = new Set(["test", "it", "bench"]);
const SUITE_ROOTS = new Set(["describe", "suite"]);
const SETUP_HOOKS = new Set(["beforeAll", "beforeEach"]);
const TEARDOWN_HOOKS = new Set(["afterAll", "afterEach"]);
const TEST_MODIFIERS = new Set([
  "only",
  "skip",
  "todo",
  "each",
  "concurrent",
  "sequential",
  "fails",
  "fixme",
  "slow",
]);

const SKIP_WALK_KEYS = new Set([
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

const FUNCTION_TYPES = new Set([
  "FunctionDeclaration",
  "FunctionExpression",
  "ArrowFunctionExpression",
]);

/**
 * Return the active filename from an ESLint or Oxlint rule context.
 */
export function getRuleFilename(context: RuleContext): string {
  return context.filename ?? context.physicalFilename ?? "";
}

/**
 * Return true when a node is any JS/TS function node.
 */
export function isFunctionNode(node: unknown): node is RuleNode {
  return (
    typeof node === "object" &&
    node !== null &&
    FUNCTION_TYPES.has((node as { type?: string }).type ?? "")
  );
}

/**
 * Extract a finite numeric literal (including unary `+`/`-`) from an expression.
 */
export function getStaticNumberValue(node: unknown): number | null {
  const target = unwrapExpression(node);
  if (!target) {
    return null;
  }
  if (
    (target.type === "Literal" || target.type === "NumericLiteral") &&
    typeof target["value"] === "number"
  ) {
    return Number.isFinite(target["value"]) ? target["value"] : null;
  }
  if (
    target.type === "UnaryExpression" &&
    (target["operator"] === "-" || target["operator"] === "+")
  ) {
    const inner = getStaticNumberValue(target["argument"]);
    if (inner === null) {
      return null;
    }
    return target["operator"] === "-" ? -inner : inner;
  }
  return null;
}

/**
 * Extract a string value from either ESTree `Literal`, Babel `StringLiteral`, or static template literal.
 */
export function getAnyStaticString(node: unknown): string | null {
  const direct = getStaticStringValue(node);
  if (direct !== null) {
    return direct;
  }
  const target = unwrapExpression(node);
  if (target?.type === "StringLiteral" && typeof target["value"] === "string") {
    return target["value"];
  }
  return null;
}

/**
 * Return true for `test(...)`, `it(...)`, `bench(...)`, `Bun.test(...)`, or `Deno.test(...)` calls.
 */
export function isSingleTestCall(node: EstreeNode): boolean {
  if (node.type !== "CallExpression") {
    return false;
  }
  const chain = getMemberChain(node["callee"]);
  if (!chain || chain.length === 0) {
    return false;
  }
  const first = chain[0];
  const second = chain[1];
  if (first !== undefined && SINGLE_TEST_ROOTS.has(first)) {
    return chain.length === 1 || (second !== undefined && TEST_MODIFIERS.has(second));
  }
  return (first === "Bun" || first === "Deno") && second === "test";
}

/**
 * Return true for `describe(...)` or `suite(...)` calls.
 */
export function isSuiteCall(node: EstreeNode): boolean {
  if (node.type !== "CallExpression") {
    return false;
  }
  const chain = getMemberChain(node["callee"]);
  if (!chain || chain.length === 0) {
    return false;
  }
  const first = chain[0];
  const second = chain[1];
  return (
    first !== undefined &&
    SUITE_ROOTS.has(first) &&
    (chain.length === 1 || (second !== undefined && TEST_MODIFIERS.has(second)))
  );
}

/**
 * Classify a lifecycle hook call into `"setupHook"` (`beforeAll`/`beforeEach`) or `"teardownHook"`.
 */
export function getHookKind(node: EstreeNode): "setupHook" | "teardownHook" | null {
  if (node.type !== "CallExpression") {
    return null;
  }
  const chain = getMemberChain(node["callee"]);
  const name = chain?.length === 1 ? chain[0] : undefined;
  if (name === undefined) {
    return null;
  }
  if (SETUP_HOOKS.has(name)) {
    return "setupHook";
  }
  if (TEARDOWN_HOOKS.has(name)) {
    return "teardownHook";
  }
  return null;
}

/**
 * Return the callback function argument node of a test, suite, or hook call, if present.
 */
export function getCallbackArg(node: EstreeNode): RuleNode | null {
  const args = node["arguments"];
  if (!Array.isArray(args)) {
    return null;
  }
  for (const arg of args) {
    const unwrapped = unwrapExpression(arg);
    if (unwrapped && isFunctionNode(unwrapped)) {
      return unwrapped;
    }
  }
  return null;
}

/**
 * Recursively walk an AST subtree and return true when `predicate` matches any node.
 */
export function subtreeContains(
  root: unknown,
  predicate: (node: EstreeNode) => boolean,
  stopAtNestedFn = false,
): boolean {
  const visit = (value: unknown, isRoot: boolean): boolean => {
    if (!value || typeof value !== "object") {
      return false;
    }
    if (Array.isArray(value)) {
      return value.some((item) => visit(item, false));
    }
    const rec = value as Record<string, unknown>;
    if (typeof rec["type"] !== "string") {
      return false;
    }
    const node = rec as EstreeNode;
    if (!isRoot && stopAtNestedFn && FUNCTION_TYPES.has(node.type)) {
      return false;
    }
    if (predicate(node)) {
      return true;
    }
    for (const [key, child] of Object.entries(rec)) {
      if (SKIP_WALK_KEYS.has(key)) {
        continue;
      }
      if (visit(child, false)) {
        return true;
      }
    }
    return false;
  };
  return visit(root, true);
}

/**
 * Extract the root identifier name of a member chain (e.g., `a.b.c` -> `"a"`).
 */
export function getRootIdentifierName(node: unknown): string | null {
  let current = unwrapExpression(node);
  while (
    current &&
    (current.type === "MemberExpression" || current.type === "OptionalMemberExpression")
  ) {
    current = unwrapExpression(current["object"]);
  }
  if (current?.type === "Identifier" && typeof current["name"] === "string") {
    return current["name"];
  }
  return null;
}

/**
 * Record value-import bindings from an `ImportDeclaration` node.
 */
export interface ImportBinding {
  source: string;
  importedName: string;
}

export function collectImportDeclaration(
  node: unknown,
  named: Map<string, ImportBinding>,
  namespaces: Map<string, string>,
): void {
  if (!node || typeof node !== "object") {
    return;
  }
  const rec = node as EstreeNode;
  if (rec.type !== "ImportDeclaration" || rec["importKind"] === "type") {
    return;
  }
  const sourceNode = rec["source"];
  const source = getAnyStaticString(sourceNode);
  const specifiers = rec["specifiers"];
  if (source === null || !Array.isArray(specifiers)) {
    return;
  }
  for (const spec of specifiers) {
    if (!spec || typeof spec !== "object") {
      continue;
    }
    const s = spec as Record<string, unknown>;
    const local = s["local"] as Record<string, unknown> | undefined;
    const localName = typeof local?.["name"] === "string" ? local["name"] : null;
    if (localName === null) {
      continue;
    }
    if (s["type"] === "ImportSpecifier" && s["importKind"] !== "type") {
      const importedName = getPropertyKey(s["imported"]);
      if (importedName !== null) {
        named.set(localName, { source, importedName });
      }
    } else if (s["type"] === "ImportDefaultSpecifier") {
      named.set(localName, { source, importedName: "default" });
    } else if (s["type"] === "ImportNamespaceSpecifier") {
      namespaces.set(localName, source);
    }
  }
}

/**
 * Find the static key of a property node across both ESTree (`Property`) and Babel (`ObjectProperty`).
 */
export function getAnyPropertyKey(node: unknown): string | null {
  if (!node || typeof node !== "object") {
    return null;
  }
  const rec = node as Record<string, unknown>;
  if (rec["type"] === "Property" || rec["type"] === "ObjectProperty") {
    if (rec["computed"]) {
      return getAnyStaticString(rec["key"]);
    }
    const key = rec["key"] as Record<string, unknown> | undefined;
    if (key?.["type"] === "Identifier" && typeof key["name"] === "string") {
      return key["name"];
    }
    return getAnyStaticString(key);
  }
  return getPropertyKey(node);
}

/**
 * Return the object property node matching `key` across ESTree and Babel ASTs.
 */
export function findObjectProperty(node: unknown, key: string): EstreeNode | null {
  const target = unwrapExpression(node);
  if (!target || target.type !== "ObjectExpression" || !Array.isArray(target["properties"])) {
    return null;
  }
  for (const prop of target["properties"]) {
    if (prop && typeof prop === "object" && getAnyPropertyKey(prop) === key) {
      return prop as EstreeNode;
    }
  }
  return null;
}
