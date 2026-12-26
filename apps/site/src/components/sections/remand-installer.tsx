import { CopyButton } from '@/components/shell/copy-button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { REMAND_INSTALL_TABS } from '@/data/remand-install';
import { getCommonDictionary } from '@/i18n/dictionaries/common';
import { getRemandDictionary } from '@/i18n/dictionaries/remand';
import type { Locale } from '@/i18n/locales';
import { toDocsPath } from '@/i18n/urls';

export interface RemandInstallerProps {
  readonly locale: Locale;
}

const DEFAULT_TAB_ID = REMAND_INSTALL_TABS[0]?.id ?? 'binary';

export function RemandInstaller({ locale }: RemandInstallerProps) {
  const common = getCommonDictionary(locale);
  const dict = getRemandDictionary(locale);

  return (
    <div className="overflow-hidden rounded-xl border border-border bg-card text-card-foreground">
      <Tabs defaultValue={DEFAULT_TAB_ID} className="gap-0">
        <div className="border-b border-border bg-muted/40 px-2 py-1.5 sm:px-3">
          <TabsList
            aria-label={dict.installer.tabsAria}
            className="min-h-8 max-w-full flex-wrap justify-start gap-1 group-data-horizontal/tabs:h-auto"
          >
            {REMAND_INSTALL_TABS.map((tab) => {
              const tabCopy = dict.installer.tabs[tab.id];

              return (
                <TabsTrigger key={tab.id} value={tab.id} className="h-7 px-2 font-mono text-xs">
                  {tabCopy.label}
                </TabsTrigger>
              );
            })}
          </TabsList>
        </div>

        {REMAND_INSTALL_TABS.map((tab) => {
          const tabCopy = dict.installer.tabs[tab.id];

          return (
            <TabsContent key={tab.id} value={tab.id} keepMounted>
              <div className="flex flex-col gap-4 p-4 pt-5 sm:p-5 sm:pt-6">
                <div className="flex flex-col gap-2">
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <span className="font-mono text-xs font-medium text-muted-foreground">
                      {tabCopy.commandLabel}
                    </span>
                    <CopyButton
                      text={tab.command}
                      label={dict.installer.copyCommand}
                      copiedLabel={common.copy.copied}
                      errorLabel={common.copy.error}
                    />
                  </div>
                  <pre
                    tabIndex={0}
                    role="region"
                    aria-label={`${tabCopy.label} ${dict.installer.tabCommandAriaSuffix}`}
                    className="overflow-x-auto rounded-lg border border-border bg-muted/30 p-3.5 font-mono text-xs leading-relaxed text-foreground focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
                  >
                    <code>{tab.command}</code>
                  </pre>
                  <p className="text-xs leading-relaxed text-muted-foreground">{tabCopy.note}</p>
                </div>

                {tab.secondaryCommand && (
                  <div className="flex flex-col gap-2 border-t border-border pt-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <span className="font-mono text-xs font-medium text-muted-foreground">
                        {tabCopy.secondaryLabel}
                      </span>
                      <CopyButton
                        text={tab.secondaryCommand}
                        label={dict.installer.copySnippet}
                        copiedLabel={common.copy.copied}
                        errorLabel={common.copy.error}
                      />
                    </div>
                    <pre
                      tabIndex={0}
                      role="region"
                      aria-label={`${tabCopy.label} ${dict.installer.tabSecondaryAriaSuffix}`}
                      className="overflow-x-auto rounded-lg border border-border bg-muted/30 p-3.5 font-mono text-xs leading-relaxed text-foreground focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
                    >
                      <code>{tab.secondaryCommand}</code>
                    </pre>
                  </div>
                )}
              </div>
            </TabsContent>
          );
        })}
      </Tabs>

      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border bg-muted/40 px-4 py-3 font-mono text-xs leading-relaxed text-muted-foreground sm:px-5">
        <span>{dict.installer.footerNotice}</span>
        <a
          href={toDocsPath('', locale)}
          className="text-foreground underline underline-offset-4 transition-colors hover:text-muted-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
        >
          {dict.installer.docsLinkLabel}
        </a>
      </div>
    </div>
  );
}
