/**
 * Web 侧单测（`pnpm test`）。
 *
 * 默认 `environment: 'node'`：store 归约、Diff 统计这类不碰 DOM 的逻辑仍然跑在 node 下，
 * 比 jsdom 快得多，也不会因为缺 `ResizeObserver` 之类的浏览器 API 而挂。
 *
 * 组件测试**逐文件**声明环境，不在这里全局改：
 * ```ts
 * // @vitest-environment jsdom
 * ```
 * 一行注释就够（vitest 支持文件级 environment 覆盖），代价是只让真正需要 DOM 的文件付
 * jsdom 的启动成本；反过来若全局改成 jsdom，32 个 store 测试会全部跟着变慢。
 *
 * `include` 同时收 `.test.ts` 与 `.test.tsx`：组件测试用 tsx（JSX），漏掉一条后缀就会
 * 让新增的测试文件**静默不跑**（本仓踩过这个坑：`vitest.config.mts` 收窄过一次
 * include，结果 364 个测试文件被孤立，见 AGENTS.md §5 第 1 条）。
 */

import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    environment: 'node',
    include: ['src/**/*.test.ts', 'src/**/*.test.tsx'],
    // 本机逻辑核数高时 Vitest 会按核数起近百个 jsdom worker；并发挤占 CPU 后，
    // 组件测试里 1s 的 findBy* 默认等待会随机超时（不同文件轮流失败）。
    // 限到 4 个 worker，整套单测仍在 1 分钟内跑完，闸门结果稳定。
    maxWorkers: 4,
    coverage: {
      provider: 'v8',
      // 只统计真正被测试加载的源码；阈值是下限，不是“追求数字”的装饰。
      // 老基线约 69% statements / 64% branches / 66% functions / 71% lines，
      // 这里留出合理回退空间，但阻止覆盖率继续往下掉。
      thresholds: {
        statements: 65,
        branches: 55,
        functions: 60,
        lines: 65,
      },
    },
  },
})