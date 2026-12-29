---
title: CI 与故障排查
description: 配置缓存 ~/.remand/tools/ 并上传 SARIF 2.1.0 的 GitHub Actions、本地 Git pre-commit 钩子，以及常见 Remand 退出码与诊断排查指南。
---

在 CI 中使用 `--mode ci`、缓存托管工具并配合 `--format sarif`，确保每个 Pull Request 都经过与本地完全一致的静态校验、格式化、配置治理与棘轮约束。

## GitHub Actions（上传 SARIF）

```yaml
name: Verify

on:
  pull_request:
  push:
    branches: [main, release]

permissions:
  contents: read
  security-events: write

jobs:
  remand:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0

      - name: Install Remand
        run: curl -fsSL https://github.com/judexlabs/remand/releases/latest/download/install.sh | sh

      - name: Sync managed tools
        run: remand tools sync

      - name: Run static verification gate
        run: |
          remand check \
            --mode ci \
            --base origin/${{ github.base_ref || github.ref_name }} \
            --format sarif > remand.sarif

      - name: Upload SARIF
        if: always()
        uses: github/codeql-action/upload-sarif@v3
        with:
          sarif_file: remand.sarif
```

::: tip 完整 Git 历史与工具缓存
请为 `actions/checkout` 保留 `fetch-depth: 0`，以便 `--base origin/...` 能准确计算变更行并拦截删断言（`RMD-TST-002`）或新增豁免（`RMD-WVR-001`）。可按 `remand.toml` 与操作系统/架构缓存 `~/.remand/tools`。
:::

## 本地 Git pre-commit 钩子

运行 `remand init --harness git` 会生成 `.githooks/pre-commit`：

```sh
#!/bin/sh
set -eu
exec remand check --staged --mode human
```

在本地克隆中激活仓库托管的钩子目录：

```bash
git config core.hooksPath .githooks
```

在 `--staged` 模式下，Remand 从暂存区 `:remand.toml`（回退至 `HEAD:remand.toml`）加载配置，防止未暂存的配置改动削弱提交前检查。

## 故障排查

### 退出码 `1`（`FIX` / `LOWER_RATCHET`）

| 诊断 | 原因与修复 |
| --- | --- |
| `RMD-RAT-001` | 指标超出 `remand.toml` 中记录的基线。请重构压降债务，不得上调基线。 |
| `RMD-RAT-002` | 指标已改善至基线以下。请运行 `remand ratchet sync` 将 `remand.toml` 向下收紧。 |
| `RMD-TST-001`..`005` | 存在跳过/聚焦标记、恒真测试、固定睡眠或重试/拉高超时。请修复测试或改用确定性同步信号。 |
| `oxfmt/format` / `rustfmt` | 运行 `remand fmt`（或 `remand check --fix`）格式化受影响文件。 |

### 退出码 `2`（`ESCALATE_TO_HUMAN`）

| 诊断 | 原因与修复 |
| --- | --- |
| `RMD-CFG-001` | 在 `--mode agent` 下修改了锁定配置，或调用了 `remand ratchet snapshot --mode agent`。请回滚修改或升级交由人工处理。 |
| `RMD-ENV-001` | 缺失托管工具、系统工具链，或在 `--offline` 模式下缓存缺失。请联网执行 `remand tools sync`、在 TS/JS 仓库确认 Node.js `>= 22.18.0`，或请人工补齐系统工具。 |
| `RMD-WVR-001` | 在 agent 模式下新增了行内禁用指令或 `WAIVER(...)`。请移除禁用指令并修复根因，或升级交由人工确认。 |
| `RMD-TST-002` | 修改的测试文件中测试数量或断言数净减少。请恢复校验或请人工确认有意移除。 |

### 退出码 `3`（运行错误）

- **未知规则 ID：** 请从[规则参考](/zh-cn/docs/rules)中选择规范 `RMD-*` ID 并执行 `remand explain <RULE_ID>`。
- **需要迁移配置（`version = 1`）：** 移除 `[evidence]`、将 `[adapters.*]` 重命名为 `[languages.*]`、移除 `[ratchet.skipped_tests]` 并升级至 `version = 2`（或重跑 `remand init`）。
- **`remand.toml` 格式错误：** Remand 使用严格解析（`deny_unknown_fields`）。请检查字段拼写、`[tools.versions]` 与自定义 `npm` 工具的精确 semver 版本号，以及 `format = "regex"` 是否定义了 `file`/`message` 命名捕获组。
- **找不到 Git 基准引用：** 请先 fetch 目标分支，或显式传入 `--base <ref>`。
