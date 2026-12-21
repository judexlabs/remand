import { formatRuleMessage } from "../catalog.js";
import { hasSafetyOrWaiverJustification } from "../lib/comments.js";
import {
  getRuleFilename,
  type RuleContext,
  type RuleModule,
  type RuleNode,
  type RuleVisitor,
} from "../lib/rule-utils.js";
import { isTestOrFixtureFile } from "../lib/test-context.js";

const rule: RuleModule = {
  meta: {
    type: "problem",
    docs: {
      description:
        "Disallow explicit `any` and non-null assertions (`!`) in non-test code without a SAFETY or WAIVER comment.",
    },
    schema: [],
  },
  create(context: RuleContext): RuleVisitor {
    if (isTestOrFixtureFile(getRuleFilename(context))) {
      return {};
    }
    return {
      TSAnyKeyword(node: RuleNode) {
        if (!hasSafetyOrWaiverJustification(context, node)) {
          context.report({
            node,
            message: formatRuleMessage(
              "no-unsafe-type-escape",
              "Explicit `any` in production code lacks a `// SAFETY:` or `// WAIVER(reason):` justification.",
            ),
          });
        }
      },
      TSNonNullExpression(node: RuleNode) {
        if (!hasSafetyOrWaiverJustification(context, node)) {
          context.report({
            node,
            message: formatRuleMessage(
              "no-unsafe-type-escape",
              "Non-null assertion (`!`) in production code lacks a `// SAFETY:` or `// WAIVER(reason):` justification.",
            ),
          });
        }
      },
    };
  },
};

export default rule;
