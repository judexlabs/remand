---
title: 快速开始
description: 在仓库中初始化 Remand v2、同步托管工具、配置 Agent 与 Git 钩子、运行快速 diff 校验、格式化或自动修复代码，并通过静态门禁。
---

在[安装 `remand`](/zh-cn/docs/installation) 后，可在 1 分钟内跑通端到端静态校验闭环。

<DocsSteps>

1. **初始化仓库并同步托管工具**

   生成 v2 `remand.toml`、将 `.remand/` 写入 `.gitignore`、安装幂等的宿主钩子，并可选预热 `~/.remand/tools/` 中的托管工具：

   ```bash
   remand init --harness claude,cursor,codex,antigravity,git --preset standard --sync-tools
   ```

   两个预设均默认将 `gate.default_mode` 设为 `"agent"`。传入 `--preset strict` 会启用 `languages.ts.preset = "all"`、全量检查契约注释，并收紧 `max_file_lines`（`400`）与 `max_files_per_dir`（`16`）。

   安全创建或更新的文件（保留已有配置）：

   | 宿主 / 产物 | 文件路径 | 行为 |
   | --- | --- | --- |
   | 核心配置 | `remand.toml` | 仅在缺失时创建（`version = 2`），顶部注释列出已探测语言栈。 |
   | 缓存忽略 | `.gitignore` | 若尚未忽略则追加 `.remand/`。 |
   | `claude` | `.claude/settings.json` | 合并 `PostToolUse`（`--changed --fast --mode agent`）与 `Stop`（`--mode agent`）钩子。 |
   | `cursor` | `.cursor/rules/remand.mdc` | 缺失时创建全局生效的校验契约规则。 |
   | `codex` | `AGENTS.md` | 缺失时追加 `<!-- remand:begin -->` ... `<!-- remand:end -->` 契约块。 |
   | `antigravity` | `.agents/rules/remand.md` | 缺失时创建校验契约规则。 |
   | `git` | `.githooks/pre-commit` | 写入可执行 `remand check --staged --mode human` 钩子；通过 `git config core.hooksPath .githooks` 启用。 |

2. **编码期间运行快速反馈循环**

   迭代编辑时使用 `--changed --fast`（默认为 agent 模式），仅检查配置锁定治理与 diff 上的 Tree-sitter 守卫，跳过托管适配器与全量棘轮：

   ```bash
   remand check --changed --fast
   ```

3. **格式化并执行安全自动修复**

   使用已配置的格式化器整理文件、一键执行安全修复并复验，或运行 `remand lint` 跳过格式化检查：

   ```bash
   remand fmt
   remand check --fix
   remand lint
   ```

4. **通过完整静态校验门禁**

   联合运行配置治理、Tree-sitter 守卫、代码检查、格式检查与单向熵棘轮：

   ```bash
   remand check
   ```

   若门禁以退出码 `2`（`ESCALATE_TO_HUMAN`）失败，请立即停机并交由人工审核，切勿修改锁定配置或插入豁免注释。

5. **检查托管工具、棘轮与规则说明**

   查看缓存状态、当前熵基线，并在出现 `RMD-RAT-002` 时向下收紧余量：

   ```bash
   remand tools status
   remand ratchet status
   remand ratchet sync
   remand explain RMD-TST-004
   ```

</DocsSteps>

::: warning 存量技术债仓库的首次接入
若老仓库已超出默认阈值（例如存在超过 500 行的文件），请由人类执行一次 `remand ratchet snapshot --mode human` 在 `remand.toml` 中记录初始基线。`snapshot` 在 `--mode agent` 下会被刻意拦截（退出码 `2`，`RMD-CFG-001`）。
:::

## 下一步

- 在[CLI 与运行模式](/zh-cn/docs/cli-and-modes)中查看全部参数、模式、输出格式与退出码。
- 在[配置参考](/zh-cn/docs/configuration)中定制 `remand.toml`（v2）、托管工具设置与自定义语言。
- 在[MCP 与 Agent 插件](/zh-cn/docs/mcp)中将编码 Agent 接入 `remand mcp`。
