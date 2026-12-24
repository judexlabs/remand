import { formatRuleMessage } from '../catalog.js';
import {
  getSourceLines,
  isDirectiveComment,
  isJsDocComment,
  isSingleLineContractComment,
} from '../lib/comments.js';
import type {
  RuleContext,
  RuleModule,
  RuleNode,
  RuleVisitor,
  SourceComment,
  SourceLocation,
} from '../lib/rule-utils.js';

const CLASS_MEMBER_TYPES = new Set([
  'MethodDefinition',
  'PropertyDefinition',
  'AccessorProperty',
  'TSAbstractMethodDefinition',
  'TSAbstractPropertyDefinition',
  'TSIndexSignature',
]);

const INTERFACE_MEMBER_TYPES = new Set([
  'TSPropertySignature',
  'TSMethodSignature',
  'TSCallSignatureDeclaration',
  'TSConstructSignatureDeclaration',
  'TSIndexSignature',
]);

function addNodeStartLine(node: unknown, target: Set<number>): void {
  if (typeof node !== 'object' || node === null) {
    return;
  }
  const rec = node as Record<string, unknown>;
  const loc = rec['loc'] as SourceLocation | undefined;
  if (loc?.start?.line !== undefined) {
    target.add(loc.start.line);
  }
  const decorators = rec['decorators'];
  if (Array.isArray(decorators) && decorators.length > 0) {
    const firstLoc = (decorators[0] as Record<string, unknown> | undefined)?.['loc'] as
      | SourceLocation
      | undefined;
    if (firstLoc?.start?.line !== undefined) {
      target.add(firstLoc.start.line);
    }
  }
}

function collectMemberLines(node: unknown, target: Set<number>): void {
  if (typeof node !== 'object' || node === null) {
    return;
  }
  const rec = node as Record<string, unknown>;
  const type = rec['type'];
  if (type === 'ClassDeclaration' || type === 'ClassExpression') {
    const body = rec['body'] as Record<string, unknown> | undefined;
    const members = body?.['body'];
    if (Array.isArray(members)) {
      for (const member of members) {
        const mType = (member as Record<string, unknown> | undefined)?.['type'];
        if (typeof mType === 'string' && CLASS_MEMBER_TYPES.has(mType)) {
          addNodeStartLine(member, target);
        }
      }
    }
    return;
  }
  if (type === 'TSInterfaceDeclaration') {
    const body = rec['body'] as Record<string, unknown> | undefined;
    const members = body?.['body'];
    if (Array.isArray(members)) {
      for (const member of members) {
        const mType = (member as Record<string, unknown> | undefined)?.['type'];
        if (typeof mType === 'string' && INTERFACE_MEMBER_TYPES.has(mType)) {
          addNodeStartLine(member, target);
        }
      }
    }
    return;
  }
  if (type === 'TSTypeAliasDeclaration') {
    const typeAnnotation = rec['typeAnnotation'] as Record<string, unknown> | undefined;
    if (typeAnnotation?.['type'] === 'TSTypeLiteral' && Array.isArray(typeAnnotation['members'])) {
      for (const member of typeAnnotation['members']) {
        const mType = (member as Record<string, unknown> | undefined)?.['type'];
        if (typeof mType === 'string' && INTERFACE_MEMBER_TYPES.has(mType)) {
          addNodeStartLine(member, target);
        }
      }
    }
    return;
  }
  if (type === 'TSEnumDeclaration') {
    const body = rec['body'] as Record<string, unknown> | undefined;
    const members = Array.isArray(rec['members'])
      ? rec['members']
      : Array.isArray(body?.['members'])
        ? body['members']
        : [];
    for (const member of members) {
      addNodeStartLine(member, target);
    }
  }
}

function collectExportedLocalNames(body: readonly unknown[]): Set<string> {
  const names = new Set<string>();
  for (const stmt of body) {
    if (typeof stmt !== 'object' || stmt === null) {
      continue;
    }
    const rec = stmt as Record<string, unknown>;
    const type = rec['type'];
    if (type === 'ExportDefaultDeclaration') {
      const decl = rec['declaration'] as Record<string, unknown> | undefined;
      if (decl?.['type'] === 'Identifier' && typeof decl['name'] === 'string') {
        names.add(decl['name']);
      }
      continue;
    }
    if (type === 'TSExportAssignment') {
      const expr = rec['expression'] as Record<string, unknown> | undefined;
      if (expr?.['type'] === 'Identifier' && typeof expr['name'] === 'string') {
        names.add(expr['name']);
      }
      continue;
    }
    if (type !== 'ExportNamedDeclaration' || rec['source'] != null) {
      continue;
    }
    const specifiers = rec['specifiers'];
    if (!Array.isArray(specifiers)) {
      continue;
    }
    for (const spec of specifiers) {
      const local = (spec as Record<string, unknown> | undefined)?.['local'] as
        | Record<string, unknown>
        | undefined;
      if (local?.['type'] === 'Identifier' && typeof local['name'] === 'string') {
        names.add(local['name']);
      }
    }
  }
  return names;
}

function collectPatternNames(pattern: unknown, out: Set<string>): void {
  if (typeof pattern !== 'object' || pattern === null) {
    return;
  }
  const rec = pattern as Record<string, unknown>;
  if (rec['type'] === 'Identifier' && typeof rec['name'] === 'string') {
    out.add(rec['name']);
  } else if (rec['type'] === 'ObjectPattern' && Array.isArray(rec['properties'])) {
    for (const prop of rec['properties']) {
      const p = prop as Record<string, unknown> | undefined;
      collectPatternNames(p?.['type'] === 'RestElement' ? p['argument'] : p?.['value'], out);
    }
  } else if (rec['type'] === 'ArrayPattern' && Array.isArray(rec['elements'])) {
    for (const el of rec['elements']) {
      const e = el as Record<string, unknown> | undefined;
      collectPatternNames(e?.['type'] === 'RestElement' ? e['argument'] : e, out);
    }
  } else if (rec['type'] === 'AssignmentPattern') {
    collectPatternNames(rec['left'], out);
  }
}

function collectExportedSymbolLines(program: RuleNode): Set<number> {
  const lines = new Set<number>();
  const body = Array.isArray(program['body']) ? program['body'] : [];
  const exportedLocalNames = collectExportedLocalNames(body);

  for (const stmt of body) {
    if (typeof stmt !== 'object' || stmt === null) {
      continue;
    }
    const rec = stmt as Record<string, unknown>;
    const type = rec['type'];
    if (type === 'ExportNamedDeclaration' || type === 'ExportDefaultDeclaration') {
      addNodeStartLine(rec, lines);
      addNodeStartLine(rec['declaration'], lines);
      collectMemberLines(rec['declaration'], lines);
      continue;
    }
    if (type === 'TSExportAssignment') {
      addNodeStartLine(rec, lines);
      continue;
    }
    if (type === 'VariableDeclaration' && Array.isArray(rec['declarations'])) {
      const declared = new Set<string>();
      for (const decl of rec['declarations']) {
        collectPatternNames((decl as Record<string, unknown> | undefined)?.['id'], declared);
      }
      if ([...declared].some((name) => exportedLocalNames.has(name))) {
        addNodeStartLine(rec, lines);
      }
      continue;
    }
    const id = rec['id'] as Record<string, unknown> | undefined;
    if (
      id?.['type'] === 'Identifier' &&
      typeof id['name'] === 'string' &&
      exportedLocalNames.has(id['name'])
    ) {
      addNodeStartLine(rec, lines);
      collectMemberLines(rec, lines);
    }
  }

  return lines;
}

function isAttachedToExportedSymbol(
  comment: SourceComment,
  lines: readonly string[],
  exportedLines: ReadonlySet<number>,
): boolean {
  const endLoc = comment.loc?.end;
  if (!endLoc) {
    return false;
  }
  const endLineText = lines[endLoc.line - 1] ?? '';
  if (endLineText.slice(endLoc.column).trim().length > 0 && exportedLines.has(endLoc.line)) {
    return true;
  }
  for (let lineNo = endLoc.line + 1; lineNo <= lines.length; lineNo += 1) {
    const trimmed = (lines[lineNo - 1] ?? '').trim();
    if (trimmed.length === 0) {
      continue;
    }
    return exportedLines.has(lineNo);
  }
  return false;
}

function fallbackLocation(): SourceLocation {
  return { start: { line: 1, column: 0 }, end: { line: 1, column: 0 } };
}

const rule: RuleModule = {
  meta: {
    type: 'suggestion',
    docs: {
      description:
        'Allow only exported-symbol TSDoc, directives, SPDX/shebang, and contract comments (`WHY:`, `INVARIANT:`, `SAFETY:`, `WARNING:`, `WAIVER(reason):`).',
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    return {
      Program(node: RuleNode) {
        const comments = context.sourceCode?.getAllComments?.() ?? [];
        if (comments.length === 0) {
          return;
        }
        const lines = getSourceLines(context);
        const exportedLines = collectExportedSymbolLines(node);
        for (const comment of comments) {
          if (isDirectiveComment(comment) || isSingleLineContractComment(comment)) {
            continue;
          }
          if (
            isJsDocComment(comment) &&
            isAttachedToExportedSymbol(comment, lines, exportedLines)
          ) {
            continue;
          }
          context.report({
            loc: comment.loc ?? fallbackLocation(),
            message: formatRuleMessage('contract-comments'),
          });
        }
      },
    };
  },
};

export default rule;
