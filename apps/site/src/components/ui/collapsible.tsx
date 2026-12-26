'use client';

import { Collapsible as CollapsiblePrimitive } from '@base-ui/react/collapsible';
import { AnimatePresence, motion } from 'motion/react';
import { useCallback, useLayoutEffect, useRef, useState, type ReactElement, type Ref } from 'react';
import {
  OverlayOpenProvider,
  RUBRIC_MOTION,
  useControllableOpen,
  useOverlayOpen,
  useRubricTransition,
} from '@/lib/motion';
import { cn } from '@/lib/utils';

const COLLAPSIBLE_CONTENT_CLASS = 'overflow-hidden';

function assignRef<T>(ref: Ref<T> | undefined, value: T | null): void {
  if (typeof ref === 'function') {
    ref(value);
  } else if (ref !== undefined && ref !== null) {
    ref.current = value;
  }
}

export function Collapsible({
  open,
  defaultOpen,
  onOpenChange,
  ...props
}: CollapsiblePrimitive.Root.Props): ReactElement {
  const [currentOpen, setCurrentOpen] = useControllableOpen({
    open,
    defaultOpen,
  });

  const handleOpenChange = useCallback<
    NonNullable<CollapsiblePrimitive.Root.Props['onOpenChange']>
  >(
    (nextOpen, eventDetails) => {
      onOpenChange?.(nextOpen, eventDetails);
      if (!eventDetails.isCanceled) {
        setCurrentOpen(nextOpen);
      }
    },
    [onOpenChange, setCurrentOpen],
  );

  return (
    <OverlayOpenProvider open={currentOpen} setOpen={setCurrentOpen}>
      <CollapsiblePrimitive.Root
        data-slot="collapsible"
        open={currentOpen}
        onOpenChange={handleOpenChange}
        {...props}
      />
    </OverlayOpenProvider>
  );
}

export function CollapsibleTrigger(props: CollapsiblePrimitive.Trigger.Props): ReactElement {
  return <CollapsiblePrimitive.Trigger data-slot="collapsible-trigger" {...props} />;
}

export function CollapsibleContent({
  className,
  children,
  keepMounted,
  hiddenUntilFound,
  ref,
  ...props
}: CollapsiblePrimitive.Panel.Props): ReactElement {
  const { open } = useOverlayOpen();
  const snappyTransition = useRubricTransition(RUBRIC_MOTION.snappy);
  const fadeTransition = useRubricTransition(RUBRIC_MOTION.fade);
  const panelRef = useRef<HTMLDivElement | null>(null);
  const [isExited, setIsExited] = useState(!open);
  const openRef = useRef(open);
  openRef.current = open;

  if (open && isExited) {
    setIsExited(false);
  }

  const shouldHide = !open && isExited;
  const shouldHideRef = useRef(shouldHide);
  shouldHideRef.current = shouldHide;
  const resolvedClassName: CollapsiblePrimitive.Panel.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(COLLAPSIBLE_CONTENT_CLASS, className(state))
      : cn(COLLAPSIBLE_CONTENT_CLASS, className);

  const handlePanelRef = useCallback(
    (node: HTMLDivElement | null): void => {
      panelRef.current = node;
      assignRef(ref, node);
    },
    [ref],
  );

  // WHY: Base UI sets hidden="until-found" via internal state on close before Motion's exit animation finishes.
  useLayoutEffect(() => {
    const node = panelRef.current;
    if (!hiddenUntilFound || node === null) {
      return;
    }
    if (shouldHide) {
      node.setAttribute('hidden', 'until-found');
      return;
    }
    node.removeAttribute('hidden');
    const observer = new MutationObserver(() => {
      if (!shouldHideRef.current && node.hasAttribute('hidden')) {
        node.removeAttribute('hidden');
      }
    });
    observer.observe(node, { attributes: true, attributeFilter: ['hidden'] });
    return () => {
      observer.disconnect();
    };
  }, [hiddenUntilFound, open, shouldHide]);

  if (keepMounted || hiddenUntilFound) {
    return (
      <CollapsiblePrimitive.Panel
        ref={handlePanelRef}
        data-slot="collapsible-content"
        keepMounted={keepMounted}
        hiddenUntilFound={hiddenUntilFound}
        hidden={shouldHide}
        className={resolvedClassName}
        {...props}
      >
        <motion.div
          initial={false}
          animate={open ? { height: 'auto', opacity: 1 } : { height: 0, opacity: 0 }}
          transition={{
            height: snappyTransition,
            opacity: fadeTransition,
          }}
          aria-hidden={!hiddenUntilFound && !open ? true : undefined}
          inert={!hiddenUntilFound && !open ? true : undefined}
          style={{ overflow: 'hidden' }}
          onAnimationComplete={() => {
            if (!openRef.current) {
              setIsExited(true);
            }
          }}
        >
          {children}
        </motion.div>
      </CollapsiblePrimitive.Panel>
    );
  }

  return (
    <AnimatePresence initial={false}>
      {open ? (
        <CollapsiblePrimitive.Panel
          key="collapsible-panel"
          ref={handlePanelRef}
          data-slot="collapsible-content"
          keepMounted
          hidden={false}
          className={resolvedClassName}
          render={
            <motion.div
              initial={{ height: 0, opacity: 0 }}
              animate={{ height: 'auto', opacity: 1 }}
              exit={{ height: 0, opacity: 0 }}
              transition={{
                height: snappyTransition,
                opacity: fadeTransition,
              }}
            />
          }
          {...props}
        >
          {children}
        </CollapsiblePrimitive.Panel>
      ) : null}
    </AnimatePresence>
  );
}
