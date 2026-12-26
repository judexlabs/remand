import { ArrowRightIcon } from 'lucide-react';
import { RemandInstaller } from '@/components/sections/remand-installer';
import { Badge } from '@/components/ui/badge';
import { buttonVariants } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import {
  REMAND_EXIT_CODES,
  REMAND_PILLARS,
  REMAND_STACKS,
  REMAND_VERDICT_SAMPLE,
} from '@/data/remand-install';
import { getRemandDictionary } from '@/i18n/dictionaries/remand';
import type { Locale } from '@/i18n/locales';
import { toDocsPath } from '@/i18n/urls';
import { cn } from '@/lib/utils';

export interface RemandPageProps {
  readonly locale: Locale;
}

type ExitTone = (typeof REMAND_EXIT_CODES)[number]['tone'];

function renderExitCodeBadge(code: string, tone: ExitTone) {
  if (tone === 'accent') {
    return (
      <Badge variant="destructive" className="min-w-6 justify-center font-mono tabular-nums">
        {code}
      </Badge>
    );
  }

  if (tone === 'muted') {
    return (
      <Badge variant="secondary" className="min-w-6 justify-center font-mono tabular-nums">
        {code}
      </Badge>
    );
  }

  const toneClass =
    tone === 'pass'
      ? 'border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-400'
      : 'border-amber-500/30 bg-amber-500/10 text-amber-700 dark:text-amber-400';

  return (
    <Badge
      variant="outline"
      className={cn('min-w-6 justify-center font-mono tabular-nums', toneClass)}
    >
      {code}
    </Badge>
  );
}

export function RemandPage({ locale }: RemandPageProps) {
  const dict = getRemandDictionary(locale);
  const docsHref = toDocsPath('', locale);

  const docsLinks = [
    { label: dict.install.docsLinks.overview, href: docsHref },
    { label: dict.install.docsLinks.rules, href: toDocsPath('rules', locale) },
    { label: dict.install.docsLinks.config, href: toDocsPath('configuration', locale) },
    { label: dict.install.docsLinks.mcp, href: toDocsPath('mcp', locale) },
  ] as const;

  return (
    <div data-pagefind-body className="flex flex-col">
      <section aria-labelledby="remand-hero-heading" className="bg-background">
        <div className="mx-auto w-full max-w-6xl px-4 pt-16 pb-12 sm:px-6 sm:pt-24 sm:pb-16">
          <div className="max-w-3xl">
            <h1
              id="remand-hero-heading"
              className="text-[clamp(2.125rem,4.5vw,3.375rem)] leading-[1.08] font-semibold tracking-[-0.03em] text-foreground text-balance"
            >
              {dict.hero.heading}
            </h1>
            <p className="mt-4 max-w-[60ch] text-[1.0625rem] leading-[1.65] text-muted-foreground text-pretty">
              {dict.hero.lead}
            </p>

            <div className="mt-8 flex flex-wrap items-center gap-3">
              <a
                href="#install"
                className={cn(buttonVariants({ variant: 'default', size: 'lg' }), 'px-4.5')}
              >
                {dict.hero.installCta}
              </a>
              <a
                href={docsHref}
                className={cn(buttonVariants({ variant: 'outline', size: 'lg' }), 'px-4.5')}
              >
                {dict.hero.docsCta}
              </a>
            </div>

            <p className="mt-6 font-mono text-xs leading-relaxed text-muted-foreground tabular-nums">
              {dict.hero.metaLine}
            </p>
          </div>
        </div>
      </section>

      <section
        id="protocol"
        aria-labelledby="protocol-heading"
        className="scroll-mt-20 border-t border-border bg-background"
      >
        <div className="mx-auto w-full max-w-6xl px-4 py-14 sm:px-6 sm:py-18">
          <div className="max-w-2xl">
            <h2
              id="protocol-heading"
              className="text-2xl font-semibold tracking-[-0.02em] text-foreground text-balance sm:text-3xl"
            >
              {dict.protocol.heading}
            </h2>
            <p className="mt-2.5 text-[0.9375rem] leading-relaxed text-muted-foreground text-pretty">
              {dict.protocol.leadBeforeCode}
              <code className="font-mono text-foreground">{dict.protocol.leadCode}</code>
              {dict.protocol.leadAfterCode}
            </p>
          </div>

          <div className="mt-8 grid grid-cols-1 gap-6 lg:grid-cols-[minmax(0,1fr)_18rem] lg:items-start">
            <Card className="gap-0 py-0">
              <div className="flex items-center justify-between border-b border-border bg-muted/40 px-4 py-2.5 font-mono text-xs text-muted-foreground tabular-nums">
                <span>{dict.protocol.terminalCommand}</span>
                <span>{dict.protocol.terminalExit}</span>
              </div>
              <pre
                tabIndex={0}
                role="region"
                aria-label={dict.protocol.sampleAria}
                className="overflow-x-auto p-4 font-mono text-xs leading-[1.65] text-foreground focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring sm:p-5"
              >
                <code>{REMAND_VERDICT_SAMPLE}</code>
              </pre>
            </Card>

            <dl className="divide-y divide-border rounded-xl border border-border bg-muted/30">
              {REMAND_EXIT_CODES.map((entry) => (
                <div key={entry.code} className="flex flex-col gap-1 px-4 py-3.5">
                  <dt className="flex items-center gap-2 font-mono text-xs font-medium">
                    {renderExitCodeBadge(entry.code, entry.tone)}
                    <span className="text-foreground">
                      {dict.protocol.exitCodes[entry.code].label}
                    </span>
                  </dt>
                  <dd className="text-xs leading-relaxed text-muted-foreground">
                    {dict.protocol.exitCodes[entry.code].meaning}
                  </dd>
                </div>
              ))}
            </dl>
          </div>
        </div>
      </section>

      <section
        id="capabilities"
        aria-labelledby="capabilities-heading"
        className="scroll-mt-20 border-t border-border bg-background"
      >
        <div className="mx-auto w-full max-w-6xl px-4 py-16 sm:px-6 sm:py-20">
          <div className="max-w-2xl">
            <h2
              id="capabilities-heading"
              className="text-2xl font-semibold tracking-[-0.02em] text-foreground text-balance sm:text-3xl"
            >
              {dict.capabilities.heading}
            </h2>
          </div>

          <div className="mt-8 grid grid-cols-1 gap-4 md:grid-cols-2">
            {REMAND_PILLARS.map((pillar) => {
              const pillarCopy = dict.capabilities.pillars[pillar.code];

              return (
                <Card key={pillar.code}>
                  <CardHeader>
                    <span className="font-mono text-xs font-medium text-muted-foreground tabular-nums">
                      {pillarCopy.badge}
                    </span>
                    <CardTitle>{pillarCopy.title}</CardTitle>
                  </CardHeader>
                  <CardContent>
                    <p className="text-sm leading-relaxed text-muted-foreground text-pretty">
                      {pillarCopy.body}
                    </p>
                  </CardContent>
                </Card>
              );
            })}
          </div>

          <div className="mt-14 border-t border-border pt-12">
            <h3 className="text-lg font-semibold tracking-[-0.01em] text-foreground">
              {dict.capabilities.stacksHeading}
            </h3>
            <div
              tabIndex={0}
              role="region"
              aria-label={dict.capabilities.stacksHeading}
              className="mt-4 overflow-x-auto rounded-xl border border-border focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring [&_[data-slot=table-container]]:overflow-visible"
            >
              <Table className="min-w-[40rem]">
                <TableHeader className="bg-muted/40 font-mono text-xs">
                  <TableRow>
                    <TableHead className="px-4 font-medium text-muted-foreground">
                      {dict.capabilities.stackColumns.stack}
                    </TableHead>
                    <TableHead className="px-4 font-medium text-muted-foreground">
                      {dict.capabilities.stackColumns.linter}
                    </TableHead>
                    <TableHead className="px-4 font-medium text-muted-foreground">
                      {dict.capabilities.stackColumns.formatter}
                    </TableHead>
                    <TableHead className="px-4 font-medium text-muted-foreground">
                      {dict.capabilities.stackColumns.source}
                    </TableHead>
                    <TableHead className="px-4 font-medium text-muted-foreground">
                      {dict.capabilities.stackColumns.guards}
                    </TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody className="text-xs text-muted-foreground">
                  {REMAND_STACKS.map((row) => (
                    <TableRow key={row.stack}>
                      <th
                        scope="row"
                        className="px-4 py-3.5 text-left font-sans text-sm font-medium whitespace-nowrap text-foreground"
                      >
                        {row.stack}
                      </th>
                      <TableCell className="px-4 py-3.5 font-mono text-foreground">
                        {row.linter}
                      </TableCell>
                      <TableCell className="px-4 py-3.5 font-mono">{row.formatter}</TableCell>
                      <TableCell className="px-4 py-3.5 font-mono">{row.source}</TableCell>
                      <TableCell className="px-4 py-3.5 font-mono text-foreground">
                        {row.guards === 'Tree-sitter guards'
                          ? dict.capabilities.treeSitterGuardsLabel
                          : row.guards}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </div>
          </div>
        </div>
      </section>

      <section
        id="install"
        aria-labelledby="remand-install-heading"
        className="scroll-mt-20 border-t border-border bg-background"
      >
        <div className="mx-auto w-full max-w-6xl px-4 py-16 sm:px-6 sm:py-20">
          <div className="max-w-2xl">
            <h2
              id="remand-install-heading"
              className="text-2xl font-semibold tracking-[-0.02em] text-foreground text-balance sm:text-3xl"
            >
              {dict.install.heading}
            </h2>
            <p className="mt-2.5 text-[0.9375rem] leading-relaxed text-muted-foreground text-pretty">
              {dict.install.leadBeforeCli}
              <code className="font-mono text-foreground">{dict.install.cliCode}</code>
              {dict.install.leadBetween}
              <code className="font-mono text-foreground">{dict.install.lintCode}</code>
              {dict.install.leadAfterLint}
            </p>
          </div>

          <div className="mt-8">
            <RemandInstaller locale={locale} />
          </div>

          <nav
            aria-label={dict.install.docsNavAria}
            className="mt-10 grid grid-cols-1 gap-3 border-t border-border pt-8 sm:grid-cols-2 lg:grid-cols-4"
          >
            {docsLinks.map((link) => (
              <a
                key={link.href}
                href={link.href}
                className="flex min-h-11 items-center justify-between gap-2 rounded-lg border border-border bg-card px-4 py-3 text-sm font-medium text-foreground transition-colors hover:bg-muted/50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
              >
                <span>{link.label}</span>
                <ArrowRightIcon className="size-3.5 text-muted-foreground" aria-hidden="true" />
              </a>
            ))}
          </nav>
        </div>
      </section>
    </div>
  );
}
