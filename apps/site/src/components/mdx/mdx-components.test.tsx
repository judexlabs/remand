import '@testing-library/jest-dom/vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vite-plus/test';
import { MDX_COMPONENTS, WebsiteDocsCard } from '@/components/mdx';
import { ProductVersion } from '@/components/mdx/product-version';
import { RuleIndexTable } from '@/components/mdx/rule-index-table';
import { UpstreamCount } from '@/components/mdx/upstream-count';
import { Callout } from '@/components/rubric/docs/callout';
import { DocsCardGrid } from '@/components/rubric/docs/card-grid';
import { CodeBlock } from '@/components/rubric/docs/code-block';
import { DocsBadge } from '@/components/rubric/docs/docs-badge';
import { DocsTabItem, DocsTabs } from '@/components/rubric/docs/docs-tabs';
import { Steps } from '@/components/rubric/docs/steps';
import { REMAND_SITE_DATA } from '@/data/site-data';

afterEach(() => {
  cleanup();
});

describe('MDX components', () => {
  it('renders Callout variants with default and custom titles using note role', () => {
    render(
      <>
        <Callout>Default note body</Callout>
        <Callout type="tip" title="Pro tip">
          Tip body
        </Callout>
        <Callout type="caution">Caution body</Callout>
        <Callout type="danger" title="Stop">
          Danger body
        </Callout>
      </>,
    );

    expect(screen.getByRole('note', { name: 'Note' }).getAttribute('data-callout-type')).toBe(
      'note',
    );
    expect(screen.getByRole('note', { name: 'Pro tip' }).getAttribute('data-callout-type')).toBe(
      'tip',
    );
    expect(screen.getByRole('note', { name: 'Caution' }).getAttribute('data-callout-type')).toBe(
      'caution',
    );
    expect(screen.getByRole('note', { name: 'Stop' }).getAttribute('data-callout-type')).toBe(
      'danger',
    );
  });

  it('renders DocsBadge variants with text and data attribute', () => {
    const { container } = render(
      <>
        <DocsBadge text="Default" />
        <DocsBadge text="ESCALATE_TO_HUMAN" variant="danger" />
        <DocsBadge text="FIX" variant="caution" />
      </>,
    );

    expect(screen.getByText('Default')).toBeInTheDocument();
    expect(container.querySelector('[data-badge-variant="danger"]')?.textContent).toBe(
      'ESCALATE_TO_HUMAN',
    );
    expect(container.querySelector('[data-badge-variant="caution"]')?.textContent).toBe('FIX');
  });

  it('renders DocsCardGrid and WebsiteDocsCard with valid lucide icons and ignores unknown icons', () => {
    const { container } = render(
      <DocsCardGrid>
        <WebsiteDocsCard title="Quick Start" icon="rocket">
          Start here.
        </WebsiteDocsCard>
        <WebsiteDocsCard title="No Icon">Plain card.</WebsiteDocsCard>
        <WebsiteDocsCard title="Invalid Icon" icon="not-an-icon">
          Still renders cleanly.
        </WebsiteDocsCard>
      </DocsCardGrid>,
    );

    expect(screen.getByRole('heading', { level: 3, name: 'Quick Start' })).toBeInTheDocument();
    expect(container.querySelectorAll('[data-card-icon]').length).toBe(1);
    expect(container.querySelector('[data-card-icon="rocket"]')).not.toBeNull();
  });

  it('renders Steps wrapper around an ordered list', () => {
    const { container } = render(
      <Steps>
        <ol>
          <li>First step</li>
          <li>Second step</li>
        </ol>
      </Steps>,
    );

    expect(container.querySelectorAll('.rubric-steps ol > li').length).toBe(2);
  });

  it('renders interactive Rubric DocsTabs and keeps panels mounted via MDX_COMPONENTS', () => {
    const TabsComponent = MDX_COMPONENTS['Tabs'] as typeof DocsTabs;
    const { container } = render(
      <TabsComponent
        items={[
          { value: 'binary', label: 'macOS / Linux' },
          { value: 'cargo', label: 'Cargo' },
        ]}
      >
        <DocsTabItem value="binary">Install binary</DocsTabItem>
        <DocsTabItem value="cargo">Install with cargo</DocsTabItem>
      </TabsComponent>,
    );

    const tabsRoot = container.querySelector('[data-slot="docs-tabs"]');

    expect(tabsRoot?.className).toContain('[&_[data-slot=tabs-list]]:flex-wrap');
    expect(screen.getByText('Install binary')).toBeVisible();
    expect(screen.getByText('Install with cargo')).not.toBeVisible();

    fireEvent.click(screen.getByRole('tab', { name: 'Cargo' }));
    expect(screen.getByText('Install with cargo')).toBeVisible();
  });

  it('renders ProductVersion and UpstreamCount directly from REMAND_SITE_DATA', () => {
    const builtInCount = REMAND_SITE_DATA.rules.filter(
      (rule) => rule.engine !== 'remand-lint',
    ).length;
    const lintCount = REMAND_SITE_DATA.rules.filter((rule) => rule.engine === 'remand-lint').length;

    const { container } = render(
      <>
        <ProductVersion product="remand" artifact="cli" />
        <ProductVersion product="remand" artifact="lint" />
        <UpstreamCount source="remand" metric="rules" />
        <UpstreamCount source="remand" metric="mcpTools" />
        <UpstreamCount source="remand" metric="remandBuiltInRules" />
        <UpstreamCount source="remand" metric="remandLintRules" />
      </>,
    );

    expect(container.textContent).toContain(REMAND_SITE_DATA.cliVersion);
    expect(container.textContent).toContain(REMAND_SITE_DATA.lintVersion);
    expect(container.textContent).toContain(String(REMAND_SITE_DATA.rules.length));
    expect(container.textContent).toContain(String(REMAND_SITE_DATA.mcpTools.length));
    expect(container.textContent).toContain(String(builtInCount));
    expect(container.textContent).toContain(String(lintCount));
  });

  it('renders RuleIndexTable with product-local /docs/rules/ and /zh-cn/docs/rules/ anchor links', () => {
    const { container } = render(
      <>
        <RuleIndexTable source="remand" locale="en" />
        <RuleIndexTable source="remand" locale="zh-cn" />
      </>,
    );

    expect(container.querySelector('a[href="/docs/rules/built-in#rmd-cfg-001"]')).not.toBeNull();
    expect(
      container.querySelector('a[href="/zh-cn/docs/rules/remand-lint#rmd-ts-001"]'),
    ).not.toBeNull();
    expect(container.querySelector('a[href*="/docs/remand/"]')).toBeNull();
    expect(screen.getByText('Rule ID')).toBeInTheDocument();
    expect(screen.getByText('规则 ID')).toBeInTheDocument();
    expect(container.querySelectorAll('[role="region"][tabindex="0"]').length).toBe(2);
  });

  it('renders CodeBlock with title, language label, copy button, and focusable pre', () => {
    render(
      <CodeBlock data-title="remand.toml" data-lang="toml" className="shiki">
        <code>
          <span>version = 2</span>
        </code>
      </CodeBlock>,
    );

    expect(screen.getByText('remand.toml')).toBeInTheDocument();
    expect(
      screen.getByRole('region', { name: 'remand.toml code block' }).getAttribute('tabindex'),
    ).toBe('0');
    expect(screen.getByRole('button', { name: 'Copy code' })).toBeInTheDocument();
  });

  it('exports all 10 MDX components plus pre and table overrides in MDX_COMPONENTS', () => {
    expect(Object.keys(MDX_COMPONENTS).toSorted()).toEqual([
      'Aside',
      'Badge',
      'Card',
      'CardGrid',
      'ProductVersion',
      'RuleIndexTable',
      'Steps',
      'TabItem',
      'Tabs',
      'UpstreamCount',
      'pre',
      'table',
    ]);
  });
});
