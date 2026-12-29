<script setup lang="ts">
import {
  ArrowRight,
  BookOpen,
  CircleCheck,
  FileText,
  Laptop,
  Puzzle,
  Rocket,
  Search,
  Settings,
  Sun,
  TriangleAlert,
} from 'lucide-vue-next';
import { computed, type Component } from 'vue';

const CARD_ICONS: Readonly<Record<string, Component>> = {
  rocket: Rocket,
  'open-book': BookOpen,
  puzzle: Puzzle,
  setting: Settings,
  warning: TriangleAlert,
  'approve-check': CircleCheck,
  magnifier: Search,
  laptop: Laptop,
  document: FileText,
  sun: Sun,
};

const props = defineProps<{
  title: string;
  icon?: string;
  description?: string;
  href?: string;
}>();

const resolvedIcon = computed(() =>
  props.icon !== undefined ? CARD_ICONS[props.icon] : undefined,
);
</script>

<template>
  <a v-if="href !== undefined" :href="href" class="judex-card-link">
    <div class="judex-card">
      <div v-if="resolvedIcon !== undefined" class="judex-card-icon" aria-hidden="true">
        <component :is="resolvedIcon" :size="16" aria-hidden="true" />
      </div>
      <div class="judex-card-title-row">
        <h3 class="judex-card-title">{{ title }}</h3>
        <ArrowRight :size="14" class="judex-card-arrow" aria-hidden="true" />
      </div>
      <p v-if="description !== undefined" class="judex-card-description">{{ description }}</p>
      <div v-if="$slots.default" class="judex-card-body">
        <slot />
      </div>
    </div>
  </a>
  <div v-else class="judex-card">
    <div v-if="resolvedIcon !== undefined" class="judex-card-icon" aria-hidden="true">
      <component :is="resolvedIcon" :size="16" aria-hidden="true" />
    </div>
    <div class="judex-card-title-row">
      <h3 class="judex-card-title">{{ title }}</h3>
    </div>
    <p v-if="description !== undefined" class="judex-card-description">{{ description }}</p>
    <div v-if="$slots.default" class="judex-card-body">
      <slot />
    </div>
  </div>
</template>
