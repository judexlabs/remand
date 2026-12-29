<script setup lang="ts">
import { computed, inject, onMounted, type InjectionKey, type Ref } from 'vue';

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

const props = defineProps<{
  value: string;
  label?: string;
}>();

const context = inject(TABS_KEY, null);
const isActive = computed(() => context === null || context.activeValue.value === props.value);
const panelId = computed(() =>
  context !== null ? toDomId(context.baseId, 'panel', props.value) : undefined,
);
const labelledBy = computed(() =>
  context !== null ? toDomId(context.baseId, 'tab', props.value) : undefined,
);

onMounted(() => {
  if (context !== null && props.label !== undefined) {
    context.registerTab({ value: props.value, label: props.label });
  }
});
</script>

<template>
  <div
    v-show="isActive"
    :id="panelId"
    role="tabpanel"
    :aria-labelledby="labelledBy"
    class="judex-tab-panel"
    data-slot="docs-tab-item"
  >
    <slot />
  </div>
</template>
