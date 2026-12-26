import { createElement, type ReactNode } from 'react';

const UNSAFE_SCHEME_PATTERN = /^[a-zA-Z][a-zA-Z0-9+.-]*:/;
const SCRIPT_OR_STYLE_BLOCK =
  /<(script|style)\b[^>]*>[\s\S]*?<\/\1\s*>|<(script|style)\b[\s\S]*$/gi;
const MARK_SEGMENT_PATTERN = /(<mark(?:\s[^>]*)?>[\s\S]*?<\/mark\s*>)/gi;
const MARK_WRAPPER_PATTERN = /^<mark(?:\s[^>]*)?>([\s\S]*?)<\/mark\s*>$/i;
const HTML_TAG_PATTERN = /<\/?[a-zA-Z!][^>]*>/g;

function stripControlChars(value: string): string {
  let result = '';
  for (let index = 0; index < value.length; index += 1) {
    const code = value.charCodeAt(index);
    if (code > 0x1f && code !== 0x7f) {
      result += value[index] ?? '';
    }
  }
  return result;
}

function stripControlCharsAndSpace(value: string): string {
  let result = '';
  for (let index = 0; index < value.length; index += 1) {
    const code = value.charCodeAt(index);
    if (code > 0x20 && code !== 0x7f) {
      result += value[index] ?? '';
    }
  }
  return result;
}

function decodeBasicEntities(value: string): string {
  return value
    .replaceAll('&lt;', '<')
    .replaceAll('&gt;', '>')
    .replaceAll('&quot;', '"')
    .replaceAll('&#39;', "'")
    .replaceAll('&#x27;', "'")
    .replaceAll('&amp;', '&');
}

function stripUnsafeMarkup(value: string): string {
  const withoutDangerousBlocks = value.replace(SCRIPT_OR_STYLE_BLOCK, '');
  const withoutTags = withoutDangerousBlocks.replace(HTML_TAG_PATTERN, '');
  return decodeBasicEntities(withoutTags);
}

export function normalizeSafeDocsUrl(rawUrl: string): string {
  const sanitized = stripControlChars(rawUrl).trim();
  if (sanitized.length === 0) {
    return '/';
  }

  // WHY: Remove whitespace and ASCII control characters before scheme detection to block obfuscated javascript:/data: URLs.
  const compact = stripControlCharsAndSpace(sanitized);
  if (UNSAFE_SCHEME_PATTERN.test(compact)) {
    return '/';
  }

  const hashIndex = sanitized.indexOf('#');
  const hash = hashIndex >= 0 ? sanitized.slice(hashIndex) : '';
  const pathWithQuery = hashIndex >= 0 ? sanitized.slice(0, hashIndex) : sanitized;

  const queryIndex = pathWithQuery.indexOf('?');
  const query = queryIndex >= 0 ? pathWithQuery.slice(queryIndex) : '';
  const rawPath = queryIndex >= 0 ? pathWithQuery.slice(0, queryIndex) : pathWithQuery;

  const strippedLeading = rawPath.replace(/^[\\/]+/, '');
  const withLeadingSlash = `/${strippedLeading}`;
  const withoutHtml = withLeadingSlash.replace(/\/index\.html$/i, '').replace(/\.html$/i, '');
  const trimmedPath = withoutHtml.replace(/\/+$/, '');
  const normalizedPath = trimmedPath === '' ? '/' : trimmedPath;

  return `${normalizedPath}${query}${hash}`;
}

export function renderSafeMarkedExcerpt(rawHtml: string): ReactNode[] {
  const withoutDangerousBlocks = rawHtml.replace(SCRIPT_OR_STYLE_BLOCK, '');
  const segments = withoutDangerousBlocks.split(MARK_SEGMENT_PATTERN);
  const nodes: ReactNode[] = [];
  let cursor = 0;

  for (const segment of segments) {
    if (segment.length === 0) {
      continue;
    }

    const markMatch = MARK_WRAPPER_PATTERN.exec(segment);
    if (markMatch !== null) {
      const text = stripUnsafeMarkup(markMatch[1] ?? '');
      if (text.length > 0) {
        nodes.push(
          createElement(
            'mark',
            {
              key: `m-${cursor}`,
              className: 'rounded bg-muted px-0.5 font-medium text-foreground',
            },
            text,
          ),
        );
      }
    } else {
      const text = stripUnsafeMarkup(segment);
      if (text.length > 0) {
        nodes.push(createElement('span', { key: `t-${cursor}` }, text));
      }
    }

    cursor += 1;
  }

  return nodes;
}
