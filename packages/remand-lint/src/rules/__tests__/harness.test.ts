import { describe, expect, it } from "vitest";
import { formatRuleMessage } from "../../catalog.js";
import { assertRuleBothEngines } from "./harness.js";

describe("catalog and dual-engine harness", () => {
  it("formats rule messages from catalog/rules.json without hardcoding .oxlintrc.jsonc", () => {
    const msg = formatRuleMessage("no-fixed-sleep");
    expect(msg).toContain("Why:");
    expect(msg).toContain("Fix:");
    expect(msg).toContain("Do NOT:");
    expect(msg).not.toContain(".oxlintrc.jsonc");

    const custom = formatRuleMessage("max-exports-per-module", "Too many exports (7 > 6)");
    expect(custom.startsWith("Too many exports (7 > 6)\nWhy:")).toBe(true);
    expect(custom).toContain("remand.toml");
    expect(custom).not.toContain(".oxlintrc.jsonc");

    expect(() => formatRuleMessage("does-not-exist")).toThrow(/does-not-exist/);
  });

  it("runs fixtures through both Oxlint and ESLint flat config", async () => {
    const probeRuleModule = `
      export default {
        meta: {
          type: "problem",
          docs: { description: "Probe rule for dual-engine harness verification" },
          schema: [],
        },
        create(context) {
          return {
            DebuggerStatement(node) {
              context.report({
                node,
                message: "Avoid debugger statements.\\nWhy: test\\nFix: remove\\nDo NOT: ignore",
              });
            },
          };
        },
      };
    `;

    await assertRuleBothEngines(
      "harness-probe",
      {
        valid: [{ code: "const count: number = 1;\nexport { count };\n", filename: "ok.ts" }],
        invalid: [
          {
            code: "const count: number = 1;\ndebugger;\nexport { count };\n",
            filename: "bad.ts",
            errors: [{ line: 2, messageIncludes: "Avoid debugger statements." }],
          },
        ],
      },
      { ruleSource: probeRuleModule },
    );
  });
});
