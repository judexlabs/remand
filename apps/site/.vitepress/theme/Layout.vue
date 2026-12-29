<script setup lang="ts">
import DefaultTheme from 'vitepress/theme';
import EcosystemSwitcher from './components/EcosystemSwitcher.vue';
import JudexMark from './components/JudexMark.vue';

const { Layout } = DefaultTheme;
</script>

<template>
  <Layout>
    <template #nav-bar-title-before>
      <span class="judex-mark-wrap">
        <JudexMark :size="20" />
      </span>
    </template>
    <template #nav-bar-content-before>
      <EcosystemSwitcher current-product-id="remand" />
    </template>
  </Layout>
</template>
