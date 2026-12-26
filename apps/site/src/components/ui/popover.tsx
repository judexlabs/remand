'use client';

import { Popover as PopoverPrimitive } from '@base-ui/react/popover';
import { AnimatePresence, motion } from 'motion/react';
import {
  createContext,
  useCallback,
  useContext,
  useLayoutEffect,
  useRef,
  type CSSProperties,
  type HTMLAttributes,
  type ReactElement,
  type RefObject,
} from 'react';
import {
  OverlayOpenProvider,
  RUBRIC_MOTION,
  useControllableOpen,
  useOverlayOpen,
  useRubricTransition,
} from '@/lib/motion';
import { cn } from '@/lib/utils';

type FloatingSide = 'top' | 'bottom' | 'left' | 'right' | 'inline-start' | 'inline-end';

const PopoverActionsContext = createContext<RefObject<PopoverPrimitive.Root.Actions | null> | null>(
  null,
);

const POPOVER_CONTENT_CLASS = [
  'flex w-72 flex-col gap-2.5 rounded-lg border border-border bg-popover p-3.5 text-sm text-popover-foreground shadow-md outline-none',
  'origin-[var(--transform-origin)]',
  'data-[closed]:pointer-events-none',
].join(' ');

function isPositionedStyle(style: CSSProperties | undefined): style is CSSProperties {
  if (style === undefined) {
    return false;
  }
  return !(style.top === '0px' && style.left === '0px' && style.transform === undefined);
}

function getSideOffset(side: FloatingSide): { readonly x?: number; readonly y?: number } {
  switch (side) {
    case 'top':
      return { y: 4 };
    case 'bottom':
      return { y: -4 };
    case 'left':
    case 'inline-start':
      return { x: 4 };
    case 'right':
    case 'inline-end':
      return { x: -4 };
  }
}

function omitMotionConflicts(
  props: HTMLAttributes<HTMLDivElement>,
): Omit<
  HTMLAttributes<HTMLDivElement>,
  'onDrag' | 'onDragStart' | 'onDragEnd' | 'onAnimationStart'
> {
  const {
    onDrag: _onDrag,
    onDragStart: _onDragStart,
    onDragEnd: _onDragEnd,
    onAnimationStart: _onAnimationStart,
    ...rest
  } = props;
  return rest;
}

export function Popover<Payload = unknown>({
  open,
  defaultOpen,
  onOpenChange,
  actionsRef,
  ...props
}: PopoverPrimitive.Root.Props<Payload>): ReactElement {
  const internalActionsRef = useRef<PopoverPrimitive.Root.Actions | null>(null);
  const [currentOpen, setCurrentOpen] = useControllableOpen({
    open,
    defaultOpen,
  });

  useLayoutEffect(() => {
    if (actionsRef === undefined) {
      return;
    }
    actionsRef.current = internalActionsRef.current;
    return () => {
      actionsRef.current = null;
    };
  }, [actionsRef]);

  const handleOpenChange = useCallback<
    NonNullable<PopoverPrimitive.Root.Props<Payload>['onOpenChange']>
  >(
    (nextOpen, eventDetails) => {
      onOpenChange?.(nextOpen, eventDetails);
      if (!eventDetails.isCanceled) {
        if (!nextOpen) {
          eventDetails.preventUnmountOnClose();
        }
        setCurrentOpen(nextOpen);
      }
    },
    [onOpenChange, setCurrentOpen],
  );

  return (
    <PopoverActionsContext.Provider value={internalActionsRef}>
      <OverlayOpenProvider open={currentOpen} setOpen={setCurrentOpen}>
        <PopoverPrimitive.Root
          open={currentOpen}
          onOpenChange={handleOpenChange}
          actionsRef={internalActionsRef}
          {...props}
        />
      </OverlayOpenProvider>
    </PopoverActionsContext.Provider>
  );
}

export function PopoverTrigger(props: PopoverPrimitive.Trigger.Props): ReactElement {
  return <PopoverPrimitive.Trigger data-slot="popover-trigger" {...props} />;
}

export type PopoverContentProps = PopoverPrimitive.Popup.Props &
  Pick<PopoverPrimitive.Positioner.Props, 'align' | 'alignOffset' | 'side' | 'sideOffset'>;

export function PopoverContent({
  className,
  align = 'center',
  alignOffset = 0,
  side = 'bottom',
  sideOffset = 4,
  ...props
}: PopoverContentProps): ReactElement {
  const { open } = useOverlayOpen();
  const actionsRef = useContext(PopoverActionsContext);
  const snappyTransition = useRubricTransition(RUBRIC_MOTION.snappy);
  const lastPositionStyleRef = useRef<CSSProperties | null>(null);
  const openRef = useRef(open);
  openRef.current = open;

  const handleExitComplete = useCallback((): void => {
    if (!openRef.current) {
      actionsRef?.current?.unmount();
    }
  }, [actionsRef]);

  const resolvedClassName: PopoverPrimitive.Popup.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(POPOVER_CONTENT_CLASS, className(state))
      : cn(POPOVER_CONTENT_CLASS, className);

  return (
    <AnimatePresence onExitComplete={handleExitComplete}>
      {open ? (
        <PopoverPrimitive.Portal key="popover-portal" keepMounted>
          <PopoverPrimitive.Positioner
            data-slot="popover-positioner"
            align={align}
            alignOffset={alignOffset}
            side={side}
            sideOffset={sideOffset}
            hidden={false}
            className="z-50 outline-none data-[closed]:pointer-events-none"
            render={(positionerProps, state) => {
              if (state.open && isPositionedStyle(positionerProps.style)) {
                lastPositionStyleRef.current = positionerProps.style;
              }
              const style: CSSProperties | undefined = state.open
                ? positionerProps.style
                : {
                    ...(lastPositionStyleRef.current ?? positionerProps.style),
                    pointerEvents: 'none',
                  };
              return <div {...positionerProps} style={style} />;
            }}
          >
            <PopoverPrimitive.Popup
              data-slot="popover-content"
              className={resolvedClassName}
              render={(popupProps, state) => {
                const offset = getSideOffset(state.side);
                return (
                  <motion.div
                    {...omitMotionConflicts(popupProps)}
                    initial={{ opacity: 0, scale: 0.96, ...offset }}
                    animate={{ opacity: 1, scale: 1, x: 0, y: 0 }}
                    exit={{ opacity: 0, scale: 0.96, ...offset }}
                    transition={snappyTransition}
                  />
                );
              }}
              {...props}
            />
          </PopoverPrimitive.Positioner>
        </PopoverPrimitive.Portal>
      ) : null}
    </AnimatePresence>
  );
}

export function PopoverTitle({ className, ...props }: PopoverPrimitive.Title.Props): ReactElement {
  const resolvedClassName: PopoverPrimitive.Title.Props['className'] =
    typeof className === 'function'
      ? (state) => cn('text-sm leading-none font-semibold', className(state))
      : cn('text-sm leading-none font-semibold', className);

  return (
    <PopoverPrimitive.Title data-slot="popover-title" className={resolvedClassName} {...props} />
  );
}

export function PopoverDescription({
  className,
  ...props
}: PopoverPrimitive.Description.Props): ReactElement {
  const resolvedClassName: PopoverPrimitive.Description.Props['className'] =
    typeof className === 'function'
      ? (state) => cn('text-sm text-muted-foreground', className(state))
      : cn('text-sm text-muted-foreground', className);

  return (
    <PopoverPrimitive.Description
      data-slot="popover-description"
      className={resolvedClassName}
      {...props}
    />
  );
}

export function PopoverClose(props: PopoverPrimitive.Close.Props): ReactElement {
  return <PopoverPrimitive.Close data-slot="popover-close" {...props} />;
}
