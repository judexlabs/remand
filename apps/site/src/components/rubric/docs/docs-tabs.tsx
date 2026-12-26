import type { ReactElement, ReactNode } from 'react';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { cn } from '@/lib/utils';

export interface DocsTabOption {
  readonly value: string;
  readonly label: string;
}

export interface DocsTabsProps {
  readonly items: readonly DocsTabOption[];
  readonly defaultValue?: string;
  readonly children?: ReactNode;
  readonly className?: string;
}

export interface DocsTabItemProps {
  readonly value: string;
  readonly children?: ReactNode;
  readonly className?: string;
}

export function DocsTabs({
  items,
  defaultValue,
  children,
  className,
}: DocsTabsProps): ReactElement {
  const resolvedDefaultValue = defaultValue ?? items[0]?.value;

  return (
    <Tabs
      data-slot="docs-tabs"
      defaultValue={resolvedDefaultValue}
      className={cn('my-5', className)}
    >
      <TabsList>
        {items.map((item) => (
          <TabsTrigger key={item.value} value={item.value}>
            {item.label}
          </TabsTrigger>
        ))}
      </TabsList>
      {children}
    </Tabs>
  );
}

export function DocsTabItem({ value, children, className }: DocsTabItemProps): ReactElement {
  return (
    <TabsContent
      data-slot="docs-tab-item"
      value={value}
      keepMounted
      className={cn('pt-3', className)}
    >
      {children}
    </TabsContent>
  );
}
