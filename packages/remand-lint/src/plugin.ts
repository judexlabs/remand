import type { RuleModule } from "./lib/rule-utils.js";
import contractComments from "./rules/contract-comments.js";
import maxExportsPerModule from "./rules/max-exports-per-module.js";
import noColdStartInTest from "./rules/no-cold-start-in-test.js";
import noConditionalExpect from "./rules/no-conditional-expect.js";
import noDoubleTypeAssertion from "./rules/no-double-type-assertion.js";
import noElapsedTimeBound from "./rules/no-elapsed-time-bound.js";
import noFixedSleep from "./rules/no-fixed-sleep.js";
import noFlakeMasking from "./rules/no-flake-masking.js";
import noImportedMutation from "./rules/no-imported-mutation.js";
import noSilentCatch from "./rules/no-silent-catch.js";
import noTestDoubles from "./rules/no-test-doubles.js";
import noUnsafeTypeEscape from "./rules/no-unsafe-type-escape.js";
import noUnsignaledPoll from "./rules/no-unsignaled-poll.js";
import packageExports from "./rules/package-exports.js";
import strictMsw from "./rules/strict-msw.js";

export const RECOMMENDED_RULE_NAMES = [
  "no-test-doubles",
  "no-fixed-sleep",
  "no-flake-masking",
  "no-unsignaled-poll",
  "no-conditional-expect",
  "no-silent-catch",
  "no-imported-mutation",
  "no-elapsed-time-bound",
  "no-cold-start-in-test",
  "strict-msw",
] as const;

export const STRICT_RULE_NAMES = [
  ...RECOMMENDED_RULE_NAMES,
  "no-double-type-assertion",
  "no-unsafe-type-escape",
  "contract-comments",
] as const;

export const LAYOUT_RULE_NAMES = [
  "max-exports-per-module",
  "package-exports",
] as const;

export const ALL_RULE_NAMES = [
  ...STRICT_RULE_NAMES,
  ...LAYOUT_RULE_NAMES,
] as const;

export interface RemandLintPlugin {
  meta: {
    name: "remand-lint";
  };
  rules: Record<(typeof ALL_RULE_NAMES)[number], RuleModule>;
}

const plugin: RemandLintPlugin = {
  meta: {
    name: "remand-lint",
  },
  rules: {
    "no-test-doubles": noTestDoubles,
    "no-fixed-sleep": noFixedSleep,
    "no-flake-masking": noFlakeMasking,
    "no-unsignaled-poll": noUnsignaledPoll,
    "no-conditional-expect": noConditionalExpect,
    "no-silent-catch": noSilentCatch,
    "no-imported-mutation": noImportedMutation,
    "no-elapsed-time-bound": noElapsedTimeBound,
    "no-cold-start-in-test": noColdStartInTest,
    "strict-msw": strictMsw,
    "no-double-type-assertion": noDoubleTypeAssertion,
    "no-unsafe-type-escape": noUnsafeTypeEscape,
    "contract-comments": contractComments,
    "max-exports-per-module": maxExportsPerModule,
    "package-exports": packageExports,
  },
};

export default plugin;
