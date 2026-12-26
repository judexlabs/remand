import { Info, Lightbulb, OctagonAlert, TriangleAlert, type LucideIcon } from 'lucide-react';
import type { ComponentProps, ReactElement } from 'react';
import { Alert, AlertDescription, AlertTitle, type AlertProps } from '@/components/ui/alert';
import { cn } from '@/lib/utils';

export type CalloutType = 'note' | 'tip' | 'caution' | 'danger';

export interface CalloutProps extends Omit<ComponentProps<'div'>, 'title'> {
  readonly type?: CalloutType;
  readonly title?: string;
}

interface CalloutConfig {
  readonly variant: NonNullable<AlertProps['variant']>;
  readonly defaultTitle: string;
  readonly icon: LucideIcon;
  readonly className: string;
}

const CALLOUT_CONFIG: Record<CalloutType, CalloutConfig> = {
  note: {
    variant: 'default',
    defaultTitle: 'Note',
    icon: Info,
    className: 'border-border bg-muted/40 text-foreground [&>svg]:text-foreground',
  },
  tip: {
    variant: 'success',
    defaultTitle: 'Tip',
    icon: Lightbulb,
    className: 'border-success/40 bg-success/10 text-foreground [&>svg]:text-success',
  },
  caution: {
    variant: 'warning',
    defaultTitle: 'Caution',
    icon: TriangleAlert,
    className:
      'border-warning/40 bg-warning/12 text-foreground [&>svg]:text-foreground dark:[&>svg]:text-warning',
  },
  danger: {
    variant: 'destructive',
    defaultTitle: 'Danger',
    icon: OctagonAlert,
    className: 'border-destructive/40 bg-destructive/10 text-foreground [&>svg]:text-destructive',
  },
};

export function Callout({
  type = 'note',
  title,
  children,
  className,
  ...props
}: CalloutProps): ReactElement {
  const config = CALLOUT_CONFIG[type];
  const Icon = config.icon;
  const resolvedTitle = title ?? config.defaultTitle;

  return (
    <Alert
      variant={config.variant}
      role="note"
      aria-label={resolvedTitle}
      data-callout-type={type}
      className={cn('my-5', config.className, className)}
      {...props}
    >
      <Icon aria-hidden="true" />
      <AlertTitle className="text-foreground">{resolvedTitle}</AlertTitle>
      {children !== undefined && children !== null ? (
        <AlertDescription className="text-foreground/90">{children}</AlertDescription>
      ) : null}
    </Alert>
  );
}
