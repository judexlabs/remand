---
title: Remand 验证门禁
description: Remand 概览——独立运行的 Agent 优先静态校验、格式化与完整性门禁，在 ~/.remand/tools/ 中托管固定版本引擎并通过单一 remand.toml（v2）配置。
---

<DocsBadge text="MIT" variant="note" />

Remand（<ProductVersion product="remand" artifact="cli" />）是面向 TypeScript/JavaScript 与 Rust 仓库的**独立 Agent 优先静态校验、格式化与完整性门禁**。它优先复用仓库原生的 Vite+、Oxlint、Oxfmt 或 Clippy 配置，仅在缺少原生 JS/TS 配置时回退至隔离的用户级缓存（`~/.remand/tools/`），并叠加基于 diff 的 Tree-sitter 守卫、单向熵棘轮、自定义语言扩展与 8 工具 stdio MCP 服务。

## 为什么需要独立的 Agent 优先校验

传统 Linter 假设人类会在每个仓库维护配置 dotfiles 与 `devDependencies`；而 AI 编码 Agent 的常见失效模式是它们会为了拿到退出码 `0` 而走捷径：

- 添加行内豁免注释（`oxlint-disable`、`eslint-disable`、`@ts-expect-error`、`#[allow(...)]`）而不是修复根因。
- 跳过测试、删除断言，或使用固定睡眠、重试与拉高超时来掩盖竞态条件。
- 修改受锁定的编译器、清单或 CI 配置文件以削弱门禁。
- 让超大文件、扁平目录和历史豁免债随时间不断膨胀。

Remand 保持与现有 Linter 和编辑器诊断一致（默认 `source = "auto"`），在缺少原生 JS/TS 配置时回退至隔离工具缓存且不污染目标仓库，并通过 `remand.toml` 中的 `[languages.<id>]` 支持任意自定义语言。测试执行交还给仓库脚本与编码 Agent。

## 能力对比

| 能力 | Oxlint / Clippy | Lefthook / pre-commit | Remand |
| --- | --- | --- | --- |
| 直接复用现有 oxlint / Vite+ / clippy 配置 | 支持 | 支持 | 支持（原生优先，无漂移） |
| 零仓库 `devDependencies` 或 dotfiles 开箱即用 | 不支持 | 不支持 | 支持（隔离 `~/.remand/tools/`） |
| 单一自包含配置（`remand.toml` v2） | 不支持 | 部分 | 支持 |
| 在 Agent 模式下拦截新增豁免与 `WAIVER(...)` | 部分 | 不支持 | 支持（`RMD-WVR-001`） |
| 拦截弱化配置修改（允许棘轮严格向下收缩） | 不支持 | 不支持 | 支持（`RMD-CFG-001`） |
| 拦截删断言、跳过/聚焦测试、固定睡眠与重试 | 部分 | 不支持 | 支持（`RMD-TST-001`..`005`） |
| 单向熵棘轮（只降不升，Agent 模式严禁上调） | 不支持 | 不支持 | 支持（`RMD-RAT-001`..`002`） |
| 声明式自定义语言包（`sarif` / `json` / `regex` / `exit_code`） | 不支持 | 编排 | 支持（`[languages.<id>]`） |
| 确定性 `Why / Fix / Do NOT` 与 `ESCALATE_TO_HUMAN` 契约 | 不支持 | 不支持 | 支持（Compact / JSON / SARIF / MCP） |

## 核心支柱

<DocsCardGrid>
<DocsCard title="Diff 治理与 Tree-sitter 守卫" icon="warning">

在默认的 `--mode agent` 下锁定门禁、编译器、清单与 CI 配置，防止被削弱；并检查 JS/TS 与 Rust 变更中的豁免注释、测试篡改、静默吞错与非契约注释。

</DocsCard>
<DocsCard title="JS/TS 原生优先与托管回退" icon="approve-check">

优先运行仓库原生的 Vite+、Oxlint 与 Oxfmt（或自定义 `lint_command`/`fmt_command`），无原生配置时回退至 `~/.remand/tools/` 中经内嵌 npm SRI 校验的固定版本引擎，并支持声明式 `[languages.<id>]` 扩展。

</DocsCard>
<DocsCard title="单向熵棘轮" icon="setting">

在 `remand.toml` 中追踪存量技术债（`max_file_lines`、`max_files_per_dir`、`legacy_waivers`、`rust_unwrap`、`ts_any`），基线仅可通过 `remand ratchet sync` 向下收紧。

</DocsCard>
<DocsCard title="Stdio MCP 与 @judexlabs/remand-lint" icon="puzzle">

为编码 Agent 暴露 8 个 stdio MCP 工具（6 个只读 + 2 个幂等写入），并在 `~/.remand/tools/` 中自动打包 15 条深度 JS/TS 规则，同时支持在 Vite+/Oxlint 与 ESLint v9+ 中独立使用。

</DocsCard>
</DocsCardGrid>

## 诊断协议与退出码

每条诊断都源自统一的 <UpstreamCount source="remand" metric="rules" /> 条规范规则目录，包含确定性的 `Why`、`Fix`、`Do NOT` 指引，并支持 `compact`、`json`（schema v2）、`sarif` 三种机器可解析格式：

```text
FAIL (mode=agent, exit=2, 2 issues, 41ms)
RMD-CFG-001 [integrity] [ESCALATE_TO_HUMAN] remand.toml:1:1 — Locked configuration file modified in agent mode
  Why: Editing linter, compiler, workflow, or gate configuration weakens enforcement instead of fixing the underlying code defect.
  Fix: Revert the configuration change and fix the reported source defect directly; in agent mode only strict downward edits inside `[ratchet.*]` are permitted.
  Do NOT: Relax lint rules, widen ignore globs, alter `tsconfig*.json`, or modify CI workflows to bypass a failing check.
RMD-TST-004 [stability] [FIX] src/worker.test.ts:18:9 — Fixed wall-clock sleep inside test code
  Why: Hard-coded sleeps (`setTimeout`, `Bun.sleep`, `waitForTimeout`, `thread::sleep`, `tokio::time::sleep`) mask race conditions, slow test suites, and flake under load.
  Fix: Await a deterministic completion signal (event, promise, channel, condition variable, or fake timers) instead of sleeping.
  Do NOT: Increase the sleep duration, move it into a helper module, or add a `WAIVER` (this rule is never waivable).
```

| 退出码 | 含义 | 预期动作 |
| --- | --- | --- |
| `0` | `PASS` | 无阻断性诊断。 |
| `1` | `FIX` / `LOWER_RATCHET` | 修复源码缺陷、运行 `remand check --fix` / `remand fmt`，或执行 `remand ratchet sync`。 |
| `2` | `ESCALATE_TO_HUMAN` | 立即停机并请求人工介入，不得擅自修改锁定配置或添加豁免。 |
| `3` | 运行错误 | 排查无效 CLI 参数、未知规则 ID、格式错误或 v1 配置、Git 错误或子进程崩溃。 |

::: info 绝不静默跳过
当已启用或自动探测到的语言栈缺少托管工具或系统工具链（或在 `--offline` 模式下缓存缺失）时，Remand 会以 `RMD-ENV-001`（退出码 `2`） fail-closed 失败，而不会静默跳过检查。
:::

## 支持的语言栈

| 语言栈 | Linter | Formatter | 工具来源 | 深度守卫 / 插件 |
| --- | --- | --- | --- | --- |
| TypeScript / JavaScript | `vp lint` / `oxlint`（原生优先） | `vp fmt` / `oxfmt` | 仓库原生或 `~/.remand/tools/` | `@judexlabs/remand-lint` |
| Rust | `cargo clippy`（自动去重 `RMD-INT-002`） | `cargo fmt` | 系统工具链 | Tree-sitter 守卫 |
| 自定义（`[languages.<id>]`） | `sarif` / `json` / `regex` / `exit_code` | 可选命令 | `system` / `binary` / `npm` | 可选熵统计 |

## 已发布能力与后续规划

| 能力 | 状态 |
| --- | --- |
| `remand` CLI（8 个子命令，默认 `agent` 模式 + `human` / `ci`） | 已发布 |
| <UpstreamCount source="remand" metric="remandBuiltInRules" /> 条内置核心、治理、熵与 Tree-sitter 规则 | 已发布 |
| `@judexlabs/remand-lint`（<UpstreamCount source="remand" metric="remandLintRules" /> 条规则，支持 Oxlint/Vite+ 与 ESLint v9+） | 已发布 |
| 多源隔离托管工具缓存（`~/.remand/tools/`） | 已发布 |
| TS/JS（原生优先）与 Rust（Clippy 去重）内置适配器及声明式 `[languages.<id>]` | 已发布 |
| 5 张单向熵棘轮表与配置锁定治理 | 已发布 |
| Stdio MCP 服务（8 个工具：6 只读 + 2 幂等写入）与多宿主插件清单 | 已发布 |
| Compact、JSON schema v2 与 SARIF 2.1.0 输出格式 | 已发布 |
| macOS/Linux 预编译安装脚本（`SHA256SUMS.txt`）与 Windows `x86_64` 压缩包 | 已发布 |
| Homebrew、Scoop 与 Winget 包分发 | 规划中 |
| 基于 `[languages.<id>]` 的更多官方自定义语言配方 | 规划中 |
| Rust 更深的跨文件 AST 守卫 | 规划中 |
| 基于 `catalog/rules.json` 的自定义组织规则包 | 规划中 |

## 下一步

- 在[安装说明](/zh-cn/docs/installation)中安装 `remand`（以及可选的独立 `@judexlabs/remand-lint`）。
- 在[快速开始](/zh-cn/docs/quick-start)中初始化 `remand.toml`（v2）、同步托管工具并跑通首次门禁闭环。
- 在[规则参考](/zh-cn/docs/rules)中浏览全部 <UpstreamCount source="remand" metric="rules" /> 条规范规则。
- 在[MCP 与 Agent 插件](/zh-cn/docs/mcp)中将 8 工具 MCP 服务接入编码 Agent。
