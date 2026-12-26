import { ThemeSwitcher as RubricThemeSwitcher } from '@/components/rubric/docs/theme-switcher';
import { getCommonDictionary } from '@/i18n/dictionaries/common';
import type { Locale } from '@/i18n/locales';
import { useTheme } from './theme-provider';

export interface ThemeSwitcherProps {
  readonly locale: Locale;
}

export function ThemeSwitcher({ locale }: ThemeSwitcherProps) {
  const { theme, setTheme } = useTheme();
  const dict = getCommonDictionary(locale).theme;

  return (
    <RubricThemeSwitcher
      value={theme}
      onValueChange={setTheme}
      labels={{
        ariaLabel: dict.ariaLabel,
        label: dict.label,
        light: dict.light,
        dark: dict.dark,
        system: dict.system,
      }}
    />
  );
}
