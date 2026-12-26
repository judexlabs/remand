'use client';

import { Button as ButtonPrimitive } from '@base-ui/react/button';
import { cva, type VariantProps } from 'class-variance-authority';
import type { ReactElement } from 'react';
import { cn } from '@/lib/utils';

export const buttonVariants = cva(
  [
    'inline-flex shrink-0 items-center justify-center rounded-md border border-transparent font-medium whitespace-nowrap select-none',
    'transition-[color,background-color,border-color,box-shadow,transform] duration-[var(--duration-fast)] ease-[var(--ease-out)]',
    'active:scale-[0.985]',
    'outline-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/45 focus-visible:ring-offset-1 focus-visible:ring-offset-background',
    'disabled:pointer-events-none disabled:opacity-50 aria-disabled:pointer-events-none aria-disabled:opacity-50',
    'aria-invalid:border-destructive aria-invalid:ring-2 aria-invalid:ring-destructive/20',
    "[&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
  ],
  {
    variants: {
      variant: {
        default: 'bg-primary text-primary-foreground hover:bg-primary/88',
        secondary: 'bg-secondary text-secondary-foreground hover:bg-secondary/80',
        outline:
          'border-border bg-background text-foreground hover:bg-accent hover:text-accent-foreground',
        ghost: 'text-foreground hover:bg-accent hover:text-accent-foreground',
        destructive:
          'border-destructive/35 bg-destructive/10 text-destructive hover:bg-destructive/18 focus-visible:border-destructive focus-visible:ring-destructive/35',
        link: 'text-foreground underline-offset-4 hover:underline',
      },
      size: {
        xs: "h-[var(--control-h-xs)] gap-1 rounded-[min(var(--radius-md),8px)] px-2 text-xs [&_svg:not([class*='size-'])]:size-3",
        sm: "h-[var(--control-h-sm)] gap-1.5 rounded-[min(var(--radius-md),10px)] px-2.5 text-[0.8125rem] [&_svg:not([class*='size-'])]:size-3.5",
        default: 'h-[var(--control-h-md)] gap-1.5 px-3 text-sm',
        lg: 'h-[var(--control-h-lg)] gap-2 px-4 text-sm',
        'icon-xs':
          "size-[var(--control-h-xs)] rounded-[min(var(--radius-md),8px)] [&_svg:not([class*='size-'])]:size-3",
        'icon-sm':
          "size-[var(--control-h-sm)] rounded-[min(var(--radius-md),10px)] [&_svg:not([class*='size-'])]:size-3.5",
        icon: 'size-[var(--control-h-md)]',
        'icon-lg': 'size-[var(--control-h-lg)]',
      },
    },
    defaultVariants: {
      variant: 'default',
      size: 'default',
    },
  },
);

export type ButtonProps = ButtonPrimitive.Props & VariantProps<typeof buttonVariants>;

export function Button({
  className,
  variant = 'default',
  size = 'default',
  ...props
}: ButtonProps): ReactElement {
  const variantClasses = buttonVariants({ variant, size });
  const resolvedClassName: ButtonPrimitive.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(variantClasses, className(state))
      : cn(variantClasses, className);

  return <ButtonPrimitive data-slot="button" className={resolvedClassName} {...props} />;
}
