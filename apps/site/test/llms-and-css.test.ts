import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { describe, expect, it } from 'vite-plus/test';
import { ALL_DOC_SLUGS } from '../src/config/docs.ts';
import { REMAND_SITE_DATA } from '../src/data/site-data.ts';
import { emitStaticEndpoints } from '../.vitepress/lib/llms.ts';
import { normalizeVitepressMarkdown } from '../.vitepress/lib/markdown-normalize.ts';
import { buildSitemapXml } from '../.vitepress/lib/sitemap.ts';

const SITE_DIR = path.resolve(import.meta.dirname, '..');
const CUSTOM_CSS_PATH = path.resolve(SITE_DIR, '.vitepress/theme/custom.css');

function stripFencedCodeBlocks(markdown: string): string {
  const out: string[] = [];
  let activeFence: { char: '`' | '~'; len: number } | null = null;

  for (const line of markdown.split('\n')) {
    if (activeFence === null) {
      const openMatch = line.match(/^[ \t]*(`{3,}|~{3,})(.*)$/);
      if (openMatch !== null) {
        const marker = openMatch[1] ?? '';
        const info = openMatch[2] ?? '';
        const char = marker[0] as '`' | '~';
        if (!(char === '`' && info.includes('`'))) {
          activeFence = { char, len: marker.length };
          continue;
        }
      }
      out.push(line);
      continue;
    }

    if (new RegExp(`^[ \\t]*${activeFence.char}{${activeFence.len},}[ \\t]*$`).test(line)) {
      activeFence = null;
    }
  }

  return out.join('\n');
}

function writeFixtureDoc(siteRoot: string, slug: string, body: string): void {
  const docsDir = path.join(siteRoot, 'docs');
  const relPath =
    slug === '' ? 'index.md' : slug === 'rules' ? path.join('rules', 'index.md') : `${slug}.md`;
  const target = path.join(docsDir, relPath);
  fs.mkdirSync(path.dirname(target), { recursive: true });
  fs.writeFileSync(
    target,
    `---\ntitle: "Doc ${slug || 'index'}"\ndescription: "Description for ${slug || 'index'}."\n---\n\n${body}\n`,
    'utf8',
  );
}

describe('normalizeVitepressMarkdown', () => {
  it('lowers containers and Vue doc/data components while preserving fenced code blocks', () => {
    const input = [
      '::: warning Watch out',
      'Body line inside warning.',
      ':::',
      '',
      '::: info',
      'Untitled info body.',
      ':::',
      '',
      '::: tip Quick tip',
      '- Item one',
      '- Item two',
      ':::',
      '',
      '::: danger Critical',
      'Do not bypass exit code 2.',
      ':::',
      '',
      '::: code-group',
      '```bash [pnpm]',
      'pnpm add -D @judexlabs/remand-lint',
      '```',
      '```md [example]',
      '::: warning Inside fence',
      'Keep verbatim',
      ':::',
      '<ProductVersion product="remand" artifact="cli" />',
      '```',
      ':::',
      '',
      'Version <ProductVersion product="remand" artifact="cli" /> and lint <ProductVersion product="remand" artifact="lint" />.',
      'Counts: <UpstreamCount source="remand" metric="rules" /> rules, <UpstreamCount source="remand" metric="remandBuiltInRules" /> built-in, <UpstreamCount source="remand" metric="remandLintRules" /> lint, <UpstreamCount source="remand" metric="mcpTools" /> MCP tools.',
      '',
      '<DocsBadge text="FIX" variant="caution" />',
      '',
      '<DocsCardGrid>',
      '  <DocsCard title="Guards" description="Diff-aware AST guards" href="/docs/rules/built-in">',
      '    Details here.',
      '  </DocsCard>',
      '</DocsCardGrid>',
      '',
      '<DocsSteps>',
      '1. Run `remand init`.',
      '2. Run `remand check`.',
      '</DocsSteps>',
      '',
      '<DocsTabs :items=\'[{"value":"cli","label":"CLI"},{"value":"mcp","label":"MCP"}]\'>',
      '  <DocsTabItem value="cli">',
      '    Run `remand check`.',
      '  </DocsTabItem>',
      '  <DocsTabItem value="mcp">',
      '    Call `remand_check`.',
      '  </DocsTabItem>',
      '</DocsTabs>',
      '',
      '<RuleIndexTable source="remand" locale="en" />',
    ].join('\n');

    const output = normalizeVitepressMarkdown(input);
    const outsideFences = stripFencedCodeBlocks(output);

    expect(output).toContain('> **Watch out:** Body line inside warning.');
    expect(output).toContain('> **Note:** Untitled info body.');
    expect(output).toContain('> **Quick tip:**\n> - Item one\n> - Item two');
    expect(output).toContain('> **Critical:** Do not bypass exit code 2.');
    expect(output).toContain('::: warning Inside fence\nKeep verbatim\n:::');
    expect(output).toContain('<ProductVersion product="remand" artifact="cli" />');

    expect(outsideFences).toContain(`Version ${REMAND_SITE_DATA.cliVersion}`);
    expect(outsideFences).toContain(`lint ${REMAND_SITE_DATA.lintVersion}`);
    expect(outsideFences).toContain(`${REMAND_SITE_DATA.rules.length} rules`);
    expect(outsideFences).toContain(`${REMAND_SITE_DATA.mcpTools.length} MCP tools`);
    expect(outsideFences).toContain('`FIX`');
    expect(outsideFences).toContain('### [Guards](/docs/rules/built-in)');
    expect(outsideFences).toContain('### CLI');
    expect(outsideFences).toContain('### MCP');
    for (const rule of REMAND_SITE_DATA.rules) {
      expect(outsideFences).toContain(`\`${rule.id}\``);
    }

    expect(outsideFences).not.toMatch(/^:::/m);
    expect(outsideFences).not.toMatch(
      /<\/?(?:Docs[A-Za-z]+|ProductVersion|UpstreamCount|RuleIndexTable)\b/,
    );
  });

  it('expands zh-cn RuleIndexTable with localized headers and links', () => {
    const output = normalizeVitepressMarkdown('<RuleIndexTable source="remand" locale="zh-cn" />');

    expect(output).toContain('| 规则 ID | 域 | 引擎 | 默认动作 | 语言 |');
    expect(output).toContain('(/zh-cn/docs/rules/built-in#');
    expect(output).toContain('(/zh-cn/docs/rules/remand-lint#');
  });
});

describe('buildSitemapXml and emitStaticEndpoints', () => {
  it('emits 26 slashless URLs with en, zh-Hans, and x-default alternates', () => {
    const xml = buildSitemapXml();
    const locs = [...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1] ?? '');

    expect(locs).toHaveLength(26);
    expect(
      locs.filter((loc) => loc !== 'https://remand.judexlabs.com/' && loc.endsWith('/')),
    ).toEqual([]);

    const urlBlocks = xml.split('<url>').slice(1);
    expect(urlBlocks).toHaveLength(26);
    for (const block of urlBlocks) {
      expect(block).toContain('hreflang="en"');
      expect(block).toContain('hreflang="zh-Hans"');
      expect(block).toContain('hreflang="x-default"');
    }
  });

  it('writes llms.txt, llms-full.txt, and sitemap.xml from VitePress docs', async () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'remand-vp-endpoints-'));
    try {
      const siteRoot = path.join(tmpDir, 'site');
      const distDir = path.join(tmpDir, 'dist');

      for (const slug of ALL_DOC_SLUGS) {
        if (slug === 'rules') {
          writeFixtureDoc(
            siteRoot,
            slug,
            '::: warning Heads up\nRule catalog.\n:::\n\n<RuleIndexTable source="remand" locale="en" />',
          );
        } else if (slug === 'mcp') {
          writeFixtureDoc(
            siteRoot,
            slug,
            REMAND_SITE_DATA.mcpTools
              .map((tool) => `- \`${tool.name}\`: ${tool.description}`)
              .join('\n'),
          );
        } else {
          writeFixtureDoc(
            siteRoot,
            slug,
            'Remand <ProductVersion product="remand" artifact="cli" /> body.',
          );
        }
      }

      await emitStaticEndpoints(distDir, siteRoot);

      const llms = fs.readFileSync(path.join(distDir, 'llms.txt'), 'utf8');
      const llmsFull = fs.readFileSync(path.join(distDir, 'llms-full.txt'), 'utf8');
      const sitemap = fs.readFileSync(path.join(distDir, 'sitemap.xml'), 'utf8');

      expect(llms).toContain('https://remand.judexlabs.com/llms-full.txt');
      expect(llms).toContain('https://remand.judexlabs.com/docs/rules/built-in');
      expect(llmsFull).toContain('> **Heads up:** Rule catalog.');
      expect(llmsFull).toContain(REMAND_SITE_DATA.cliVersion);

      for (const rule of REMAND_SITE_DATA.rules) {
        expect(llmsFull).toContain(rule.id);
      }
      for (const tool of REMAND_SITE_DATA.mcpTools) {
        expect(llmsFull).toContain(tool.name);
      }

      const outsideFences = stripFencedCodeBlocks(llmsFull);
      expect(outsideFences).not.toMatch(/^:::/m);
      expect(outsideFences).not.toMatch(
        /<\/?(?:Docs[A-Za-z]+|ProductVersion|UpstreamCount|RuleIndexTable)\b/,
      );

      expect([...sitemap.matchAll(/<loc>/g)]).toHaveLength(26);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});

describe('custom.css neutral OKLCH theme', () => {
  it('uses neutral OKLCH overrides, self-hosted fonts, reduced motion, and zero Tailwind or indigo', () => {
    const css = fs.readFileSync(CUSTOM_CSS_PATH, 'utf8');

    expect(css).toContain("@import '@fontsource-variable/inter';");
    expect(css).toContain("@import '@fontsource-variable/jetbrains-mono';");
    expect(css).toContain('--vp-font-family-base:');
    expect(css).toContain('--vp-font-family-mono:');

    expect(css).toMatch(/:root\s*\{[^}]*--vp-c-brand-1:\s*oklch\(/);
    expect(css).toMatch(/\.dark\s*\{[^}]*--vp-c-brand-1:\s*oklch\(/);
    expect(css).toMatch(/:root\s*\{[^}]*--vp-c-important-1:\s*var\(--vp-c-text-1\)/);
    expect(css).toMatch(/\.dark\s*\{[^}]*--vp-c-important-1:\s*var\(--vp-c-text-1\)/);

    expect(css).not.toMatch(
      /#3451b2|#646cff|#3a5ccc|#5672cd|#a8b1ff|#5c73e7|#3e63dd|#6f42c1|#7e4cc9|#8e5cd9|#c8abfa|#a879e6/i,
    );
    expect(css).toContain('overflow-x: clip');
    expect(css).toContain('prefers-reduced-motion');
    expect(css).not.toMatch(/transition\s*:\s*all\b/i);
    expect(css).not.toMatch(/\btransition-all\b/);
    expect(css).not.toMatch(/@import\s+['"]tailwindcss['"]/);
  });

  it('keeps EcosystemSwitcher out of #nav-bar-title-after and wires dialog ARIA and max-height', () => {
    const layout = fs.readFileSync(path.resolve(SITE_DIR, '.vitepress/theme/Layout.vue'), 'utf8');
    const switcher = fs.readFileSync(
      path.resolve(SITE_DIR, '.vitepress/theme/components/EcosystemSwitcher.vue'),
      'utf8',
    );
    const css = fs.readFileSync(CUSTOM_CSS_PATH, 'utf8');

    expect(layout).toContain('#nav-bar-content-before');
    expect(layout).not.toContain('#nav-bar-title-after');
    expect(switcher).toContain('aria-haspopup="dialog"');
    expect(switcher).toContain(':aria-controls=');
    expect(switcher).toContain('onDocumentFocusIn');
    expect(css).toMatch(/\.judex-switcher-panel\s*\{[\s\S]*max-height:/);
    expect(css).toMatch(/\.judex-switcher-panel\s*\{[\s\S]*overflow-y:\s*auto/);
  });

  it('wires ARIA IDs, keyboard focus transfer, and SSR slot collection in DocsTabs', () => {
    const tabs = fs.readFileSync(
      path.resolve(SITE_DIR, '.vitepress/theme/components/DocsTabs.vue'),
      'utf8',
    );
    const tabItem = fs.readFileSync(
      path.resolve(SITE_DIR, '.vitepress/theme/components/DocsTabItem.vue'),
      'utf8',
    );

    expect(tabs).toContain('useId()');
    expect(tabs).toContain(':aria-controls=');
    expect(tabs).toContain('?.focus()');
    expect(tabs).toContain('collectSlotTabOptions');
    expect(tabItem).toContain(':aria-labelledby=');
  });
});
