import {
  renderRuleIndexMarkdown,
  resolveProductVersion,
  resolveUpstreamCount,
} from '../../src/lib/upstream-markdown.ts';

interface FencedBlock {
  readonly openingIndent: string;
  readonly lines: readonly string[];
}

interface ContainerFrame {
  readonly depth: number;
  readonly kind: string;
  readonly title: string;
  readonly lines: string[];
}

const FENCE_TOKEN_PREFIX = '\u0000JUDEX_FENCE_';
const FENCE_TOKEN_SUFFIX = '\u0000';
const DEFAULT_CONTAINER_LABELS: Readonly<Record<string, string>> = {
  info: 'Note',
  note: 'Note',
  tip: 'Tip',
  caution: 'Warning',
  warning: 'Warning',
  danger: 'Danger',
  details: 'Details',
};

function unquoteYamlValue(raw: string): string {
  const trimmed = raw.trim();
  if (trimmed.startsWith('"') && trimmed.endsWith('"')) {
    return trimmed.slice(1, -1).replace(/\\(["\\])/g, '$1');
  }
  if (trimmed.startsWith("'") && trimmed.endsWith("'")) {
    return trimmed.slice(1, -1).replaceAll("''", "'");
  }
  return trimmed;
}

export function parseFrontmatter(
  source: string,
  filePath: string,
): { title: string; description: string; body: string } {
  const normalized = source.replaceAll('\r\n', '\n');
  const match = normalized.match(/^---\n([\s\S]*?)\n---\n?([\s\S]*)$/);
  if (match === null) {
    throw new Error(`Missing YAML frontmatter in ${filePath}.`);
  }

  const header = match[1] ?? '';
  const body = match[2] ?? '';
  const titleMatch = header.match(/^title:\s*(.+)$/m);
  const descMatch = header.match(/^description:\s*(.+)$/m);
  const title = titleMatch?.[1] ? unquoteYamlValue(titleMatch[1]) : '';
  const description = descMatch?.[1] ? unquoteYamlValue(descMatch[1]) : '';
  if (title === '' || description === '') {
    throw new Error(`Frontmatter in ${filePath} must define both title and description.`);
  }

  return { title, description, body };
}

function extractFencedBlocks(input: string): { text: string; blocks: FencedBlock[] } {
  const outLines: string[] = [];
  const blocks: FencedBlock[] = [];
  let active: { char: '`' | '~'; len: number; openingIndent: string; lines: string[] } | null =
    null;

  const flushActive = (): void => {
    if (active === null) return;
    const idx = blocks.length;
    blocks.push({ openingIndent: active.openingIndent, lines: active.lines });
    outLines.push(`${active.openingIndent}${FENCE_TOKEN_PREFIX}${idx}${FENCE_TOKEN_SUFFIX}`);
    active = null;
  };

  for (const line of input.split('\n')) {
    if (active === null) {
      const openMatch = line.match(/^([ \t]*)(`{3,}|~{3,})(.*)$/);
      if (openMatch !== null) {
        const openingIndent = openMatch[1] ?? '';
        const marker = openMatch[2] ?? '';
        const info = openMatch[3] ?? '';
        const char = marker[0] as '`' | '~';
        if (!(char === '`' && info.includes('`'))) {
          active = { char, len: marker.length, openingIndent, lines: [line] };
          continue;
        }
      }
      outLines.push(line);
      continue;
    }

    active.lines.push(line);
    if (new RegExp(`^[ \\t]*${active.char}{${active.len},}[ \\t]*$`).test(line)) {
      flushActive();
    }
  }

  flushActive();
  return { text: outLines.join('\n'), blocks };
}

function stripLeadingIndent(line: string, count: number): string {
  if (count <= 0 || line === '') return line;
  let removed = 0;
  while (removed < count && (line[removed] === ' ' || line[removed] === '\t')) {
    removed += 1;
  }
  return line.slice(removed);
}

function restoreFencedBlocks(input: string, blocks: readonly FencedBlock[]): string {
  const tokenPattern = new RegExp(`${FENCE_TOKEN_PREFIX}(\\d+)${FENCE_TOKEN_SUFFIX}`);

  return input
    .split('\n')
    .flatMap((line) => {
      const match = line.match(tokenPattern);
      if (match === null || match.index === undefined) return [line];

      const block = blocks[Number(match[1])];
      if (block === undefined) return [line];

      const prefix = line.slice(0, match.index);
      const quoteMatch = prefix.match(/^((?:[ \t]*>[ \t]?)+)/);
      const blockquotePrefix = quoteMatch?.[1] ?? '';
      const remainingIndent = prefix.slice(blockquotePrefix.length);
      const removedIndent = Math.max(0, block.openingIndent.length - remainingIndent.length);

      return block.lines.map((rawLine) => {
        const adjusted = stripLeadingIndent(rawLine, removedIndent);
        if (blockquotePrefix === '') return adjusted;
        return adjusted === '' ? blockquotePrefix.trimEnd() : `${blockquotePrefix}${adjusted}`;
      });
    })
    .join('\n');
}

function dedentBlock(raw: string): string {
  const lines = raw.split('\n');
  while (lines.length > 0 && (lines[0]?.trim() ?? '') === '') lines.shift();
  while (lines.length > 0 && (lines[lines.length - 1]?.trim() ?? '') === '') lines.pop();

  const indents = lines
    .filter((line) => line.trim() !== '')
    .map((line) => line.match(/^[ \t]*/)?.[0].length ?? 0);
  const minIndent = indents.length > 0 ? Math.min(...indents) : 0;

  return lines.map((line) => (line.trim() === '' ? '' : line.slice(minIndent))).join('\n');
}

function formatBlockquote(title: string, inner: string): string {
  const body = dedentBlock(inner);
  const lines = body === '' ? [] : body.split('\n');

  if (title === '') {
    return lines.map((line) => (line === '' ? '>' : `> ${line}`)).join('\n');
  }
  if (lines.length === 0) {
    return `> **${title}**`;
  }

  const firstLine = lines[0] ?? '';
  const startsWithBlock =
    /^(?:[-*+]\s|\d+\.\s|>|#)/.test(firstLine) ||
    firstLine.trimStart().startsWith(FENCE_TOKEN_PREFIX);

  if (lines.length === 1 && !startsWithBlock) {
    return `> **${title}:** ${firstLine}`;
  }
  if (startsWithBlock) {
    return [`> **${title}:**`, ...lines.map((line) => (line === '' ? '>' : `> ${line}`))].join(
      '\n',
    );
  }
  return [
    `> **${title}:** ${firstLine}`,
    ...lines.slice(1).map((line) => (line === '' ? '>' : `> ${line}`)),
  ].join('\n');
}

function renderContainerFrame(frame: ContainerFrame): string[] {
  const inner = frame.lines.join('\n');
  if (frame.kind === 'code-group') {
    return dedentBlock(inner).split('\n');
  }
  const heading = frame.title || (DEFAULT_CONTAINER_LABELS[frame.kind] ?? '');
  return formatBlockquote(heading, inner).split('\n');
}

function lowerContainers(input: string): string {
  const stack: ContainerFrame[] = [];
  const out: string[] = [];

  const pushLines = (lines: readonly string[]): void => {
    const parent = stack.at(-1);
    if (parent !== undefined) {
      parent.lines.push(...lines);
    } else {
      out.push(...lines);
    }
  };

  for (const line of input.split('\n')) {
    const openMatch = line.match(/^[ \t]*(:{3,})[ \t]*([a-zA-Z][\w-]*)(?:[ \t]+(.*?))?[ \t]*$/);
    if (openMatch !== null) {
      const depth = (openMatch[1] ?? '').length;
      const kind = (openMatch[2] ?? '').toLowerCase();
      const title = (openMatch[3] ?? '').trim();
      stack.push({ depth, kind, title, lines: [] });
      continue;
    }

    const closeMatch = line.match(/^[ \t]*(:{3,})[ \t]*$/);
    if (closeMatch !== null && stack.length > 0) {
      const closeDepth = (closeMatch[1] ?? '').length;
      const top = stack.at(-1);
      if (top !== undefined && closeDepth >= top.depth) {
        stack.pop();
        pushLines(renderContainerFrame(top));
        continue;
      }
    }

    pushLines([line]);
  }

  while (stack.length > 0) {
    const frame = stack.pop();
    if (frame !== undefined) {
      pushLines(renderContainerFrame(frame));
    }
  }

  return out.join('\n');
}

function extractAttr(attrs: string, name: string): string {
  return (
    attrs.match(new RegExp(`\\b${name}="([^"]*)"`))?.[1] ??
    attrs.match(new RegExp(`\\b${name}='([^']*)'`))?.[1] ??
    ''
  );
}

function parseTabLabels(attrs: string): Map<string, string> {
  const map = new Map<string, string>();
  const rawBound =
    attrs.match(/:items="([^"]*)"/)?.[1] ??
    attrs.match(/:items='([^']*)'/)?.[1] ??
    attrs.match(/\bitems\s*=\s*\{\s*(\[[\s\S]*?\])\s*\}/)?.[1] ??
    '';

  for (const obj of rawBound.matchAll(/\{([^{}]+)\}/g)) {
    const body = obj[1] ?? '';
    const value = body.match(/["']?value["']?\s*:\s*(['"])((?:\\.|(?!\1).)*)\1/)?.[2];
    const label = body
      .match(/["']?label["']?\s*:\s*(['"])((?:\\.|(?!\1).)*)\1/)?.[2]
      ?.replaceAll(/\\(['"])/g, '$1');
    if (value && label) {
      map.set(value, label);
    }
  }

  return map;
}

function findTagEnd(source: string, openStart: number): number {
  let braceDepth = 0;
  let quote: '"' | "'" | '`' | null = null;

  for (let i = openStart; i < source.length; i += 1) {
    const ch = source[i];
    if (quote !== null) {
      if (ch === '\\') {
        i += 1;
      } else if (ch === quote) {
        quote = null;
      }
      continue;
    }
    if (ch === '"' || ch === "'" || ch === '`') {
      quote = ch;
    } else if (ch === '{') {
      braceDepth += 1;
    } else if (ch === '}') {
      braceDepth = Math.max(0, braceDepth - 1);
    } else if (ch === '>' && braceDepth === 0) {
      return i;
    }
  }

  return -1;
}

function transformBalancedTag(
  input: string,
  tagName: string,
  render: (attrs: string, body: string) => string,
): string {
  const openPattern = new RegExp(`[ \\t]*<${tagName}(?=[\\s>/])`, 'g');
  const closePattern = new RegExp(`[ \\t]*<\\/${tagName}>[ \\t]*`);
  let result = input;
  let match = openPattern.exec(result);

  while (match !== null) {
    const start = match.index;
    const openEnd = findTagEnd(result, start);
    if (openEnd === -1) break;

    const attrs = result.slice(start, openEnd).replace(new RegExp(`^\\s*<${tagName}`), '');
    const closeMatch = result.slice(openEnd + 1).match(closePattern);
    if (closeMatch === null || closeMatch.index === undefined) break;

    const rawBody = dedentBlock(result.slice(openEnd + 1, openEnd + 1 + closeMatch.index));
    const replacement = render(attrs, rawBody);
    const endOffset = openEnd + 1 + closeMatch.index + closeMatch[0].length;

    result = `${result.slice(0, start)}${replacement}${result.slice(endOffset)}`;
    openPattern.lastIndex = start + replacement.length;
    match = openPattern.exec(result);
  }

  return result;
}

function expandTag(input: string, tagName: string, render: (attrs: string) => string): string {
  const pattern = new RegExp(`<${tagName}\\b([^>]*?)\\s*(?:\\/>|>\\s*<\\/${tagName}>)`, 'g');
  return input.replace(pattern, (_match, attrs: string) => render(attrs));
}

function parseArtifact(raw: string): 'cli' | 'lint' | undefined {
  if (raw === '') return undefined;
  if (raw === 'cli' || raw === 'lint') return raw;
  throw new Error(`Invalid ProductVersion artifact="${raw}".`);
}

function parseUpstreamMetric(
  raw: string,
): 'rules' | 'mcpTools' | 'remandBuiltInRules' | 'remandLintRules' {
  if (
    raw === 'rules' ||
    raw === 'mcpTools' ||
    raw === 'remandBuiltInRules' ||
    raw === 'remandLintRules'
  ) {
    return raw;
  }
  throw new Error(`Invalid UpstreamCount metric="${raw}".`);
}

function parseLocale(raw: string): 'en' | 'zh-cn' {
  if (raw === '' || raw === 'en') return 'en';
  if (raw === 'zh-cn') return 'zh-cn';
  throw new Error(`Invalid RuleIndexTable locale="${raw}".`);
}

function lowerCard(attrs: string, inner: string): string {
  const title = extractAttr(attrs, 'title');
  const href = extractAttr(attrs, 'href');
  const description = extractAttr(attrs, 'description');
  const heading = title === '' ? '' : href === '' ? `### ${title}` : `### [${title}](${href})`;
  const parts = [heading, description, dedentBlock(inner)].filter((part) => part !== '');
  return parts.length === 0 ? '' : `\n${parts.join('\n\n')}\n`;
}

export function normalizeVitepressMarkdown(body: string): string {
  const { text: fencedText, blocks } = extractFencedBlocks(body.replaceAll('\r\n', '\n'));
  const withContainers = lowerContainers(fencedText);

  const withBadges = expandTag(withContainers, 'DocsBadge', (attrs) => {
    const label = extractAttr(attrs, 'text');
    return label === '' ? '' : `\`${label}\``;
  });

  const withVersions = expandTag(withBadges, 'ProductVersion', (attrs) => {
    const product = extractAttr(attrs, 'product');
    if (product !== 'remand') {
      throw new Error(`Invalid ProductVersion product="${product}".`);
    }
    return resolveProductVersion('remand', parseArtifact(extractAttr(attrs, 'artifact')));
  });

  const withCounts = expandTag(withVersions, 'UpstreamCount', (attrs) => {
    const source = extractAttr(attrs, 'source');
    if (source !== 'remand') {
      throw new Error(`Invalid UpstreamCount source="${source}".`);
    }
    return String(
      resolveUpstreamCount('remand', parseUpstreamMetric(extractAttr(attrs, 'metric'))),
    );
  });

  const withRuleTables = expandTag(withCounts, 'RuleIndexTable', (attrs) => {
    const source = extractAttr(attrs, 'source');
    if (source !== 'remand') {
      throw new Error(`Invalid RuleIndexTable source="${source}".`);
    }
    return renderRuleIndexMarkdown('remand', parseLocale(extractAttr(attrs, 'locale')));
  });

  const withCards = transformBalancedTag(withRuleTables, 'DocsCard', lowerCard);

  const withTabs = transformBalancedTag(withCards, 'DocsTabs', (tabsAttrs, tabsBody) => {
    const labels = parseTabLabels(tabsAttrs);
    const rendered = transformBalancedTag(tabsBody, 'DocsTabItem', (itemAttrs, itemBody) => {
      const label =
        extractAttr(itemAttrs, 'label') || labels.get(extractAttr(itemAttrs, 'value')) || '';
      const content = [label ? `### ${label}` : '', itemBody].filter(Boolean).join('\n\n');
      return content ? `\n${content}\n` : '';
    });
    return rendered ? `\n${rendered}\n` : '';
  });

  const cleaned = withTabs
    .replace(/[ \t]*<\/?(?:DocsTabs|DocsCardGrid|DocsSteps)\b[^>]*>[ \t]*/g, '')
    .replace(/\n{3,}/g, '\n\n')
    .trim();

  return restoreFencedBlocks(cleaned, blocks);
}
