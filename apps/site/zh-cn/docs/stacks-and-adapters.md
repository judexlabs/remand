---
title: 语言栈与适配器
description: 自动探测清单、JS/TS 原生优先解析（Vite+/Oxlint/Oxfmt）、托管回退缓存、Rust Clippy 去重、@judexlabs/remand-lint 覆盖，以及声明式自定义 [languages.<id>] 扩展。
---

Remand 会自动扫描仓库清单以探测 TypeScript/JavaScript 与 Rust 语言栈、合并同一语言栈内的嵌套根目录，并优先运行仓库原生的校验与格式化配置，仅在缺少原生 JS/TS 配置时回退至 `~/.remand/tools/` 中的固定版本引擎。

## 探测清单与支持矩阵

| 语言栈 | 清单 / 扩展名 | 工具来源 | 格式化器 | 深度守卫 / 插件 |
| --- | --- | --- | --- | --- |
| TypeScript / JavaScript（`ts`） | `package.json`、`tsconfig.json`、`vite.config.*`、`.oxlintrc.*` | 原生优先（`lint_command`/`fmt_command`、Vite+、`.oxlintrc.*`/`.oxfmtrc.*`）或隔离 npm 回退（`oxlint`、`oxfmt`、`@judexlabs/remand-lint`、`oxlint-tsgolint`） | `vp fmt` / `oxfmt` | `@judexlabs/remand-lint` |
| Rust（`rust`） | `Cargo.toml` | 系统（`cargo clippy`） | `cargo fmt` | Tree-sitter 守卫（自动去重 `RMD-INT-002`） |
| 自定义（`[languages.<id>]`） | `remand.toml` 中的 `extensions` / `manifests` | `system`、`binary`（SHA-256）或 `npm`（精确 semver） | 可选命令 | 可选熵统计 |

内置 Python 与 Go 适配器已在 `0.4` 移除；如需继续接入 Ruff 或 golangci-lint 等外部检查器，请使用下方声明式 `[languages.<id>]` 扩展。

### JS/TS 原生优先解析（`[languages.ts].source`）

Lint 与 Format 运行器各自按以下严格优先级独立解析：

- **Lint：** `lint_command` -> `source = "managed"` -> Vite+（`package.json` deps/devDeps 含 `vite-plus` 且存在 `vite.config.*` -> `vp lint`）-> `.oxlintrc.json` / `.oxlintrc.jsonc` / `oxlint.config.ts`（`oxlint`）-> `RMD-ENV-001`（若 `source = "native"`）-> 托管回退。
- **Format：** `fmt_command` -> `source = "managed"` -> Vite+（`vp fmt`）-> `.oxfmtrc.json` / `.oxfmtrc.jsonc`（`oxfmt`）-> `RMD-ENV-001`（若 `source = "native"`）-> 托管回退。

在原生模式下，Remand 省略 `--config`、`--disable-nested-config`、`--type-aware` 与 `--type-check`，完全交由仓库自身配置决定。不带路径分隔符的可执行文件会先沿祖先目录查找至仓库根的 `node_modules/.bin`，再回退至 `PATH`。

### 始终跳过的目录

目录扫描遵循 `.gitignore` 与 `remand.toml` 中的 `ignore.paths`，并始终跳过：

- `.git`
- `.remand`
- `node_modules`
- `target`
- `.venv`
- `venv`
- `__pycache__`
- `dist`
- `build`

## 托管工具缓存与 fail-closed 行为

Remand 将回退及自定义工具安装并缓存至 `~/.remand/tools/`（可通过 `REMAND_TOOLS_DIR` 或 `tools.cache_dir` 覆盖）：

- **隔离 npm 工具包（`oxc`）：** 仅当 TS lint 或 format 解析为托管回退时需要。使用内嵌 npm 锁文件并通过 SRI 校验安装固定版本的 `oxlint`、`oxfmt`、`@judexlabs/remand-lint` 与 `oxlint-tsgolint`（`--ignore-scripts`），仅在此时需要 Node.js `>= 22.18.0`。
- **自定义校验二进制：** 通过 TLS（`ring`）下载 `[languages.<id>.tool]` 声明的归档包，原子落盘前校验精确 SHA-256 摘要，并拒绝路径穿越与越界符号链接。
- **系统工具链（`cargo`）：** 直接从 `PATH` 解析。
- **缓存 CLI：** 使用 `remand tools status` 查看状态、`remand tools sync` 在线预热、`remand tools clean` 清理未引用槽位；传入 `--offline`（或设置 `REMAND_OFFLINE=1`）禁止联网下载。

托管模式下生成的临时配置文件（供 `oxlint` 与 `oxfmt` 使用）仅写入 `.remand/cache/`，保持仓库根目录整洁。

每种语言均可在 `remand.toml` 中配置 `enabled = "auto" | true | false`：

- `"auto"`（默认）—— 探测到匹配清单或扩展名时自动启用。
- `true` — 即使缺少清单也在仓库根目录强制运行。
- `false` — 显式禁用该语言适配器。

::: info 缺失工具链 fail-closed（RMD-ENV-001）
当 `gate.fail_on_missing_tool = true`（默认）且活跃语言栈缺失托管工具或系统工具链（或在 `--offline` 模式下缓存缺失）时，Remand 会以退出码 `2`（`ESCALATE_TO_HUMAN`）报出 `RMD-ENV-001`，绝不静默跳过检查。
:::

## 自动守卫去重

### TypeScript / JavaScript（`@judexlabs/remand-lint`）

在 **managed** 模式下，Remand 直接根据 `remand.toml` 中的 `[languages.ts]` 驱动 `@judexlabs/remand-lint` 并按栈抑制重叠的 Tree-sitter 守卫。在 **native** 模式下，校验无崩溃完成后会执行一次 `<prefix> --print-config`：顶层设为 `"deny"`、`"error"` 或 `2` 的规则可触发覆盖，但若任意 `overrides[].rules` 将该规则放宽为非 error 级别，则取消对应守卫的抑制（例如在测试覆盖中关闭 `no-double-type-assertion` 时会保留 `RMD-INT-002`）。若 `--print-config` 失败，Remand 宁可重复报告也绝不静默漏检。

| 已启用的 `@judexlabs/remand-lint` 规则 | 被覆盖的内置规则 |
| --- | --- |
| `preset = "recommended"`（managed） | `RMD-TST-004`、`RMD-TST-005`、`RMD-INT-001`、`RMD-INT-003` |
| `preset = "strict"` 或 `"all"`（managed） | `RMD-TST-004`、`RMD-TST-005`、`RMD-INT-001`、`RMD-INT-003`、`RMD-INT-002`（仅当 `guards.contract_comments = "all"` 且前缀为默认值时同时覆盖 `RMD-CMT-001`） |
| `"remand-lint/no-fixed-sleep"` 为 error/`deny` | `RMD-TST-004` |
| `"remand-lint/no-flake-masking"` 为 error/`deny` | `RMD-TST-005` |
| `"remand-lint/no-silent-catch"` 为 error/`deny` | `RMD-INT-001` |
| `"remand-lint/no-conditional-expect"` 为 error/`deny` | `RMD-INT-003` |
| 同时将 `no-double-type-assertion` 与 `no-unsafe-type-escape` 设为 error/`deny` | `RMD-INT-002` |

### Rust（`cargo clippy`）

当 `cargo clippy` 无工具崩溃完成且栈根目录下**每个**包含 `[package]` 的 `Cargo.toml` 均显式将 `unwrap_used`、`expect_used`、`todo`、`unimplemented`、`dbg_macro` 五条 lint 设为 `"deny"` 或 `"forbid"`（可在自身 `[lints.clippy]` 中定义，或通过 `[lints] workspace = true` 继承 `[workspace.lints.clippy]`）时，Remand 会自动抑制重叠的 Rust `RMD-INT-002` 守卫诊断以避免重复报错。`clippy::all` 等规则组不会触发去重。

无重叠的守卫（`RMD-WVR-001`、`RMD-TST-001`、`RMD-TST-002`、`RMD-TST-003`、`RMD-ENT-001`、`RMD-ENT-002`）在两类语言栈下均始终保持启用。

## 声明式自定义语言（`[languages.<id>]`）

可在 `remand.toml` 中通过离散 `argv` 参数数组（无 Shell 字符串拼接）与占位符 `{bin}`、`{files}`、`{root}`、`{config}` 接入任意语言或检查器：

```toml
[languages.sql]
extensions = [".sql"]
entropy = false

[languages.sql.tool]
provider = "system" # "system" | "binary" | "npm"
bin = "sqlfluff"

[languages.sql.lint]
command = ["{bin}", "lint", "--format", "json", "{files}"]
fix_command = ["{bin}", "fix", "{files}"]
format = "json" # "sarif" | "json" | "regex" | "exit_code"

[languages.sql.fmt]
command = ["{bin}", "format", "{files}"]
check_command = ["{bin}", "format", "--check", "{files}"]
check_format = "exit_code" # "list_files" | "exit_code"
```

- `provider = "binary"` 必须提供 `version`、`url` 与 64 位十六进制 `sha256`（`archive` 支持 `"tar.gz"`、`"zip"`、`"raw"`）。
- `provider = "npm"` 必须在 `version` 或 `packages` 中填写精确 semver 版本号（禁止版本范围）。
- `format = "regex"` 必须在 `regex` 中定义命名捕获组 `file` 与 `message`。
