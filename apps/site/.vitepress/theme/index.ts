import type { Theme } from 'vitepress';
import DefaultTheme from 'vitepress/theme';
import './custom.css';
import Layout from './Layout.vue';
import DocsBadge from './components/DocsBadge.vue';
import DocsCard from './components/DocsCard.vue';
import DocsCardGrid from './components/DocsCardGrid.vue';
import DocsSteps from './components/DocsSteps.vue';
import DocsTabItem from './components/DocsTabItem.vue';
import DocsTabs from './components/DocsTabs.vue';
import EcosystemSwitcher from './components/EcosystemSwitcher.vue';
import JudexMark from './components/JudexMark.vue';
import ProductVersion from './components/ProductVersion.vue';
import RuleIndexTable from './components/RuleIndexTable.vue';
import UpstreamCount from './components/UpstreamCount.vue';

const theme: Theme = {
  extends: DefaultTheme,
  Layout,
  enhanceApp({ app }) {
    app.component('JudexMark', JudexMark);
    app.component('EcosystemSwitcher', EcosystemSwitcher);
    app.component('DocsBadge', DocsBadge);
    app.component('DocsCard', DocsCard);
    app.component('DocsCardGrid', DocsCardGrid);
    app.component('DocsSteps', DocsSteps);
    app.component('DocsTabs', DocsTabs);
    app.component('DocsTabItem', DocsTabItem);
    app.component('ProductVersion', ProductVersion);
    app.component('UpstreamCount', UpstreamCount);
    app.component('RuleIndexTable', RuleIndexTable);
  },
};

export default theme;
