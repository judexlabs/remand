'use client';

import { Input as InputPrimitive } from '@base-ui/react/input';
import type { ReactElement } from 'react';
import { cn } from '@/lib/utils';

const INPUT_BASE_CLASS = [
  'flex h-[var(--control-h-md)] w-full min-w-0 rounded-md border border-input bg-transparent px-2.5 py-1 text-sm text-foreground',
  'transition-[color,border-color,box-shadow] duration-[var(--duration-fast)] ease-[var(--ease-out)]',
  'placeholder:text-muted-foreground',
  'file:inline-flex file:h-6 file:border-0 file:bg-transparent file:text-xs file:font-medium file:text-foreground',
  'outline-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/45',
  'disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50',
  'aria-invalid:border-destructive aria-invalid:ring-2 aria-invalid:ring-destructive/20',
].join(' ');

export function Input({ className, type = 'text', ...props }: InputPrimitive.Props): ReactElement {
  const resolvedClassName: InputPrimitive.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(INPUT_BASE_CLASS, className(state))
      : cn(INPUT_BASE_CLASS, className);

  return <InputPrimitive type={type} data-slot="input" className={resolvedClassName} {...props} />;
}
