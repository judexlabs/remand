import plugin, {
  ALL_RULE_NAMES,
  LAYOUT_RULE_NAMES,
  RECOMMENDED_RULE_NAMES,
  STRICT_RULE_NAMES,
  type RemandLintPlugin,
} from './plugin.js';

export interface RemandEslintFlatConfig {
  name: string;
  plugins: {
    'remand-lint': RemandLintPlugin;
  };
  rules: Record<string, 'error'>;
}

function createFlatConfig(name: string, ruleNames: readonly string[]): RemandEslintFlatConfig {
  const rules: Record<string, 'error'> = {};
  for (const ruleName of ruleNames) {
    rules[`remand-lint/${ruleName}`] = 'error';
  }
  return {
    name: `remand-lint/${name}`,
    plugins: {
      'remand-lint': plugin,
    },
    rules,
  };
}

export const recommended: RemandEslintFlatConfig = createFlatConfig(
  'recommended',
  RECOMMENDED_RULE_NAMES,
);

export const strict: RemandEslintFlatConfig = createFlatConfig('strict', STRICT_RULE_NAMES);

export const layout: RemandEslintFlatConfig = createFlatConfig('layout', LAYOUT_RULE_NAMES);

export const all: RemandEslintFlatConfig = createFlatConfig('all', ALL_RULE_NAMES);
