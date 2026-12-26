import { GlobeIcon } from 'lucide-react';
import { buttonVariants } from '@/components/ui/button';
import { getCommonDictionary } from '@/i18n/dictionaries/common';
import { stripLocalePrefix, type Locale } from '@/i18n/locales';
import { toSitePath } from '@/i18n/urls';
import { cn } from '@/lib/utils';

export interface LocaleSwitcherProps {
  readonly locale: Locale;
  readonly pathname: string;
  readonly className?: string;
}

export function LocaleSwitcher({ locale, pathname, className }: LocaleSwitcherProps) {
  const dict = getCommonDictionary(locale);
  const targetLocale: Locale = locale === 'en' ? 'zh-cn' : 'en';
  const cleanPath = stripLocalePrefix(pathname);
  const targetHref = toSitePath(cleanPath === '/404' ? '/' : cleanPath, targetLocale);
  const targetHrefLang = targetLocale === 'en' ? 'en' : 'zh-Hans';

  return (
    <a
      href={targetHref}
      hrefLang={targetHrefLang}
      lang={targetHrefLang}
      aria-label={dict.locale.switchAria}
      title={dict.locale.targetLabel}
      className={cn(
        buttonVariants({ variant: 'ghost', size: 'sm' }),
        'gap-1.5 font-mono text-xs text-muted-foreground hover:text-foreground',
        className,
      )}
    >
      <GlobeIcon className="size-3.5" aria-hidden="true" />
      <span>{dict.locale.targetShort}</span>
    </a>
  );
}
