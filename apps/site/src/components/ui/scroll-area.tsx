'use client';

import { ScrollArea as ScrollAreaPrimitive } from '@base-ui/react/scroll-area';
import type { ReactElement } from 'react';
import { cn } from '@/lib/utils';

const SCROLL_AREA_ROOT_CLASS = 'relative overflow-hidden';

const SCROLLBAR_BASE_CLASS = [
  'flex touch-none p-px select-none',
  'opacity-0 transition-opacity duration-[var(--duration-fast)] ease-[var(--ease-out)]',
  'data-[hovering]:opacity-100 data-[scrolling]:opacity-100',
  'data-[orientation=vertical]:h-full data-[orientation=vertical]:w-2.5 data-[orientation=vertical]:border-l data-[orientation=vertical]:border-l-transparent',
  'data-[orientation=horizontal]:h-2.5 data-[orientation=horizontal]:flex-col data-[orientation=horizontal]:border-t data-[orientation=horizontal]:border-t-transparent',
].join(' ');

export function ScrollArea({
  className,
  children,
  ...props
}: ScrollAreaPrimitive.Root.Props): ReactElement {
  const resolvedClassName: ScrollAreaPrimitive.Root.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(SCROLL_AREA_ROOT_CLASS, className(state))
      : cn(SCROLL_AREA_ROOT_CLASS, className);

  return (
    <ScrollAreaPrimitive.Root data-slot="scroll-area" className={resolvedClassName} {...props}>
      <ScrollAreaPrimitive.Viewport
        data-slot="scroll-area-viewport"
        className="size-full rounded-[inherit] outline-none focus-visible:ring-2 focus-visible:ring-ring/45 focus-visible:ring-offset-1 focus-visible:ring-offset-background"
      >
        {children}
      </ScrollAreaPrimitive.Viewport>
      <ScrollBar orientation="vertical" />
      <ScrollBar orientation="horizontal" />
      <ScrollAreaPrimitive.Corner />
    </ScrollAreaPrimitive.Root>
  );
}

export function ScrollBar({
  className,
  orientation = 'vertical',
  ...props
}: ScrollAreaPrimitive.Scrollbar.Props): ReactElement {
  const resolvedClassName: ScrollAreaPrimitive.Scrollbar.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(SCROLLBAR_BASE_CLASS, className(state))
      : cn(SCROLLBAR_BASE_CLASS, className);

  return (
    <ScrollAreaPrimitive.Scrollbar
      data-slot="scroll-area-scrollbar"
      orientation={orientation}
      className={resolvedClassName}
      {...props}
    >
      <ScrollAreaPrimitive.Thumb
        data-slot="scroll-area-thumb"
        className="relative flex-1 rounded-full bg-border transition-colors duration-[var(--duration-fast)] ease-[var(--ease-out)] hover:bg-muted-foreground/60"
      />
    </ScrollAreaPrimitive.Scrollbar>
  );
}
