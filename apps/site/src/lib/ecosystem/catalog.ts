import type {
  EcosystemCatalog,
  EcosystemGroup,
  EcosystemGroupId,
  EcosystemLocale,
  EcosystemProductItem,
} from './types.ts';

export const ECOSYSTEM_CATALOG_URL = 'https://judexlabs.com/ecosystem.json';

export const STATIC_ECOSYSTEM_CATALOG: EcosystemCatalog = {
  schemaVersion: 1,
  orgHomeUrl: 'https://judexlabs.com',
  groups: [
    {
      id: 'pipeline',
      label: {
        en: 'Core Pipeline',
        'zh-cn': '核心闭环',
      },
    },
    {
      id: 'foundation',
      label: {
        en: 'Craft & Foundation',
        'zh-cn': '工艺与基础设施',
      },
    },
  ],
  items: [
    {
      id: 'docket',
      group: 'pipeline',
      stage: '01',
      name: 'Docket',
      subtitle: {
        en: 'Before Code · Evidence docket',
        'zh-cn': '编码之前 · 证据案卷',
      },
      status: 'live',
      href: 'https://docket.judexlabs.com',
      supportsLocalePrefix: false,
      repoUrl: 'https://github.com/judexlabs/docket',
    },
    {
      id: 'remand',
      group: 'pipeline',
      stage: '02',
      name: 'Remand',
      subtitle: {
        en: 'At the Gate · Static lint & format gate',
        'zh-cn': '交付门禁 · 静态校验与格式化门禁',
      },
      status: 'live',
      href: 'https://remand.judexlabs.com',
      supportsLocalePrefix: true,
      docsHref: 'https://remand.judexlabs.com/docs',
      repoUrl: 'https://github.com/judexlabs/remand',
    },
    {
      id: 'inquest',
      group: 'pipeline',
      stage: '03',
      name: 'Inquest',
      subtitle: {
        en: 'In the Browser · Live-DOM judge',
        'zh-cn': '浏览器实景 · 实时 DOM 审查',
      },
      status: 'live',
      href: 'https://inquest.judexlabs.com',
      supportsLocalePrefix: true,
      docsHref: 'https://inquest.judexlabs.com/docs',
      repoUrl: 'https://github.com/judexlabs/inquest',
    },
    {
      id: 'rubric',
      group: 'foundation',
      name: 'Rubric',
      subtitle: {
        en: 'Neutral OKLCH UI registry',
        'zh-cn': '中性 OKLCH UI 组件注册表',
      },
      status: 'live',
      href: 'https://rubric.judexlabs.com',
      supportsLocalePrefix: false,
      repoUrl: 'https://github.com/judexlabs/rubric',
    },
    {
      id: 'miter',
      group: 'foundation',
      name: 'Miter',
      subtitle: {
        en: 'SVG & motion geometry linter',
        'zh-cn': 'SVG 与动效几何校验器',
      },
      status: 'dev',
      href: 'https://github.com/judexlabs/miter',
      supportsLocalePrefix: false,
      repoUrl: 'https://github.com/judexlabs/miter',
    },
    {
      id: 'assize',
      group: 'foundation',
      name: 'Assize',
      subtitle: {
        en: 'Ablation benchmark & attestation',
        'zh-cn': 'Agent 消融评测与存证',
      },
      status: 'dev',
      href: 'https://github.com/judexlabs/assize',
      supportsLocalePrefix: false,
      repoUrl: 'https://github.com/judexlabs/assize',
    },
    {
      id: 'rostra',
      group: 'foundation',
      name: 'Rostra',
      subtitle: {
        en: '2D/3D deterministic staging & render',
        'zh-cn': '2D/3D 确定性制片与渲染内核',
      },
      status: 'live',
      href: 'https://rostra.judexlabs.com',
      supportsLocalePrefix: true,
      docsHref: 'https://rostra.judexlabs.com/docs',
      repoUrl: 'https://github.com/judexlabs/rostra',
    },
  ],
};

const SUBDOMAIN_LABEL_RE = /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/;
const JUDEXLABS_SUFFIX = '.judexlabs.com';

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isNonEmptyString(value: unknown): value is string {
  return typeof value === 'string' && value.trim().length > 0;
}

function hasControlChars(value: string): boolean {
  for (let index = 0; index < value.length; index += 1) {
    const code = value.charCodeAt(index);
    if (code <= 0x1f || code === 0x7f) {
      return true;
    }
  }
  return false;
}

function isValidSubdomainPrefix(prefix: string): boolean {
  if (prefix.length === 0 || prefix.startsWith('.') || prefix.endsWith('.')) {
    return false;
  }

  return prefix.split('.').every((label) => SUBDOMAIN_LABEL_RE.test(label));
}

function isAllowedEcosystemUrl(value: unknown): value is string {
  if (
    typeof value !== 'string' ||
    value.length === 0 ||
    value.trim() !== value ||
    hasControlChars(value)
  ) {
    return false;
  }

  let parsed: URL;
  try {
    parsed = new URL(value);
  } catch {
    return false;
  }

  if (
    parsed.protocol !== 'https:' ||
    parsed.username !== '' ||
    parsed.password !== '' ||
    parsed.port !== ''
  ) {
    return false;
  }

  const { hostname, pathname } = parsed;

  if (hostname === 'judexlabs.com') {
    return true;
  }

  if (hostname.endsWith(JUDEXLABS_SUFFIX)) {
    const prefix = hostname.slice(0, -JUDEXLABS_SUFFIX.length);
    return isValidSubdomainPrefix(prefix);
  }

  if (hostname === 'github.com') {
    return pathname === '/judexlabs' || pathname.startsWith('/judexlabs/');
  }

  return false;
}

function parseLocalizedText(
  value: unknown,
): { readonly en: string; readonly 'zh-cn': string } | null {
  if (!isRecord(value)) {
    return null;
  }

  const en = value['en'];
  const zhCn = value['zh-cn'];
  if (!isNonEmptyString(en) || !isNonEmptyString(zhCn)) {
    return null;
  }

  return { en, 'zh-cn': zhCn };
}

function parseGroup(value: unknown): EcosystemGroup | null {
  if (!isRecord(value)) {
    return null;
  }

  const id = value['id'];
  if (id !== 'pipeline' && id !== 'foundation') {
    return null;
  }

  const label = parseLocalizedText(value['label']);
  if (!label) {
    return null;
  }

  return { id, label };
}

function parseItem(
  value: unknown,
  validGroups: ReadonlySet<EcosystemGroupId>,
): EcosystemProductItem | null {
  if (!isRecord(value)) {
    return null;
  }

  const id = value['id'];
  const group = value['group'];
  const stage = value['stage'];
  const name = value['name'];
  const status = value['status'];
  const href = value['href'];
  const supportsLocalePrefix = value['supportsLocalePrefix'];
  const docsHref = value['docsHref'];
  const repoUrl = value['repoUrl'];

  if (!isNonEmptyString(id) || id.trim() !== id) {
    return null;
  }

  if ((group !== 'pipeline' && group !== 'foundation') || !validGroups.has(group)) {
    return null;
  }

  if (stage !== undefined && !isNonEmptyString(stage)) {
    return null;
  }

  if (!isNonEmptyString(name)) {
    return null;
  }

  const subtitle = parseLocalizedText(value['subtitle']);
  if (!subtitle) {
    return null;
  }

  if (status !== 'live' && status !== 'dev') {
    return null;
  }

  if (!isAllowedEcosystemUrl(href)) {
    return null;
  }

  if (typeof supportsLocalePrefix !== 'boolean') {
    return null;
  }

  if (docsHref !== undefined && !isAllowedEcosystemUrl(docsHref)) {
    return null;
  }

  if (repoUrl !== undefined && !isAllowedEcosystemUrl(repoUrl)) {
    return null;
  }

  return {
    id,
    group,
    ...(stage !== undefined ? { stage } : {}),
    name,
    subtitle,
    status,
    href,
    supportsLocalePrefix,
    ...(docsHref !== undefined ? { docsHref } : {}),
    ...(repoUrl !== undefined ? { repoUrl } : {}),
  };
}

export function validateEcosystemCatalog(raw: unknown): EcosystemCatalog | null {
  if (!isRecord(raw) || raw['schemaVersion'] !== 1) {
    return null;
  }

  const rawOrgHomeUrl = raw['orgHomeUrl'];
  let orgHomeUrl = STATIC_ECOSYSTEM_CATALOG.orgHomeUrl;
  if (rawOrgHomeUrl !== undefined) {
    if (!isAllowedEcosystemUrl(rawOrgHomeUrl)) {
      return null;
    }
    orgHomeUrl = rawOrgHomeUrl;
  }

  const rawGroups = raw['groups'];
  const rawItems = raw['items'];
  if (!Array.isArray(rawGroups) || rawGroups.length === 0) {
    return null;
  }
  if (!Array.isArray(rawItems) || rawItems.length === 0) {
    return null;
  }

  const groups: EcosystemGroup[] = [];
  const seenGroupIds = new Set<EcosystemGroupId>();

  for (const rawGroup of rawGroups) {
    const parsed = parseGroup(rawGroup);
    if (!parsed || seenGroupIds.has(parsed.id)) {
      return null;
    }
    seenGroupIds.add(parsed.id);
    groups.push(parsed);
  }

  const items: EcosystemProductItem[] = [];
  const seenItemIds = new Set<string>();

  for (const rawItem of rawItems) {
    const parsed = parseItem(rawItem, seenGroupIds);
    if (!parsed || seenItemIds.has(parsed.id)) {
      return null;
    }
    seenItemIds.add(parsed.id);
    items.push(parsed);
  }

  return {
    schemaVersion: 1,
    orgHomeUrl,
    groups,
    items,
  };
}

function appendLocalePrefix(url: string, locale: EcosystemLocale): string {
  if (locale !== 'zh-cn') {
    return url;
  }

  const trimmed = url.replace(/\/+$/, '');
  return `${trimmed}/zh-cn`;
}

export function resolveEcosystemHref(item: EcosystemProductItem, locale: EcosystemLocale): string {
  if (locale === 'zh-cn' && item.supportsLocalePrefix) {
    return appendLocalePrefix(item.href, locale);
  }

  return item.href;
}

export function resolveOrgHomeHref(catalog: EcosystemCatalog, locale: EcosystemLocale): string {
  return appendLocalePrefix(catalog.orgHomeUrl, locale);
}
