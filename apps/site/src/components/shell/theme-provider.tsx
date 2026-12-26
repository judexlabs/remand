import { useMemo, type ReactNode } from 'react';
import { ThemeProvider as RubricThemeProvider, useTheme, type ThemePreference } from '@/lib/theme';
import { THEME_STORAGE_KEY } from '@/lib/theme-state';

export type { ThemePreference };
export { useTheme };

export interface ThemeProviderProps {
  readonly children: ReactNode;
  readonly initialTheme?: ThemePreference;
  readonly storage?: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> | null;
}

function wrapStorageForSystemRemoval(
  target: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>,
): Pick<Storage, 'getItem' | 'setItem'> {
  return {
    getItem(key) {
      return target.getItem(key);
    },
    setItem(key, value) {
      // WHY: Keep judex-theme removed on 'system' instead of storing a string literal.
      if (value === 'system') {
        target.removeItem(key);
        return;
      }
      target.setItem(key, value);
    },
  };
}

export function ThemeProvider({ children, initialTheme, storage }: ThemeProviderProps) {
  const adaptedStorage = useMemo(() => {
    if (storage === null) {
      return null;
    }
    if (storage !== undefined) {
      return wrapStorageForSystemRemoval(storage);
    }
    if (typeof window === 'undefined') {
      return undefined;
    }
    try {
      return wrapStorageForSystemRemoval(window.localStorage);
    } catch {
      return null;
    }
  }, [storage]);

  return (
    <RubricThemeProvider
      initialTheme={initialTheme}
      storageKey={THEME_STORAGE_KEY}
      storage={adaptedStorage}
    >
      {children}
    </RubricThemeProvider>
  );
}
