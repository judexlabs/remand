<script setup lang="ts">
import { computed, provide, ref, watch, type InjectionKey, type Ref } from 'vue';

interface DocsTabOption {
  readonly value: string;
  readonly label: string;
}

interface DocsTabsContext {
  readonly activeValue: Ref<string>;
  registerTab(option: DocsTabOption): void;
}

const TABS_KEY = Symbol.for('judex.docs-tabs') as InjectionKey<DocsTabsContext>;

const props = withDefaults(
  defineProps<{
    items?: readonly DocsTabOption[];
    defaultValue?: string;
  }>(),
  {
    items: () => [],
  },
);

const registeredTabs = ref<DocsTabOption[]>([]);
const tabOptions = computed<readonly DocsTabOption[]>(() =>
  props.items.length > 0 ? props.items : registeredTabs.value,
);
const activeValue = ref<string>(props.defaultValue ?? props.items[0]?.value ?? '');

watch(
  tabOptions,
  (next) => {
    if (activeValue.value === '' && next[0] !== undefined) {
      activeValue.value = next[0].value;
    }
  },
  { immediate: true },
);

function registerTab(option: DocsTabOption): void {
  if (props.items.length > 0) return;
  if (!registeredTabs.value.some((item) => item.value === option.value)) {
    registeredTabs.value = [...registeredTabs.value, option];
  }
  if (activeValue.value === '') {
    activeValue.value = option.value;
  }
}

function selectTab(value: string): void {
  activeValue.value = value;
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
    activeValue.value = nextOption.value;
  }
}

provide(TABS_KEY, { activeValue, registerTab });
</script>

<template>
  <div class="judex-tabs" data-slot="docs-tabs">
    <div class="judex-tabs-list" role="tablist">
      <button
        v-for="(item, index) in tabOptions"
        :key="item.value"
        type="button"
        role="tab"
        class="judex-tabs-trigger"
        :aria-selected="activeValue === item.value ? 'true' : 'false'"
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
