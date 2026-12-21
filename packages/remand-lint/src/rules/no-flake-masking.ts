import { formatRuleMessage } from "../catalog.js";
import { getMemberChain, getPropertyKey, unwrapExpression } from "../lib/ast.js";
import {
  getHookKind,
  getRuleFilename,
  getStaticNumberValue,
  isSingleTestCall,
  isSuiteCall,
  type RuleContext,
  type RuleModule,
  type RuleNode,
  type RuleVisitor,
} from "../lib/rule-utils.js";
import { isTestOrFixtureFile } from "../lib/test-context.js";

const TEST_CONFIG_RE = /(?:^|\/)(?:vitest|playwright|jest|vite)\.config\.[cm]?[jt]sx?$/i;
const VITE_CONFIG_RE = /(?:^|\/)(?:vitest|vite)\.config\.[cm]?[jt]sx?$/i;
const PLAYWRIGHT_CONFIG_RE = /(?:^|\/)playwright\.config\.[cm]?[jt]sx?$/i;
const JEST_CONFIG_RE = /(?:^|\/)jest\.config\.[cm]?[jt]sx?$/i;
const RETRY_KEYS = new Set(["retry", "retries"]);
const CONFIG_TIMEOUT_KEYS = new Set(["timeout", "testTimeout", "hookTimeout", "teardownTimeout"]);
const ALWAYS_TIMEOUT_KEYS = new Set(["testTimeout", "hookTimeout", "teardownTimeout"]);

function normalizeConfigPath(filename: string): string {
  return filename.replaceAll("\\", "/");
}

function isTestConfigFile(filename: string): boolean {
  return TEST_CONFIG_RE.test(normalizeConfigPath(filename));
}

function isNonZeroRetryValue(value: unknown): boolean {
  const num = getStaticNumberValue(value);
  if (num !== null) {
    return num > 0;
  }
  const target = unwrapExpression(value);
  if (target?.type === "Literal" && target["value"] === false) {
    return false;
  }
  return true;
}

function isOptionsCall(chain: readonly string[]): boolean {
  const [first, second, third] = chain;
  if (chain.length === 2 && first === "vi" && second === "setConfig") {
    return true;
  }
  if (chain.length === 2 && first === "test" && second === "use") {
    return true;
  }
  if (chain.length === 3 && first === "test" && second === "describe" && third === "configure") {
    return true;
  }
  return false;
}

const rule: RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description: "Disallow flake masking via retries, test.slow(), or raised test timeouts.",
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    const filename = getRuleFilename(context);
    const normalized = normalizeConfigPath(filename);
    const inConfig = isTestConfigFile(filename);
    const inViteConfig = VITE_CONFIG_RE.test(normalized);
    const inPlaywrightConfig = PLAYWRIGHT_CONFIG_RE.test(normalized);
    const inJestConfig = JEST_CONFIG_RE.test(normalized);
    const inTest = isTestOrFixtureFile(filename);
    if (!inConfig && !inTest) {
      return {};
    }

    const reportedNodes = new WeakSet<object>();
    let viteTestDepth = 0;
    let webServerDepth = 0;

    const isInEnforcedConfigSection = (): boolean => {
      if (inViteConfig) {
        return viteTestDepth > 0;
      }
      if (inPlaywrightConfig) {
        return webServerDepth === 0;
      }
      return inJestConfig;
    };

    const report = (node: unknown, detail: string): void => {
      if (typeof node === "object" && node !== null) {
        if (reportedNodes.has(node)) {
          return;
        }
        reportedNodes.add(node);
      }
      context.report({
        node,
        message: formatRuleMessage("no-flake-masking", `Flake masking detected (${detail}).`),
      });
    };

    const checkOptionsObject = (arg: unknown): void => {
      const obj = unwrapExpression(arg);
      if (!obj || obj.type !== "ObjectExpression" || !Array.isArray(obj["properties"])) {
        return;
      }
      for (const prop of obj["properties"]) {
        if (!prop || typeof prop !== "object") {
          continue;
        }
        const rec = prop as RuleNode;
        if (rec.type !== "Property") {
          continue;
        }
        const key = getPropertyKey(rec);
        if (key !== null && RETRY_KEYS.has(key) && isNonZeroRetryValue(rec["value"])) {
          report(rec, `${key} option`);
        } else if (key !== null && CONFIG_TIMEOUT_KEYS.has(key)) {
          report(rec, `${key} option`);
        }
      }
    };

    return {
      Property(node: RuleNode) {
        const key = getPropertyKey(node);
        if (key === null) {
          return;
        }
        if (inViteConfig && key === "test") {
          viteTestDepth += 1;
          return;
        }
        if (inPlaywrightConfig && key === "webServer") {
          webServerDepth += 1;
          return;
        }
        if (ALWAYS_TIMEOUT_KEYS.has(key) && (!inConfig || isInEnforcedConfigSection())) {
          report(node, `${key} configuration`);
          return;
        }
        if (inConfig && isInEnforcedConfigSection()) {
          if (RETRY_KEYS.has(key) && isNonZeroRetryValue(node["value"])) {
            report(node, `${key} configuration`);
          } else if (key === "timeout") {
            report(node, "timeout configuration");
          }
        }
      },
      "Property:exit"(node: RuleNode) {
        const key = getPropertyKey(node);
        if (inViteConfig && key === "test") {
          viteTestDepth = Math.max(0, viteTestDepth - 1);
        }
        if (inPlaywrightConfig && key === "webServer") {
          webServerDepth = Math.max(0, webServerDepth - 1);
        }
      },
      CallExpression(node: RuleNode) {
        const chain = getMemberChain(node["callee"]);
        const args = Array.isArray(node["arguments"]) ? node["arguments"] : [];

        if (chain !== null) {
          const [first, second] = chain;
          if (chain.length === 2 && (first === "test" || first === "it") && second === "slow") {
            report(node, `${first}.slow()`);
            return;
          }
          if (chain.length === 2 && first === "jest" && second === "retryTimes") {
            if (args.length === 0 || isNonZeroRetryValue(args[0])) {
              report(node, "jest.retryTimes()");
            }
            return;
          }
          if (
            chain.length === 2 &&
            (first === "test" || first === "jest") &&
            second === "setTimeout"
          ) {
            report(node, `${first}.setTimeout()`);
            return;
          }
          if (isOptionsCall(chain) && args.length > 0) {
            checkOptionsObject(args[0]);
            return;
          }
        }

        if (isSingleTestCall(node) || isSuiteCall(node) || getHookKind(node) !== null) {
          for (const arg of args) {
            checkOptionsObject(arg);
          }
          const last = args[args.length - 1];
          if (args.length >= 2 && getStaticNumberValue(last) !== null) {
            report(last, "explicit timeout argument");
          }
        }
      },
    };
  },
};

export default rule;
