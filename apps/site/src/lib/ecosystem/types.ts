export type EcosystemLocale = 'en' | 'zh-cn';

export type EcosystemGroupId = 'pipeline' | 'foundation';

export type EcosystemProductStatus = 'live' | 'dev';

export interface EcosystemProductItem {
  readonly id: string;
  readonly group: EcosystemGroupId;
  readonly stage?: string;
  readonly name: string;
  readonly subtitle: {
    readonly en: string;
    readonly 'zh-cn': string;
  };
  readonly status: EcosystemProductStatus;
  readonly href: string;
  readonly supportsLocalePrefix: boolean;
  readonly docsHref?: string;
  readonly repoUrl?: string;
}

export interface EcosystemGroup {
  readonly id: EcosystemGroupId;
  readonly label: {
    readonly en: string;
    readonly 'zh-cn': string;
  };
}

export interface EcosystemCatalog {
  readonly schemaVersion: 1;
  readonly orgHomeUrl: string;
  readonly groups: readonly EcosystemGroup[];
  readonly items: readonly EcosystemProductItem[];
}
