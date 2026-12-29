<script setup lang="ts">
const VIEWBOX = '0 0 100 100';
const PRIMARY_PATH = 'M 50 10 A 40 40 0 1 1 10 50 H 30 A 20 20 0 0 0 50 70 Z';
const ACCENT_PATH = 'M 10.62 43 A 40 40 0 0 1 43 10.62 V 43 Z';

withDefaults(
  defineProps<{
    size?: number;
    label?: string;
  }>(),
  {
    size: 24,
  },
);
</script>

<template>
  <svg
    xmlns="http://www.w3.org/2000/svg"
    :width="size"
    :height="size"
    :viewBox="VIEWBOX"
    fill="none"
    :role="label ? 'img' : undefined"
    :aria-label="label"
    :aria-hidden="label ? undefined : 'true'"
  >
    <path :d="PRIMARY_PATH" class="judex-mark-primary" />
    <path :d="ACCENT_PATH" class="judex-mark-accent" />
  </svg>
</template>
