import { SITE_CONFIG } from '@/config/site';
import { getCommonDictionary } from '@/i18n/dictionaries/common';
import type { Locale } from '@/i18n/locales';
import { toDocsPath } from '@/i18n/urls';
import { JudexMark } from './judex-mark';

export interface SiteFooterProps {
  readonly locale: Locale;
}

export function SiteFooter({ locale }: SiteFooterProps) {
  const dict = getCommonDictionary(locale);
  const orgHomeHref =
    locale === 'zh-cn' ? `${SITE_CONFIG.orgHomeUrl}/zh-cn` : SITE_CONFIG.orgHomeUrl;
  const inquestHref =
    locale === 'zh-cn' ? `${SITE_CONFIG.inquestUrl}/zh-cn` : SITE_CONFIG.inquestUrl;
  const privacyHref =
    locale === 'zh-cn' ? `${SITE_CONFIG.orgHomeUrl}/zh-cn/privacy` : SITE_CONFIG.privacyUrl;
  const inquestPrivacyHref =
    locale === 'zh-cn'
      ? `${SITE_CONFIG.orgHomeUrl}/zh-cn/privacy/inquest`
      : SITE_CONFIG.privacyExtensionUrl;

  const footerLinks = [
    { label: dict.brandName, href: orgHomeHref, external: true },
    { label: dict.nav.inquest, href: inquestHref, external: true },
    { label: dict.nav.docket, href: SITE_CONFIG.docketUrl, external: true },
    { label: dict.nav.docs, href: toDocsPath('', locale), external: false },
    { label: dict.nav.llmsTxt, href: '/llms.txt', external: false },
    { label: dict.nav.github, href: SITE_CONFIG.repoUrl, external: true },
    { label: dict.nav.privacy, href: privacyHref, external: true },
    { label: dict.nav.inquestPrivacy, href: inquestPrivacyHref, external: true },
    {
      label: SITE_CONFIG.emails.support,
      href: `mailto:${SITE_CONFIG.emails.support}`,
      external: false,
    },
  ] as const;

  return (
    <footer data-pagefind-ignore className="mt-auto border-t border-border bg-background">
      <div className="mx-auto flex w-full max-w-6xl flex-col gap-4 px-4 py-8 text-xs text-muted-foreground sm:flex-row sm:items-center sm:justify-between sm:px-6">
        <div className="flex shrink-0 items-center gap-2">
          <JudexMark size={18} />
          <span className="font-mono text-xs tracking-[0.04em] whitespace-nowrap text-muted-foreground tabular-nums">
            {dict.footer.copyright}
          </span>
        </div>

        <nav
          aria-label={dict.nav.footerAria}
          className="flex flex-wrap items-center gap-x-5 gap-y-2"
        >
          {footerLinks.map((link) => (
            <a
              key={link.href}
              href={link.href}
              target={link.external ? '_blank' : undefined}
              rel={link.external ? 'noopener noreferrer' : undefined}
              className="inline-flex min-h-8 items-center whitespace-nowrap text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
            >
              {link.label}
              {link.external && <span className="sr-only"> {dict.nav.externalHint}</span>}
            </a>
          ))}
        </nav>
      </div>
    </footer>
  );
}
