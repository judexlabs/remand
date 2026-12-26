import type { ComponentProps, ReactElement, ReactNode } from 'react';
import { cn } from '@/lib/utils';

export interface StepsProps extends ComponentProps<'div'> {
  readonly children?: ReactNode;
  readonly className?: string;
}

export function Steps({ children, className, ...props }: StepsProps): ReactElement {
  return (
    <div data-slot="steps" className={cn('rubric-steps', className)} {...props}>
      {children}
    </div>
  );
}
