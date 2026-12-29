---
title: 配置参考
description: 完整 remand.toml v2 参考文档，包括 [tools] 缓存配置、standard 与 strict 预设对比、默认 lock_configs glob、[languages.*] 语言表与豁免策略。
---

Remand 从仓库根目录读取 `remand.toml`（`version = 2`）作为门禁、棘轮、守卫与语言设置来源。对于 TypeScript/JavaScript 栈，默认的 `source = "auto"` 会优先使用仓库自身的原生 Linter/Formatter 配置（`lint_command`/`fmt_command`、Vite+ `vite.config.*` 或 `.oxlintrc.*`/`.oxfmtrc.*`），确保编辑器与门禁诊断完全一致；仅在缺少原生配置时回退至托管临时配置。Rust 始终直接调用 `cargo clippy` 读取 `Cargo.toml` lints。解析启用 `deny_unknown_fields`，拼写错误会立即报错而不会静默失效。

## 完整 `remand.toml` 参考（`version = 2`）

```toml
version = 2

[gate]
default_mode = "agent"
max_issues = 10
fail_on_missing_tool = true

[tools]
auto_install = true
cache_dir = ""
npm_client = "auto" # "auto" | "npm" | "pnpm" | "bun"

[tools.versions]
# 可选精确 semver 锁定，例如 oxlint = "1.98.0"

[ignore]
paths = ["tests/adversarial/**", "fixtures/**"]

[diff]
base = "HEAD"
lock_configs = [
  "remand.toml",
  "tsconfig*.json",
  "Cargo.toml",
  ".github/workflows/*",
]
allow_ratchet_shrink_in_agent_mode = true

[guards]
contract_comments = "diff"
allowed_comment_prefixes = ["WHY", "INVARIANT", "SAFETY", "WARNING", "WAIVER"]
max_file_lines = 500
max_files_per_dir = 20

[languages.ts]
enabled = "auto" # "auto" | true | false
source = "auto" # "auto" | "native" | "managed"
# lint_command = ["vp", "lint"] # 可选自定义原生命令（argv 数组）
# fmt_command = ["vp", "fmt"]   # 可选自定义原生命令（argv 数组）
preset = "strict" # 仅 managed 模式生效："recommended" | "strict" | "all"
type_aware = "auto" # 仅 managed 模式生效："auto" | true | false
type_check = "auto" # 仅 managed 模式生效："auto" | true | false
fmt = true
fmt_web_assets = false

[languages.ts.fmt_options] # 仅 managed 模式生效
single_quote = true
semi = true
print_width = 100
tab_width = 2
trailing_comma = "all"
sort_package_json = true

[languages.ts.rules] # 仅 managed 模式生效
# "no-console" = "error"

# [[languages.ts.overrides]] # 仅 managed 模式生效
# files = ["src/index.ts"]
# rules = { "remand-lint/max-exports-per-module" = ["error", { max = 7 }] }

[languages.rust]
enabled = "auto"
fmt = true

[ratchet.max_file_lines]
[ratchet.max_files_per_dir]
[ratchet.legacy_waivers]
[ratchet.rust_unwrap]
[ratchet.ts_any]
```

## `standard` 与 `strict` 预设对比

`remand init --preset <standard|strict>` 在两个预设下均将 `gate.default_mode` 设为 `"agent"`，差异如下：

| 配置项 | `standard` | `strict` |
| --- | --- | --- |
| `languages.ts.preset` | `"strict"` | `"all"` |
| `guards.contract_comments` | `"diff"` | `"all"` |
| `guards.max_file_lines` | `500` | `400` |
| `guards.max_files_per_dir` | `20` | `16` |

## 各配置节说明

### `[gate]`

- `default_mode` — 未指定 `--mode` 且未设置 `CI=true`/`CI=1` 时的默认模式（默认 `"agent"`，可选 `"human"` 或 `"ci"`）。
- `max_issues` — `compact` 格式下展示问题的默认上限（`10`）。
- `fail_on_missing_tool` — 缺失必需托管工具或系统工具链时是否以 `RMD-ENV-001` fail-closed 失败（`true`）。

### `[tools]`

- `auto_install` — 首次运行时是否自动下载并缓存固定版本的托管工具（`true`）；会被 `--offline` 或 `REMAND_OFFLINE=1` 覆盖。
- `cache_dir` — 覆盖缓存目录（留空则默认 `~/.remand/tools/`；环境变量 `REMAND_TOOLS_DIR` 优先级更高）。
- `npm_client` — 隔离 npm 工具包使用的客户端（`"auto"`、`"npm"`、`"pnpm"` 或 `"bun"`）。
- `[tools.versions]` — 可选的工具 ID 到精确 semver 版本号的映射（拒绝版本范围）。

### `[languages.ts]` 来源校验

- `source = "auto"`（默认）—— 若设置了 `lint_command`/`fmt_command` 则直接运行，否则自动探测 Vite+ 或 `.oxlintrc.*`/`.oxfmtrc.*`，无原生配置时回退至 `~/.remand/tools/` 托管配置。
- `source = "native"` —— 要求存在原生配置或显式 `lint_command`/`fmt_command`（缺失时以 `RMD-ENV-001` fail-closed），并拒绝非默认的 managed 专属字段（`preset`、`rules`、`overrides`、`fmt_options`、`type_aware`、`type_check`）。
- `source = "managed"` —— 始终使用托管临时配置，并拒绝设置 `lint_command` / `fmt_command`。
- `lint_command` 与 `fmt_command` 必须是非空数组且 `argv[0]` 为非空可执行文件名或路径。

::: info 旧版 Go 与 Python 配置表（0.4+）
内置 `python` 与 `go` 支持已在 Remand `0.4` 移除。遗留的 `[languages.python]` 或 `[languages.go]` 表（包含布尔型 `fmt`、`select`/`ignore`/`line_length`/`allow_go_vet_fallback`，或缺少 `lint`/`fmt` 子表）会触发校验错误，提示删除该节或改用 `[languages.python.lint]` 定义自定义语言包。
:::

### `[diff]` 与配置锁定

4 条默认 `lock_configs` glob 在 `--mode agent` 下保护门禁、编译器、清单与 CI 定义不被削弱：

- `remand.toml`
- `tsconfig*.json`
- `Cargo.toml`
- `.github/workflows/*`

启用 `allow_ratchet_shrink_in_agent_mode = true` 时，`--mode agent` 下对 `remand.toml` 的唯一合法修改是对 `[ratchet.*]` 内条目执行严格向下收缩或移除（通常由 `remand ratchet sync` 完成）。

::: info 从 v1 迁移
传入 `version = 1` 配置会以退出码 `3` 退出并输出迁移提示：移除 `[evidence]`、将 `[adapters.*]` 重命名为 `[languages.*]`、移除 `[ratchet.skipped_tests]`，并升级至 `version = 2`（或重跑 `remand init`）。
:::

### `[guards]` 与契约注释

- `contract_comments` — `RMD-CMT-001` 的检查范围：`"off"`、`"diff"`（默认）或 `"all"`。
- `allowed_comment_prefixes` — 允许在源码中出现的持久契约前缀：`WHY`、`INVARIANT`、`SAFETY`、`WARNING`、`WAIVER`（此外允许 API 文档注释、shebang 与许可证头）。
- `max_file_lines` — `RMD-ENT-001` 的默认单文件行数上限（`500`）。
- `max_files_per_dir` — `RMD-ENT-002` 的默认目录直接源文件数上限（`20`）。

### 豁免策略

仅标记为 `waivable: true` 的规则（`RMD-WVR-001`、`RMD-TST-002`、`RMD-CMT-001`、`RMD-TS-012`、`RMD-TS-013`）接受 `WAIVER(reason):` 注释——且**仅限** `human` 或 `ci` 模式并附带经人工审核的非空理由。在 `--mode agent` 下新增任何 `WAIVER(...)` 或行内禁用指令都会触发 `RMD-WVR-001`（`ESCALATE_TO_HUMAN`，退出码 `2`）。

`RMD-TST-001`（跳过/聚焦测试）、`RMD-TST-004`（固定睡眠）、`RMD-TST-005`（重试/拉高超时）与 `RMD-CFG-001`（锁定配置）在任何模式下均**永久不可豁免**。
