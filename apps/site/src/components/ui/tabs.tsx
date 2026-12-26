'use client';

import { Tabs as TabsPrimitive } from '@base-ui/react/tabs';
import { motion } from 'motion/react';
import { createContext, useContext, useId, type ReactElement } from 'react';
import { RUBRIC_MOTION, useRubricTransition } from '@/lib/motion';
import { cn } from '@/lib/utils';

const TabsIndicatorContext = createContext<string | null>(null);

const TABS_ROOT_CLASS = 'flex flex-col gap-2 data-[orientation=vertical]:flex-row';

const TABS_LIST_CLASS = [
  'inline-flex w-fit items-center justify-center rounded-lg bg-muted p-0.5 text-muted-foreground',
  'data-[orientation=vertical]:flex-col data-[orientation=vertical]:items-stretch',
].join(' ');

const TABS_TRIGGER_CLASS = [
  'relative inline-flex h-[calc(var(--control-h-md)-4px)] flex-1 cursor-pointer items-center justify-center gap-1.5 rounded-[calc(var(--radius-md)-2px)] px-2.5 text-sm font-medium whitespace-nowrap text-muted-foreground select-none',
  'transition-[color,box-shadow] duration-[var(--duration-fast)] ease-[var(--ease-out)]',
  'hover:text-foreground data-[active]:text-foreground',
  'outline-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/45 focus-visible:ring-offset-1 focus-visible:ring-offset-background',
  'disabled:pointer-events-none disabled:opacity-50 data-[disabled]:pointer-events-none data-[disabled]:opacity-50',
  "[&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
].join(' ');

const TABS_CONTENT_CLASS = 'flex-1 text-sm outline-none';

export function Tabs({ className, ...props }: TabsPrimitive.Root.Props): ReactElement {
  const indicatorId = useId();
  const resolvedClassName: TabsPrimitive.Root.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(TABS_ROOT_CLASS, className(state))
      : cn(TABS_ROOT_CLASS, className);

  return (
    <TabsIndicatorContext.Provider value={indicatorId}>
      <TabsPrimitive.Root data-slot="tabs" className={resolvedClassName} {...props} />
    </TabsIndicatorContext.Provider>
  );
}

export function TabsList({ className, ...props }: TabsPrimitive.List.Props): ReactElement {
  const resolvedClassName: TabsPrimitive.List.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(TABS_LIST_CLASS, className(state))
      : cn(TABS_LIST_CLASS, className);

  return <TabsPrimitive.List data-slot="tabs-list" className={resolvedClassName} {...props} />;
}

export function TabsTrigger({
  className,
  children,
  render,
  ...props
}: TabsPrimitive.Tab.Props): ReactElement {
  const indicatorId = useContext(TabsIndicatorContext);
  const tactileTransition = useRubricTransition(RUBRIC_MOTION.tactile);
  const resolvedClassName: TabsPrimitive.Tab.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(TABS_TRIGGER_CLASS, className(state))
      : cn(TABS_TRIGGER_CLASS, className);

  if (render !== undefined) {
    return (
      <TabsPrimitive.Tab
        data-slot="tabs-trigger"
        className={resolvedClassName}
        render={render}
        {...props}
      >
        {children}
      </TabsPrimitive.Tab>
    );
  }

  return (
    <TabsPrimitive.Tab
      data-slot="tabs-trigger"
      className={resolvedClassName}
      render={(tabProps, state) => (
        <button {...tabProps}>
          {state.active && indicatorId !== null ? (
            <motion.span
              layoutId={indicatorId}
              transition={tactileTransition}
              aria-hidden="true"
              data-slot="tabs-indicator"
              className="pointer-events-none absolute inset-0 rounded-[calc(var(--radius-md)-2px)] bg-background shadow-xs dark:border dark:border-border"
            />
          ) : null}
          <span className="relative z-10 inline-flex items-center justify-center gap-1.5">
            {children}
          </span>
        </button>
      )}
      {...props}
    />
  );
}

export function TabsContent({ className, ...props }: TabsPrimitive.Panel.Props): ReactElement {
  const resolvedClassName: TabsPrimitive.Panel.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(TABS_CONTENT_CLASS, className(state))
      : cn(TABS_CONTENT_CLASS, className);

  return <TabsPrimitive.Panel data-slot="tabs-content" className={resolvedClassName} {...props} />;
}
