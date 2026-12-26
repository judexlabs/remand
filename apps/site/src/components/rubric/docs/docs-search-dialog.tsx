'use client';

import { LoaderCircleIcon, SearchIcon } from 'lucide-react';
import { motion } from 'motion/react';
import {
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent,
  type ReactElement,
  type ReactNode,
} from 'react';
import { normalizeSafeDocsUrl } from '@/components/rubric/docs/search-helpers';
import { Badge } from '@/components/ui/badge';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Kbd } from '@/components/ui/kbd';
import { RUBRIC_MOTION, useRubricTransition } from '@/lib/motion';
import { cn } from '@/lib/utils';

type SearchStatus = 'idle' | 'loading' | 'results' | 'empty' | 'unavailable';

export interface DocsSearchResult {
  readonly id: string;
  readonly url: string;
  readonly title: string;
  readonly badge?: string;
  readonly excerpt?: ReactNode;
}

export interface DocsSearchDialogLabels {
  readonly title?: string;
  readonly placeholder?: string;
  readonly emptyPrompt?: string;
  readonly loading?: string;
  readonly noResults?: string;
  readonly unavailable?: string;
  readonly closeLabel?: string;
  readonly navigateHint?: string;
  readonly selectHint?: string;
  readonly closeHint?: string;
}

export interface DocsSearchDialogProps {
  readonly open: boolean;
  readonly onOpenChange: (open: boolean) => void;
  readonly onSearch: (query: string) => Promise<readonly DocsSearchResult[]>;
  readonly onNavigate?: (url: string) => void;
  readonly labels?: DocsSearchDialogLabels;
}

const DEFAULT_LABELS = {
  title: 'Search documentation',
  placeholder: 'Search guides and components...',
  emptyPrompt: 'Type to search documentation.',
  loading: 'Searching...',
  noResults: 'No matching documents found.',
  unavailable: 'Search is currently unavailable.',
  closeLabel: 'Close search',
  navigateHint: 'Navigate',
  selectHint: 'Select',
  closeHint: 'Close',
} as const;

export function DocsSearchDialog({
  open,
  onOpenChange,
  onSearch,
  onNavigate,
  labels,
}: DocsSearchDialogProps): ReactElement {
  const listboxId = useId();
  const activeBarId = useId();
  const activeBarTransition = useRubricTransition(RUBRIC_MOTION.snappy);
  const [query, setQuery] = useState('');
  const [results, setResults] = useState<readonly DocsSearchResult[]>([]);
  const [status, setStatus] = useState<SearchStatus>('idle');
  const [activeIndex, setActiveIndex] = useState(0);
  const requestIdRef = useRef(0);

  const titleLabel = labels?.title ?? DEFAULT_LABELS.title;
  const placeholderLabel = labels?.placeholder ?? DEFAULT_LABELS.placeholder;
  const emptyPromptLabel = labels?.emptyPrompt ?? DEFAULT_LABELS.emptyPrompt;
  const loadingLabel = labels?.loading ?? DEFAULT_LABELS.loading;
  const noResultsLabel = labels?.noResults ?? DEFAULT_LABELS.noResults;
  const unavailableLabel = labels?.unavailable ?? DEFAULT_LABELS.unavailable;
  const closeLabel = labels?.closeLabel ?? DEFAULT_LABELS.closeLabel;
  const navigateHint = labels?.navigateHint ?? DEFAULT_LABELS.navigateHint;
  const selectHint = labels?.selectHint ?? DEFAULT_LABELS.selectHint;
  const closeHint = labels?.closeHint ?? DEFAULT_LABELS.closeHint;

  useEffect(() => {
    if (!open) {
      requestIdRef.current += 1;
      setQuery('');
      setResults([]);
      setActiveIndex(0);
      setStatus('idle');
    }
  }, [open]);

  const runSearch = useCallback(
    async (rawQuery: string): Promise<void> => {
      const trimmed = rawQuery.trim();
      const requestId = requestIdRef.current + 1;
      requestIdRef.current = requestId;

      if (trimmed.length === 0) {
        setResults([]);
        setActiveIndex(0);
        setStatus('idle');
        return;
      }

      setStatus('loading');

      try {
        const rawResults = await onSearch(trimmed);
        if (requestIdRef.current !== requestId) {
          return;
        }
        const safeResults = rawResults.map((item) => ({
          ...item,
          url: normalizeSafeDocsUrl(item.url),
        }));
        setResults(safeResults);
        setActiveIndex(0);
        setStatus(safeResults.length > 0 ? 'results' : 'empty');
      } catch {
        if (requestIdRef.current === requestId) {
          setResults([]);
          setActiveIndex(0);
          setStatus('unavailable');
        }
      }
    },
    [onSearch],
  );

  const navigateToResult = useCallback(
    (url: string): void => {
      const safeUrl = normalizeSafeDocsUrl(url);
      onOpenChange(false);

      if (onNavigate !== undefined) {
        onNavigate(safeUrl);
        return;
      }

      if (typeof window !== 'undefined') {
        window.location.assign(safeUrl);
      }
    },
    [onNavigate, onOpenChange],
  );

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>): void => {
    if (event.nativeEvent.isComposing || status !== 'results' || results.length === 0) {
      return;
    }

    if (event.key === 'ArrowDown') {
      event.preventDefault();
      setActiveIndex((prev) => (prev + 1) % results.length);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      setActiveIndex((prev) => (prev - 1 + results.length) % results.length);
    } else if (event.key === 'Enter') {
      const selected = results[activeIndex] ?? results[0];
      if (selected !== undefined) {
        event.preventDefault();
        navigateToResult(selected.url);
      }
    }
  };

  const handleResultClick = (event: MouseEvent<HTMLAnchorElement>, url: string): void => {
    if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) {
      return;
    }
    event.preventDefault();
    navigateToResult(url);
  };

  const statusText =
    status === 'unavailable'
      ? unavailableLabel
      : status === 'loading'
        ? loadingLabel
        : status === 'empty'
          ? noResultsLabel
          : emptyPromptLabel;

  const activeResult = status === 'results' ? results[activeIndex] : undefined;

  useEffect(() => {
    if (activeResult === undefined) {
      return;
    }
    document
      .getElementById(`${listboxId}-${activeResult.id}`)
      ?.scrollIntoView?.({ block: 'nearest' });
  }, [activeResult, listboxId]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        showCloseButton={false}
        data-slot="docs-search-dialog"
        data-pagefind-ignore
        className="mt-[10vh] max-w-[38rem] gap-0 self-start overflow-hidden p-0 sm:max-w-[38rem]"
      >
        <DialogTitle className="sr-only">{titleLabel}</DialogTitle>
        <DialogDescription className="sr-only">{emptyPromptLabel}</DialogDescription>

        <div className="flex items-center gap-2.5 border-b border-border px-4">
          {status === 'loading' ? (
            <LoaderCircleIcon
              className="size-4 shrink-0 animate-spin text-muted-foreground"
              aria-hidden="true"
            />
          ) : (
            <SearchIcon className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          )}
          <Input
            type="search"
            role="combobox"
            autoFocus
            value={query}
            aria-expanded={status === 'results'}
            aria-autocomplete="list"
            aria-controls={status === 'results' ? listboxId : undefined}
            aria-activedescendant={
              activeResult !== undefined ? `${listboxId}-${activeResult.id}` : undefined
            }
            aria-label={titleLabel}
            autoComplete="off"
            spellCheck={false}
            placeholder={placeholderLabel}
            onKeyDown={handleKeyDown}
            onChange={(event) => {
              const nextValue = event.target.value;
              setQuery(nextValue);
              void runSearch(nextValue);
            }}
            className="h-13 flex-1 rounded-none border-0 bg-transparent px-0 text-[0.9375rem] shadow-none focus-visible:ring-0"
          />
          <button
            type="button"
            aria-label={closeLabel}
            onClick={() => {
              onOpenChange(false);
            }}
            className="inline-flex min-h-7 min-w-7 shrink-0 cursor-pointer items-center justify-center rounded-md border border-border bg-muted px-1.5 font-mono text-[0.6875rem] text-muted-foreground transition-colors duration-[var(--duration-fast)] ease-[var(--ease-out)] hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/45"
          >
            Esc
          </button>
        </div>

        <div className="rubric-scroll max-h-[min(60vh,26rem)] overflow-y-auto p-2">
          {status === 'results' ? (
            <ul
              id={listboxId}
              role="listbox"
              aria-label={titleLabel}
              className="flex flex-col gap-0.5"
            >
              {results.map((result, index) => {
                const selected = index === activeIndex;

                return (
                  <li
                    key={result.id}
                    id={`${listboxId}-${result.id}`}
                    role="option"
                    aria-selected={selected}
                    onMouseEnter={() => {
                      setActiveIndex(index);
                    }}
                    className="relative"
                  >
                    {selected ? (
                      <motion.span
                        layoutId={activeBarId}
                        transition={activeBarTransition}
                        aria-hidden="true"
                        data-slot="docs-search-active-bar"
                        className="pointer-events-none absolute inset-y-1 left-0 z-10 w-0.5 rounded-full bg-foreground"
                      />
                    ) : null}
                    <a
                      href={result.url}
                      tabIndex={-1}
                      onClick={(event) => {
                        handleResultClick(event, result.url);
                      }}
                      className={cn(
                        'flex flex-col gap-1 rounded-md px-3 py-2.5 text-start text-foreground transition-colors duration-[var(--duration-fast)] ease-[var(--ease-out)]',
                        selected ? 'bg-muted' : 'hover:bg-muted/60',
                      )}
                    >
                      <span className="flex items-center justify-between gap-2">
                        <span className="text-sm leading-snug font-semibold">{result.title}</span>
                        {result.badge !== undefined ? (
                          <Badge variant="outline" className="font-mono text-[0.6875rem]">
                            {result.badge}
                          </Badge>
                        ) : null}
                      </span>
                      {result.excerpt !== undefined && result.excerpt !== null ? (
                        <span className="line-clamp-2 text-[0.8125rem] leading-relaxed text-muted-foreground">
                          {result.excerpt}
                        </span>
                      ) : null}
                    </a>
                  </li>
                );
              })}
            </ul>
          ) : (
            <p
              role="status"
              aria-live="polite"
              className="px-3 py-8 text-center text-sm text-muted-foreground"
            >
              {statusText}
            </p>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-x-4 gap-y-1.5 border-t border-border bg-muted/40 px-4 py-2.5 text-xs text-muted-foreground">
          <span className="inline-flex items-center gap-1.5">
            <Kbd>↑↓</Kbd>
            <span>{navigateHint}</span>
          </span>
          <span className="inline-flex items-center gap-1.5">
            <Kbd>↵</Kbd>
            <span>{selectHint}</span>
          </span>
          <span className="inline-flex items-center gap-1.5">
            <Kbd>Esc</Kbd>
            <span>{closeHint}</span>
          </span>
        </div>
      </DialogContent>
    </Dialog>
  );
}
