---
title: 安装
description: 通过预编译 macOS/Linux 安装脚本、Windows 归档包、crates.io 或源码安装 remand CLI，并在 ~/.remand/tools/ 中管理固定版本的校验引擎。
---

Remand 提供两个独立版本化的 MIT 许可产物：

- **`remand`**（crates.io 包名为 `remand-cli`，当前版本 <ProductVersion product="remand" artifact="cli" />）—— 包含核心治理、熵棘轮、Tree-sitter 守卫、隔离工具缓存与安装器、内置及自定义语言适配器与 8 工具 `remand mcp` 服务的独立 Rust CLI 二进制。
- **`@judexlabs/remand-lint`**（npm 包，当前版本 <ProductVersion product="remand" artifact="lint" />）—— <UpstreamCount source="remand" metric="remandLintRules" /> 条深度 JS/TS 规则，由 `remand` 自动打包进 `~/.remand/tools/`，也支持在 Vite+/Oxlint 与 ESLint v9+ 中独立安装使用。

## 预编译二进制（macOS 与 Linux）

POSIX 安装脚本会从 [GitHub Releases](https://github.com/judexlabs/remand/releases) 下载对应架构归档包，强制校验 `SHA256SUMS.txt` 后安装 `remand`：

```bash
curl -fsSL https://github.com/judexlabs/remand/releases/latest/download/install.sh | sh
```

可通过环境变量固定版本或自定义安装路径：

| 环境变量 | 用途 |
| --- | --- |
| `REMAND_VERSION` | 安装指定版本（例如 <ProductVersion product="remand" artifact="cli" />）而非 `latest`。 |
| `REMAND_INSTALL_DIR` | 覆盖 `remand` 二进制的安装目录。 |

预编译归档包覆盖五个目标平台：

- `aarch64-apple-darwin`
- `x86_64-apple-darwin`
- `x86_64-unknown-linux-gnu`
- `aarch64-unknown-linux-gnu`
- `x86_64-pc-windows-msvc`（`.zip` 压缩包，附带 `SHA256SUMS.txt`）

## Windows

从[最新 `remand@*` GitHub Release](https://github.com/judexlabs/remand/releases) 下载 `x86_64-pc-windows-msvc` `.zip` 压缩包与 `SHA256SUMS.txt`，校验 SHA-256 摘要后解压 `remand.exe` 并加入 `PATH`。

## 通过 crates.io 安装（Rust `>= 1.88`）

```bash
cargo install remand-cli
```

## 可选：`@judexlabs/remand-lint`（独立 JS/TS 使用）

Remand 会在隔离的 JS/TS 工具缓存中自动安装 `@judexlabs/remand-lint`。如果你也直接运行 Vite+、Oxlint 或 ESLint v9+（Node.js `>= 22.18.0`），可将其作为开发依赖安装：

```bash
pnpm add -D @judexlabs/remand-lint
```

预设配置见 [@judexlabs/remand-lint 规则](/zh-cn/docs/rules/remand-lint)。

## 从源码构建

```bash
git clone https://github.com/judexlabs/remand.git
cd remand
cargo install --path crates/remand-cli
```

## 验证安装

确认二进制可用、查看托管工具缓存状态并查询任意内置规则元数据：

```bash
remand --version
remand tools status
remand explain RMD-TST-004
```

::: tip 托管工具缓存与 Node.js
当未检测到原生 JS/TS 配置（或显式设置 `source = "managed"`）时，Remand 会将固定版本的 `oxlint`、`oxfmt` 与 `@judexlabs/remand-lint` 安装到 `~/.remand/tools/`（可通过 `REMAND_TOOLS_DIR` 覆盖）。离线或 CI 环境可使用 `remand tools sync` 预热缓存，并通过 `--offline`（或 `REMAND_OFFLINE=1`）禁止联网下载。仅当启用 `npm` 系语言栈（如 `ts` 或自定义 `npm` 工具）时才需要 Node.js（`>= 22.18.0`）；纯 Rust 仓库无需 Node.js。
:::

## 下一步

- 在[快速开始](/zh-cn/docs/quick-start)中生成 `remand.toml`（v2）、`.gitignore` 与 Agent/Git 钩子。
- 在[MCP 与 Agent 插件](/zh-cn/docs/mcp)中将 8 工具 MCP 服务接入编码 Agent。
