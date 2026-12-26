'use client';

import { Separator as SeparatorPrimitive } from '@base-ui/react/separator';
import type { ReactElement } from 'react';
import { cn } from '@/lib/utils';

const SEPARATOR_BASE_CLASS = [
  'shrink-0 bg-border',
  'data-[orientation=horizontal]:h-px data-[orientation=horizontal]:w-full',
  'data-[orientation=vertical]:w-px data-[orientation=vertical]:self-stretch',
].join(' ');

export function Separator({
  className,
  orientation = 'horizontal',
  ...props
}: SeparatorPrimitive.Props): ReactElement {
  const resolvedClassName: SeparatorPrimitive.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(SEPARATOR_BASE_CLASS, className(state))
      : cn(SEPARATOR_BASE_CLASS, className);

  return (
    <SeparatorPrimitive
      data-slot="separator"
      orientation={orientation}
      className={resolvedClassName}
      {...props}
    />
  );
}
