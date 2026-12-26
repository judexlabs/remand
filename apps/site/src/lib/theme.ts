'use client';

import {
  createContext,
  createElement,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  useSyncExternalStore,
  type ReactElement,
  type ReactNode,
} from 'react';

const DEFAULT_THEME_STORAGE_KEY = 'rubric-theme';
const DARK_COLOR_SCHEME_QUERY = '(prefers-color-scheme: dark)';

export type ThemePreference = 'light' | 'dark' | 'system';

interface ThemeContextValue {
  readonly theme: ThemePreference;
  readonly resolvedTheme: 'light' | 'dark';
  readonly setTheme: (preference: ThemePreference) => void;
}

interface ThemeProviderProps {
  readonly children: ReactNode;
  readonly initialTheme?: ThemePreference;
  readonly storageKey?: string;
  readonly storage?: Pick<Storage, 'getItem' | 'setItem'> | null;
}

const ThemeContext = createContext<ThemeContextValue | null>(null);

function isThemePreference(value: string | null): value is ThemePreference {
  return value === 'light' || value === 'dark' || value === 'system';
}

function resolveDefaultStorage(): Storage | null {
  if (typeof window === 'undefined') {
    return null;
  }
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

function readSystemPrefersDark(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return window.matchMedia(DARK_COLOR_SCHEME_QUERY).matches;
}

function subscribeSystemTheme(onChange: () => void): () => void {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return () => {};
  }
  const mediaQuery = window.matchMedia(DARK_COLOR_SCHEME_QUERY);
  mediaQuery.addEventListener('change', onChange);
  return () => {
    mediaQuery.removeEventListener('change', onChange);
  };
}

function noopSubscribe(): () => void {
  return () => {};
}

export function readThemePreference(
  storage?: Pick<Storage, 'getItem'> | null,
  storageKey: string = DEFAULT_THEME_STORAGE_KEY,
): ThemePreference {
  const target = storage === undefined ? resolveDefaultStorage() : storage;
  if (target === null) {
    return 'system';
  }
  try {
    const stored = target.getItem(storageKey);
    return isThemePreference(stored) ? stored : 'system';
  } catch {
    return 'system';
  }
}

function tryPersistTheme(
  storage: Pick<Storage, 'setItem'>,
  storageKey: string,
  preference: ThemePreference,
): boolean {
  try {
    storage.setItem(storageKey, preference);
    return true;
  } catch {
    return false;
  }
}

export function writeThemePreference(
  preference: ThemePreference,
  storage?: Pick<Storage, 'setItem'> | null,
  storageKey: string = DEFAULT_THEME_STORAGE_KEY,
): void {
  const target = storage === undefined ? resolveDefaultStorage() : storage;
  if (target === null) {
    return;
  }
  // WHY: Best-effort theme persistence must not throw in private browsing or restricted iframes.
  tryPersistTheme(target, storageKey, preference);
}

export function resolveIsDark(preference: ThemePreference, systemPrefersDark: boolean): boolean {
  if (preference === 'dark') {
    return true;
  }
  if (preference === 'light') {
    return false;
  }
  return systemPrefersDark;
}

export function ThemeProvider({
  children,
  initialTheme,
  storageKey = DEFAULT_THEME_STORAGE_KEY,
  storage,
}: ThemeProviderProps): ReactElement {
  const [theme, setThemeState] = useState<ThemePreference>(initialTheme ?? 'system');
  const [hasHydratedStorage, setHasHydratedStorage] = useState(initialTheme !== undefined);
  const systemPrefersDark = useSyncExternalStore(
    theme === 'system' ? subscribeSystemTheme : noopSubscribe,
    readSystemPrefersDark,
    () => false,
  );
  const isDark = resolveIsDark(theme, systemPrefersDark);
  const resolvedTheme: 'light' | 'dark' = isDark ? 'dark' : 'light';

  useEffect(() => {
    if (initialTheme !== undefined) {
      setHasHydratedStorage(true);
      return;
    }
    setThemeState(readThemePreference(storage, storageKey));
    setHasHydratedStorage(true);
  }, [initialTheme, storage, storageKey]);

  useEffect(() => {
    if (!hasHydratedStorage || typeof document === 'undefined') {
      return;
    }
    document.documentElement.classList.toggle('dark', isDark);
    document.documentElement.style.colorScheme = resolvedTheme;
  }, [hasHydratedStorage, isDark, resolvedTheme]);

  const setTheme = useCallback(
    (preference: ThemePreference): void => {
      setThemeState(preference);
      writeThemePreference(preference, storage, storageKey);
    },
    [storage, storageKey],
  );

  const value = useMemo<ThemeContextValue>(
    () => ({ theme, resolvedTheme, setTheme }),
    [theme, resolvedTheme, setTheme],
  );

  return createElement(ThemeContext.Provider, { value }, children);
}

export function useTheme(): ThemeContextValue {
  const context = useContext(ThemeContext);
  if (context === null) {
    throw new Error('useTheme must be used within a ThemeProvider.');
  }
  return context;
}
