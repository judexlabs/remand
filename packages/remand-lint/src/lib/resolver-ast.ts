import type { ParsedProgram } from "./resolver.js";

export interface ImportBinding {
  source: string;
  importedName: string;
}

interface CollectedImports {
  bindings: Map<string, ImportBinding>;
  namespaces: Map<string, string>;
}

const SKIPPED_AST_KEYS = new Set([
  "loc",
  "start",
  "end",
  "typeAnnotation",
  "typeParameters",
  "typeArguments",
  "superTypeParameters",
  "superTypeArguments",
  "returnType",
  "implements",
]);
const TS_EXPR_WRAPPERS = new Set([
  "TSAsExpression",
  "TSSatisfiesExpression",
  "TSNonNullExpression",
  "TSTypeAssertion",
  "TSInstantiationExpression",
]);
const NON_COMPUTED_KEY_NODES = new Set([
  "ObjectProperty",
  "Property",
  "ObjectMethod",
  "ClassProperty",
  "PropertyDefinition",
  "MethodDefinition",
  "ClassMethod",
]);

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
    if (
      obj &&
      typeof obj === "object" &&
      (obj as Record<string, unknown>)["type"] === "Identifier"
    ) {
      const nsName = (obj as Record<string, unknown>)["name"];
      const propRec = prop && typeof prop === "object" ? (prop as Record<string, unknown>) : null;
      const memberName =
        !computed || propRec?.["type"] === "StringLiteral" ? getExportKeyName(prop) : null;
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

/**
 * Collect downstream import bindings referenced by an exported symbol or re-export.
 */
export function collectNextTargets(ast: ParsedProgram, exportName: string): ImportBinding[] {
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
        const localName =
          getExportKeyName(spec.exported) === exportName ? getExportKeyName(spec.local) : null;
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
