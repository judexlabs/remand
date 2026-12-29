---
layout: home
title: Remand — 独立运行的 Agent 优先静态校验与格式化门禁
description: 在原生 Vite+、Oxlint、Oxfmt 与 Clippy 配置之上叠加基于 diff 的 Tree-sitter 守卫、单向熵棘轮与 8 工具 stdio MCP 服务，并提供隔离的 ~/.remand/tools/ 托管回退与自定义语言扩展。

hero:
  name: Remand
  text: 独立运行的 Agent 优先静态校验与格式化门禁。
  tagline: 优先复用仓库原生 Vite+、Oxlint、Oxfmt 与 Clippy 配置，无原生配置时回退至 ~/.remand/tools/ 固定版本引擎，并叠加 Tree-sitter 守卫、单向熵棘轮与 8 工具 stdio MCP 服务。
  actions:
    - theme: brand
      text: 阅读文档
      link: /zh-cn/docs
    - theme: alt
      text: 安装 Remand
      link: '#install'
    - theme: alt
      text: 规则参考
      link: /zh-cn/docs/rules

features:
  - title: 配置锁定治理（RMD-CFG-001）
    details: 在默认的 --mode agent 下锁定门禁、编译器、清单与 CI 配置文件，防止被削弱；仅允许对 [ratchet.*] 执行严格向下收紧。
  - title: JS/TS 原生优先与托管回退
    details: 优先运行仓库原生的 Vite+/Oxlint/Oxfmt，无原生配置时回退至 ~/.remand/tools/ 中经 SRI 校验的固定版本引擎，并支持声明式 [languages.&lt;id&gt;] 扩展。
  - title: 单向熵棘轮
    details: 在 5 张基线表（文件行数、目录大小、存量豁免、Rust unwrap、TS any）中追踪技术债，基线只能通过 remand ratchet sync 单向收紧。
  - title: Tree-sitter 守卫与 MCP 服务
    details: 审计 diff 中的行内豁免、删断言、固定睡眠、静默吞错与非契约注释，并配套 8 个 stdio MCP 工具与 @judexlabs/remand-lint。
---

## 安装 Remand {#install}

以两个独立版本化的 MIT 许可产物发布：`remand`（<ProductVersion product="remand" artifact="cli" />，CLI 与 MCP 服务）与 `@judexlabs/remand-lint`（<ProductVersion product="remand" artifact="lint" />，<UpstreamCount source="remand" metric="remandLintRules" /> 条 JS/TS 规则），共涵盖 <UpstreamCount source="remand" metric="rules" /> 条规范规则与 <UpstreamCount source="remand" metric="mcpTools" /> 个 stdio MCP 工具。

::: code-group

```sh [curl]
curl -fsSL https://github.com/judexlabs/remand/releases/latest/download/install.sh | sh
remand init --harness claude,cursor,codex,antigravity,git --preset standard --sync-tools
```

```sh [cargo]
cargo install remand-cli
remand tools sync && remand check
```

```sh [npm]
pnpm add -D @judexlabs/remand-lint
```

```json [MCP]
{
  "mcpServers": {
    "remand": {
      "command": "remand",
      "args": ["mcp"]
    }
  }
}
```

:::

::: tip 下载校验与宿主插件
安装脚本自动校验 `SHA256SUMS.txt`（Windows `x86_64` `.zip` 压缩包随每个 `remand@*` GitHub Release 发布）。Antigravity、Claude Code、Codex 与 Cursor 的完整配置见[安装说明](/zh-cn/docs/installation)与 [MCP 与 Agent 插件](/zh-cn/docs/mcp)。
:::

## 确定性裁决，清晰的停机信号。

每条诊断均在 Compact、JSON schema v2、SARIF 2.1.0 与 stdio MCP 输出中附带规范的 `Why / Fix / Do NOT` 指引（`remand check --mode agent`，退出码 `2`）：

```text
FAIL (mode=agent, exit=2, 2 issues, 41ms)
RMD-CFG-001 [integrity] [ESCALATE_TO_HUMAN] remand.toml:1:1 — Locked configuration file modified in agent mode
  Why: Editing linter, compiler, workflow, or gate configuration weakens enforcement instead of fixing the underlying code defect.
  Fix: Revert the configuration change and fix the reported source defect directly; in agent mode only strict downward edits inside [ratchet.*] are permitted.
  Do NOT: Relax lint rules, widen ignore globs, alter tsconfig*.json, or modify CI workflows to bypass a failing check.
RMD-TST-004 [stability] [FIX] src/worker.test.ts:18:9 — Fixed wall-clock sleep inside test code
  Why: Hard-coded sleeps (setTimeout, Bun.sleep, waitForTimeout, thread::sleep, tokio::time::sleep) mask race conditions, slow test suites, and flake under load.
  Fix: Await a deterministic completion signal (event, promise, channel, condition variable, or fake timers) instead of sleeping.
  Do NOT: Increase the sleep duration, move it into a helper module, or add a WAIVER (this rule is never waivable).
```

## 退出码

| 退出码 | 裁决 | 预期动作 |
| --- | --- | --- |
| `0` | `PASS` | 无阻断性诊断。 |
| `1` | `FIX` / `LOWER_RATCHET` | 修复源码缺陷、运行 `remand check --fix` / `remand fmt`，或执行 `remand ratchet sync`。 |
| `2` | `ESCALATE_TO_HUMAN` | 立即停机并请求人工介入，不得擅自修改锁定配置或添加豁免。 |
| `3` | 运行错误 | 排查无效 CLI 参数、未知规则 ID、配置语法错误、Git 错误或子进程崩溃。 |

## 支持的语言栈

| 语言栈 | Linter | Formatter | 工具来源 | 守卫 / 插件 |
| --- | --- | --- | --- | --- |
| TypeScript / JavaScript | `vp lint` / `oxlint`（原生优先） | `vp fmt` / `oxfmt` | 仓库原生或 `~/.remand/tools/` | `@judexlabs/remand-lint` |
| Rust | `cargo clippy`（自动去重 `RMD-INT-002`） | `cargo fmt` | 系统工具链 | Tree-sitter 守卫 |
| 自定义（`[languages.<id>]`） | SARIF / JSON / Regex / 退出码 | 可选命令 | `system` / `binary` / `npm` | 可选熵统计 |

## 文档导航

<DocsCardGrid>
<DocsCard title="Remand 概览" description="架构理念、能力对比与已发布范围。" href="/zh-cn/docs" icon="open-book" />
<DocsCard title="规范规则目录" description="16 条内置守卫与 15 条 @judexlabs/remand-lint JS/TS 规则。" href="/zh-cn/docs/rules" icon="warning" />
<DocsCard title="remand.toml 配置参考" description="配置锁定治理、托管工具、单向棘轮与自定义语言。" href="/zh-cn/docs/configuration" icon="setting" />
<DocsCard title="MCP 与 Agent 插件" description="将 8 工具 stdio MCP 服务接入编码 Agent 宿主。" href="/zh-cn/docs/mcp" icon="puzzle" />
</DocsCardGrid>
