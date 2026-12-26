'use client';

import { Dialog as DialogPrimitive } from '@base-ui/react/dialog';
import { XIcon } from 'lucide-react';
import { AnimatePresence, motion } from 'motion/react';
import {
  createContext,
  useCallback,
  useContext,
  useLayoutEffect,
  useRef,
  useState,
  type ComponentProps,
  type ReactElement,
  type RefObject,
} from 'react';
import { Button } from '@/components/ui/button';
import {
  OverlayOpenProvider,
  RUBRIC_MOTION,
  useControllableOpen,
  useOverlayOpen,
  useRubricTransition,
} from '@/lib/motion';
import { cn } from '@/lib/utils';

const DialogActionsContext = createContext<RefObject<DialogPrimitive.Root.Actions | null> | null>(
  null,
);
const KeepMountedPortalContext = createContext<boolean>(false);

const DIALOG_OVERLAY_CLASS =
  'fixed inset-0 z-50 bg-[oklch(0_0_0_/_45%)] dark:bg-[oklch(0_0_0_/_65%)] supports-backdrop-filter:backdrop-blur-xs data-[closed]:pointer-events-none';

const DIALOG_VIEWPORT_CLASS =
  'fixed inset-0 z-50 grid place-items-center overflow-y-auto p-4 data-[closed]:pointer-events-none';

const DIALOG_CONTENT_CLASS = [
  'relative grid w-full max-w-[calc(100%-2rem)] gap-4 rounded-xl border border-border bg-background p-5 text-sm text-foreground shadow-lg outline-none sm:max-w-md',
  'data-[closed]:pointer-events-none',
].join(' ');

type DialogProps<Payload = unknown> = DialogPrimitive.Root.Props<Payload>;

export function Dialog<Payload = unknown>({
  open,
  defaultOpen,
  onOpenChange,
  actionsRef,
  ...props
}: DialogProps<Payload>): ReactElement {
  const internalActionsRef = useRef<DialogPrimitive.Root.Actions | null>(null);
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
    NonNullable<DialogPrimitive.Root.Props<Payload>['onOpenChange']>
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

  const handleOverlaySetOpen = useCallback(
    (next: boolean): void => {
      if (!next && internalActionsRef.current !== null) {
        internalActionsRef.current.close();
        return;
      }
      setCurrentOpen(next);
    },
    [setCurrentOpen],
  );

  return (
    <DialogActionsContext.Provider value={internalActionsRef}>
      <OverlayOpenProvider open={currentOpen} setOpen={handleOverlaySetOpen}>
        <DialogPrimitive.Root
          open={currentOpen}
          onOpenChange={handleOpenChange}
          actionsRef={internalActionsRef}
          {...props}
        />
      </OverlayOpenProvider>
    </DialogActionsContext.Provider>
  );
}

export function DialogTrigger(props: DialogPrimitive.Trigger.Props): ReactElement {
  return <DialogPrimitive.Trigger data-slot="dialog-trigger" {...props} />;
}

export function DialogClose(props: DialogPrimitive.Close.Props): ReactElement {
  return <DialogPrimitive.Close data-slot="dialog-close" {...props} />;
}

export function DialogPortal({
  children,
  keepMounted,
  ...props
}: DialogPrimitive.Portal.Props): ReactElement {
  const { open } = useOverlayOpen();
  const actionsRef = useContext(DialogActionsContext);
  const openRef = useRef(open);
  openRef.current = open;

  const handleExitComplete = useCallback((): void => {
    if (!openRef.current) {
      actionsRef?.current?.unmount();
    }
  }, [actionsRef]);

  if (keepMounted) {
    return (
      <KeepMountedPortalContext.Provider value={true}>
        <DialogPrimitive.Portal keepMounted {...props}>
          {children}
        </DialogPrimitive.Portal>
      </KeepMountedPortalContext.Provider>
    );
  }

  return (
    <KeepMountedPortalContext.Provider value={false}>
      <AnimatePresence onExitComplete={handleExitComplete}>
        {open ? (
          <DialogPrimitive.Portal key="dialog-portal" keepMounted {...props}>
            {children}
          </DialogPrimitive.Portal>
        ) : null}
      </AnimatePresence>
    </KeepMountedPortalContext.Provider>
  );
}

export function DialogOverlay({
  className,
  ...props
}: DialogPrimitive.Backdrop.Props): ReactElement {
  const { open } = useOverlayOpen();
  const isKeepMounted = useContext(KeepMountedPortalContext);
  const fadeTransition = useRubricTransition(RUBRIC_MOTION.fade);
  const [isExited, setIsExited] = useState(!open);
  const openRef = useRef(open);
  openRef.current = open;

  if (open && isExited) {
    setIsExited(false);
  }

  const shouldHide = isKeepMounted && !open && isExited;
  const resolvedClassName: DialogPrimitive.Backdrop.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(DIALOG_OVERLAY_CLASS, className(state))
      : cn(DIALOG_OVERLAY_CLASS, className);

  return (
    <DialogPrimitive.Backdrop
      data-slot="dialog-overlay"
      hidden={shouldHide}
      aria-hidden={!open || undefined}
      className={resolvedClassName}
      render={
        <motion.div
          initial={isKeepMounted ? false : { opacity: 0 }}
          animate={open ? { opacity: 1 } : { opacity: 0 }}
          exit={{ opacity: 0 }}
          transition={fadeTransition}
          style={open ? undefined : { pointerEvents: 'none' }}
          onAnimationComplete={() => {
            if (isKeepMounted && !openRef.current) {
              setIsExited(true);
            }
          }}
        />
      }
      {...props}
    />
  );
}

export type DialogContentProps = DialogPrimitive.Popup.Props & {
  readonly showCloseButton?: boolean;
};

export function DialogContent({
  className,
  children,
  showCloseButton = true,
  ...props
}: DialogContentProps): ReactElement {
  const { open } = useOverlayOpen();
  const actionsRef = useContext(DialogActionsContext);
  const isKeepMounted = useContext(KeepMountedPortalContext);
  const snappyTransition = useRubricTransition(RUBRIC_MOTION.snappy);
  const [isExited, setIsExited] = useState(!open);
  const openRef = useRef(open);
  openRef.current = open;

  if (open && isExited) {
    setIsExited(false);
  }

  const shouldHide = isKeepMounted && !open && isExited;
  const resolvedClassName: DialogPrimitive.Popup.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(DIALOG_CONTENT_CLASS, className(state))
      : cn(DIALOG_CONTENT_CLASS, className);

  const inner = (
    <>
      <DialogOverlay />
      <DialogPrimitive.Viewport
        data-slot="dialog-viewport"
        hidden={shouldHide}
        className={DIALOG_VIEWPORT_CLASS}
        style={open ? undefined : { pointerEvents: 'none' }}
      >
        <DialogPrimitive.Popup
          data-slot="dialog-content"
          hidden={shouldHide}
          inert={!open || undefined}
          className={resolvedClassName}
          render={
            <motion.div
              initial={isKeepMounted ? false : { opacity: 0, scale: 0.96, y: 6 }}
              animate={open ? { opacity: 1, scale: 1, y: 0 } : { opacity: 0, scale: 0.96, y: 6 }}
              exit={{ opacity: 0, scale: 0.96, y: 6 }}
              transition={snappyTransition}
              onAnimationComplete={() => {
                if (isKeepMounted && !openRef.current) {
                  setIsExited(true);
                  actionsRef?.current?.unmount();
                }
              }}
            />
          }
          {...props}
        >
          {children}
          {showCloseButton ? (
            <DialogPrimitive.Close
              data-slot="dialog-close"
              aria-label="Close"
              className="absolute top-3 right-3"
              render={<Button variant="ghost" size="icon-sm" />}
            >
              <XIcon aria-hidden="true" />
              <span className="sr-only">Close</span>
            </DialogPrimitive.Close>
          ) : null}
        </DialogPrimitive.Popup>
      </DialogPrimitive.Viewport>
    </>
  );

  if (isKeepMounted) {
    return inner;
  }

  return <DialogPortal>{inner}</DialogPortal>;
}

export function DialogHeader({ className, ...props }: ComponentProps<'div'>): ReactElement {
  return (
    <div
      data-slot="dialog-header"
      className={cn('flex flex-col gap-1.5 text-start', className)}
      {...props}
    />
  );
}

export type DialogFooterProps = ComponentProps<'div'> & {
  readonly showCloseButton?: boolean;
};

export function DialogFooter({
  className,
  children,
  showCloseButton = false,
  ...props
}: DialogFooterProps): ReactElement {
  return (
    <div
      data-slot="dialog-footer"
      className={cn('flex flex-col-reverse gap-2 pt-1 sm:flex-row sm:justify-end', className)}
      {...props}
    >
      {children}
      {showCloseButton ? (
        <DialogClose render={<Button variant="outline" />}>Close</DialogClose>
      ) : null}
    </div>
  );
}

export function DialogTitle({ className, ...props }: DialogPrimitive.Title.Props): ReactElement {
  const resolvedClassName: DialogPrimitive.Title.Props['className'] =
    typeof className === 'function'
      ? (state) => cn('text-base leading-none font-semibold tracking-tight', className(state))
      : cn('text-base leading-none font-semibold tracking-tight', className);

  return (
    <DialogPrimitive.Title data-slot="dialog-title" className={resolvedClassName} {...props} />
  );
}

export function DialogDescription({
  className,
  ...props
}: DialogPrimitive.Description.Props): ReactElement {
  const resolvedClassName: DialogPrimitive.Description.Props['className'] =
    typeof className === 'function'
      ? (state) => cn('text-sm text-muted-foreground', className(state))
      : cn('text-sm text-muted-foreground', className);

  return (
    <DialogPrimitive.Description
      data-slot="dialog-description"
      className={resolvedClassName}
      {...props}
    />
  );
}
