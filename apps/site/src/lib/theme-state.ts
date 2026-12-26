export type ThemePreference = 'system' | 'light' | 'dark';

export const THEME_STORAGE_KEY = 'judex-theme';

export const THEME_INIT_SCRIPT = [
  '(function(){',
  'var d=document.documentElement;',
  'var p="system";',
  'try{var s=localStorage.getItem(\'judex-theme\');if(s==="light"||s==="dark")p=s;}catch(e){}',
  'var m=typeof window.matchMedia==="function"&&window.matchMedia("(prefers-color-scheme: dark)").matches;',
  'var k=p==="dark"||(p!=="light"&&m);',
  "d.classList.toggle('dark',k);",
  'd.style.colorScheme=k?"dark":"light";',
  '})();',
].join('');

export function readThemePreference(storage?: Pick<Storage, 'getItem'> | null): ThemePreference {
  if (storage === null) {
    return 'system';
  }

  try {
    const target = storage ?? (typeof window === 'undefined' ? null : window.localStorage);

    if (target === null) {
      return 'system';
    }

    const raw = target.getItem(THEME_STORAGE_KEY);

    if (raw === 'light' || raw === 'dark') {
      return raw;
    }
  } catch {
    return 'system';
  }

  return 'system';
}

export function writeThemePreference(
  pref: ThemePreference,
  storage?: Pick<Storage, 'setItem' | 'removeItem'> | null,
): void {
  if (storage === null) {
    return;
  }

  try {
    const target = storage ?? (typeof window === 'undefined' ? null : window.localStorage);

    if (target === null) {
      return;
    }

    if (pref === 'system') {
      target.removeItem(THEME_STORAGE_KEY);
    } else {
      target.setItem(THEME_STORAGE_KEY, pref);
    }
  } catch {
    return;
  }
}

export function resolveIsDark(pref: ThemePreference, prefersDark: boolean): boolean {
  if (pref === 'light') {
    return false;
  }

  if (pref === 'dark') {
    return true;
  }

  return prefersDark;
}
