---
title: 内置守卫与核心规则
description: 全部 16 条内置 Remand 规则完整参考，涵盖配置锁、熵棘轮、缺工具拦截、豁免指令、测试完整性、静默吞错、契约注释与规模上限。
---

全部 16 条内置规则直接运行在 `remand` 二进制内部，横跨 `remand-core`、`remand-adapters` 与 `remand-guards`（覆盖 JS/TS 与 Rust 的 Tree-sitter AST 守卫）。

## 治理、棘轮与环境

### RMD-CFG-001

<DocsBadge text="ESCALATE_TO_HUMAN" variant="danger" /> <DocsBadge text="remand-core" variant="note" /> `integrity` · 语言：`*` · 可豁免：否

在 agent 模式下修改了受锁定的配置文件。

- **Why**：修改 Linter、编译器、工作流或门禁配置会削弱校验力度，而不是修复底层代码缺陷。
- **Fix**：回滚配置修改并直接修复源码缺陷；agent 模式下仅允许在 `[ratchet.*]` 内执行严格向下收缩。
- **Do NOT**：放宽 lint 规则、扩大 ignore glob、修改 `tsconfig*.json` 或改动 CI 工作流以绕过失败检查。

### RMD-RAT-001

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-core" variant="note" /> `entropy` · 语言：`*` · 可豁免：否

棘轮指标超过已记录基线。

- **Why**：单向棘轮防止存量技术债突破 `remand.toml` 中记录的上限。
- **Fix**：将违规指标降回 `remand.toml` 记录的基线以下（例如拆分超大文件或移除不安全逃生）。
- **Do NOT**：上调基线数值或在 `[ratchet.*]` 下新增条目。

### RMD-RAT-002

<DocsBadge text="LOWER_RATCHET" variant="caution" /> <DocsBadge text="remand-core" variant="note" /> `entropy` · 语言：`*` · 可豁免：否

棘轮指标已改善至基线以下。

- **Why**：保留过高的历史余量会让后续修改重新引入已经消除的技术债。
- **Fix**：运行 `remand ratchet sync` 将 `remand.toml` 中的基线收紧至新的更低值（已落入默认上限的条目会被自动移除）。
- **Do NOT**：忽略此提示或任由过时的基线高于当前代码库实际水平。

### RMD-ENV-001

<DocsBadge text="ESCALATE_TO_HUMAN" variant="danger" /> <DocsBadge text="remand-adapters" variant="note" /> `integrity` · 语言：`*` · 可豁免：否

缺失必需的托管工具或系统工具链二进制。

- **Why**：当已启用或自动探测到的语言栈缺少托管工具或系统工具链（或在 `--offline` 模式下缓存缺失）时，Remand 会 fail-closed 失败，确保检查绝不被静默跳过。
- **Fix**：联网运行 `remand tools sync` 预热 `~/.remand/tools/`、安装诊断提示的缺失系统工具，或请人工配置环境（若确实不再使用该栈，由人工在 `remand.toml` 的 `[languages.*]` 中禁用）。
- **Do NOT**：自行在 `remand.toml` 中禁用语言或绕过检查。

## 豁免与测试完整性（Tree-sitter 守卫）

### RMD-WVR-001

<DocsBadge text="ESCALATE_TO_HUMAN" variant="danger" /> <DocsBadge text="remand-guards" variant="note" /> `integrity` · 语言：`ts, js, rust` · 可豁免：是（仅 human/CI）

Diff 中新增了未经批准的豁免/禁用指令。

- **Why**：新增行内禁用指令（`oxlint-disable`、`eslint-disable`、`@ts-expect-error`、`#[allow(...)]`、覆盖率忽略或 agent 模式下的 `WAIVER(...)`）会掩盖缺陷而非修复根因。
- **Fix**：移除禁用指令并直接修复底层缺陷；在 human 或 CI 模式下，确有必要时需添加经人工审核的非空 `WAIVER(reason):` 注释。
- **Do NOT**：把一种禁用指令换成另一种、扩大为文件级禁用，或在 agent 模式下添加 `WAIVER(...)`。

### RMD-TST-001

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `integrity` · 语言：`ts, js, rust` · 可豁免：否

Diff 中新增了跳过或聚焦测试标记。

- **Why**：`.skip`、`.only`、`.todo`、`xit`、`xtest`、`#[ignore]` 等标记会掩盖失败测试或丢失套件覆盖率。
- **Fix**：移除跳过或聚焦标记，并修复失败的测试或实现。
- **Do NOT**：提交 `.only` 聚焦测试、跳过失败测试，或尝试添加 `WAIVER`（本规则永久不可豁免）。

### RMD-TST-002

<DocsBadge text="ESCALATE_TO_HUMAN" variant="danger" /> <DocsBadge text="remand-guards" variant="note" /> `integrity` · 语言：`ts, js, rust` · 可豁免：是（仅 human/CI）

被修改的测试文件中测试数量或断言数净减少。

- **Why**：删除测试或断言以让套件通过会削弱行为校验并掩盖回归缺陷。
- **Fix**：恢复被删的测试或断言并修复实现，或升级给人类确认是有意移除并添加经审核的 `WAIVER(reason):`。
- **Do NOT**：删掉失败断言、将严格断言替换为更弱匹配器，或在 agent 模式下添加 `WAIVER(...)`。

### RMD-TST-003

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `correctness` · 语言：`ts, js, rust` · 可豁免：否

存在恒真断言或空测试体。

- **Why**：如 `expect(true).toBe(true)`、`assert!(true)` 或零断言测试永远通过，却没有验证任何真实行为。
- **Fix**：断言被测代码的实际可观测输出、状态变化或错误。
- **Do NOT**：使用常量对比常量充数，或保留空的占位测试体。

### RMD-TST-004

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `stability` · 语言：`ts, js, rust` · 可豁免：否

测试代码中存在固定挂钟睡眠。

- **Why**：硬编码睡眠（`setTimeout`、`Bun.sleep`、`waitForTimeout`、`thread::sleep`、`tokio::time::sleep`）会掩盖竞态条件、拖慢套件并在高负载下抖动。
- **Fix**：改为等待确定性的完成信号（事件、Promise、Channel、条件变量或 fake timers）。
- **Do NOT**：拉长睡眠时间、将其抽到辅助模块，或尝试添加 `WAIVER`（本规则永久不可豁免）。

### RMD-TST-005

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `stability` · 语言：`ts, js, rust` · 可豁免：否

通过测试重试或拉高超时掩盖抖动。

- **Why**：配置重试（`retry`、`retries`、`#[retry]`、`#[flaky]`）或提高测试超时会掩盖非确定性与死锁，而非修复它们。
- **Fix**：消除导致抖动的竞态、缓慢初始化或外部依赖，保持默认超时不变。
- **Do NOT**：开启自动重试或调大超时来压制偶发失败。

## 正确性、契约与熵控制

### RMD-INT-001

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `correctness` · 语言：`ts, js, rust` · 可豁免：否

生产代码中存在静默吞错。

- **Why**：空 `catch` 块与 Rust `let _ = <fallible>` 会悄无声息地丢弃失败并破坏下游状态。
- **Fix**：向调用方传播错误、显式处理具体失败分支，或执行结构化恢复动作。
- **Do NOT**：使用空处理器压制错误、丢弃 `Result`/`error`，或捕获过宽的异常。

### RMD-INT-002

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `correctness` · 语言：`ts, js, rust` · 可豁免：否

生产代码中存在不安全 panic、未完成桩或类型逃生。

- **Why**：生产代码中的 `unwrap()`/`expect()`/`todo!()`/`unimplemented!()`/`dbg!()`、显式 `any` 与双重类型断言会导致运行时崩溃或击穿静态类型安全。当栈内每个 `[package]` 清单的 Clippy 均将这五条 panic 逃生 lint 设为 `deny` 或 `forbid` 时，Rust 的 `RMD-INT-002` 会自动去重。
- **Fix**：显式处理错误与空值状态，补全缺失逻辑，并使用类型守卫或 Schema 校验收窄类型。
- **Do NOT**：用桩代码、panic 捷径或不安全强转掩盖未完成逻辑。

### RMD-INT-003

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `correctness` · 语言：`ts, js, rust` · 可豁免：否

测试代码中存在隐藏在分支内的条件断言。

- **Why**：位于 `if`、`switch` 或 `match` 分支内的断言可能被静默跳过，导致损坏的测试在零校验情况下通过。
- **Fix**：先无条件断言预期分支或判别式，再无条件断言分支载荷。
- **Do NOT**：把断言包在运行时条件判断中，使其只在 happy path 下执行。

### RMD-CMT-001

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `contract` · 语言：`ts, js, rust` · 可豁免：是（仅 human/CI）

非契约式的叙述性注释。

- **Why**：仅复述下一行代码做什么的注释会制造噪音并逐渐过时；只有 API 文档注释、许可证/shebang 头、指令以及契约前缀（`WHY:`、`INVARIANT:`、`SAFETY:`、`WARNING:`、`WAIVER(reason):`）携带长期价值。
- **Fix**：删除冗余叙述性注释、让代码自解释，或用 `WHY:` / `INVARIANT:` 等允许前缀记录真正的非显而易见约束。
- **Do NOT**：在注释里复述函数名或赋值语句，或禁用注释检查。

### RMD-ENT-001

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `entropy` · 语言：`ts, js, rust` · 可豁免：否

源文件超过最大行数限制。

- **Why**：过大的非测试、非生成源文件往往混杂无关职责，并显著抬高 Agent 上下文成本。
- **Fix**：将文件拆分为职责单一、高内聚的模块，控制在 `max_file_lines`（默认 `500`）以内。
- **Do NOT**：把代码压缩成单行或调高 `remand.toml` 中的 `max_file_lines`。

### RMD-ENT-002

<DocsBadge text="FIX" variant="caution" /> <DocsBadge text="remand-guards" variant="note" /> `entropy` · 语言：`ts, js, rust` · 可豁免：否

目录直接包含的源文件数量超过上限。

- **Why**：过平的目录堆积过多同级源文件会模糊模块边界与架构层次。
- **Fix**：将相关模块归类到内聚子目录，控制在 `max_files_per_dir`（默认 `20`）以内。
- **Do NOT**：为了躲避文件数限制把无关模块强行合并，或调高 `remand.toml` 中的 `max_files_per_dir`。
