import { formatRuleMessage } from '../catalog.js';
import { getMemberChain } from '../lib/ast.js';
import {
  collectImportDeclaration,
  getCallbackArg,
  getRuleFilename,
  isSingleTestCall,
  type ImportBinding,
  type RuleContext,
  type RuleModule,
  type RuleNode,
  type RuleVisitor,
} from '../lib/rule-utils.js';
import { isTestOrFixtureFile } from '../lib/test-context.js';

const CHILD_PROCESS_MODULE_RE = /^(?:node:)?child_process$/;
const CHILD_PROCESS_METHODS = new Set([
  'spawn',
  'spawnSync',
  'exec',
  'execSync',
  'execFile',
  'execFileSync',
  'fork',
]);
const BARE_CHILD_PROCESS_NAMES = new Set([
  'spawn',
  'spawnSync',
  'execFile',
  'execFileSync',
  'fork',
]);
const BROWSER_MODULES = new Set(['playwright', 'playwright-core', '@playwright/test']);
const BROWSER_ENGINES = new Set(['chromium', 'firefox', 'webkit']);
const PUPPETEER_MODULES = new Set(['puppeteer', 'puppeteer-core']);
const LAUNCH_METHODS = new Set(['launch', 'launchPersistentContext']);

function detectColdStart(
  chain: readonly string[],
  namedImports: ReadonlyMap<string, ImportBinding>,
  namespaces: ReadonlyMap<string, string>,
): string | null {
  const [first, second] = chain;
  if (first === undefined) {
    return null;
  }

  if (chain.length === 1) {
    const binding = namedImports.get(first);
    if (binding) {
      if (
        CHILD_PROCESS_MODULE_RE.test(binding.source) &&
        CHILD_PROCESS_METHODS.has(binding.importedName)
      ) {
        return `${binding.importedName}()`;
      }
      if (PUPPETEER_MODULES.has(binding.source) && binding.importedName === 'launch') {
        return 'puppeteer.launch()';
      }
      if (binding.source === 'vite' && binding.importedName === 'build') {
        return 'vite.build()';
      }
      return null;
    }
    if (BARE_CHILD_PROCESS_NAMES.has(first)) {
      return `${first}()`;
    }
    return null;
  }

  if (chain.length === 2 && second !== undefined) {
    const nsSource = namespaces.get(first);
    if (nsSource !== undefined) {
      if (CHILD_PROCESS_MODULE_RE.test(nsSource) && CHILD_PROCESS_METHODS.has(second)) {
        return `${first}.${second}()`;
      }
      if (nsSource === 'vite' && second === 'build') {
        return `${first}.build()`;
      }
      if (PUPPETEER_MODULES.has(nsSource) && second === 'launch') {
        return `${first}.launch()`;
      }
    }

    const binding = namedImports.get(first);
    if (binding) {
      if (
        BROWSER_MODULES.has(binding.source) &&
        BROWSER_ENGINES.has(binding.importedName) &&
        LAUNCH_METHODS.has(second)
      ) {
        return `${binding.importedName}.${second}()`;
      }
      if (
        PUPPETEER_MODULES.has(binding.source) &&
        binding.importedName === 'default' &&
        second === 'launch'
      ) {
        return 'puppeteer.launch()';
      }
      if (
        CHILD_PROCESS_MODULE_RE.test(binding.source) &&
        binding.importedName === 'default' &&
        CHILD_PROCESS_METHODS.has(second)
      ) {
        return `${first}.${second}()`;
      }
      return null;
    }

    if (BROWSER_ENGINES.has(first) && LAUNCH_METHODS.has(second)) {
      return `${first}.${second}()`;
    }
    if (first === 'puppeteer' && second === 'launch') {
      return 'puppeteer.launch()';
    }
    if (first === 'vite' && second === 'build') {
      return 'vite.build()';
    }
  }

  return null;
}

const rule: RuleModule = {
  meta: {
    type: 'problem',
    docs: {
      description:
        'Disallow spawning child processes, launching browsers, or running builds inside individual test bodies.',
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    if (!isTestOrFixtureFile(getRuleFilename(context))) {
      return {};
    }

    const namedImports = new Map<string, ImportBinding>();
    const namespaces = new Map<string, string>();
    const testCallbacks = new WeakSet<object>();
    const scopeDepths: boolean[] = [];
    let testBodyDepth = 0;

    const enterFn = (node: RuleNode): void => {
      const isTest = testCallbacks.has(node);
      scopeDepths.push(isTest);
      if (isTest) {
        testBodyDepth += 1;
      }
    };

    const exitFn = (): void => {
      if (scopeDepths.pop()) {
        testBodyDepth = Math.max(0, testBodyDepth - 1);
      }
    };

    return {
      ImportDeclaration(node: RuleNode) {
        collectImportDeclaration(node, namedImports, namespaces);
      },
      FunctionDeclaration: enterFn,
      FunctionExpression: enterFn,
      ArrowFunctionExpression: enterFn,
      'FunctionDeclaration:exit': exitFn,
      'FunctionExpression:exit': exitFn,
      'ArrowFunctionExpression:exit': exitFn,
      CallExpression(node: RuleNode) {
        if (isSingleTestCall(node)) {
          const cb = getCallbackArg(node);
          if (cb) {
            testCallbacks.add(cb);
          }
          return;
        }
        if (testBodyDepth === 0) {
          return;
        }
        const chain = getMemberChain(node['callee']);
        if (!chain) {
          return;
        }
        const hit = detectColdStart(chain, namedImports, namespaces);
        if (hit !== null) {
          context.report({
            node,
            message: formatRuleMessage(
              'no-cold-start-in-test',
              `Cold-start operation \`${hit}\` runs inside a test body.`,
            ),
          });
        }
      },
    };
  },
};

export default rule;
