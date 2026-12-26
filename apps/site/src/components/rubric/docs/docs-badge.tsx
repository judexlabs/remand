import type { ReactElement } from 'react';
import { Badge, type BadgeProps } from '@/components/ui/badge';

export type DocsBadgeVariant = 'default' | 'note' | 'tip' | 'caution' | 'danger';

export interface DocsBadgeProps {
  readonly text: string;
  readonly variant?: DocsBadgeVariant;
  readonly className?: string;
}

const BADGE_VARIANT_MAP: Record<DocsBadgeVariant, NonNullable<BadgeProps['variant']>> = {
  default: 'default',
  note: 'secondary',
  tip: 'success',
  caution: 'warning',
  danger: 'destructive',
};

export function DocsBadge({ text, variant = 'default', className }: DocsBadgeProps): ReactElement {
  return (
    <Badge variant={BADGE_VARIANT_MAP[variant]} data-badge-variant={variant} className={className}>
      {text}
    </Badge>
  );
}
