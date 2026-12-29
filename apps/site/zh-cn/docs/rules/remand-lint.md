---
title: "@judexlabs/remand-lint 规则"
description: Vite+/Oxlint JSON 预设与 ESLint v9+ 扁平配置接入指南，以及全部 15 条 JS/TS 规则（RMD-TS-001 至 RMD-TS-015）详解。
---

`@judexlabs/remand-lint` 为 Oxlint、Vite+ 与 ESLint v9+ 提供 **15 条深度 JS/TS 静态规则**。`remand` 会自动在隔离的 `~/.remand/tools/` 工具包中安装并按 `[languages.ts].preset` 启用它，同时关闭重叠的 Tree-sitter 守卫以避免重复诊断；独立安装也完全支持直接用于 Oxlint、Vite+ 或 ESLint v9+ 项目。

## 安装与预设配置

```bash
pnpm add -D @judexlabs/remand-lint
```

### Vite+ / Oxlint

可用的 JSON 预设：

- `@judexlabs/remand-lint/oxlint/recommended`（`RMD-TS-001`..`010`）
- `@judexlabs/remand-lint/oxlint/strict`（增加 `RMD-TS-011`..`013`）
- `@judexlabs/remand-lint/oxlint/layout`（`RMD-TS-014`..`015`）
- `@judexlabs/remand-lint/oxlint/all`（全部 15 条规则）

```ts
import { defineConfig } from 'vite-plus';
import remandLintStrict from '@judexlabs/remand-lint/oxlint/strict' with { type: 'json' };

export default defineConfig({
  lint: {
    extends: [remandLintStrict],
  },
});
```

### ESLint v9+ 扁平配置

```js
import { recommended, strict, layout, all } from '@judexlabs/remand-lint/eslint';

export default [strict];
```

## `recommended` 预设（`RMD-TS-001`..`010`）

### RMD-TS-001

<DocsBadge text="no-test-doubles" variant="note" /> `stability` · 默认动作：`FIX` · 可豁免：否

测试中使用了测试替身、模块 Mock 或全局桩。

- **Why**：模块 Mock、`vi.fn(impl)`、全局 stub 与原型篡改测试的是假行为而非真实协作者，会与生产代码悄然脱节。
- **Fix**：使用真实协作者、纯注入 fake 或边界级 HTTP 拦截（`strict-msw`），仅将 spy 用于观察调用。
- **Do NOT**：Mock 内部模块、桩化全局变量或篡改原型以强行变绿。

### RMD-TS-002

<DocsBadge text="no-fixed-sleep" variant="note" /> `stability` · 覆盖：`RMD-TST-004` · 可豁免：否

测试中存在固定挂钟睡眠（含通过导入辅助函数间接调用）。

- **Why**：挂钟延时（`setTimeout`、`timers/promises`、`Bun.sleep`、`waitForTimeout`、`networkidle`，或通过相对路径 / `tsconfig` 别名解析的辅助函数）会掩盖竞态并在高负载下抖动。
- **Fix**：等待被测单元发出的显式完成信号，或使用确定性 fake timers。
- **Do NOT**：将延时挪入辅助模块、藏在路径别名后，或调大测试超时。

### RMD-TS-003

<DocsBadge text="no-flake-masking" variant="note" /> `stability` · 覆盖：`RMD-TST-005` · 可豁免：否

通过重试选项或拉高超时掩盖测试抖动。

- **Why**：在 Vitest、Playwright、Jest 或 Bun 测试中配置重试或膨胀超时会隐藏非确定性与回归缺陷。
- **Fix**：修复底层异步协同或缓慢初始化，使测试在默认超时内首次即稳定通过。
- **Do NOT**：添加 `retry`/`retries` 或传入更大的超时参数压制偶发失败。

### RMD-TS-004

<DocsBadge text="no-unsignaled-poll" variant="note" /> `stability` · 默认动作：`FIX` · 可豁免：否

针对 spy 计数器或挂钟截止时间执行无信号轮询。

- **Why**：使用 `expect.poll`/`waitFor` 轮询 spy/recorder 计数或写挂钟 deadline 循环会引入时序敏感性，却未与真实完成信号同步。
- **Fix**：暴露并等待显式事件、Deferred Promise 或状态跃迁，而不是循环轮询。
- **Do NOT**：把固定睡眠替换成忙等待循环或缩短轮询间隔。

### RMD-TS-005

<DocsBadge text="no-conditional-expect" variant="note" /> `correctness` · 覆盖：`RMD-INT-003` · 可豁免：否

条件分支内或提前返回之后的断言。

- **Why**：`if`、三元表达式、`&&`、`catch` 中或提前 `return` 之后的 `expect(...)` 可能被静默跳过，导致测试什么都没测却显示通过。
- **Fix**：先无条件断言条件或判别式，或将不同场景拆分为独立测试用例。
- **Do NOT**：用条件语句包裹 `expect(...)`，或在断言前静默提前返回。

### RMD-TS-006

<DocsBadge text="no-silent-catch" variant="note" /> `correctness` · 覆盖：`RMD-INT-001` · 可豁免：否

空 `catch` 块或丢弃 Promise 拒绝的处理器。

- **Why**：空 `catch {}`、`.catch(() => {})` 与 `.then(_, () => {})` 会静默吞错，隐藏损坏的执行路径。
- **Fix**：重新抛出、返回带类型的错误结果，或显式处理具体错误并产生可观测行为。
- **Do NOT**：仅为了绕过空块检查而塞入占位注释或空回调。

### RMD-TS-007

<DocsBadge text="no-imported-mutation" variant="note" /> `correctness` · 默认动作：`FIX` · 可豁免：否

直接修改导入的模块对象。

- **Why**：篡改导入的命名空间或对象会在测试间泄漏状态，使执行顺序影响测试结果。
- **Fix**：在本地深拷贝导入值，或向被测函数显式传入配置与依赖。
- **Do NOT**：对导入绑定的属性赋值，或依赖测试运行顺序重置状态。

### RMD-TS-008

<DocsBadge text="no-elapsed-time-bound" variant="note" /> `stability` · 默认动作：`FIX` · 可豁免：否

未使用 fake timers 的真实挂钟耗时断言。

- **Why**：断言真实毫秒耗时（`Date.now()`、`performance.now()`）在繁忙的 CI 机器上极易抖动，把调度抖动误报为逻辑缺陷。
- **Fix**：使用确定性 fake timers 推进虚拟时间，或改为断言逻辑顺序与计数。
- **Do NOT**：放宽毫秒阈值以迁就慢速机器上的挂钟耗时断言。

### RMD-TS-009

<DocsBadge text="no-cold-start-in-test" variant="note" /> `stability` · 默认动作：`FIX` · 可豁免：否

在单个测试内冷启动进程、浏览器或打包器。

- **Why**：在每个 `test()` 体内启动重型运行时会放大启动抖动、拖慢整套测试并诱发人工调高超时。
- **Fix**：将共享生命周期初始化提升至 `beforeAll`/`afterAll`（并在每条测试间重置状态），或直接测试纯逻辑单元。
- **Do NOT**：调高单测试超时或增加重试来消化冷启动耗时。

### RMD-TS-010

<DocsBadge text="strict-msw" variant="note" /> `stability` · 默认动作：`FIX` · 可豁免：否

启动 MSW 时未启用未处理请求/帧报错。

- **Why**：允许未处理请求或 WebSocket 帧会让测试意外访问真实网络，或静默绕过缺失的 Mock 处理器。
- **Fix**：启动 MSW 时配置 `onUnhandledRequest: "error"`（WebSocket 监听同时配置 `onUnhandledFrame: "error"`）。
- **Do NOT**：将 `onUnhandledRequest` 设为 `"bypass"` 或 `"warn"` 以隐藏缺失的处理器。

## `strict` 预设新增规则（`RMD-TS-011`..`013`）

### RMD-TS-011

<DocsBadge text="no-double-type-assertion" variant="note" /> `correctness` · 覆盖：`RMD-INT-002` · 可豁免：否

双重类型断言（`as unknown as T` 或 `as any as T`）。

- **Why**：链式强转彻底绕过 TypeScript 兼容性检查，把契约不匹配推迟为运行时故障。
- **Fix**：使用类型守卫、运行时 Schema 解析器或合理定义的泛型/重载来收窄类型。
- **Do NOT**：将双重强转拆成两个临时变量或绕经 `any` 来逃避检测。

### RMD-TS-012

<DocsBadge text="no-unsafe-type-escape" variant="note" /> `correctness` · 覆盖：`RMD-INT-002` · 可豁免：是（仅 human/CI）

生产代码中未经论证的非空断言或显式 `any`。

- **Why**：非空断言（`!`）与显式 `any` 会在没有文档或运行时校验的情况下消音空值与类型检查。
- **Fix**：显式处理 `null`/`undefined`，使用 `unknown` 加类型收窄；若不变量由外部严格保证，使用 `// SAFETY: <proof>` 说明（human/CI 模式也可使用经审核的 `// WAIVER(reason):`）。
- **Do NOT**：将 `any` 替换为 `as unknown as T`，或在 agent 模式下添加未经审核的 `WAIVER(...)`。

### RMD-TS-013

<DocsBadge text="contract-comments" variant="note" /> `contract` · 覆盖：`RMD-CMT-001` · 可豁免：是（仅 human/CI）

JS/TS 源码中的非契约式叙述性注释。

- **Why**：复述显而易见代码的注释增加维护噪音；只有导出 API 的 TSDoc、指令以及契约前缀（`WHY:`、`INVARIANT:`、`SAFETY:`、`WARNING:`、`WAIVER(reason):`）传递长期不变量。
- **Fix**：删除冗余叙述性注释，或使用 `WHY:`、`INVARIANT:`、`SAFETY:`、`WARNING:` 记录非显而易见的设计依据。
- **Do NOT**：仅为了消音规则而给废话强行加上 `WHY:` 前缀。

## `layout` 预设（`RMD-TS-014`..`015`）

### RMD-TS-014

<DocsBadge text="max-exports-per-module" variant="note" /> `contract` · 默认动作：`FIX` · 可豁免：否

模块导出数量超过上限。

- **Why**：过宽的导出面模糊模块职责，并诱发无关调用方之间的紧耦合。
- **Fix**：将模块拆分为职责更聚焦的子模块或将内部辅助函数设为私有；存量超标项可在 `remand.toml` 中通过棘轮管理。
- **Do NOT**：仅仅为了降低导出计数而把无关导出打包进单个大对象。

### RMD-TS-015

<DocsBadge text="package-exports" variant="note" /> `contract` · 默认动作：`FIX` · 可豁免：否

`package.json` 的 `exports` 中存在过宽的通配符映射。

- **Why**：如 `"./*": "./src/*.ts"` 这类通配符会把内部实现文件暴露为公开 API，阻碍安全重构。
- **Fix**：在 `package.json` 的 `exports` 中显式声明预期的具名子路径入口。
- **Do NOT**：保留会发布内部辅助函数或测试工具的兜底通配符。
