# BotDeck 视觉基线 inventory（2026-11-26）

> 目的（P0-01）：把**已经在生产壳里生效**的视觉事实列成一份可核对的清单，后续新页面只从这里取，不再各写一套字号、圆角、颜色。
>
> 这份清单不是设计规范全集：它只记录代码里真实存在的令牌与布局来源。没有令牌化的值（例如个别 `padding`）不在这里假装有，改动时按相邻组件取值并在 review 里说明。

## 1. 唯一真源

| 维度 | 文件 | 规则 |
|---|---|---|
| 颜色 / 圆角 / 阴影 / 字体 | `apps/web/src/styles/theme.css` | 组件只用 `var(--…)`，不写颜色字面量；浅色是默认，`html[data-theme="dark"]` 是深色映射 |
| 布局数值 | `apps/web/src/lib/layout.ts` | 侧栏、Agent 栏、底部面板、活动栏、状态栏、分隔线；运行时写成 `.ide` 上的 CSS 变量 |
| 壳层页面 | `apps/web/src/app/botdeck-shell.tsx` | 唯一根：`view = hub / studio / project / code`；页面只从 `HubPageView`、`StudioHome`、`StudioProjectPage`、`CodeWorkspace` 懒加载 |
| 启动台样式 | `apps/web/src/styles/hub.css` | `bd-` 前缀；卡片、平台、详情、目录页 |
| IDE 子工作区 | `apps/web/src/styles/app.css` + `mino.css` | 代码编辑沿用原 IDE 视觉，不重造第三套 |

## 2. 颜色令牌（浅色 / 深色同名）

| 用途 | 令牌 | 浅色 | 深色 |
|---|---|---|---|
| 页面底 | `--bg` | `#f6f3ee` | `#171513` |
| 浮起卡片 | `--bg-elevated` | `#fffdf9` | `#26221f` |
| 面板 | `--bg-panel` | `#fffdf9` | `#211e1b` |
| hover / active 底 | `--bg-hover` / `--bg-active` | `#f1ece4` / `#f7e3d2` | 见 theme.css dark 段 |
| 正文 / 次要 / 弱文字 | `--fg` / `--fg-muted` / `--fg-dim` | `#211a14` / `#6f6155` / `#73655a` | 见 theme.css dark 段 |
| 强调（文字 / 实底 / 浅底） | `--accent` / `--accent-fill` / `--accent-soft` | `#b34f15` / `#b34f15` / 13% 橙 | 见 theme.css dark 段 |
| 状态 | `--ok` / `--warn` / `--danger` | `#1f7f60` / `#8a5f0d` / `#c0392b` | 见 theme.css dark 段 |
| 状态文字 | `--ok-text` / `--danger-text` / `--accent-on-soft` | 更深一档，专供浅底文字 | 见 theme.css dark 段 |
| 边界 | `--border` / `--border-strong` | 14% / 60% 暖棕 | 见 theme.css dark 段 |
| 焦点 | `--focus` | `#b34f15` | 见 theme.css dark 段 |

**两档颜色不能混用**：`--ok` / `--danger` / `--warn` / `--accent` 是图形、边框、底纹；做成文字时必须换 `--ok-text` / `--danger-text` / `--accent-on-soft`。实底按钮文字用 `--accent-fg`。

## 3. 圆角 / 阴影 / 字体

| 令牌 | 值 | 只用在哪 |
|---|---|---|
| `--radius-control` | 11px | 按钮、输入框、下拉 |
| `--radius-card` | 18px | 浮层、卡片、菜单外壳 |
| `--radius-row` | 12px | 列表行、卡片内部块（消息气泡、Diff 卡、请求行） |
| `--radius-pill` | 999px | 徽章、胶囊、计数、圆点 |
| `--radius-sm` | 4px | ≤24px 高的内联小元素（键帽、行内代码、tag 局部） |
| `--shadow-card` | `0 18px 40px -28px rgba(60,35,15,.5)` | 普通卡片 |
| `--shadow-pop` | `0 24px 60px -20px rgba(60,35,15,.38)` | 浮层 / 菜单 |
| `--font-ui` | system-ui / Segoe UI / Microsoft YaHei | 全局 UI |
| `--font-mono` | JetBrains Mono / Cascadia Code / Consolas | 代码、路径、行内代码 |

不在上表的圆角数值视为违规（`8/6/3` 已并档）；不要新增中间档。

## 4. 布局事实

| 元素 | 值 | 来源 |
|---|---|---|
| 活动栏宽 | `ACTIVITY_BAR_WIDTH` | `lib/layout.ts` |
| 侧栏 | `SIDEBAR_MIN/DEFAULT/MAX_WIDTH` | 同上 |
| Agent 栏 | `AGENT_MIN/DEFAULT/MAX_WIDTH` | 同上 |
| 编辑区最小宽 | `EDITOR_MIN_WIDTH`（320px） | 同上 |
| 底部面板 | `BOTTOM_PANEL_MIN/DEFAULT/MAX_HEIGHT` | 同上 |
| 状态栏高 | `STATUS_BAR_HEIGHT`（26px） | 同上 |
| 窄窗策略 | 窗口变窄先压 Agent 栏，压到底自动折叠 | `botdeck-shell.tsx` + `layout.ts` |
| 顶栏 | 四态（启动 / 工坊 / 项目 / 代码） | `botdeck-header.tsx` |
| 侧栏 | 一容器三态（启动 / 工坊 / 代码） | `botdeck-sidebar.tsx` |

## 5. 页面密度与形态

- **启动台**：KPI 行 + 消息流 + 平台/Bot 集群卡；卡片用 `bd-card`，圆角走 `--radius-card`，内部行用 `--radius-row`。
- **工坊总览**：8 个 surface 卡 + 模板/角色入口；目录页用 `bd-catalog-grid`，卡片信息量高于启动台。
- **项目页**：顶部项目身份 + 8 个 surface tabs + 6 步 stepper；窄窗（≤1100px）详情/卡片单列。
- **代码**：原 IDE 编辑器、文件树、Agent Diff；Monaco 动态加载，不占首屏。
- **详情**：Bot 详情五页签（概览 / 能力 / 作业等待 / 会话 / 日志），运行指标来自 `BotRuntimeView`，无来源的字段显示 `—`。

## 6. 明确禁止

1. 新页面自造颜色、圆角、阴影、字体；只能引用上面的令牌。
2. 把 `--ok` / `--danger` 直接当正文颜色（对比度不达标，用 `*-text`）。
3. 用 0 或假值填核心没有的指标（PID、端口、延迟、CPU、内存、平台心跳）。
4. 为“看起来完整”加假按钮、假发布、假数据；没有写入口的目录页必须标明“未接入”。
5. 在组件里写死布局 px；宽度/高度只从 `lib/layout.ts` 取。
