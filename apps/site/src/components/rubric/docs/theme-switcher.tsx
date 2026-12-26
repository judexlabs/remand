'use client';

import { MonitorIcon, MoonIcon, SunIcon } from 'lucide-react';
import type { ReactElement } from 'react';
import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import type { ThemePreference } from '@/lib/theme';

export interface ThemeSwitcherLabels {
  readonly ariaLabel?: string;
  readonly label?: string;
  readonly light?: string;
  readonly dark?: string;
  readonly system?: string;
}

export interface ThemeSwitcherProps {
  readonly value: ThemePreference;
  readonly onValueChange: (next: ThemePreference) => void;
  readonly labels?: ThemeSwitcherLabels;
  readonly className?: string;
}

const DEFAULT_LABELS = {
  ariaLabel: 'Switch theme',
  label: 'Theme',
  light: 'Light',
  dark: 'Dark',
  system: 'System',
} as const;

function isThemePreference(value: unknown): value is ThemePreference {
  return value === 'light' || value === 'dark' || value === 'system';
}

export function ThemeSwitcher({
  value,
  onValueChange,
  labels,
  className,
}: ThemeSwitcherProps): ReactElement {
  const ariaLabel = labels?.ariaLabel ?? DEFAULT_LABELS.ariaLabel;
  const label = labels?.label ?? DEFAULT_LABELS.label;
  const lightLabel = labels?.light ?? DEFAULT_LABELS.light;
  const darkLabel = labels?.dark ?? DEFAULT_LABELS.dark;
  const systemLabel = labels?.system ?? DEFAULT_LABELS.system;

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label={ariaLabel}
            title={label}
            className={className}
          />
        }
      >
        {value === 'light' ? (
          <SunIcon className="size-4" aria-hidden="true" />
        ) : value === 'dark' ? (
          <MoonIcon className="size-4" aria-hidden="true" />
        ) : (
          <MonitorIcon className="size-4" aria-hidden="true" />
        )}
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto min-w-36">
        <DropdownMenuRadioGroup
          aria-label={label}
          value={value}
          onValueChange={(nextValue) => {
            if (isThemePreference(nextValue)) {
              onValueChange(nextValue);
            }
          }}
        >
          <DropdownMenuRadioItem value="light" closeOnClick>
            <SunIcon className="size-4" aria-hidden="true" />
            <span>{lightLabel}</span>
          </DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="dark" closeOnClick>
            <MoonIcon className="size-4" aria-hidden="true" />
            <span>{darkLabel}</span>
          </DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="system" closeOnClick>
            <MonitorIcon className="size-4" aria-hidden="true" />
            <span>{systemLabel}</span>
          </DropdownMenuRadioItem>
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
