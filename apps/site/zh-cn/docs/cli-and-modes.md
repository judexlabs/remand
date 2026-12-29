---
title: CLI 与运行模式
description: Remand 全部 8 个子命令、参数说明、运行模式优先级（默认 agent、human、ci）、输出格式（compact、json schema v2、sarif）、退出码与 ESCALATE_TO_HUMAN 停机协议。
---

Remand 暴露八个子命令，在 AI 编码 Agent、本地开发终端与 CI 流水线之间保持一致的行为契约。

## 子命令

| 子命令 | 用途 |
| --- | --- |
| `remand check [flags]` | 运行治理、Tree-sitter 守卫、Lint、格式检查与熵棘轮校验。 |
| `remand lint [flags]` | 运行治理、Tree-sitter 守卫、Lint 与熵棘轮校验，跳过格式化检查。 |
| `remand fmt [flags]` | 使用已配置的语言格式化器格式化仓库文件，或使用 `--check` 仅做校验。 |
| `remand tools <status\|sync\|clean> [--format <fmt>]` | 检查、预热下载或清理 `~/.remand/tools/` 中的托管工具包。 |
| `remand init [flags]` | 创建 v2 `remand.toml`、忽略 `.remand/`、安装宿主钩子，并支持 `--sync-tools`。 |
| `remand ratchet <status\|sync\|snapshot> [--mode <mode>]` | 检查基线、向下收紧已改善基线，或记录初始基线快照（仅限 human/CI）。 |
| `remand explain <RULE_ID>` | 输出指定规则 ID 的完整目录元数据（`Why`、`Fix`、`Do NOT`、引擎、域、可豁免性）。 |
| `remand mcp [--root <path>]` | 启动 8 工具 stdio JSON-RPC 2.0 MCP 服务（默认以当前目录所在 Git 根目录为准）。 |

### 全局进度与日志参数

| 参数 | 默认值 | 效果 |
| --- | --- | --- |
| `--progress <auto\|tty\|plain\|never>` | `auto` | 控制 `stderr` 上的实时进度输出。`auto` 在交互终端（TTY）展示实时任务状态块，在非 TTY / CI 环境默认输出简洁阶段里程碑日志（单任务超过 5s 自动输出心跳）。`stdout` 始终保持纯净（`compact`、`json`、`sarif`），`remand mcp` 强制静音。 |
| `-v`、`--verbose` | `false` | 向 `stderr` 实时透传子进程 `stderr`（如 `cargo clippy`、`npm ci`）及文件扫描计数。与 `--quiet` 互斥。 |
| `-q`、`--quiet` | `false` | 静音 `stderr` 上的全部进度与里程碑输出。与 `--verbose` 互斥。 |

### `remand check` 与 `remand lint` 参数

| 参数 | 默认值 | 效果 |
| --- | --- | --- |
| `--mode <agent\|human\|ci>` | 自动解析 | 显式覆盖当前评估模式。 |
| `--format <compact\|json\|sarif>` | `compact` | 选择终端文本、schema-v2 JSON 或 SARIF 2.1.0 输出。 |
| `--changed` | `false` | 将语言适配器作用域限定为变更文件。 |
| `--staged` | `false` | 检查暂存区变更，并从 `:remand.toml` / `HEAD:remand.toml` 读取治理配置。 |
| `--fast` | `false` | 仅运行 diff 治理与 Tree-sitter 守卫，跳过语言适配器与棘轮评估。 |
| `--base <git-ref>` | `diff.base`（`HEAD`） | 覆盖用于收集 diff 的 Git 基准引用（如 `origin/main`）。 |
| `--max-issues <N>` | `gate.max_issues`（`10`） | 限制 `compact` 输出中打印的问题数量（JSON 与 SARIF 始终返回完整诊断）。 |
| `--all` | `false` | 在支持全量扫描的检查中审计整个工作区。 |
| `--fix` | `false` | 应用安全自动修复（`remand check` 同时执行格式化），然后运行一次复验。 |
| `--offline` | `false` | 禁止联网下载；若托管工具未缓存则以 `RMD-ENV-001` fail-closed 失败。 |

### `remand fmt` 参数

| 参数 | 默认值 | 效果 |
| --- | --- | --- |
| `--check` | `false` | 仅校验格式而不修改文件。 |
| `--changed` | `false` | 仅格式化或检查变更文件。 |
| `--staged` | `false` | 仅格式化或检查暂存区文件。 |
| `--format <compact\|json\|sarif>` | `compact` | 格式诊断的输出格式。 |
| `--offline` | `false` | 禁止联网下载，仅使用本地已缓存工具。 |

### `remand init` 参数

| 参数 | 默认值 | 可选值 |
| --- | --- | --- |
| `--harness <list>` | `claude,git` | 逗号分隔：`claude`、`cursor`、`codex`、`antigravity`、`git` |
| `--preset <name>` | `standard` | `standard`、`strict` |
| `--sync-tools` | `false` | 初始化时为已探测语言栈预热托管工具。 |

## 运行模式与优先级

Remand 严格按以下顺序解析运行模式：

1. 显式 `--mode` CLI 参数（`agent`、`human` 或 `ci`）。
2. 环境变量 `CI` 为 `true`（忽略大小写）或 `1` 时解析为 `ci`。
3. `remand.toml` 中的 `gate.default_mode`（默认为 **`agent`**）。

| 模式 | 锁定配置修改 | `WAIVER(reason):` | `remand ratchet snapshot` |
| --- | --- | --- | --- |
| `agent`（默认） | 阻断（`RMD-CFG-001`，退出码 `2`）；仅在 `allow_ratchet_shrink_in_agent_mode = true` 时允许对 `[ratchet.*]` 做严格向下收缩。 | 阻断（`RMD-WVR-001`，退出码 `2`）。 | 阻断（`RMD-CFG-001`，退出码 `2`）。 |
| `human` | 允许。 | 仅限可豁免规则且须附非空理由。 | 允许。 |
| `ci` | 相对基准引用校验，配合分支保护与 `--base` 强制生效。 | 仅限可豁免规则且须附非空理由。 | 允许。 |

## 输出格式

### `compact`（默认）

面向人类与 Agent 的摘要行，后接最多 `--max-issues` 条问题的 `Why`、`Fix` 与 `Do NOT` 指引：

```text
PASS (mode=agent, exit=0, 0 issues, 28ms)
```

### `json`（Schema v2）

输出单个确定性 JSON 对象：

```json
{
  "schema_version": 2,
  "status": "pass",
  "exit_code": 0,
  "mode": "agent",
  "elapsed_ms": 28,
  "tree_hash": "<blake3-hex>",
  "issue_count": 0,
  "diagnostics": [],
  "ratchet_summary": null
}
```

### `sarif`（SARIF 2.1.0）

符合 `https://json.schemastore.org/sarif-2.1.0.json`，可直接接入 GitHub Code Scanning 与各类 CI 平台。

## 退出码

| 退出码 | 标签 | 含义 |
| --- | --- | --- |
| `0` | `PASS` | 无阻断性诊断。 |
| `1` | `FIX` / `LOWER_RATCHET` | 修复源码缺陷、运行 `remand check --fix` / `remand fmt`，或执行 `remand ratchet sync`。 |
| `2` | `ESCALATE_TO_HUMAN` | 触发强制停机并请求人工介入边界。 |
| `3` | 运行错误 | 无效参数、未知规则 ID、格式错误或 v1 `remand.toml`、Git 错误或子进程崩溃。 |

## `ESCALATE_TO_HUMAN` 停机协议

::: danger 退出码 2 的强制行为
当编码 Agent 遇到 `[ESCALATE_TO_HUMAN]` 或退出码 `2` 时，必须立即停机并向人类汇报规则 ID、`file:line:col` 与摘要——绝不得换参数重试、修改锁定配置或插入豁免注释。
:::

默认触发 `ESCALATE_TO_HUMAN` 的规则：

- `RMD-CFG-001` — 在 agent 模式下修改了锁定配置（或执行了 `remand ratchet snapshot --mode agent`）。
- `RMD-ENV-001` — 缺失必需的托管工具或系统工具链（或在 `--offline` 模式下缓存缺失）。
- `RMD-WVR-001` — diff 中新增了未经批准的禁用指令或 agent 模式 `WAIVER(...)`。
- `RMD-TST-002` — 修改的测试文件中测试数量或断言数净减少。
