'use client';

import { MotionConfig, useReducedMotion, type Transition } from 'motion/react';
import {
  createContext,
  createElement,
  useCallback,
  useContext,
  useMemo,
  useState,
  useSyncExternalStore,
  type ReactElement,
  type ReactNode,
} from 'react';

const REDUCED_MOTION_QUERY = '(prefers-reduced-motion: reduce)';
const REDUCED_MOTION_TRANSITION: Transition = { duration: 0.01 };

interface ControllableOpenParams {
  readonly open?: boolean;
  readonly defaultOpen?: boolean;
  readonly onOpenChange?: (open: boolean) => void;
}

interface OverlayOpenContextValue {
  readonly open: boolean;
  readonly setOpen: (next: boolean) => void;
}

interface OverlayOpenProviderProps extends OverlayOpenContextValue {
  readonly children: ReactNode;
}

interface RubricMotionProviderProps {
  readonly children: ReactNode;
}

const OverlayOpenContext = createContext<OverlayOpenContextValue | null>(null);

function readMediaReducedMotion(): boolean | null {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return null;
  }
  return window.matchMedia(REDUCED_MOTION_QUERY).matches;
}

function subscribeMediaReducedMotion(onChange: () => void): () => void {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return () => {};
  }
  const mediaQuery = window.matchMedia(REDUCED_MOTION_QUERY);
  mediaQuery.addEventListener('change', onChange);
  return () => {
    mediaQuery.removeEventListener('change', onChange);
  };
}

export const RUBRIC_MOTION = {
  snappy: {
    type: 'spring',
    visualDuration: 0.18,
    bounce: 0.06,
  },
  tactile: {
    type: 'spring',
    visualDuration: 0.22,
    bounce: 0.16,
  },
  sheet: {
    type: 'spring',
    visualDuration: 0.26,
    bounce: 0.04,
  },
  fade: {
    duration: 0.14,
    ease: [0.16, 1, 0.3, 1],
  },
} as const satisfies Record<string, Transition>;

export function useRubricTransition(preset: Transition): Transition {
  const motionReducedMotion = useReducedMotion();
  // WHY: motion/react's useReducedMotion() latches once on (prefers-reduced-motion) without live updates.
  const mediaReducedMotion = useSyncExternalStore(
    subscribeMediaReducedMotion,
    readMediaReducedMotion,
    () => null,
  );
  const shouldReduceMotion = mediaReducedMotion ?? motionReducedMotion ?? false;
  return shouldReduceMotion ? REDUCED_MOTION_TRANSITION : preset;
}

export function useControllableOpen({
  open,
  defaultOpen = false,
  onOpenChange,
}: ControllableOpenParams): readonly [boolean, (next: boolean) => void] {
  const isControlled = open !== undefined;
  const [uncontrolledOpen, setUncontrolledOpen] = useState(defaultOpen);
  const currentOpen = isControlled ? open : uncontrolledOpen;

  const setOpen = useCallback(
    (next: boolean): void => {
      if (!isControlled) {
        setUncontrolledOpen(next);
      }
      onOpenChange?.(next);
    },
    [isControlled, onOpenChange],
  );

  return [currentOpen, setOpen] as const;
}

export function OverlayOpenProvider({
  open,
  setOpen,
  children,
}: OverlayOpenProviderProps): ReactElement {
  const value = useMemo<OverlayOpenContextValue>(() => ({ open, setOpen }), [open, setOpen]);
  return createElement(OverlayOpenContext.Provider, { value }, children);
}

export function useOverlayOpen(): OverlayOpenContextValue {
  const context = useContext(OverlayOpenContext);
  if (context === null) {
    throw new Error('useOverlayOpen must be used within an OverlayOpenProvider.');
  }
  return context;
}

export function RubricMotionProvider({ children }: RubricMotionProviderProps): ReactElement {
  return createElement(MotionConfig, { reducedMotion: 'user' }, children);
}
