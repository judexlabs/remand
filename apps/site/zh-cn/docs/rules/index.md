---
title: 规则参考
description: Remand 全部 31 条规范规则的完整索引——包括 16 条内置核心、治理、熵与 Tree-sitter 规则，以及 15 条 @judexlabs/remand-lint JS/TS 规则。
---

Remand 强制执行 **<UpstreamCount source="remand" metric="rules" /> 条规范规则**，分布在两个引擎中：`remand` 二进制内的 **<UpstreamCount source="remand" metric="remandBuiltInRules" /> 条内置规则**（`remand-core`、`remand-adapters`、`remand-guards`）以及 [`@judexlabs/remand-lint`](/zh-cn/docs/rules/remand-lint) 中的 **<UpstreamCount source="remand" metric="remandLintRules" /> 条深度 JS/TS 规则**。

每条规则都具备稳定的 `RMD-*` ID、域分类（`integrity`、`stability`、`correctness`、`contract`、`entropy`）、默认动作（`FIX`、`LOWER_RATCHET`、`ESCALATE_TO_HUMAN`）、`waivable` 标记以及结构化的 `Why / Fix / Do NOT` 指引。

## 规则套件

<DocsCardGrid>
<DocsCard title="内置守卫与核心规则（16 条）" icon="warning">

<DocsBadge text="JS/TS · Rust" variant="note" /> 配置锁、熵棘轮、缺工具拦截、豁免指令、测试篡改、静默吞错与契约注释。

[浏览内置规则 →](/zh-cn/docs/rules/built-in)

</DocsCard>
<DocsCard title="@judexlabs/remand-lint（15 条）" icon="puzzle">

<DocsBadge text="Vite+ · Oxlint · ESLint v9+" variant="tip" /> 支持跨文件/路径别名睡眠追踪、测试替身检测、严格 MSW 校验、类型逃逸与模块布局约束。

[浏览 @judexlabs/remand-lint 规则 →](/zh-cn/docs/rules/remand-lint)

</DocsCard>
</DocsCardGrid>

## 通过 CLI 查询规则

```bash
remand explain RMD-TST-004
```

接入 `remand mcp` 的编码 Agent 可通过只读工具 `remand_explain_rule` 读取相同的目录元数据。

## 动作与豁免说明

| 术语 | 含义 |
| --- | --- |
| `FIX`（退出码 `1`） | 修复源码缺陷、运行 `remand check --fix` / `remand fmt` 或调整模块边界。 |
| `LOWER_RATCHET`（退出码 `1`） | 指标低于已记录基线；运行 `remand ratchet sync` 向下收紧以锁定收益。 |
| `ESCALATE_TO_HUMAN`（退出码 `2`） | 立即停机并询问人类，不得擅自修改锁定配置、豁免指令、缺失工具或删除的测试。 |
| `waivable: true` | 仅限在 `human` 或 `ci` 模式下使用经人工审核的 `WAIVER(reason):` 注释（agent 模式严禁）。 |

## 全部规则总表

<RuleIndexTable source="remand" locale="zh-cn" />

## 覆盖关系摘要

在 JS/TS 栈启用 `@judexlabs/remand-lint`（通过原生 `--print-config` 或 managed 预设 `[languages.ts].preset`）后，其更深层的 AST 规则会自动取代重叠的 Tree-sitter 检查（`RMD-TS-002` 覆盖 `RMD-TST-004`；`RMD-TS-003` 覆盖 `RMD-TST-005`；`RMD-TS-005` 覆盖 `RMD-INT-003`；`RMD-TS-006` 覆盖 `RMD-INT-001`；`RMD-TS-011` 与 `RMD-TS-012` 覆盖 `RMD-INT-002`；仅当 `guards.contract_comments = "all"` 且前缀为默认值时 `RMD-TS-013` 覆盖 `RMD-CMT-001`）。在 Rust 栈中，当每个 `[package]` 清单都将五条 panic 逃生 Clippy lint 设为 `deny`/`forbid` 时，`RMD-INT-002` 会自动去重。
