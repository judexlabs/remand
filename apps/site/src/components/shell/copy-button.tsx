import { AlertCircleIcon, CheckIcon, CopyIcon } from 'lucide-react';
import { AnimatePresence, motion } from 'motion/react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { Button, type ButtonProps } from '@/components/ui/button';
import { RUBRIC_MOTION, useRubricTransition } from '@/lib/motion';
import { cn } from '@/lib/utils';

export interface CopyButtonProps {
  readonly text: string;
  readonly label?: string;
  readonly copiedLabel?: string;
  readonly errorLabel?: string;
  readonly className?: string;
  readonly size?: ButtonProps['size'];
  readonly variant?: ButtonProps['variant'];
  readonly writeText?: (text: string) => Promise<void>;
}

type CopyStatus = 'idle' | 'copied' | 'error';

const FEEDBACK_RESET_MS = 2000;

async function defaultWriteText(text: string): Promise<void> {
  if (typeof navigator === 'undefined' || !navigator.clipboard?.writeText) {
    throw new Error('Clipboard API unavailable');
  }

  await navigator.clipboard.writeText(text);
}

export function CopyButton({
  text,
  label = 'Copy',
  copiedLabel = 'Copied',
  errorLabel = 'Copy failed',
  className,
  size = 'sm',
  variant = 'outline',
  writeText = defaultWriteText,
}: CopyButtonProps) {
  const [status, setStatus] = useState<CopyStatus>('idle');
  const [announcement, setAnnouncement] = useState('');
  const resetTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const announceToggleRef = useRef(false);
  const isMountedRef = useRef(true);
  const iconTransition = useRubricTransition(RUBRIC_MOTION.tactile);
  const popoverTransition = useRubricTransition(RUBRIC_MOTION.fade);

  useEffect(() => {
    isMountedRef.current = true;

    return () => {
      isMountedRef.current = false;

      if (resetTimerRef.current !== null) {
        clearTimeout(resetTimerRef.current);
        resetTimerRef.current = null;
      }
    };
  }, []);

  const scheduleReset = useCallback((): void => {
    if (resetTimerRef.current !== null) {
      clearTimeout(resetTimerRef.current);
    }

    resetTimerRef.current = setTimeout(() => {
      resetTimerRef.current = null;

      if (isMountedRef.current) {
        setStatus('idle');
        setAnnouncement('');
      }
    }, FEEDBACK_RESET_MS);
  }, []);

  const announceMessage = useCallback((message: string): void => {
    // WHY: Toggle a trailing NBSP so screen readers re-announce identical consecutive copy results.
    const suffix = announceToggleRef.current ? '\u00A0' : '';
    announceToggleRef.current = !announceToggleRef.current;
    setAnnouncement(`${message}${suffix}`);
  }, []);

  const handleCopy = useCallback(async (): Promise<void> => {
    try {
      await writeText(text);

      if (!isMountedRef.current) {
        return;
      }

      setStatus('copied');
      announceMessage(copiedLabel);
      scheduleReset();
    } catch {
      if (!isMountedRef.current) {
        return;
      }

      setStatus('error');
      announceMessage(errorLabel);
      scheduleReset();
    }
  }, [announceMessage, copiedLabel, errorLabel, scheduleReset, text, writeText]);

  return (
    <span className="relative inline-flex shrink-0 items-center">
      <Button
        type="button"
        variant={variant}
        size={size}
        data-copy-status={status}
        onClick={() => {
          void handleCopy();
        }}
        className={cn('font-mono text-xs', className)}
      >
        <AnimatePresence mode="wait" initial={false}>
          <motion.span
            key={status}
            initial={{ opacity: 0, scale: 0.72 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.72 }}
            transition={iconTransition}
            className="inline-flex items-center justify-center"
          >
            {status === 'copied' ? (
              <CheckIcon className="size-3.5" aria-hidden="true" />
            ) : status === 'error' ? (
              <AlertCircleIcon className="size-3.5" aria-hidden="true" />
            ) : (
              <CopyIcon className="size-3.5" aria-hidden="true" />
            )}
          </motion.span>
        </AnimatePresence>
        <span>{label}</span>
      </Button>
      <span
        role="status"
        aria-live="polite"
        aria-atomic="true"
        className="pointer-events-none absolute top-full right-0 z-20 mt-1.5"
      >
        <AnimatePresence initial={false}>
          {status !== 'idle' ? (
            <motion.span
              key={status}
              initial={{ opacity: 0, y: -2 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -2 }}
              transition={popoverTransition}
              className={cn(
                'inline-block rounded-md border border-border bg-popover px-2 py-0.5 font-mono text-xs whitespace-nowrap shadow-sm select-none',
                status === 'error' ? 'text-destructive' : 'text-popover-foreground',
              )}
            >
              {announcement}
            </motion.span>
          ) : null}
        </AnimatePresence>
      </span>
    </span>
  );
}
