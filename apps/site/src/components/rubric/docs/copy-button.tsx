'use client';

import { AlertCircle, Check, Copy } from 'lucide-react';
import { AnimatePresence, motion } from 'motion/react';
import { useCallback, useEffect, useRef, useState, type ReactElement } from 'react';
import { Button, type ButtonProps } from '@/components/ui/button';
import { RUBRIC_MOTION, useRubricTransition } from '@/lib/motion';
import { cn } from '@/lib/utils';

type CopyStatus = 'idle' | 'copied' | 'error';

const RESET_DELAY_MS = 2000;

export interface CopyButtonProps {
  readonly text: string;
  readonly label?: string;
  readonly copiedLabel?: string;
  readonly errorLabel?: string;
  readonly className?: string;
  readonly size?: ButtonProps['size'];
  readonly variant?: ButtonProps['variant'];
  readonly writeText?: (value: string) => Promise<void>;
}

async function writeToClipboard(
  text: string,
  customWriteText?: (value: string) => Promise<void>,
): Promise<void> {
  if (customWriteText !== undefined) {
    await customWriteText(text);
    return;
  }
  if (typeof navigator === 'undefined' || !navigator.clipboard?.writeText) {
    throw new Error('Clipboard API is unavailable');
  }
  await navigator.clipboard.writeText(text);
}

export function CopyButton({
  text,
  label = 'Copy code',
  copiedLabel = 'Copied',
  errorLabel = 'Copy failed',
  className,
  size = 'icon-sm',
  variant = 'ghost',
  writeText,
}: CopyButtonProps): ReactElement {
  const [status, setStatus] = useState<CopyStatus>('idle');
  const [announcement, setAnnouncement] = useState('');
  const resetTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const announceToggleRef = useRef(false);
  const mountedRef = useRef(true);
  const iconTransition = useRubricTransition(RUBRIC_MOTION.tactile);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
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
      if (mountedRef.current) {
        setStatus('idle');
        setAnnouncement('');
      }
    }, RESET_DELAY_MS);
  }, []);

  const announceMessage = useCallback((message: string): void => {
    // WHY: Toggle a trailing NBSP so screen readers re-announce identical consecutive copy results.
    const suffix = announceToggleRef.current ? '\u00A0' : '';
    announceToggleRef.current = !announceToggleRef.current;
    setAnnouncement(`${message}${suffix}`);
  }, []);

  const handleCopy = useCallback(async (): Promise<void> => {
    try {
      await writeToClipboard(text, writeText);
      if (!mountedRef.current) {
        return;
      }
      setStatus('copied');
      announceMessage(copiedLabel);
      scheduleReset();
    } catch {
      if (!mountedRef.current) {
        return;
      }
      setStatus('error');
      announceMessage(errorLabel);
      scheduleReset();
    }
  }, [announceMessage, copiedLabel, errorLabel, scheduleReset, text, writeText]);

  const accessibleLabel =
    status === 'copied' ? copiedLabel : status === 'error' ? errorLabel : label;

  return (
    <span className={cn('inline-flex shrink-0 items-center', className)}>
      <Button
        type="button"
        size={size}
        variant={variant}
        aria-label={accessibleLabel}
        data-copy-status={status}
        onClick={() => {
          void handleCopy();
        }}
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
              <Check aria-hidden="true" />
            ) : status === 'error' ? (
              <AlertCircle aria-hidden="true" />
            ) : (
              <Copy aria-hidden="true" />
            )}
          </motion.span>
        </AnimatePresence>
      </Button>
      <span role="status" aria-live="polite" aria-atomic="true" className="sr-only">
        {announcement}
      </span>
    </span>
  );
}
