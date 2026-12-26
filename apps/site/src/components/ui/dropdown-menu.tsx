'use client';

import { Menu as MenuPrimitive } from '@base-ui/react/menu';
import { CheckIcon } from 'lucide-react';
import { AnimatePresence, motion } from 'motion/react';
import {
  createContext,
  useCallback,
  useContext,
  useLayoutEffect,
  useRef,
  type ComponentProps,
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

const MenuActionsContext = createContext<RefObject<MenuPrimitive.Root.Actions | null> | null>(null);

const MENU_CONTENT_CLASS = [
  'min-w-36 overflow-x-hidden overflow-y-auto rounded-lg border border-border bg-popover p-1 text-popover-foreground shadow-md outline-none',
  'max-h-[var(--available-height)] origin-[var(--transform-origin)]',
  'data-[closed]:pointer-events-none',
].join(' ');

const MENU_ITEM_CLASS = [
  'relative flex cursor-default items-center gap-2 rounded-md px-2 py-1.5 text-sm outline-none select-none',
  'data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground',
  'data-[disabled]:pointer-events-none data-[disabled]:opacity-50',
  'data-[inset]:pl-8',
  'data-[variant=destructive]:text-destructive data-[variant=destructive]:data-[highlighted]:bg-destructive/10 data-[variant=destructive]:data-[highlighted]:text-destructive',
  "[&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
].join(' ');

const MENU_INDICATOR_ITEM_CLASS = [
  'relative flex cursor-default items-center gap-2 rounded-md py-1.5 pr-8 pl-2 text-sm outline-none select-none',
  'data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground',
  'data-[disabled]:pointer-events-none data-[disabled]:opacity-50',
  'data-[inset]:pl-8',
  "[&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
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

export function DropdownMenu<Payload = unknown>({
  open,
  defaultOpen,
  onOpenChange,
  actionsRef,
  ...props
}: MenuPrimitive.Root.Props<Payload>): ReactElement {
  const internalActionsRef = useRef<MenuPrimitive.Root.Actions | null>(null);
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
    NonNullable<MenuPrimitive.Root.Props<Payload>['onOpenChange']>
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
    <MenuActionsContext.Provider value={internalActionsRef}>
      <OverlayOpenProvider open={currentOpen} setOpen={setCurrentOpen}>
        <MenuPrimitive.Root
          open={currentOpen}
          onOpenChange={handleOpenChange}
          actionsRef={internalActionsRef}
          {...props}
        />
      </OverlayOpenProvider>
    </MenuActionsContext.Provider>
  );
}

export function DropdownMenuTrigger(props: MenuPrimitive.Trigger.Props): ReactElement {
  return <MenuPrimitive.Trigger data-slot="dropdown-menu-trigger" {...props} />;
}

export type DropdownMenuContentProps = MenuPrimitive.Popup.Props &
  Pick<MenuPrimitive.Positioner.Props, 'align' | 'alignOffset' | 'side' | 'sideOffset'>;

export function DropdownMenuContent({
  className,
  align = 'start',
  alignOffset = 0,
  side = 'bottom',
  sideOffset = 4,
  ...props
}: DropdownMenuContentProps): ReactElement {
  const { open } = useOverlayOpen();
  const actionsRef = useContext(MenuActionsContext);
  const snappyTransition = useRubricTransition(RUBRIC_MOTION.snappy);
  const lastPositionStyleRef = useRef<CSSProperties | null>(null);
  const openRef = useRef(open);
  openRef.current = open;

  const handleExitComplete = useCallback((): void => {
    if (!openRef.current) {
      actionsRef?.current?.unmount();
    }
  }, [actionsRef]);

  const resolvedClassName: MenuPrimitive.Popup.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(MENU_CONTENT_CLASS, className(state))
      : cn(MENU_CONTENT_CLASS, className);

  return (
    <AnimatePresence onExitComplete={handleExitComplete}>
      {open ? (
        <MenuPrimitive.Portal key="dropdown-menu-portal" keepMounted>
          <MenuPrimitive.Positioner
            data-slot="dropdown-menu-positioner"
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
            <MenuPrimitive.Popup
              data-slot="dropdown-menu-content"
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
          </MenuPrimitive.Positioner>
        </MenuPrimitive.Portal>
      ) : null}
    </AnimatePresence>
  );
}

export function DropdownMenuGroup(props: MenuPrimitive.Group.Props): ReactElement {
  return <MenuPrimitive.Group data-slot="dropdown-menu-group" {...props} />;
}

export type DropdownMenuLabelProps = MenuPrimitive.GroupLabel.Props & {
  readonly inset?: boolean;
};

export function DropdownMenuLabel({
  className,
  inset = false,
  ...props
}: DropdownMenuLabelProps): ReactElement {
  const resolvedClassName: MenuPrimitive.GroupLabel.Props['className'] =
    typeof className === 'function'
      ? (state) =>
          cn(
            'px-2 py-1.5 text-xs font-medium text-muted-foreground data-[inset]:pl-8',
            className(state),
          )
      : cn('px-2 py-1.5 text-xs font-medium text-muted-foreground data-[inset]:pl-8', className);

  return (
    <MenuPrimitive.GroupLabel
      data-slot="dropdown-menu-label"
      data-inset={inset ? '' : undefined}
      className={resolvedClassName}
      {...props}
    />
  );
}

export type DropdownMenuItemProps = MenuPrimitive.Item.Props & {
  readonly inset?: boolean;
  readonly variant?: 'default' | 'destructive';
};

export function DropdownMenuItem({
  className,
  inset = false,
  variant = 'default',
  ...props
}: DropdownMenuItemProps): ReactElement {
  const resolvedClassName: MenuPrimitive.Item.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(MENU_ITEM_CLASS, className(state))
      : cn(MENU_ITEM_CLASS, className);

  return (
    <MenuPrimitive.Item
      data-slot="dropdown-menu-item"
      data-inset={inset ? '' : undefined}
      data-variant={variant}
      className={resolvedClassName}
      {...props}
    />
  );
}

export type DropdownMenuCheckboxItemProps = MenuPrimitive.CheckboxItem.Props & {
  readonly inset?: boolean;
};

export function DropdownMenuCheckboxItem({
  className,
  children,
  inset = false,
  ...props
}: DropdownMenuCheckboxItemProps): ReactElement {
  const resolvedClassName: MenuPrimitive.CheckboxItem.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(MENU_INDICATOR_ITEM_CLASS, className(state))
      : cn(MENU_INDICATOR_ITEM_CLASS, className);

  return (
    <MenuPrimitive.CheckboxItem
      data-slot="dropdown-menu-checkbox-item"
      data-inset={inset ? '' : undefined}
      className={resolvedClassName}
      {...props}
    >
      <span
        data-slot="dropdown-menu-checkbox-item-indicator"
        className="pointer-events-none absolute right-2 flex items-center justify-center"
      >
        <MenuPrimitive.CheckboxItemIndicator>
          <CheckIcon className="size-4" aria-hidden="true" />
        </MenuPrimitive.CheckboxItemIndicator>
      </span>
      {children}
    </MenuPrimitive.CheckboxItem>
  );
}

export function DropdownMenuRadioGroup<Value = unknown>(
  props: MenuPrimitive.RadioGroup.Props<Value>,
): ReactElement {
  return <MenuPrimitive.RadioGroup data-slot="dropdown-menu-radio-group" {...props} />;
}

export type DropdownMenuRadioItemProps = MenuPrimitive.RadioItem.Props & {
  readonly inset?: boolean;
};

export function DropdownMenuRadioItem({
  className,
  children,
  inset = false,
  ...props
}: DropdownMenuRadioItemProps): ReactElement {
  const resolvedClassName: MenuPrimitive.RadioItem.Props['className'] =
    typeof className === 'function'
      ? (state) => cn(MENU_INDICATOR_ITEM_CLASS, className(state))
      : cn(MENU_INDICATOR_ITEM_CLASS, className);

  return (
    <MenuPrimitive.RadioItem
      data-slot="dropdown-menu-radio-item"
      data-inset={inset ? '' : undefined}
      className={resolvedClassName}
      {...props}
    >
      <span
        data-slot="dropdown-menu-radio-item-indicator"
        className="pointer-events-none absolute right-2 flex items-center justify-center"
      >
        <MenuPrimitive.RadioItemIndicator>
          <CheckIcon className="size-4" aria-hidden="true" />
        </MenuPrimitive.RadioItemIndicator>
      </span>
      {children}
    </MenuPrimitive.RadioItem>
  );
}

export function DropdownMenuSeparator({
  className,
  ...props
}: MenuPrimitive.Separator.Props): ReactElement {
  const resolvedClassName: MenuPrimitive.Separator.Props['className'] =
    typeof className === 'function'
      ? (state) => cn('-mx-1 my-1 h-px bg-border', className(state))
      : cn('-mx-1 my-1 h-px bg-border', className);

  return (
    <MenuPrimitive.Separator
      data-slot="dropdown-menu-separator"
      className={resolvedClassName}
      {...props}
    />
  );
}

export function DropdownMenuShortcut({
  className,
  ...props
}: ComponentProps<'span'>): ReactElement {
  return (
    <span
      data-slot="dropdown-menu-shortcut"
      className={cn('ml-auto font-mono text-xs tracking-wider text-muted-foreground', className)}
      {...props}
    />
  );
}
