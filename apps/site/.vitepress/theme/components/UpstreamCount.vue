<script setup lang="ts">
import { computed } from 'vue';
import { resolveUpstreamCount } from '../../../src/lib/upstream-markdown.ts';

const props = defineProps<{
  source: 'remand';
  metric: 'rules' | 'mcpTools' | 'remandBuiltInRules' | 'remandLintRules';
}>();

const count = computed(() => resolveUpstreamCount(props.source, props.metric));
</script>

<template>
  <span class="judex-tabular">{{ count }}</span>
</template>
