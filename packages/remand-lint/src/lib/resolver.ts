import { existsSync, readFileSync, statSync } from "node:fs";
import { dirname, extname, resolve, sep } from "node:path";
import { parse, type ParserPlugin } from "@babel/parser";
import { ResolverFactory } from "oxc-resolver";
import { collectNextTargets } from "./resolver-ast.js";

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
  } catch (error: unknown) {
    const code = (error as { code?: unknown } | null)?.code;
    if (code === "ENOENT" || code === "ENOTDIR") {
      return null;
    }
    throw error;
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
