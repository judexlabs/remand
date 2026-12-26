import {
  renderRuleIndexMarkdown,
  resolveProductVersion,
  resolveUpstreamCount,
} from './upstream-markdown.ts';

interface FencedBlock {
  openingIndent: string;
  lines: string[];
}

const FENCE_TOKEN_PREFIX = '\u0000JUDEX_FENCE_';
const FENCE_TOKEN_SUFFIX = '\u0000';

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

  const flushActive = () => {
    if (active === null) {
      return;
    }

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
  if (count <= 0 || line === '') {
    return line;
  }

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

      if (match === null || match.index === undefined) {
        return [line];
      }

      const block = blocks[Number(match[1])];

      if (block === undefined) {
        return [line];
      }

      const prefix = line.slice(0, match.index);
      const quoteMatch = prefix.match(/^((?:[ \t]*>[ \t]?)+)/);
      const blockquotePrefix = quoteMatch?.[1] ?? '';
      const remainingIndent = prefix.slice(blockquotePrefix.length);
      const removedIndent = Math.max(0, block.openingIndent.length - remainingIndent.length);

      return block.lines.map((rawLine) => {
        const adjusted = stripLeadingIndent(rawLine, removedIndent);

        if (blockquotePrefix === '') {
          return adjusted;
        }

        return adjusted === '' ? blockquotePrefix.trimEnd() : `${blockquotePrefix}${adjusted}`;
      });
    })
    .join('\n');
}

function stripTopLevelImports(input: string): string {
  const kept: string[] = [];
  let inMultilineImport = false;

  for (const line of input.split('\n')) {
    if (inMultilineImport) {
      inMultilineImport = !/from\s+['"][^'"]+['"]\s*;?\s*$/.test(line);
      continue;
    }

    if (/^import\s+(?:type\s+)?(?:[\w*{}$\s,]+from\s+)?['"][^'"]+['"]\s*;?\s*$/.test(line)) {
      continue;
    }

    if (/^import\s+(?:type\s+)?(?:\{|[\w*$]+,\s*\{)/.test(line)) {
      inMultilineImport = true;
      continue;
    }

    kept.push(line);
  }

  return kept.join('\n');
}

function dedentBlock(raw: string): string {
  const lines = raw.split('\n');

  while (lines.length > 0 && (lines[0]?.trim() ?? '') === '') {
    lines.shift();
  }

  while (lines.length > 0 && (lines[lines.length - 1]?.trim() ?? '') === '') {
    lines.pop();
  }

  const indents = lines
    .filter((line) => line.trim() !== '')
    .map((line) => line.match(/^[ \t]*/)?.[0].length ?? 0);

  const minIndent = indents.length > 0 ? Math.min(...indents) : 0;

  return lines.map((line) => (line.trim() === '' ? '' : line.slice(minIndent))).join('\n');
}

function extractAttr(attrs: string, name: string): string {
  return (
    attrs.match(new RegExp(`\\b${name}="([^"]*)"`))?.[1] ??
    attrs.match(new RegExp(`\\b${name}='([^']*)'`))?.[1] ??
    ''
  );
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
  paired: boolean,
  render?: (attrs: string, body: string) => string,
): string {
  const openPattern = new RegExp(`[ \\t]*<${tagName}(?=[\\s>/])`, 'g');
  const closePattern = paired ? new RegExp(`[ \\t]*<\\/${tagName}>[ \\t]*`) : null;
  let result = input;
  let match = openPattern.exec(result);

  while (match !== null) {
    const start = match.index;
    const openEnd = findTagEnd(result, start);

    if (openEnd === -1) break;

    const attrs = result.slice(start, openEnd).replace(new RegExp(`^\\s*<${tagName}`), '');
    let replacement = '';
    let endOffset = openEnd + 1;

    if (closePattern !== null) {
      const closeMatch = result.slice(endOffset).match(closePattern);

      if (closeMatch === null || closeMatch.index === undefined) break;

      const rawReplacement = dedentBlock(result.slice(endOffset, endOffset + closeMatch.index));

      replacement = render
        ? render(attrs, rawReplacement)
        : rawReplacement
          ? `\n${rawReplacement}\n`
          : '';

      endOffset += closeMatch.index + closeMatch[0].length;
    } else {
      while (
        endOffset < result.length &&
        (result[endOffset] === ' ' || result[endOffset] === '\t')
      ) {
        endOffset += 1;
      }
    }

    result = `${result.slice(0, start)}${replacement}${result.slice(endOffset)}`;
    openPattern.lastIndex = start + replacement.length;
    match = openPattern.exec(result);
  }

  return result;
}

function parseTabLabels(attrs: string): Map<string, string> {
  const items = attrs.match(/\bitems\s*=\s*\{\s*\[([\s\S]*?)\]\s*\}/)?.[1] ?? '';

  return new Map(
    [...items.matchAll(/\{([^{}]+)\}/g)]
      .map((obj) => {
        const body = obj[1] ?? '';

        return [
          body.match(/\bvalue\s*:\s*(['"])((?:\\.|(?!\1).)*)\1/)?.[2],
          body
            .match(/\blabel\s*:\s*(['"])((?:\\.|(?!\1).)*)\1/)?.[2]
            ?.replaceAll(/\\(['"])/g, '$1'),
        ] as const;
      })
      .filter((entry): entry is [string, string] => Boolean(entry[0] && entry[1])),
  );
}

function formatAside(attrs: string, inner: string): string {
  const title = extractAttr(attrs, 'title');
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

function parseProduct(raw: string): 'remand' {
  if (raw === 'remand') {
    return raw;
  }

  throw new Error(`Invalid ProductVersion product="${raw}".`);
}

function parseArtifact(raw: string): 'cli' | 'lint' | undefined {
  if (raw === '') return undefined;

  if (raw === 'cli' || raw === 'lint') {
    return raw;
  }

  throw new Error(`Invalid ProductVersion artifact="${raw}".`);
}

function parseUpstreamSource(raw: string): 'remand' {
  if (raw === 'remand') {
    return raw;
  }

  throw new Error(`Invalid upstream source="${raw}".`);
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

function expandInlineOrPairedTag(
  input: string,
  tagName: string,
  render: (attrs: string) => string,
): string {
  const pattern = new RegExp(`<${tagName}\\b([^>]*?)\\s*(?:\\/>|>\\s*<\\/${tagName}>)`, 'g');

  return input.replace(pattern, (_m, attrs: string) => render(attrs));
}

export function normalizeMdxToMarkdown(rawBody: string): string {
  const { text: fencedText, blocks } = extractFencedBlocks(rawBody.replaceAll('\r\n', '\n'));
  const withoutImports = stripTopLevelImports(fencedText);

  const withBadges = expandInlineOrPairedTag(withoutImports, 'Badge', (attrs) => {
    const label = extractAttr(attrs, 'text');

    return label === '' ? '' : `\`${label}\``;
  });

  const withVersions = expandInlineOrPairedTag(withBadges, 'ProductVersion', (attrs) =>
    resolveProductVersion(
      parseProduct(extractAttr(attrs, 'product')),
      parseArtifact(extractAttr(attrs, 'artifact')),
    ),
  );

  const withCounts = expandInlineOrPairedTag(withVersions, 'UpstreamCount', (attrs) =>
    String(
      resolveUpstreamCount(
        parseUpstreamSource(extractAttr(attrs, 'source')),
        parseUpstreamMetric(extractAttr(attrs, 'metric')),
      ),
    ),
  );

  const withRuleTables = expandInlineOrPairedTag(withCounts, 'RuleIndexTable', (attrs) =>
    renderRuleIndexMarkdown(
      parseUpstreamSource(extractAttr(attrs, 'source')),
      parseLocale(extractAttr(attrs, 'locale')),
    ),
  );

  const withAsides = withRuleTables.replace(
    /[ \t]*<Aside\b([^>]*)>([\s\S]*?)<\/Aside>[ \t]*/g,
    (_m, attrs: string, inner: string) => formatAside(attrs, inner),
  );

  const withCards = withAsides.replace(
    /[ \t]*<Card\b([^>]*)>([\s\S]*?)<\/Card>[ \t]*/g,
    (_m, attrs: string, inner: string) => {
      const title = extractAttr(attrs, 'title');
      const body = dedentBlock(inner);

      if (title === '') return body === '' ? '' : `\n${body}\n`;

      return `\n${body === '' ? `### ${title}` : `### ${title}\n\n${body}`}\n`;
    },
  );

  const unwrapped = transformBalancedTag(withCards, 'Tabs', true, (tabsAttrs, tabsBody) => {
    const labels = parseTabLabels(tabsAttrs);
    const body = transformBalancedTag(tabsBody, 'TabItem', true, (itemAttrs, itemBody) => {
      const label = labels.get(extractAttr(itemAttrs, 'value')) ?? '';
      const content = [label ? `### ${label}` : '', itemBody].filter(Boolean).join('\n\n');

      return content ? `\n${content}\n` : '';
    });

    return body ? `\n${body}\n` : '';
  })
    .replace(/[ \t]*<\/?(?:Tabs|CardGrid|Steps)\b[^>]*>[ \t]*/g, '')
    .replace(/\n{3,}/g, '\n\n')
    .trim();

  return restoreFencedBlocks(unwrapped, blocks);
}
