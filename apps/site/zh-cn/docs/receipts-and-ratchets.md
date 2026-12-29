---
title: 治理与单向熵棘轮
description: Remand 如何通过配置锁定治理（RMD-CFG-001）与五张基线表的单向熵棘轮（RMD-RAT-001..002）防止规则弱化与技术债回流，以及 v0.2 纯静态范围迁移说明。
---

Remand 通过两项确定性机制防止编码 Agent 削弱校验规则或让存量技术债回流：**配置锁定治理**与**单向熵棘轮**。

## 配置锁定治理（`RMD-CFG-001`）

在默认的 `--mode agent` 下，Remand 将当前工作区与 `diff.base`（默认 `HEAD`）对比，并拦截对匹配 `diff.lock_configs` 的任何文件的修改：

- `remand.toml`
- `tsconfig*.json`
- `Cargo.toml`
- `.github/workflows/*`

任何未经授权的修改都会触发 `RMD-CFG-001`（`ESCALATE_TO_HUMAN`，退出码 `2`）。启用 `allow_ratchet_shrink_in_agent_mode = true` 时，对 `remand.toml` 的唯一合法修改是对 `[ratchet.*]` 内已有键执行严格向下收缩或移除（通常由 `remand ratchet sync` 完成）。

::: info 暂存区治理完整性
在 `remand check --staged` 下，Remand 从 Git 暂存区（`:remand.toml`，回退至 `HEAD:remand.toml`）加载治理配置，确保未暂存的 `remand.toml` 修改无法削弱提交前检查。
:::

## 单向熵棘轮

棘轮机制让团队无需在第一天重构所有历史代码即可接入 Remand——同时数学级保证技术债**只降不升**。

### 五张棘轮基线表

| `remand.toml` 表名 | 追踪指标 |
| --- | --- |
| `[ratchet.max_file_lines]` | 超过 `guards.max_file_lines`（默认 `500`）的非测试、非生成源文件。 |
| `[ratchet.max_files_per_dir]` | 直接源文件数超过 `guards.max_files_per_dir`（默认 `20`）的目录。 |
| `[ratchet.legacy_waivers]` | 每个文件的存量行内豁免 / 禁用注释数。 |
| `[ratchet.rust_unwrap]` | Rust 生产代码中的存量 `unwrap()` / `expect()` 计数。 |
| `[ratchet.ts_any]` | TypeScript 生产代码中的存量显式 `any` 计数。 |

### 棘轮命令

```bash
remand ratchet status                  # 查看当前基线与实测计数
remand ratchet sync                    # 在债务减少后向下收紧 remand.toml 基线
remand ratchet snapshot --mode human   # 记录初始基线快照（仅限 human/CI）
```

| 诊断 | 触发条件 | 要求动作 |
| --- | --- | --- |
| `RMD-RAT-001`（`FIX`） | 实测计数超过了 `remand.toml` 中记录的基线。 | 将债务降回基线以下；严禁上调基线。 |
| `RMD-RAT-002`（`LOWER_RATCHET`） | 实测计数低于已记录基线。 | 运行 `remand ratchet sync` 锁定改善成果（已落入默认上限的条目会被自动移除）。 |

执行 `remand ratchet sync` 时，未被当前命令扫描到的键（例如 `legacy_waivers`）会被原样保留。

::: danger Agent 模式限制
在 `--mode agent` 下运行 `remand ratchet snapshot` 会直接退出 `2`（`RMD-CFG-001`），不会修改 `remand.toml`。仅允许人类创建或上调棘轮基线。
:::

## 迁移说明：v0.2 纯静态范围

自 `remand@0.2.0` 起，Remand 聚焦于独立的静态校验、格式化与完整性治理：

- 移除了 `remand test`、`.remand/receipt.json`、`--require-evidence`、`RMD-EVD-001..004`、`remand_test_receipt` 以及 `[ratchet.skipped_tests]`。
- 测试执行交回给仓库自身脚本与编码 Agent，Remand 继续执行静态测试完整性守卫（`RMD-TST-001`..`005` 与 `@judexlabs/remand-lint`）。
- 为保持外链兼容，当前页面路径（`/zh-cn/docs/receipts-and-ratchets`）予以保留。
