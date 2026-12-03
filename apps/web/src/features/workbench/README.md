# features/workbench

> bot 工作台的八个面：**五个侧栏面**（能力、渠道、会话、资源管理器归 IDE、设置）+ **三个整页面**（首页、作业看板、设计文档），另加活动栏的 Agent 开关。开发日志面已于 2026-11-21 删除（与底部日志页签重复），筛选搬进 `features/run/run-log.tsx`；同日 `overview` / `bots` / `runtime` 三面并入首页（坑 149）。
>
> 整页面的正文渲染在编辑区位置（`App.tsx` 的 `renderPage()`），侧栏只放清单与统计 —— 三列看板在 420px 侧栏里会折成三条竖线。

## 职责

把这个项目「是什么、能不能跑、现在在做什么」一次答完，而不是要求用户先在活动栏里试图标。
形态借自 Mino（侧栏文字导航 + topbar 大标题 + stat 大数字 + list-item 两行），
颜色与间距用本仓的令牌 —— 暖色亮底、大圆角、大留白那一套在 IDE 里不适用，见
`docs/11-ui-language-bot-workbench.md` 的黑名单。

## 面与文件

| 面（`SidebarView`） | 文件 | 读什么 |
|---|---|---|
| `home`（整页面） | `home-view.tsx` | `lib/use-bot-health.ts`（六项体检）+ `run-store.bots` + `bot_jobs`/`bot_waits` 计数 + `runStore.logs` 尾 6 行；启停按钮调 `run-store` 的 start/stop |
| `capabilities` | `capabilities-view.tsx` | `workspace-store.manifest` 的 12 行声明 + `project_features` / `bot_feature_defaults` / `bot_features` 等目录与覆盖视图 |
| `channels` | `channels-view.tsx` | `workspace-store.botsFile` 的原文，解析在 `lib/bots-file.ts` |
| `conversations` | `conversations-view.tsx` | `bot_conversations` 命令 |
| `board`（整页面） | `jobs-board-view.tsx` | `bot_jobs` 只读快照（`BOARD_LIMIT=60`）+ `bot_waits`（`WAIT_LIMIT=64`），分列逻辑在 `lib/job-board.ts` |
| `docs`（整页面） | `docs-view.tsx` | `workspace.tree` 挑文档扩展名（`lib/doc-list.ts`）+ `fs.read` / `fs.write` |
| 共用 | `lib/bot-action.ts` | 五态标签、启停主动作与状态点类名（唯一判据；颜色不是唯一信号：降级与启动中都是空心环） |

清单的解析在 `lib/bot-manifest.ts`，bots.json 的解析在 `lib/bots-file.ts`，健康判据在 `lib/bot-health.ts`
—— 都是纯函数，测试直接喂字符串，不需要渲染。

## 数据来源

- **只经 `lib/ipc.ts` 的 `dispatch`**：不直接 `fetch` / WebSocket。
- **能力面的目录与覆盖走命令**：项目功能包、Bot 默认、会话覆盖分别由 `project_features`、
  `bot_feature_defaults`、`bot_features` 系列读写；清单与渠道仍读项目文件（`fs.read`），
  因为核心没有「返回清单」的命令，而这三层状态本来就在宿主库里。
- **`workspace-store` 存原文 / 视图，`run-store` 存运行态**：两个 store 各管一段，面板只读。
- **健康结论只有一份**：首页与 Agent 的建议 chips 都调 `lib/use-bot-health.ts`，不许各写一份判断。

## 约定

1. **只显示声明层**。能力面底部那句话不能删：声明 ≠ 装配 ≠ 授权（ADR-0005 三层求交）。
   用户看到 `ai` 打了勾就以为能用，是这条文案要防的事。
2. **凭据不上界面**。`lib/bots-file.ts` 压根不读 `token` / `clientSecret`。
3. **没有打开项目时不发命令**。核心对「没有项目」回 `-32002`，面板会把这条显示成红字，
   而用户什么都没做 —— 每个面的 `useEffect` 第一句都是 `projectRoot === null` 就返回。
4. **读不到 ≠ 不合格**。健康项在文件读失败时是 `warn`（「还读不到入口」），不是 `todo`。
5. **一个动作只留两个入口**。启停只有首页大按钮 + 状态栏药丸，侧栏列表只负责「选」。
6. **样式只加 `.wb*` / `.cap__*`**，复用令牌；面本身不引卡片套卡片的装饰。
7. **通用能力与平台专属分开画**。`receive` / `send` 和宿主的命令、功能包、状态、
   AI、HTTP、定时只在「通用能力」出现一次；平台行只列 `health`、`attachment`、`ws-gateway`、
   `group:<action>` 之类的专属标签。分类逻辑只在 `lib/platform-capabilities.ts`，两个平台目录
   视图共用，界面不自己猜群管能力。

## 测试

| 文件 | 钉什么 |
|---|---|
| `src/lib/bot-manifest.test.ts` | 12 行顺序、计划类 detail、坏 JSON / 缺 name 的人话、HTTP 源去重、limitsSummary |
| `src/lib/bots-file.test.ts` | 两种 platform 形状、凭据不出现在结果里、坏结构退化成空数组 |
| `src/lib/bot-health.test.ts` | 六项齐全全绿、坏清单、读不到入口降级为 warn、缺钩子、无 bot、local 平台、无能力、goto 指路 |
| `src/lib/agent-suggestions.test.ts` | 建议顺序（健康 → 钩子 → 能力 → 兜底 start）、上限 3 条、prompt 含入口路径 |
| `src/features/problems/*.test.tsx` | 「没有打开项目时不发命令」这条同族判据（问题面板那条先落地） |

面本身没有组件测试：它们的形状是「一组只读行」，判据都在纯函数里；
要验渲染时用真机（`_recovery` 下的截图）或加 jsdom 用例，别只断言类名。
