import { formatRuleMessage } from '../catalog.js';
import {
  getMemberChain,
  getObjectProperty,
  getStaticStringValue,
  unwrapExpression,
  type EstreeNode,
} from '../lib/ast.js';
import {
  collectImportDeclaration,
  getRuleFilename,
  getStaticNumberValue,
  type ImportBinding,
  type RuleContext,
  type RuleModule,
  type RuleNode,
  type RuleVisitor,
} from '../lib/rule-utils.js';
import { isTestOrFixtureFile } from '../lib/test-context.js';

const MSW_SETUP_FILE_RE = /(?:^|\/)(?:mocks?|msw)\/|(?:^|\/)(?:test[-_.])?setup\.[cm]?[jt]sx?$/i;
const NODE_SERVER_MODULES = new Set([
  'http',
  'https',
  'net',
  'tls',
  'node:http',
  'node:https',
  'node:net',
  'node:tls',
]);
const MSW_NODE_MODULES = new Set(['msw/node']);
const MSW_BROWSER_MODULES = new Set(['msw/browser']);

function isMswRelevantFile(filename: string): boolean {
  return isTestOrFixtureFile(filename) || MSW_SETUP_FILE_RE.test(filename.replaceAll('\\', '/'));
}

function isCallToFactory(
  node: unknown,
  namedImports: ReadonlyMap<string, ImportBinding>,
  modules: ReadonlySet<string>,
  factoryName: string,
): boolean {
  const target = unwrapExpression(node);
  if (!target || target.type !== 'CallExpression') {
    return false;
  }
  const chain = getMemberChain(target['callee']);
  if (!chain || chain.length === 0) {
    return false;
  }
  const first = chain[0];
  if (chain.length === 1 && first !== undefined) {
    const binding = namedImports.get(first);
    if (binding) {
      return modules.has(binding.source) && binding.importedName === factoryName;
    }
    return first === factoryName;
  }
  if (chain.length === 2 && chain[1] === factoryName && first !== undefined) {
    const binding = namedImports.get(first);
    return binding !== undefined && modules.has(binding.source);
  }
  return false;
}

function resolveOptionsNode(
  arg: unknown,
  objectConsts: ReadonlyMap<string, EstreeNode>,
): EstreeNode | null {
  let resolved = unwrapExpression(arg);
  if (resolved?.type === 'Identifier' && typeof resolved['name'] === 'string') {
    resolved = objectConsts.get(resolved['name']) ?? resolved;
  }
  return resolved;
}

function validateMswOptions(
  arg: unknown,
  objectConsts: ReadonlyMap<string, EstreeNode>,
): string | null {
  if (arg === undefined) {
    return 'Missing `{ onUnhandledRequest: "error" }` option.';
  }
  const resolved = resolveOptionsNode(arg, objectConsts);
  if (!resolved || resolved.type !== 'ObjectExpression') {
    return 'MSW listener options must explicitly set `onUnhandledRequest: "error"`.';
  }

  const reqProp = getObjectProperty(resolved, 'onUnhandledRequest');
  if (!reqProp || getStaticStringValue(reqProp['value']) !== 'error') {
    return 'MSW must set `onUnhandledRequest: "error"`.';
  }

  const frameProp = getObjectProperty(resolved, 'onUnhandledFrame');
  if (frameProp && getStaticStringValue(frameProp['value']) !== 'error') {
    return 'MSW must set `onUnhandledFrame: "error"` when configuring frame handling.';
  }

  return null;
}

const rule: RuleModule = {
  meta: {
    type: 'problem',
    docs: {
      description:
        'Require `onUnhandledRequest: "error"` (and `onUnhandledFrame: "error"` when set) when starting MSW.',
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    if (!isMswRelevantFile(getRuleFilename(context))) {
      return {};
    }

    const namedImports = new Map<string, ImportBinding>();
    const namespaces = new Map<string, string>();
    const mswServerVars = new Set<string>();
    const mswWorkerVars = new Set<string>();
    const nodeServerVars = new Set<string>();
    const objectConsts = new Map<string, EstreeNode>();

    return {
      ImportDeclaration(node: RuleNode) {
        collectImportDeclaration(node, namedImports, namespaces);
      },
      VariableDeclarator(node: RuleNode) {
        const id = node['id'] as Record<string, unknown> | undefined;
        if (id?.['type'] !== 'Identifier' || typeof id['name'] !== 'string') {
          return;
        }
        const varName = id['name'];
        const init = unwrapExpression(node['init']);
        if (!init) {
          return;
        }
        if (init.type === 'ObjectExpression') {
          objectConsts.set(varName, init);
        } else if (isCallToFactory(init, namedImports, MSW_NODE_MODULES, 'setupServer')) {
          mswServerVars.add(varName);
        } else if (isCallToFactory(init, namedImports, MSW_BROWSER_MODULES, 'setupWorker')) {
          mswWorkerVars.add(varName);
        } else if (isCallToFactory(init, namedImports, NODE_SERVER_MODULES, 'createServer')) {
          nodeServerVars.add(varName);
        } else if (init.type === 'CallExpression') {
          const chain = getMemberChain(init['callee']);
          if (chain?.length === 2 && chain[1] === 'createServer') {
            const ns = chain[0] !== undefined ? namespaces.get(chain[0]) : undefined;
            if (ns !== undefined && NODE_SERVER_MODULES.has(ns)) {
              nodeServerVars.add(varName);
            }
          }
        }
      },
      CallExpression(node: RuleNode) {
        const callee = unwrapExpression(node['callee']);
        if (!callee || callee.type !== 'MemberExpression') {
          return;
        }
        const prop = callee['property'] as Record<string, unknown> | undefined;
        const method = !callee['computed'] && prop?.['type'] === 'Identifier' ? prop['name'] : null;
        if (method !== 'listen' && method !== 'start') {
          return;
        }

        const obj = unwrapExpression(callee['object']);
        const receiverName =
          obj?.type === 'Identifier' && typeof obj['name'] === 'string' ? obj['name'] : null;
        const args = Array.isArray(node['arguments']) ? node['arguments'] : [];

        if (method === 'start') {
          if (
            (receiverName !== null && mswWorkerVars.has(receiverName)) ||
            isCallToFactory(obj, namedImports, MSW_BROWSER_MODULES, 'setupWorker')
          ) {
            const problem = validateMswOptions(args[0], objectConsts);
            if (problem !== null) {
              context.report({ node, message: formatRuleMessage('strict-msw', problem) });
            }
          }
          return;
        }

        if (receiverName !== null && nodeServerVars.has(receiverName)) {
          return;
        }

        const isKnownMswServer =
          (receiverName !== null && mswServerVars.has(receiverName)) ||
          isCallToFactory(obj, namedImports, MSW_NODE_MODULES, 'setupServer');

        if (!isKnownMswServer) {
          if (args.length >= 1 && getStaticNumberValue(args[0]) !== null) {
            return;
          }
          if (args.length === 0 && receiverName !== 'server' && receiverName !== 'mswServer') {
            return;
          }
          const resolvedArg = args.length >= 1 ? resolveOptionsNode(args[0], objectConsts) : null;
          if (
            args.length >= 1 &&
            !getObjectProperty(resolvedArg, 'onUnhandledRequest') &&
            !getObjectProperty(resolvedArg, 'onUnhandledFrame')
          ) {
            return;
          }
        }

        const problem = validateMswOptions(args[0], objectConsts);
        if (problem !== null) {
          context.report({ node, message: formatRuleMessage('strict-msw', problem) });
        }
      },
    };
  },
};

export default rule;
