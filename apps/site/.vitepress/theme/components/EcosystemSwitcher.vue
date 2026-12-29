<script setup lang="ts">
import { ArrowUpRight, Check, ChevronDown } from 'lucide-vue-next';
import { useData } from 'vitepress';
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useId, watch } from 'vue';
import {
  ECOSYSTEM_CATALOG_URL,
  STATIC_ECOSYSTEM_CATALOG,
  resolveEcosystemHref,
  resolveOrgHomeHref,
  validateEcosystemCatalog,
} from '../../../src/lib/ecosystem/catalog.ts';
import type { EcosystemCatalog, EcosystemLocale } from '../../../src/lib/ecosystem/types.ts';
import JudexMark from './JudexMark.vue';

const CACHE_KEY = 'judex-ecosystem-catalog:v1';
const CACHE_TTL_MS = 10 * 60 * 1000;

interface SwitcherCopy {
  readonly brandName: string;
  readonly orgHomeSubtitle: string;
  readonly products: string;
  readonly ecosystemAria: string;
  readonly inDev: string;
  readonly externalHint: string;
}

const SWITCHER_COPY: Readonly<Record<EcosystemLocale, SwitcherCopy>> = {
  en: {
    brandName: 'Judex Labs',
    orgHomeSubtitle: 'Ecosystem portal & charter',
    products: 'Products',
    ecosystemAria: 'Judex Labs ecosystem',
    inDev: 'In Dev',
    externalHint: '(opens in a new tab)',
  },
  'zh-cn': {
    brandName: 'Judex Labs',
    orgHomeSubtitle: '生态门户与组织章程',
    products: '产品',
    ecosystemAria: 'Judex Labs 生态导航',
    inDev: '开发中',
    externalHint: '（在新标签页中打开）',
  },
};

const props = withDefaults(
  defineProps<{
    currentProductId?: string | null;
    locale?: EcosystemLocale;
    catalogUrl?: string | null;
  }>(),
  {
    currentProductId: null,
    catalogUrl: ECOSYSTEM_CATALOG_URL,
  },
);

const { lang } = useData();
const panelId = `${useId()}-ecosystem-panel`;
const catalog = ref<EcosystemCatalog>(STATIC_ECOSYSTEM_CATALOG);
const isOpen = ref(false);
const triggerRef = ref<HTMLButtonElement | null>(null);
const panelRef = ref<HTMLDivElement | null>(null);
const panelStyle = ref<Record<string, string>>({});

let activeController: AbortController | null = null;

const activeLocale = computed<EcosystemLocale>(() => {
  if (props.locale !== undefined) {
    return props.locale;
  }
  return lang.value.toLowerCase().startsWith('zh') ? 'zh-cn' : 'en';
});

const copy = computed(() => SWITCHER_COPY[activeLocale.value]);
const orgHomeHref = computed(() => resolveOrgHomeHref(catalog.value, activeLocale.value));
const isOrgHomeCurrent = computed(() => props.currentProductId === 'portal');
const activeItem = computed(() =>
  props.currentProductId !== null
    ? (catalog.value.items.find((item) => item.id === props.currentProductId) ?? null)
    : null,
);
const triggerLabel = computed(() => activeItem.value?.name ?? copy.value.products);
const triggerAriaLabel = computed(() =>
  activeItem.value !== null
    ? `${activeItem.value.name} — ${copy.value.products}`
    : copy.value.products,
);

function isExternalHref(href: string): boolean {
  if (
    (href.startsWith('/') && !href.startsWith('//')) ||
    href.startsWith('#') ||
    href.startsWith('?')
  ) {
    return false;
  }
  try {
    const parsed = new URL(href.startsWith('//') ? `https:${href}` : href);
    return (
      (parsed.protocol === 'https:' || parsed.protocol === 'http:') && parsed.hostname.length > 0
    );
  } catch {
    return false;
  }
}

function readCachedCatalog(expectedUrl: string): EcosystemCatalog | null {
  try {
    const raw = window.sessionStorage.getItem(CACHE_KEY);
    if (raw === null) return null;
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) return null;
    const record = parsed as Record<string, unknown>;
    const fetchedAt = record['fetchedAt'];
    if (
      typeof fetchedAt !== 'number' ||
      !Number.isFinite(fetchedAt) ||
      fetchedAt > Date.now() ||
      Date.now() - fetchedAt >= CACHE_TTL_MS ||
      record['url'] !== expectedUrl
    ) {
      return null;
    }
    return validateEcosystemCatalog(record['catalog']);
  } catch {
    return null;
  }
}

function writeCachedCatalog(url: string, nextCatalog: EcosystemCatalog): boolean {
  try {
    window.sessionStorage.setItem(
      CACHE_KEY,
      JSON.stringify({ url, fetchedAt: Date.now(), catalog: nextCatalog }),
    );
    return true;
  } catch {
    return false;
  }
}

async function fetchValidatedCatalog(
  url: string,
  signal: AbortSignal,
): Promise<EcosystemCatalog | null> {
  try {
    const response = await globalThis.fetch(url, {
      credentials: 'omit',
      signal,
    });
    if (!response.ok || signal.aborted) return null;
    const payload: unknown = await response.json();
    if (signal.aborted) return null;
    return validateEcosystemCatalog(payload);
  } catch {
    return null;
  }
}

function updatePanelPosition(): void {
  const trigger = triggerRef.value;
  if (trigger === null) return;
  const rect = trigger.getBoundingClientRect();
  const maxWidth = Math.max(240, window.innerWidth - 32);
  const panelWidth = Math.min(304, maxWidth);
  const left = Math.min(Math.max(16, rect.left), window.innerWidth - panelWidth - 16);
  const top = rect.bottom + 6;
  const maxHeight = Math.max(160, window.innerHeight - top - 12);
  panelStyle.value = {
    top: `${top}px`,
    left: `${left}px`,
    width: `${panelWidth}px`,
    maxHeight: `${maxHeight}px`,
  };
}

function closePanel(restoreFocus = false): void {
  isOpen.value = false;
  if (restoreFocus) {
    triggerRef.value?.focus();
  }
}

function toggleOpen(): void {
  isOpen.value = !isOpen.value;
}

function onDocumentPointerDown(event: PointerEvent): void {
  if (!isOpen.value) return;
  const target = event.target as Node | null;
  if (target === null) return;
  if (triggerRef.value?.contains(target) || panelRef.value?.contains(target)) return;
  closePanel(false);
}

function onDocumentFocusIn(event: FocusEvent): void {
  if (!isOpen.value) return;
  const target = event.target as Node | null;
  if (target === null) return;
  if (triggerRef.value?.contains(target) || panelRef.value?.contains(target)) return;
  closePanel(false);
}

function onDocumentKeyDown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && isOpen.value) {
    closePanel(true);
  }
}

function onWindowLayoutChange(): void {
  if (isOpen.value) {
    updatePanelPosition();
  }
}

function cleanupListeners(): void {
  document.removeEventListener('pointerdown', onDocumentPointerDown);
  document.removeEventListener('focusin', onDocumentFocusIn);
  document.removeEventListener('keydown', onDocumentKeyDown);
  window.removeEventListener('resize', onWindowLayoutChange);
  window.removeEventListener('scroll', onWindowLayoutChange);
}

watch(isOpen, async (open) => {
  if (open) {
    await nextTick();
    if (!isOpen.value) return;
    updatePanelPosition();
    const firstLink = panelRef.value?.querySelector<HTMLElement>('a[href]');
    (firstLink ?? panelRef.value)?.focus();
    document.addEventListener('pointerdown', onDocumentPointerDown);
    document.addEventListener('focusin', onDocumentFocusIn);
    document.addEventListener('keydown', onDocumentKeyDown);
    window.addEventListener('resize', onWindowLayoutChange, { passive: true });
    window.addEventListener('scroll', onWindowLayoutChange, { passive: true });
  } else {
    cleanupListeners();
  }
});

onMounted(() => {
  const url = props.catalogUrl;
  if (url === null || url.trim().length === 0) return;

  const cached = readCachedCatalog(url);
  if (cached !== null) {
    catalog.value = cached;
    return;
  }

  if (typeof globalThis.fetch !== 'function') return;
  const controller = new AbortController();
  activeController = controller;

  void fetchValidatedCatalog(url, controller.signal).then((validated) => {
    if (validated === null || controller.signal.aborted) return;
    writeCachedCatalog(url, validated);
    catalog.value = validated;
  });
});

onBeforeUnmount(() => {
  activeController?.abort();
  cleanupListeners();
});
</script>

<template>
  <span class="judex-switcher-root">
    <button
      ref="triggerRef"
      type="button"
      class="judex-switcher-trigger"
      :aria-label="triggerAriaLabel"
      :aria-expanded="isOpen ? 'true' : 'false'"
      :aria-controls="isOpen ? panelId : undefined"
      aria-haspopup="dialog"
      @click="toggleOpen"
    >
      <span>{{ triggerLabel }}</span>
      <ChevronDown
        class="judex-switcher-chevron"
        :size="14"
        :data-open="isOpen ? 'true' : 'false'"
        aria-hidden="true"
      />
    </button>

    <Teleport to="body">
      <div
        v-if="isOpen"
        :id="panelId"
        ref="panelRef"
        tabindex="-1"
        role="dialog"
        :aria-label="copy.ecosystemAria"
        class="judex-switcher-panel"
        :style="panelStyle"
      >
        <div class="judex-switcher-section">
          <a
            :href="orgHomeHref"
            :target="!isOrgHomeCurrent && isExternalHref(orgHomeHref) ? '_blank' : undefined"
            :rel="
              !isOrgHomeCurrent && isExternalHref(orgHomeHref) ? 'noopener noreferrer' : undefined
            "
            :aria-current="isOrgHomeCurrent ? 'page' : undefined"
            class="judex-switcher-item"
            @click="closePanel(false)"
          >
            <span class="judex-switcher-item-main">
              <JudexMark :size="18" />
              <span class="judex-switcher-item-text">
                <span class="judex-switcher-item-name">{{ copy.brandName }}</span>
                <span class="judex-switcher-item-sub">{{ copy.orgHomeSubtitle }}</span>
              </span>
            </span>
            <Check v-if="isOrgHomeCurrent" :size="16" aria-hidden="true" />
            <template v-else-if="isExternalHref(orgHomeHref)">
              <ArrowUpRight :size="14" aria-hidden="true" />
              <span class="judex-sr-only"> {{ copy.externalHint }}</span>
            </template>
          </a>
        </div>

        <template v-for="group in catalog.groups" :key="group.id">
          <template v-if="catalog.items.some((item) => item.group === group.id)">
            <div class="judex-switcher-separator" role="separator" />
            <div class="judex-switcher-section">
              <p class="judex-switcher-group-label">{{ group.label[activeLocale] }}</p>
              <a
                v-for="item in catalog.items.filter((entry) => entry.group === group.id)"
                :key="item.id"
                :href="resolveEcosystemHref(item, activeLocale)"
                :target="
                  currentProductId !== item.id &&
                  isExternalHref(resolveEcosystemHref(item, activeLocale))
                    ? '_blank'
                    : undefined
                "
                :rel="
                  currentProductId !== item.id &&
                  isExternalHref(resolveEcosystemHref(item, activeLocale))
                    ? 'noopener noreferrer'
                    : undefined
                "
                :aria-current="currentProductId === item.id ? 'page' : undefined"
                class="judex-switcher-item"
                @click="closePanel(false)"
              >
                <span class="judex-switcher-item-text">
                  <span class="judex-switcher-item-name">
                    <span v-if="item.stage !== undefined" class="judex-switcher-item-stage">
                      {{ item.stage }}
                    </span>
                    <span>{{ item.name }}</span>
                  </span>
                  <span class="judex-switcher-item-sub">{{ item.subtitle[activeLocale] }}</span>
                </span>
                <span class="judex-switcher-item-meta">
                  <span v-if="item.status === 'dev'" class="judex-switcher-pill">
                    {{ copy.inDev }}
                  </span>
                  <Check v-if="currentProductId === item.id" :size="16" aria-hidden="true" />
                  <template v-else-if="isExternalHref(resolveEcosystemHref(item, activeLocale))">
                    <ArrowUpRight :size="14" aria-hidden="true" />
                    <span class="judex-sr-only"> {{ copy.externalHint }}</span>
                  </template>
                </span>
              </a>
            </div>
          </template>
        </template>
      </div>
    </Teleport>
  </span>
</template>
