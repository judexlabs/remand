import type { RuleContext, RuleNode, SourceComment } from './rule-utils.js';

const CONTRACT_PREFIX_RE = /^(?:WHY|INVARIANT|SAFETY|WARNING)\s*:\s*\S+/;
const SAFETY_PREFIX_RE = /^SAFETY\s*:\s*\S+/;
const WAIVER_PREFIX_RE = /^WAIVER\([^)]*\S[^)]*\)\s*:\s*\S+/;
const DIRECTIVE_RE =
  /^(?:@ts-(?:ignore|expect-error|nocheck|check)|@(?:vitest|jest)-environment\b|eslint-(?:disable|enable|env)|oxlint-(?:disable|enable)|oxfmt-ignore|prettier-ignore|biome-ignore|(?:v8|c8|istanbul)\s+ignore|[@#]__(?:PURE|NO_SIDE_EFFECTS)__\b|@vite-ignore\b|webpack(?:ChunkName|Ignore|Mode|Preload|Prefetch)\b|\/?\s*<reference\b|@license\b|@preserve\b|@copyright\b|copyright\b|SPDX-License-Identifier\b)/i;

/**
 * Strip leading comment delimiters/whitespace from a raw ESTree comment value.
 */
export function normalizeCommentText(comment: SourceComment): string {
  if (comment.type === 'Line' || comment.type === 'Shebang' || comment.type === 'Hashbang') {
    return comment.value.trim();
  }
  return comment.value
    .split('\n')
    .map((line) => line.replace(/^\s*\*?\s?/, '').trim())
    .filter((line) => line.length > 0)
    .join(' ')
    .trim();
}

/**
 * Return source lines from ESLint or Oxlint `sourceCode` without assuming optional helpers exist.
 */
export function getSourceLines(context: RuleContext): readonly string[] {
  const sc = context.sourceCode;
  if (!sc) {
    return [];
  }
  if (Array.isArray(sc.lines)) {
    return sc.lines;
  }
  if (typeof sc.getLines === 'function') {
    return sc.getLines();
  }
  const text = typeof sc.text === 'string' ? sc.text : (sc.getText?.() ?? '');
  return text.length > 0 ? text.split(/\r?\n/) : [];
}

/**
 * Return true for JSDoc/TSDoc block comments (`/** ... *\/`).
 */
export function isJsDocComment(comment: SourceComment): boolean {
  return comment.type === 'Block' && comment.value.startsWith('*');
}

/**
 * Return true for single-line `//` contract comments with non-empty justification text.
 */
export function isSingleLineContractComment(comment: SourceComment): boolean {
  if (comment.type !== 'Line') {
    return false;
  }
  const text = normalizeCommentText(comment);
  return CONTRACT_PREFIX_RE.test(text) || WAIVER_PREFIX_RE.test(text);
}

/**
 * Return true when a comment starts with a supported contract prefix.
 */
export function isContractComment(comment: SourceComment): boolean {
  return isSingleLineContractComment(comment);
}

/**
 * Return true for tool, compiler, bundler, license, or shebang directive comments.
 */
export function isDirectiveComment(comment: SourceComment): boolean {
  if (comment.type === 'Shebang' || comment.type === 'Hashbang') {
    return true;
  }
  const text = normalizeCommentText(comment);
  return DIRECTIVE_RE.test(text);
}

/**
 * Return true when the comment appears on a line with only leading whitespace before it.
 */
export function isStandaloneLineComment(comment: SourceComment, lines: readonly string[]): boolean {
  const start = comment.loc?.start;
  if (!start) {
    return false;
  }
  const lineText = lines[start.line - 1];
  if (lineText === undefined) {
    return false;
  }
  return lineText.slice(0, start.column).trim().length === 0;
}

/**
 * Return comments located on `node`'s start line or the immediately preceding standalone line.
 */
export function getCommentsOnOrBeforeLine(context: RuleContext, node: RuleNode): SourceComment[] {
  const targetLine = node.loc?.start.line;
  const all = context.sourceCode?.getAllComments?.() ?? [];
  if (targetLine === undefined) {
    return [];
  }
  const lines = getSourceLines(context);
  return all.filter((comment) => {
    const startLine = comment.loc?.start.line;
    const endLine = comment.loc?.end.line ?? startLine;
    if (startLine === undefined || endLine === undefined) {
      return false;
    }
    if (startLine === targetLine || endLine === targetLine) {
      return true;
    }
    return endLine === targetLine - 1 && isStandaloneLineComment(comment, lines);
  });
}

function isSafetyOrWaiverLineComment(comment: SourceComment): boolean {
  if (comment.type !== 'Line') {
    return false;
  }
  const text = normalizeCommentText(comment);
  return SAFETY_PREFIX_RE.test(text) || WAIVER_PREFIX_RE.test(text);
}

/**
 * Return true when `node` carries a non-empty `// SAFETY:` or `// WAIVER(reason):` justification
 * on the same line or the immediately preceding standalone comment line.
 */
export function hasSafetyOrWaiverJustification(context: RuleContext, node: RuleNode): boolean {
  return getCommentsOnOrBeforeLine(context, node).some(isSafetyOrWaiverLineComment);
}

/**
 * Return true when `node` carries a `// SAFETY: <proof>` comment on the same or previous standalone line.
 */
export function hasSafetyComment(context: RuleContext, node: RuleNode): boolean {
  return getCommentsOnOrBeforeLine(context, node).some(
    (c) => c.type === 'Line' && SAFETY_PREFIX_RE.test(normalizeCommentText(c)),
  );
}

/**
 * Return true when `node` carries a non-empty `// WAIVER(reason): <proof>` comment on the same or previous standalone line.
 */
export function hasWaiverComment(context: RuleContext, node: RuleNode): boolean {
  return getCommentsOnOrBeforeLine(context, node).some(
    (c) => c.type === 'Line' && WAIVER_PREFIX_RE.test(normalizeCommentText(c)),
  );
}
