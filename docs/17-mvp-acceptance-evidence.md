# MVP 验收证据矩阵（2026-11-27）

对应 `docs/01-requirements.md:127-136` 的 8 项 MVP 验收。口径只有三档：

- **通过**：有可复跑的自动化或真机实测，证据能定位到文件/行/命令。
- **部分**：主链路有测试，但验收句里的某个限定词（多文件、断网 30s、跳转定义、自动修复）没有证据。
- **缺失**：没有实现或没有实测，不拿"代码里有"充数。

> 2026-11-27 晚已按证据把第 1/3/5/6/7 项勾入 `docs/01-requirements.md`；第 2/4/8 项保留未勾，分别等手工确认、真实账号和 systemd 真机。勾选不改变"有测试 ≠ 已验收"的口径：未勾项必须写明缺什么。

## 总表

| # | 验收项 | 状态 | 主要证据 | 缺口 |
|---|---|---|---|---|
| 1 | Agent 从空项目写出多文件 hello→world，逐文件 Diff、逐块接受/拒绝 | 通过（口径：取消勾选=拒绝该块） | `crates/hbot-rpc/tests/agent_stream_e2e.rs:481`：清空 `src` 后一次模型响应给两个 `write_file`，两个文件各出 Diff、接受后内容各自落盘（2026-11-27 实跑 passed）；`apps/web/src/features/agent/diff-card.test.tsx:165` 两个文件各一块时逐块取消；`accept-edit.ts` 支持多文件快照与一次撤销 | 逐块"拒绝"目前表现为取消勾选后接受其余，没有单独的 per-hunk 拒绝按钮；若产品要求显式拒绝按钮，需另补 UI |
| 2 | 编辑器打开/编辑/保存/搜索/跳转定义；关闭再开恢复标签与布局 | 部分（仅差跳转定义手工确认） | `apps/web/src/app/botdeck-shell.session.test.tsx` 挂载单壳后把 journal 的标签/正文/光标/活动标签写回编辑器，并断言标签 `aria-selected`；`apps/web/src/lib/layout-prefs.test.ts:74` `writePrefs → readPrefs` 原样带回布局/侧栏面/底部页签；`apps/web/src/app/botdeck-shell.test.tsx:128` 切换模式不丢未保存缓冲区；`apps/web/src/app/use-global-keybindings.test.tsx:97` 覆盖保存快捷键 | 跳转定义依赖 Monaco 内置 TS 服务，没有自研断言；验收时手工确认一次 F12/右键菜单能从引用跳到定义。2026-11-27 在浏览器 dev 页尝试时，mock 工程 `src/main.ts` 标签已打开但编辑器视图为空，未形成可判定证据；桌面 CU 主桌面授权被拒，未继续 |
| 3 | 编译错误进问题面板；Agent 根据诊断自动修复一轮 | 通过 | `apps/web/src/features/problems/problems-panel.test.tsx`、`problems-actions.test.tsx` 覆盖面板取数与跳转；`apps/web/src/features/agent/accept-edit.ts` 的 `maybeAutoRepair` 在 Diff 落盘后触发编译，只把"本次应用文件内、应用前不存在"的 error 回灌，`agent-store.ts` 的 `sendAutoFix` 最多 2 轮；`edit-undo.test.ts` ⑧/⑨ 分别断言新错误会发 1/2 轮、旧错误不触发；2026-11-27 定向 26 tests + 全量 80 文件 / 949 tests passed，首屏 JS 399,067 B / 预算 400,000 | 自动修复只修本次 Diff 碰过的文件，不处理全项目旧错误；这是按需求"一轮内、最多 2 次"的边界 |
| 4 | OneBot 连发 100 条有序、断网 30s 不丢、重复投递不重复执行 | 部分（仅差真实账号） | `crates/hbot-bot/tests/runtime.rs:60` 100 条严格按入队顺序；`:188` 重复投递跨重启只执行一次；`:242/:421` 未处理入站重放且不与实时事件重复；`crates/hbot-adapters/tests/onebot_client.rs:221` 本地 WS 服务端断网 30s 后恢复，两条事件按序到达（2026-11-27 实跑 **30.03s passed**） | 协议层三项已齐；2026-11-27 复核 `D:\机器人\QQ JQR\QQ JQR\napcat\NapCat.Shell.Windows.OneKey` **不存在**、3001 未监听，真实 NapCat 测试账号无法只读验证；往外发消息仍需用户授权 |
| 5 | 热重载失败时旧版本继续跑 | 通过 | `crates/hbot-rpc/tests/hot_reload_e2e.rs`：`compile_error_keeps_serving_last_good_then_recovers` | 无 |
| 6 | 只读档拒绝写；命令无隔离时拒绝执行 | 通过 | `crates/hbot-agent/src/gateway.rs`：`read_only_rejects_write_before_approval`、`read_only_denies_run_command_before_approval_and_never_reaches_the_runner` | 无 |
| 7 | 桌面空闲 RSS 与启动达标（数字写入 `docs/spikes/`） | 通过（口径已定） | `docs/spikes/S0-memory.md` §7（2026-11-27）：release `hbot-desktop.exe`，30 s 采样整棵进程树 **Private 求和 249.0 MB**（243.4–260.4）、WorkingSet 422.5 MB（仅记录）；`startup-probe.ps1 -Runs 7`：窗口 353.3 / 核心 564.6 / **IPC 首次可用 632.8 ms 中位、862.6 ms p95**；headless `hbot serve` 24–38 ms；`docs/adr/0002-agent-in-rust.md` 已把桌面门槛改为 **Private ≤300 MB + IPC <1500 ms** | WorkingSet 不再作为门槛（8 个 WebView2 进程重复计同一份 DLL）；"总 RSS"旧口径正式作废 |
| 8 | Linux `hbot serve` 由 systemd 启停 | 缺失 | `packaging/systemd/hbot.service`、`packaging/install.sh`、`packaging/logrotate.d/hbot` 存在 | `packaging/README.md` 首段明确：**从未在真实 Linux 主机上跑过**，`systemd-analyze verify` 也没跑过 |

## 结论

- **可直接勾**：第 1、3、5、6 项。第 1 项按"取消勾选=拒绝该块"的口径已闭环（多文件 E2E + 逐块 UI）；第 3 项自动回灌已实现并有定向/全量测试；第 5、6 是自动化测试。
- **协议层已齐、只差真实账号**：第 4 项。100 条有序、重复投递去重、断网 30s 后按序恢复都有本地可复跑测试；但验收句写的是"OneBot 测试账号"，真实 NapCat 夹具当前已不存在，所以仍不勾。
- **接近可勾、需要补一次手工确认**：第 2（重开恢复 + 跳转定义）。整壳"关闭再打开"的标签恢复已有组件级测试，布局也有 `writePrefs → readPrefs` 往返；只剩跳转定义依赖 Monaco 内置 TS 服务，本次浏览器 dev 页 mock 编辑器为空、桌面 CU 授权被拒，未拿到可判定证据。
- **口径已定并实测达标**：第 7 项。Private 求和 ≤300 MB + 桌面 IPC <1500 ms；实测 249.0 MB / 632.8 ms 中位，headless 24–38 ms。
- **不能勾**：第 8（部署物从未上真机；本机无 WSL，云主机 PID1 是 `dumb-init`，无法 `systemctl`）。

## 建议的下一步（按成本排序）

1. 第 4 项需要重新准备真实 NapCat/QQ 测试账号与端口 3001；拿到后跑 100 条、断网/杀网关 30s、重复投递。只读验证可先做 lifecycle/心跳与入站重连，发消息需单独授权。
2. 第 2 项只剩跳转定义：在一台可用桌面会话里打开两个有引用关系的 TS 文件（`world.ts` re-export `hello.ts`），按 F12 / 右键「转到定义」，确认能跳；确认后在验收记录里写明"由 Monaco 内置 TS 服务提供，未自研"。
3. 第 8 项需要一台真 Linux（或 CI 的 ubuntu job 里起 systemd 容器），跑 `install.sh` → `systemctl start` → `healthz` → `systemctl stop`；当前只能做 `systemd-analyze verify` 静态检查。
4. 第 7 项已闭环，但若后续改动 WebView2 版本或子进程数，按 `docs/spikes/S0-memory.md` §7 的条件复测一次。

## 相关测试的复跑方式

```powershell
cargo test -p hbot-rpc --test hot_reload_e2e compile_error_keeps_serving_last_good_then_recovers
cargo test -p hbot-rpc --test agent_stream_e2e an_agent_turn_streams_text_then_applies_multi_file_diffs
npx vitest run src/app/botdeck-shell.session.test.tsx
npx vitest run src/lib/layout-prefs.test.ts
cargo test -p hbot-agent read_only_
cargo test -p hbot-bot --test runtime same_conversation_executes_in_arrival_order
cargo test -p hbot-bot --test runtime duplicate_delivery_executes_once_even_across_restart
cargo test -p hbot-adapters --test onebot_client offline_30s -- --ignored --nocapture
cargo test -p hbot-code --test s1_quickjs multi_file_project_calls_host_async_api
cd apps/web; npx vitest run src/lib/session-journal.test.ts src/features/problems
```

最后一条 `npx vitest run` 只用于快速抽查；完整闸门仍是 `npm run check`。
