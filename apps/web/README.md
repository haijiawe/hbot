# `apps/web` — HBot IDE 前端（M0 壳）

React 19 + TypeScript（strict）+ Vite 8 + zustand + Monaco。样式是普通 CSS，深色主题，无 Tailwind。

## 命令

```bash
cd apps/web
pnpm install
pnpm run dev        # 开发服务器 http://localhost:1420
pnpm run typecheck  # tsc --noEmit
pnpm run test       # vitest（105 个测试文件）
pnpm run coverage   # vitest + v8 覆盖率，阈值见 vitest.config.ts
pnpm run lint       # ESLint（Babel TS 语法解析，兼容 TS 7）
pnpm run lint:css   # Stylelint（src/**/*.css）
pnpm run format     # Prettier 写入；format:check 可做只读检查
pnpm run check      # typecheck + ESLint + Stylelint + IPC no-any + vitest + build + 首屏预算
pnpm run e2e:smoke  # 构建后跑非像素冒烟（四视图 / URL / 390）
pnpm run e2e:screens# 构建后跑全部 Playwright：真实 axe、视觉基线、非像素冒烟
pnpm run build      # 仅构建
```

`apps/web` 是独立 pnpm 包（仓根没有 `pnpm-workspace.yaml`），有自己的 `pnpm-lock.yaml`。

## 目录

```
src/
  app/       外壳：App、活动栏、状态栏、错误边界、全局快捷键 hook
  components/ 共享组件（分隔条）
  features/  explorer / editor / problems / agent / run / settings / command-palette
  lib/       ipc（命令入口 + wire registry + mock）、mock-state（mock 状态/演示数据）、layout（布局唯一真源）、keybindings、paths、format、monaco/
  stores/    workspace-store / agent-store / run-store（仅此三个）
  styles/    theme.css（变量与 reset）、app.css（外壳与各 feature）
```

## 几个约束（改代码前先看）

1. **布局数值只有一个来源**：`src/lib/layout.ts`。组件通过 `resolveLayout()` / `clamp*()` 取值，或读根元素上的 CSS 变量（`--sidebar-width` 等，由 `layoutStyleVars()` 输出）。不要在组件里写宽度像素值。
2. **命令只有一个入口**：`src/lib/ipc.ts` 的 `dispatch(command)`。非 Tauri 环境走 `src/lib/ipc-mock.ts` 的薄分发层，72 条行为在 `MOCK_HANDLERS` 表里，状态与演示数据在 `src/lib/mock-state.ts`；漏一条 handler 编译失败。接入真实后端时提供 `window.__HBOT__.dispatch`，`src/lib/ipc.ts` 会自动改走它，其余代码不用动。命令到 wire 的落点登记在 `src/lib/command-registry.ts`，同形命令由 `ipc-tauri.ts` 的通用分支转发，只有改形状的 7 条走 `custom`。
   - 这里的 `Command` 联合类型是 M0 的临时契约。真实契约在 `crates/hbot-contract/src/dto/`（`command.rs` / `event.rs`），经 `ts-rs` 生成到 `src/generated/`；届时删除手写部分并改为 re-export，不要两处维护。
3. **只有三个 store**，且不允许一个 store 直接调另一个 store 的 setter：跨域协作走 `dispatch()` 命令，或后续接入的事件流（`bot.status` / `diagnostic.changed` / `agent.diff`）。
4. **重依赖懒加载**：Monaco（`features/editor/editor-surface.tsx`）与底部面板（`features/run/bottom-panel.tsx`）都是 `React.lazy`；Monaco worker 用 Vite `?worker` 本地打包，不取 CDN（桌面离线可用）。
5. **可访问性最低线**：图标按钮有 `aria-label`，有可见文字的按钮优先让文字成为可访问名称；`:focus-visible` 有可见轮廓；日志与消息列表 `aria-live="polite"`，可滚动聊天记录可键盘聚焦；错误用 `role="alert"`。`e2e/a11y.spec.ts` 用真实构建产物跑 axe，覆盖启动台浅色 / 深色 / 390、Bot 工坊、工坊项目、代码编辑器，严重与致命问题为 0。

## M0 的范围与已知缺口

- 搜索页签（`Ctrl+Shift+F`）、调试、真实诊断、Agent 写入落盘都**不在 M0**：活动栏搜索按钮是禁用态，问题面板是占位空状态，Diff 卡片的接受/拒绝只改本地状态（不写盘）。
- 提取文本默认走 mock 数据（`src/lib/mock-state.ts` 里的示例项目），因为 Tauri 侧的 `dispatch` 还没接上。
- `check` 覆盖类型、ESLint、Stylelint、IPC `any`、单测、构建和首屏预算；CI 另跑覆盖率阈值、非像素冒烟，并在 Windows runner 上用系统 Chrome 跑像素基线（`web-visual` job，PR / 手动触发）。ESLint 用 Babel 的 TypeScript 语法解析器：typescript-eslint 8 尚不接受 TS 7 编译器，类型正确性仍由 `tsc` 负责。
- 正式会话聊天（`bot.session-chat`）已接通流式增量：后端 `bot.chat.delta` 事件 → 前端当前会话拼接，命令返回后用权威轮次替换；浏览器 mock 也会按分片回放，方便无桌面验收。长会话使用动态高度窗口化（只挂载视口附近轮次，ResizeObserver 实测高度），不是固定行高或纯 `content-visibility`。
- Monaco 目前整包引入（`import * as monaco from 'monaco-editor'`，含全部语言与语言服务），换来的是 find/suggest 等编辑器贡献开箱可用。代价是 Monaco chunk 与 `ts.worker` 偏大；M1 可改为按需注册语言（只需 ts/js、json、markdown、yaml）。