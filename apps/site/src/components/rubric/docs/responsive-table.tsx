import type { ComponentProps, ReactElement } from 'react';
import { cn } from '@/lib/utils';

export interface ResponsiveTableProps extends ComponentProps<'table'> {
  readonly label?: string;
}

export function ResponsiveTable({
  className,
  label = 'Scrollable table',
  'aria-label': ariaLabel,
  ...tableProps
}: ResponsiveTableProps): ReactElement {
  return (
    <div
      data-slot="responsive-table"
      role="region"
      tabIndex={0}
      aria-label={ariaLabel ?? label}
      className="rubric-scroll my-5 w-full overflow-x-auto rounded-lg border border-border outline-none focus-visible:ring-2 focus-visible:ring-ring/45 focus-visible:ring-offset-1 focus-visible:ring-offset-background"
    >
      <table
        className={cn('rubric-numeric w-full caption-bottom border-collapse text-sm', className)}
        {...tableProps}
      />
    </div>
  );
}
