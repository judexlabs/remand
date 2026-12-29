<script setup lang="ts">
import {
  Fragment,
  computed,
  provide,
  ref,
  useId,
  useSlots,
  type ComponentPublicInstance,
  type InjectionKey,
  type Ref,
  type VNode,
} from 'vue';

interface DocsTabOption {
  readonly value: string;
  readonly label: string;
}

interface DocsTabsContext {
  readonly baseId: string;
  readonly activeValue: Ref<string>;
  registerTab(option: DocsTabOption): void;
}

const TABS_KEY = Symbol.for('judex.docs-tabs') as InjectionKey<DocsTabsContext>;

function toDomId(baseId: string, kind: 'tab' | 'panel', value: string): string {
  const safe = value.replace(/[^a-zA-Z0-9_-]/g, '-');
  return `${baseId}-${kind}-${safe}`;
}

function collectSlotTabOptions(vnodes: readonly VNode[]): DocsTabOption[] {
  const collected: DocsTabOption[] = [];

  for (const node of vnodes) {
    if (node.type === Fragment && Array.isArray(node.children)) {
      collected.push(...collectSlotTabOptions(node.children as VNode[]));
      continue;
    }

    if (typeof node.type === 'string' || node.props === null) {
      continue;
    }

    const value = node.props['value'];
    const label = node.props['label'];
    if (typeof value === 'string' && typeof label === 'string' && value !== '' && label !== '') {
      if (!collected.some((item) => item.value === value)) {
        collected.push({ value, label });
      }
    }
  }

  return collected;
}

const props = withDefaults(
  defineProps<{
    items?: readonly DocsTabOption[];
    defaultValue?: string;
  }>(),
  {
    items: () => [],
  },
);

const slots = useSlots();
const baseId = useId();
const registeredTabs = ref<DocsTabOption[]>([]);
const tabButtonRefs = ref<Array<HTMLButtonElement | null>>([]);

const slotTabs = computed<readonly DocsTabOption[]>(() => {
  if (props.items.length > 0 || !slots.default) {
    return [];
  }
  return collectSlotTabOptions(slots.default());
});

const tabOptions = computed<readonly DocsTabOption[]>(() => {
  if (props.items.length > 0) {
    return props.items;
  }
  if (slotTabs.value.length > 0) {
    return slotTabs.value;
  }
  return registeredTabs.value;
});

const selectedValue = ref<string>(props.defaultValue ?? '');

const activeValue = computed<string>(() => {
  if (selectedValue.value !== '') {
    return selectedValue.value;
  }
  return tabOptions.value[0]?.value ?? '';
});

function registerTab(option: DocsTabOption): void {
  if (props.items.length > 0 || slotTabs.value.some((item) => item.value === option.value)) {
    return;
  }
  if (!registeredTabs.value.some((item) => item.value === option.value)) {
    registeredTabs.value = [...registeredTabs.value, option];
  }
}

function setTabButtonRef(el: Element | ComponentPublicInstance | null, index: number): void {
  tabButtonRefs.value[index] = el instanceof HTMLButtonElement ? el : null;
}

function selectTab(value: string): void {
  selectedValue.value = value;
}

function onKeyDown(event: KeyboardEvent, index: number): void {
  const list = tabOptions.value;
  if (list.length === 0) return;
  let nextIndex = index;

  if (event.key === 'ArrowRight') {
    nextIndex = (index + 1) % list.length;
  } else if (event.key === 'ArrowLeft') {
    nextIndex = (index - 1 + list.length) % list.length;
  } else if (event.key === 'Home') {
    nextIndex = 0;
  } else if (event.key === 'End') {
    nextIndex = list.length - 1;
  } else {
    return;
  }

  event.preventDefault();
  const nextOption = list[nextIndex];
  if (nextOption !== undefined) {
    selectedValue.value = nextOption.value;
    tabButtonRefs.value[nextIndex]?.focus();
  }
}

provide(TABS_KEY, { baseId, activeValue, registerTab });
</script>

<template>
  <div class="judex-tabs" data-slot="docs-tabs">
    <div class="judex-tabs-list" role="tablist">
      <button
        v-for="(item, index) in tabOptions"
        :id="toDomId(baseId, 'tab', item.value)"
        :key="item.value"
        :ref="(el) => setTabButtonRef(el, index)"
        type="button"
        role="tab"
        class="judex-tabs-trigger"
        :aria-selected="activeValue === item.value ? 'true' : 'false'"
        :aria-controls="toDomId(baseId, 'panel', item.value)"
        :tabindex="activeValue === item.value ? 0 : -1"
        @click="selectTab(item.value)"
        @keydown="onKeyDown($event, index)"
      >
        {{ item.label }}
      </button>
    </div>
    <slot />
  </div>
</template>
