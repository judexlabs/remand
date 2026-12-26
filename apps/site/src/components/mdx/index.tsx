import {
  BookOpenIcon,
  CircleCheckIcon,
  FileTextIcon,
  LaptopIcon,
  PuzzleIcon,
  RocketIcon,
  SearchIcon,
  SettingsIcon,
  SunIcon,
  TriangleAlertIcon,
} from 'lucide-react';
import type { MDXComponents } from 'mdx/types';
import type { ReactNode } from 'react';
import { Callout } from '@/components/rubric/docs/callout';
import { DocsCard, DocsCardGrid } from '@/components/rubric/docs/card-grid';
import { CodeBlock } from '@/components/rubric/docs/code-block';
import { DocsBadge } from '@/components/rubric/docs/docs-badge';
import { DocsTabItem, DocsTabs, type DocsTabsProps } from '@/components/rubric/docs/docs-tabs';
import { ResponsiveTable } from '@/components/rubric/docs/responsive-table';
import { Steps } from '@/components/rubric/docs/steps';
import { cn } from '@/lib/utils';
import { ProductVersion } from './product-version';
import { RuleIndexTable } from './rule-index-table';
import { UpstreamCount } from './upstream-count';

type CardIcon =
  | 'rocket'
  | 'open-book'
  | 'puzzle'
  | 'setting'
  | 'warning'
  | 'approve-check'
  | 'magnifier'
  | 'laptop'
  | 'document'
  | 'sun';

const CARD_ICON_MAP = {
  rocket: RocketIcon,
  'open-book': BookOpenIcon,
  puzzle: PuzzleIcon,
  setting: SettingsIcon,
  warning: TriangleAlertIcon,
  'approve-check': CircleCheckIcon,
  magnifier: SearchIcon,
  laptop: LaptopIcon,
  document: FileTextIcon,
  sun: SunIcon,
} as const satisfies Record<CardIcon, typeof RocketIcon>;

const WRAPPING_TABS_LIST_CLASS =
  '[&_[data-slot=tabs-list]]:h-auto [&_[data-slot=tabs-list]]:max-w-full [&_[data-slot=tabs-list]]:flex-wrap [&_[data-slot=tabs-list]]:justify-start';

export interface WebsiteDocsCardProps {
  readonly title: string;
  readonly icon?: string;
  readonly description?: string;
  readonly href?: string;
  readonly children?: ReactNode;
}

function isCardIcon(value: string): value is CardIcon {
  return Object.hasOwn(CARD_ICON_MAP, value);
}

export function WebsiteDocsCard({
  title,
  icon,
  description,
  href,
  children,
}: WebsiteDocsCardProps) {
  const Icon = icon !== undefined && isCardIcon(icon) ? CARD_ICON_MAP[icon] : undefined;

  return (
    <DocsCard
      title={title}
      description={description}
      href={href}
      icon={
        Icon !== undefined ? (
          <span
            data-card-icon={icon}
            aria-hidden="true"
            className="inline-flex items-center justify-center"
          >
            <Icon className="size-4" aria-hidden="true" />
          </span>
        ) : undefined
      }
    >
      {children}
    </DocsCard>
  );
}

function WebsiteDocsTabs({ className, ...props }: DocsTabsProps) {
  return <DocsTabs {...props} className={cn(WRAPPING_TABS_LIST_CLASS, className)} />;
}

export const MDX_COMPONENTS: MDXComponents = {
  Aside: Callout,
  Badge: DocsBadge,
  Card: WebsiteDocsCard,
  CardGrid: DocsCardGrid,
  Steps,
  Tabs: WebsiteDocsTabs,
  TabItem: DocsTabItem,
  ProductVersion,
  UpstreamCount,
  RuleIndexTable,
  pre: CodeBlock,
  table: ResponsiveTable,
};
