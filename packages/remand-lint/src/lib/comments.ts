import type { RuleContext, RuleNode, SourceComment } from "./rule-utils.js";

const CONTRACT_PREFIX_RE = /^(?:WHY|INVARIANT|SAFETY|WARNING)\s*:/;
const WAIVER_RE = /\bWAIVER\([^)\s][^)]*\)\s*:/;
const SAFETY_RE = /\bSAFETY\s*:\s*\S+/;
const DIRECTIVE_RE =
  /^(?:@ts-(?:ignore|expect-error|nocheck|check)|eslint-(?:disable|enable)|oxlint-(?:disable|enable)|prettier-ignore|biome-ignore|v8\s+ignore|c8\s+ignore|istanbul\s+ignore|vite-ignore|webpackChunkName|\/?\s*<reference\b|@license\b|@preserve\b|@copyright\b|copyright\b|SPDX-License-Identifier\b)/i;

/**
 * Strip leading comment delimiters/whitespace from a raw ESTree comment value.
 */
export function normalizeCommentText(comment: SourceComment): string {
  if (comment.type === "Line") {
    return comment.value.trim();
  }
  return comment.value
    .split("\n")
    .map((line) => line.replace(/^\s*\*?\s?/, "").trim())
    .filter((line) => line.length > 0)
    .join(" ")
    .trim();
}

/**
 * Return true for JSDoc/TSDoc block comments (`/** ... *\/`).
 */
export function isJsDocComment(comment: SourceComment): boolean {
  return comment.type === "Block" && comment.value.startsWith("*");
}

/**
 * Return true when a comment starts with a supported contract prefix.
 */
export function isContractComment(comment: SourceComment): boolean {
  const text = normalizeCommentText(comment);
  return CONTRACT_PREFIX_RE.test(text) || WAIVER_RE.test(text);
}

/**
 * Return true for tool, compiler, license, or bundler directive comments.
 */
export function isDirectiveComment(comment: SourceComment): boolean {
  const text = normalizeCommentText(comment);
  return DIRECTIVE_RE.test(text);
}

/**
 * Return comments located on `node`'s start line or the immediately preceding line.
 */
export function getCommentsOnOrBeforeLine(context: RuleContext, node: RuleNode): SourceComment[] {
  const targetLine = node.loc?.start.line;
  const all = context.sourceCode?.getAllComments?.() ?? [];
  if (targetLine === undefined) {
    return [];
  }
  return all.filter((comment) => {
    const endLine = comment.loc?.end.line ?? comment.loc?.start.line;
    const startLine = comment.loc?.start.line;
    if (startLine === undefined || endLine === undefined) {
      return false;
    }
    return endLine === targetLine || endLine === targetLine - 1 || startLine === targetLine;
  });
}

/**
 * Return true when `node` carries a `SAFETY: <proof>` comment on the same or previous line.
 */
export function hasSafetyComment(context: RuleContext, node: RuleNode): boolean {
  return getCommentsOnOrBeforeLine(context, node).some((c) => SAFETY_RE.test(normalizeCommentText(c)));
}

/**
 * Return true when `node` carries a non-empty `WAIVER(reason):` comment on the same or previous line.
 */
export function hasWaiverComment(context: RuleContext, node: RuleNode): boolean {
  return getCommentsOnOrBeforeLine(context, node).some((c) => WAIVER_RE.test(normalizeCommentText(c)));
}
