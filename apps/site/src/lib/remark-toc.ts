import type { Options as MdxRollupOptions } from '@mdx-js/rollup';
import rehypeShiki from '@shikijs/rehype';
import rehypeAutolinkHeadings from 'rehype-autolink-headings';
import rehypeSlug from 'rehype-slug';
import remarkFrontmatter from 'remark-frontmatter';
import remarkGfm from 'remark-gfm';
import remarkMdxFrontmatter from 'remark-mdx-frontmatter';

export interface TocEntry {
  readonly depth: 2 | 3;
  readonly text: string;
  readonly id: string;
}

interface HastText {
  readonly type: 'text';
  readonly value: string;
}

interface HastElement {
  readonly type: 'element';
  readonly tagName: string;
  properties?: Record<string, unknown>;
  readonly children?: readonly HastNode[];
}

interface HastMdxEsm {
  readonly type: 'mdxjsEsm';
  readonly value: string;
  readonly data: {
    readonly estree: {
      readonly type: 'Program';
      readonly sourceType: 'module';
      readonly body: readonly Record<string, unknown>[];
    };
  };
}

interface HastRoot {
  readonly type: 'root';
  children: HastNode[];
}

interface HastGenericNode {
  readonly type: string;
  readonly value?: unknown;
  readonly children?: readonly HastNode[];
}

type HastNode = HastText | HastElement | HastMdxEsm | HastGenericNode;

interface ShikiTransformerContext {
  readonly options: {
    readonly lang?: string;
    readonly meta?: Record<string, unknown>;
  };
}

const CODE_TITLE_PATTERN = /\btitle=(?:"([^"]*)"|'([^']*)'|([^\s]+))/;

function extractNodeText(node: HastNode): string {
  if (node.type === 'text' && typeof node.value === 'string') {
    return node.value;
  }

  if (!('children' in node) || !Array.isArray(node.children)) {
    return '';
  }

  let output = '';

  for (const child of node.children) {
    output += extractNodeText(child);
  }

  return output;
}

function createLiteral(value: string | number) {
  return {
    type: 'Literal',
    value,
    raw: JSON.stringify(value),
  };
}

function createTocEsmNode(entries: readonly TocEntry[]): HastMdxEsm {
  const elements = entries.map((entry) => ({
    type: 'ObjectExpression',
    properties: [
      {
        type: 'Property',
        method: false,
        shorthand: false,
        computed: false,
        kind: 'init',
        key: { type: 'Identifier', name: 'depth' },
        value: createLiteral(entry.depth),
      },
      {
        type: 'Property',
        method: false,
        shorthand: false,
        computed: false,
        kind: 'init',
        key: { type: 'Identifier', name: 'text' },
        value: createLiteral(entry.text),
      },
      {
        type: 'Property',
        method: false,
        shorthand: false,
        computed: false,
        kind: 'init',
        key: { type: 'Identifier', name: 'id' },
        value: createLiteral(entry.id),
      },
    ],
  }));

  return {
    type: 'mdxjsEsm',
    value: `export const toc = ${JSON.stringify(entries)};`,
    data: {
      estree: {
        type: 'Program',
        sourceType: 'module',
        body: [
          {
            type: 'ExportNamedDeclaration',
            declaration: {
              type: 'VariableDeclaration',
              kind: 'const',
              declarations: [
                {
                  type: 'VariableDeclarator',
                  id: { type: 'Identifier', name: 'toc' },
                  init: {
                    type: 'ArrayExpression',
                    elements,
                  },
                },
              ],
            },
            specifiers: [],
            source: null,
          },
        ],
      },
    },
  };
}

function parseCodeMetaTitle(metaRaw: unknown): string | undefined {
  if (typeof metaRaw !== 'string' || metaRaw.length === 0) {
    return undefined;
  }

  const match = metaRaw.match(CODE_TITLE_PATTERN);

  if (match === null) {
    return undefined;
  }

  const value = match[1] ?? match[2] ?? match[3];

  return value !== undefined && value.length > 0 ? value : undefined;
}

function isHastElement(node: HastNode): node is HastElement {
  return node.type === 'element' && 'tagName' in node && typeof node.tagName === 'string';
}

function collectTocEntries(node: HastNode, entries: TocEntry[]) {
  if (isHastElement(node) && (node.tagName === 'h2' || node.tagName === 'h3')) {
    const rawId = node.properties?.['id'];
    const id = typeof rawId === 'string' ? rawId : '';
    const text = extractNodeText(node).trim();

    if (id.length > 0 && text.length > 0) {
      entries.push({
        depth: node.tagName === 'h2' ? 2 : 3,
        text,
        id,
      });
    }

    return;
  }

  if (!('children' in node) || !Array.isArray(node.children)) {
    return;
  }

  for (const child of node.children) {
    collectTocEntries(child, entries);
  }
}

export function rehypeToc(): (tree: HastRoot) => void {
  return (tree: HastRoot) => {
    const entries: TocEntry[] = [];

    collectTocEntries(tree, entries);
    tree.children.push(createTocEsmNode(entries));
  };
}

function createCodeMetaTransformer() {
  return {
    name: 'judex:code-meta',
    pre(this: ShikiTransformerContext, node: HastElement) {
      const properties = node.properties ?? {};
      const title = parseCodeMetaTitle(this.options.meta?.['__raw']);

      if (title !== undefined) {
        properties['data-title'] = title;
      }

      if (typeof this.options.lang === 'string' && this.options.lang.length > 0) {
        properties['data-lang'] = this.options.lang;
      }

      node.properties = properties;
    },
  };
}

const SHIKI_LANGS = [
  'bash',
  'css',
  'diff',
  'go',
  'html',
  'javascript',
  'js',
  'json',
  'jsx',
  'markdown',
  'mdx',
  'python',
  'rust',
  'sh',
  'toml',
  'ts',
  'tsx',
  'typescript',
  'yaml',
];

export function createMdxOptions(): MdxRollupOptions {
  return {
    remarkPlugins: [remarkFrontmatter, [remarkMdxFrontmatter, { name: 'frontmatter' }], remarkGfm],
    rehypePlugins: [
      rehypeSlug,
      rehypeToc,
      [
        rehypeAutolinkHeadings,
        {
          behavior: 'append',
          test: ['h2', 'h3', 'h4'],
          properties: {
            className: ['rubric-heading-anchor'],
            ariaHidden: true,
            tabIndex: -1,
          },
          content: {
            type: 'text',
            value: '#',
          },
        },
      ],
      [
        rehypeShiki,
        {
          themes: {
            light: 'github-light-default',
            dark: 'github-dark-default',
          },
          defaultColor: false,
          defaultLanguage: 'text',
          fallbackLanguage: 'text',
          langs: SHIKI_LANGS,
          transformers: [createCodeMetaTransformer()],
        },
      ],
    ],
  };
}
