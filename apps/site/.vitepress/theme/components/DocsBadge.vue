<script lang="ts">
export type DocsBadgeVariant = 'default' | 'note' | 'tip' | 'caution' | 'danger';
</script>

<script setup lang="ts">
withDefaults(
  defineProps<{
    text: string;
    variant?: DocsBadgeVariant;
  }>(),
  {
    variant: 'default',
  },
);
</script>

<template>
  <span class="judex-badge" :data-badge-variant="variant">{{ text }}</span>
</template>
