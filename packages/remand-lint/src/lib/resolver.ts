import { existsSync, readFileSync, statSync } from "node:fs";
import { dirname, extname, resolve, sep } from "node:path";
import { parse, type ParserPlugin } from "@babel/parser";
import { ResolverFactory } from "oxc-resolver";

export type ParsedProgram = ReturnType<typeof parse>["program"];

interface CachedResolution {
  resolved: string;
  resolvedMtimeMs: number | null;
  tsconfigMtimes: Map<string, number>;
  nearestTsconfig: string | null;
  nearestTsconfigMtimeMs: number | null;
}

interface CachedAst {
  mtimeMs: number;
  size: number;
  ast: ParsedProgram;
}

const SOURCE_FILE_RE = /\.(?:[cm]?[jt]s|tsx|jsx)$/;

const resolver = new ResolverFactory({
  tsconfig: "auto",
  extensions: [".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".json"],
  extensionAlias: {
    ".js": [".ts", ".tsx", ".js", ".jsx"],
    ".jsx": [".tsx", ".jsx"],
    ".mjs": [".mts", ".mjs"],
    ".cjs": [".cts", ".cjs"],
  },
  conditionNames: ["import", "require", "default", "types"],
});

const resolutionCache = new Map<string, CachedResolution>();
const astCache = new Map<string, CachedAst>();
const trackedTsconfigMtimes = new Map<string, number>();

function getMtimeMs(filePath: string): number | null {
  try {
    return statSync(filePath).mtimeMs;
  } catch {
    return null;
  }
}

function findNearestTsconfig(startDir: string): { path: string; mtimeMs: number } | null {
  let current = startDir;
  while (true) {
    for (const candidate of ["tsconfig.json", "jsconfig.json"]) {
      const fullPath = resolve(current, candidate);
      const mtimeMs = getMtimeMs(fullPath);
      if (mtimeMs !== null) {
        return { path: fullPath, mtimeMs };
      }
    }
    const parent = dirname(current);
    if (parent === current) {
      return null;
    }
    current = parent;
  }
}

function hasAnyTrackedTsconfigChanged(): boolean {
  for (const [tsconfigPath, recordedMtime] of trackedTsconfigMtimes) {
    const currentMtime = getMtimeMs(tsconfigPath);
    if (currentMtime === null || currentMtime !== recordedMtime) {
      return true;
    }
  }
  return false;
}

function invalidateResolutionCaches(): void {
  resolver.clearCache();
  resolutionCache.clear();
  trackedTsconfigMtimes.clear();
}

function isResolutionEntryFresh(entry: CachedResolution, fromDir: string): boolean {
  const nearest = findNearestTsconfig(fromDir);
  if (
    (nearest?.path ?? null) !== entry.nearestTsconfig ||
    (nearest?.mtimeMs ?? null) !== entry.nearestTsconfigMtimeMs
  ) {
    return false;
  }
  for (const [tsconfigPath, recordedMtime] of entry.tsconfigMtimes) {
    if (getMtimeMs(tsconfigPath) !== recordedMtime) {
      return false;
    }
  }
  return getMtimeMs(entry.resolved) === entry.resolvedMtimeMs;
}

/**
 * Resolve relative imports and `tsconfig.json` `paths` aliases with mtime invalidation.
 */
export function resolveModulePath(fromFile: string, specifier: string): string | null {
  if (specifier.length === 0 || specifier.startsWith("node:")) {
    return null;
  }

  const absFrom = resolve(fromFile);
  const fromDir = dirname(absFrom);
  const cacheKey = `${fromDir}\0${specifier}`;

  if (hasAnyTrackedTsconfigChanged()) {
    invalidateResolutionCaches();
  }

  const cached = resolutionCache.get(cacheKey);
  if (cached && isResolutionEntryFresh(cached, fromDir)) {
    return cached.resolved;
  }

  if (cached) {
    invalidateResolutionCaches();
  }

  const result = resolver.resolveFileSync(absFrom, specifier);
  const resolved = typeof result.path === "string" && result.path.length > 0 ? result.path : null;
  if (resolved === null) {
    // WHY: oxc-resolver caches negative lookups internally; clear on miss so newly created files resolve.
    resolutionCache.delete(cacheKey);
    resolver.clearCache();
    return null;
  }

  const nearest = findNearestTsconfig(fromDir);
  const tsconfigResult = resolver.findTsconfigSync(absFrom);
  const tsconfigMtimes = new Map<string, number>();
  for (const tsPath of tsconfigResult?.tsconfigFilePaths ?? []) {
    const mtime = getMtimeMs(tsPath);
    if (mtime !== null) {
      tsconfigMtimes.set(tsPath, mtime);
      trackedTsconfigMtimes.set(tsPath, mtime);
    }
  }
  if (nearest) {
    trackedTsconfigMtimes.set(nearest.path, nearest.mtimeMs);
  }

  resolutionCache.set(cacheKey, {
    resolved,
    resolvedMtimeMs: getMtimeMs(resolved),
    tsconfigMtimes,
    nearestTsconfig: nearest?.path ?? null,
    nearestTsconfigMtimeMs: nearest?.mtimeMs ?? null,
  });

  return resolved;
}

function parserPluginsForFile(filePath: string): ParserPlugin[] {
  const ext = extname(filePath).toLowerCase();
  if (ext === ".tsx") {
    return ["typescript", "jsx", "decorators"];
  }
  if (ext === ".ts" || ext === ".mts" || ext === ".cts") {
    return ["typescript", "decorators"];
  }
  return ["jsx", "decorators"];
}

function parseFileCached(filePath: string): ParsedProgram | null {
  if (!existsSync(filePath)) {
    astCache.delete(filePath);
    return null;
  }
  let stat;
  try {
    stat = statSync(filePath);
  } catch {
    astCache.delete(filePath);
    return null;
  }
  const cached = astCache.get(filePath);
  if (cached && cached.mtimeMs === stat.mtimeMs && cached.size === stat.size) {
    return cached.ast;
  }
  try {
    const source = readFileSync(filePath, "utf8");
    const parsed = parse(source, {
      sourceType: "unambiguous",
      plugins: parserPluginsForFile(filePath),
    });
    astCache.set(filePath, {
      mtimeMs: stat.mtimeMs,
      size: stat.size,
      ast: parsed.program,
    });
    return parsed.program;
  } catch {
    astCache.delete(filePath);
    return null;
  }
}

interface ImportBinding {
  source: string;
  importedName: string;
}

function getExportKeyName(node: unknown): string | null {
  if (!node || typeof node !== "object") {
    return null;
  }
  const rec = node as Record<string, unknown>;
  if (rec["type"] === "Identifier" && typeof rec["name"] === "string") {
    return rec["name"];
  }
  if (rec["type"] === "StringLiteral" && typeof rec["value"] === "string") {
    return rec["value"];
  }
  return null;
}

interface CollectedImports {
  bindings: Map<string, ImportBinding>;
  namespaces: Map<string, string>;
}

const SKIPPED_AST_KEYS = new Set([
  "loc", "start", "end", "typeAnnotation", "typeParameters",
  "typeArguments", "superTypeParameters", "superTypeArguments", "returnType", "implements",
]);
const TS_EXPR_WRAPPERS = new Set([
  "TSAsExpression", "TSSatisfiesExpression", "TSNonNullExpression",
  "TSTypeAssertion", "TSInstantiationExpression",
]);
const NON_COMPUTED_KEY_NODES = new Set([
  "ObjectProperty", "Property", "ObjectMethod",
  "ClassProperty", "PropertyDefinition", "MethodDefinition", "ClassMethod",
]);

function collectImports(ast: ParsedProgram): CollectedImports {
  const bindings = new Map<string, ImportBinding>();
  const namespaces = new Map<string, string>();
  for (const stmt of ast.body) {
    if (stmt.type !== "ImportDeclaration" || stmt.importKind === "type") {
      continue;
    }
    const source = stmt.source.value;
    for (const spec of stmt.specifiers) {
      if (spec.type === "ImportSpecifier" && spec.importKind !== "type") {
        const importedName = getExportKeyName(spec.imported);
        if (importedName !== null) {
          bindings.set(spec.local.name, { source, importedName });
        }
      } else if (spec.type === "ImportDefaultSpecifier") {
        bindings.set(spec.local.name, { source, importedName: "default" });
      } else if (spec.type === "ImportNamespaceSpecifier") {
        namespaces.set(spec.local.name, source);
      }
    }
  }
  return { bindings, namespaces };
}

function collectReferencedAccesses(
  node: unknown,
  identifiers: Set<string>,
  namespaceMembers: Map<string, Set<string>>,
): void {
  if (!node || typeof node !== "object") {
    return;
  }
  if (Array.isArray(node)) {
    for (const item of node) {
      collectReferencedAccesses(item, identifiers, namespaceMembers);
    }
    return;
  }
  const rec = node as Record<string, unknown>;
  const type = rec["type"];
  if (typeof type !== "string") {
    return;
  }
  if (type === "Identifier" && typeof rec["name"] === "string") {
    identifiers.add(rec["name"]);
    return;
  }
  if (TS_EXPR_WRAPPERS.has(type)) {
    collectReferencedAccesses(rec["expression"], identifiers, namespaceMembers);
    return;
  }
  if (type.startsWith("TS")) {
    return;
  }
  if (type === "MemberExpression" || type === "OptionalMemberExpression") {
    const obj = rec["object"];
    const prop = rec["property"];
    const computed = Boolean(rec["computed"]);
    if (obj && typeof obj === "object" && (obj as Record<string, unknown>)["type"] === "Identifier") {
      const nsName = (obj as Record<string, unknown>)["name"];
      const propRec = prop && typeof prop === "object" ? (prop as Record<string, unknown>) : null;
      const memberName = !computed || propRec?.["type"] === "StringLiteral" ? getExportKeyName(prop) : null;
      if (typeof nsName === "string" && memberName !== null) {
        const members = namespaceMembers.get(nsName) ?? new Set<string>();
        members.add(memberName);
        namespaceMembers.set(nsName, members);
      }
    }
    collectReferencedAccesses(obj, identifiers, namespaceMembers);
    if (computed) collectReferencedAccesses(prop, identifiers, namespaceMembers);
    return;
  }
  const skipKey = NON_COMPUTED_KEY_NODES.has(type) && !rec["computed"];
  for (const [key, value] of Object.entries(rec)) {
    if (SKIPPED_AST_KEYS.has(key) || (skipKey && key === "key")) {
      continue;
    }
    collectReferencedAccesses(value, identifiers, namespaceMembers);
  }
}

function findExportedDeclaration(ast: ParsedProgram, exportName: string): unknown | null {
  for (const stmt of ast.body) {
    if (stmt.type === "ExportDefaultDeclaration" && exportName === "default") {
      return stmt.declaration;
    }
    if (stmt.type !== "ExportNamedDeclaration" || stmt.source || !stmt.declaration) {
      continue;
    }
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
  return null;
}

function collectNextTargets(ast: ParsedProgram, exportName: string): ImportBinding[] {
  const targets: ImportBinding[] = [];
  const { bindings, namespaces } = collectImports(ast);

  for (const stmt of ast.body) {
    if (stmt.type === "ExportAllDeclaration" && stmt.exportKind !== "type") {
      targets.push({ source: stmt.source.value, importedName: exportName });
      continue;
    }
    if (stmt.type !== "ExportNamedDeclaration" || stmt.exportKind === "type") {
      continue;
    }
    if (stmt.source) {
      for (const spec of stmt.specifiers) {
        if (spec.type === "ExportSpecifier" && spec.exportKind !== "type") {
          const exported = getExportKeyName(spec.exported);
          const local = exported === exportName ? getExportKeyName(spec.local) : null;
          if (local !== null) {
            targets.push({ source: stmt.source.value, importedName: local });
          }
        } else if (spec.type === "ExportNamespaceSpecifier") {
          if (getExportKeyName(spec.exported) === exportName) {
            targets.push({ source: stmt.source.value, importedName: "*" });
          }
        }
      }
      continue;
    }
    for (const spec of stmt.specifiers) {
      if (spec.type === "ExportSpecifier" && spec.exportKind !== "type") {
        const localName = getExportKeyName(spec.exported) === exportName ? getExportKeyName(spec.local) : null;
        if (localName !== null) {
          const binding = bindings.get(localName);
          if (binding) {
            targets.push(binding);
          } else {
            const nsSource = namespaces.get(localName);
            if (nsSource !== undefined) {
              targets.push({ source: nsSource, importedName: "*" });
            }
          }
        }
      }
    }
  }

  const decl = findExportedDeclaration(ast, exportName);
  if (decl !== null) {
    const referenced = new Set<string>();
    const namespaceMembers = new Map<string, Set<string>>();
    collectReferencedAccesses(decl, referenced, namespaceMembers);
    for (const name of referenced) {
      const binding = bindings.get(name);
      if (binding) {
        targets.push(binding);
      }
      const nsSource = namespaces.get(name);
      if (nsSource !== undefined) {
        const members = namespaceMembers.get(name);
        if (members && members.size > 0) {
          for (const member of members) {
            targets.push({ source: nsSource, importedName: member });
          }
        } else {
          targets.push({ source: nsSource, importedName: "*" });
        }
      }
    }
  }

  return targets;
}

/**
 * Trace an exported helper across re-exports and local imports with cycle protection
 * and an mtime-keyed AST cache.
 */
export function traceExportedHelper(
  fromFile: string,
  specifier: string,
  exportName: string,
  predicate: (ast: ParsedProgram, exportName: string) => boolean,
  maxDepth = 3,
): boolean {
  const visitedDepth = new Map<string, number>();

  const visit = (
    currentFromFile: string,
    currentSpecifier: string,
    currentExportName: string,
    depth: number,
  ): boolean => {
    if (depth > maxDepth) {
      return false;
    }
    const resolvedPath = resolveModulePath(currentFromFile, currentSpecifier);
    if (
      !resolvedPath ||
      resolvedPath.includes(`${sep}node_modules${sep}`) ||
      !SOURCE_FILE_RE.test(resolvedPath)
    ) {
      return false;
    }

    const visitKey = `${resolvedPath}\0${currentExportName}`;
    const prevDepth = visitedDepth.get(visitKey);
    if (prevDepth !== undefined && prevDepth <= depth) {
      return false;
    }
    visitedDepth.set(visitKey, depth);

    const ast = parseFileCached(resolvedPath);
    if (!ast) {
      return false;
    }
    if (predicate(ast, currentExportName)) {
      return true;
    }
    if (depth >= maxDepth) {
      return false;
    }

    for (const target of collectNextTargets(ast, currentExportName)) {
      if (visit(resolvedPath, target.source, target.importedName, depth + 1)) {
        return true;
      }
    }
    return false;
  };

  return visit(fromFile, specifier, exportName, 1);
}

/**
 * Clear cached module resolutions and parsed AST entries.
 */
export function clearResolverCache(): void {
  invalidateResolutionCaches();
  astCache.clear();
}
