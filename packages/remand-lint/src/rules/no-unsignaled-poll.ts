import { formatRuleMessage } from '../catalog.js';
import { getMemberChain, type EstreeNode } from '../lib/ast.js';
import {
  getRuleFilename,
  subtreeContains,
  type RuleContext,
  type RuleModule,
  type RuleNode,
  type RuleVisitor,
} from '../lib/rule-utils.js';
import { isTestOrFixtureFile } from '../lib/test-context.js';

const SPY_MATCHER_METHODS = new Set([
  'toHaveBeenCalled',
  'toHaveBeenCalledTimes',
  'toHaveBeenCalledWith',
  'toHaveBeenLastCalledWith',
  'toHaveBeenNthCalledWith',
  'toHaveReturned',
  'toHaveReturnedTimes',
  'toHaveReturnedWith',
  'toHaveLastReturnedWith',
  'toHaveNthReturnedWith',
]);

const SPY_MOCK_PROPS = new Set(['calls', 'results', 'lastCall', 'invocationCallOrder']);

function isClockNowCall(node: EstreeNode): boolean {
  if (node.type !== 'CallExpression') {
    return false;
  }
  const chain = getMemberChain(node['callee']);
  return (
    chain !== null &&
    chain.length === 2 &&
    (chain[0] === 'Date' || chain[0] === 'performance') &&
    chain[1] === 'now'
  );
}

function isSpyCounterAccess(node: EstreeNode): boolean {
  if (node.type === 'MemberExpression') {
    const chain = getMemberChain(node);
    if (chain !== null) {
      for (let i = 0; i < chain.length - 1; i += 1) {
        const next = chain[i + 1];
        if (chain[i] === 'mock' && next !== undefined && SPY_MOCK_PROPS.has(next)) {
          return true;
        }
      }
    }
    const prop = node['property'] as Record<string, unknown> | undefined;
    if (!node['computed'] && prop?.['type'] === 'Identifier' && typeof prop['name'] === 'string') {
      return SPY_MATCHER_METHODS.has(prop['name']);
    }
  }
  return false;
}

function isPollCall(node: EstreeNode): boolean {
  const chain = getMemberChain(node['callee']);
  if (!chain) {
    return false;
  }
  if (chain.length === 1 && chain[0] === 'waitFor') {
    return true;
  }
  if (chain.length === 2 && chain[0] === 'expect' && chain[1] === 'poll') {
    return true;
  }
  return (
    chain.length === 2 && chain[0] === 'vi' && (chain[1] === 'waitFor' || chain[1] === 'waitUntil')
  );
}

const rule: RuleModule = {
  meta: {
    type: 'problem',
    docs: {
      description:
        'Disallow polling spy counters or looping on wall-clock deadlines instead of awaiting explicit signals.',
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    if (!isTestOrFixtureFile(getRuleFilename(context))) {
      return {};
    }

    const checkLoop = (node: RuleNode): void => {
      if (node['test'] && subtreeContains(node['test'], isClockNowCall)) {
        context.report({
          node,
          message: formatRuleMessage(
            'no-unsignaled-poll',
            'Wall-clock deadline polling loop in test.',
          ),
        });
      }
    };

    return {
      WhileStatement: checkLoop,
      DoWhileStatement: checkLoop,
      ForStatement: checkLoop,
      CallExpression(node: RuleNode) {
        if (!isPollCall(node)) {
          return;
        }
        const args = Array.isArray(node['arguments']) ? node['arguments'] : [];
        if (args[0] !== undefined && subtreeContains(args[0], isSpyCounterAccess)) {
          context.report({
            node,
            message: formatRuleMessage(
              'no-unsignaled-poll',
              'Polling spy or mock call counter without an explicit signal.',
            ),
          });
        }
      },
    };
  },
};

export default rule;
