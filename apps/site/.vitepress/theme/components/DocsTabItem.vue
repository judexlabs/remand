<script setup lang="ts">
import { computed, inject, onMounted, type InjectionKey, type Ref } from 'vue';

interface DocsTabOption {
  readonly value: string;
  readonly label: string;
}

interface DocsTabsContext {
  readonly activeValue: Ref<string>;
  registerTab(option: DocsTabOption): void;
}

const TABS_KEY = Symbol.for('judex.docs-tabs') as InjectionKey<DocsTabsContext>;

const props = defineProps<{
  value: string;
  label?: string;
}>();

const context = inject(TABS_KEY, null);
const isActive = computed(() => context === null || context.activeValue.value === props.value);

onMounted(() => {
  if (context !== null && props.label !== undefined) {
    context.registerTab({ value: props.value, label: props.label });
  }
});
</script>

<template>
  <div v-show="isActive" role="tabpanel" class="judex-tab-panel" data-slot="docs-tab-item">
    <slot />
  </div>
</template>
