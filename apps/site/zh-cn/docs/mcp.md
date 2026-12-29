---
title: MCP 服务与 Agent 插件
description: 将 Antigravity、Claude Code、Codex、Cursor 及通用 MCP 客户端接入返回 schema-v2 JSON 裁决的 8 工具 remand mcp stdio JSON-RPC 2.0 服务。
---

`remand mcp [--root <path>]` 启动本地 stdio JSON-RPC 2.0 MCP 服务，兼容 `2024-11-05` 与 `2025-03-26` 协议版本。省略 `--root` 时默认以当前工作目录所属 Git 根目录为准。

Remand 暴露 **8 个工具**：其中 **6 个为只读工具**（`readOnlyHint: true`、`destructiveHint: false`、`idempotentHint: true`），**2 个为幂等写入工具**（`readOnlyHint: false`、`destructiveHint: false`、`idempotentHint: true`），可在不破坏 agent 模式配置锁的前提下执行格式化与安全自动修复。所有 check/lint/fmt/fix 工具均返回 **schema-v2** JSON 裁决。

## 接入编码 Agent 宿主

接入插件或 MCP 服务前，请先确认 `remand` 二进制已在 `PATH` 中可用（见[安装说明](/zh-cn/docs/installation)）。

<DocsTabs :items='[{"value":"antigravity","label":"Antigravity"},{"value":"claude-code","label":"Claude Code"},{"value":"codex","label":"Codex"},{"value":"cursor","label":"Cursor 与 AGENTS.md"},{"value":"other","label":"其他 MCP 客户端"}]'>
<DocsTabItem value="antigravity">

直接从 `release` 分支安装 Remand 插件（清单位于 `plugins/remand/.antigravity-plugin/plugin.json`）：

```bash
agy plugin install https://github.com/judexlabs/remand/tree/release/plugins/remand
```

也可以运行 `remand init --harness antigravity` 生成仓库级规则文件。

</DocsTabItem>

<DocsTabItem value="claude-code">

添加市场并安装插件（清单位于 `.claude-plugin/marketplace.json`）：

```text
/plugin marketplace add judexlabs/remand
/plugin install remand@remand
```

若还需向 `.claude/settings.json` 写入 `PostToolUse` 与 `Stop` 钩子，请运行 `remand init --harness claude`。

</DocsTabItem>

<DocsTabItem value="codex">

添加市场并安装插件（清单位于 `.agents/plugins/marketplace.json`）：

```bash
codex plugin marketplace add judexlabs/remand
codex plugin add remand@remand
```

若需向 `AGENTS.md` 追加 `<!-- remand:begin -->` 校验契约，请运行 `remand init --harness codex`。

</DocsTabItem>

<DocsTabItem value="cursor">

生成 `.cursor/rules/remand.mdc` 和/或向 `AGENTS.md` 追加契约块：

```bash
remand init --harness cursor,codex
```

然后按下一个标签页中的通用 `mcpServers` 配置注册 `remand mcp` stdio 服务。

</DocsTabItem>

<DocsTabItem value="other">

在任意支持 stdio 的 MCP 客户端配置中注册 `remand mcp`：

```json
{
  "mcpServers": {
    "remand": {
      "command": "remand",
      "args": ["mcp"]
    }
  }
}
```

如果客户端未在目标仓库目录下启动服务，可传入 `"args": ["mcp", "--root", "/path/to/repo"]`。

</DocsTabItem>
</DocsTabs>

## MCP 工具（8 个）

| 工具 | 权限 | 用途 | 参数 |
| --- | --- | --- | --- |
| `remand_check` | 只读 | 运行治理、守卫、Lint、格式检查与棘轮，返回 schema-v2 JSON 裁决。 | `mode`（`"agent" \| "human" \| "ci"`，默认 `"agent"`）、`changed`（`boolean`，默认 `false`）、`fast`（`boolean`，默认 `false`）、`offline`（`boolean`，默认 `false`） |
| `remand_lint` | 只读 | 运行治理、守卫、Lint 与棘轮（跳过格式检查），返回 schema-v2 JSON 裁决。 | `mode`（`"agent" \| "human" \| "ci"`，默认 `"agent"`）、`changed`（`boolean`，默认 `false`）、`fast`（`boolean`，默认 `false`）、`offline`（`boolean`，默认 `false`） |
| `remand_diff_audit` | 只读 | 仅执行 diff 收集、配置锁定治理与 Tree-sitter 守卫（跳过适配器与棘轮）。 | `mode`（`"agent" \| "human" \| "ci"`，默认 `"agent"`） |
| `remand_ratchet_status` | 只读 | 查看单向棘轮基线与熵指标，不修改 `remand.toml`。 | `mode`（`"agent" \| "human" \| "ci"`，默认 `"agent"`） |
| `remand_tools_status` | 只读 | 查看已探测语言栈的托管工具缓存状态与缓存根目录。 | *（无）* |
| `remand_explain_rule` | 只读 | 返回指定规则 ID 的完整目录元数据与修复指引。 | `rule_id`（`string`，必填，例如 `"RMD-TST-004"`） |
| `remand_fmt` | 写入 | 使用已配置的语言格式化器整理仓库文件并返回 schema-v2 JSON 裁决。 | `changed`（`boolean`，默认 `false`）、`offline`（`boolean`，默认 `false`） |
| `remand_fix` | 写入 | 在保持配置锁定的前提下执行安全自动修复与格式化，随后复验并返回 schema-v2 JSON 裁决。 | `mode`（`"agent" \| "human" \| "ci"`，默认 `"agent"`）、`changed`（`boolean`，默认 `false`）、`offline`（`boolean`，默认 `false`） |

## 零豁免 Agent 纪律

::: info plugins/remand/rules/AGENTS.md 内置规则
- 编辑期间运行 `remand check --changed --fast`，收尾前运行 `remand check`（默认为 `--mode agent`；可用 `remand lint` 跳过格式化或 `remand fmt` 整理格式）。
- 离线环境缺失托管工具时运行 `remand tools sync`；绝不得在 `remand.toml` 中禁用语言以消音 `RMD-ENV-001`。
- 出现 `RMD-RAT-002` 时运行 `remand ratchet sync` 向下收紧基线；agent 模式下严禁上调基线或运行 `remand ratchet snapshot`。
- 将 `ESCALATE_TO_HUMAN`（退出码 `2`）视为强制停机信号，不得修改锁定配置或绕过门禁。
- 在 `--mode agent` 下严禁新增行内豁免（`oxlint-disable`、`eslint-disable`、`@ts-expect-error`、`#[allow(...)]`、`# noqa`、`//nolint`）或 `WAIVER(...)` 注释。
- 使用 `remand explain <RULE_ID>`（或 MCP 工具 `remand_explain_rule`）获取准确的规则原因、修复步骤与禁止做法。
:::
