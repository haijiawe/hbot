# MVP 验收证据矩阵（2026-11-27）

对应 `docs/01-requirements.md:127-136` 的 8 项 MVP 验收。口径只有三档：

- **通过**：有可复跑的自动化或真机实测，证据能定位到文件/行/命令。
- **部分**：主链路有测试，但验收句里的某个限定词（多文件、断网 30s、跳转定义、自动修复）没有证据。
- **缺失**：没有实现或没有实测，不拿"代码里有"充数。

> 2026-11-27 晚已按证据把第 1/2/3/5/6/7 项勾入 `docs/01-requirements.md`；2026-11-28 第 4 项真实 NapCat 已登录、测试群 6 条真实入站冒烟通过，但 100 条/断网/重投仍需可控发送方，故第 4 项保留未勾；第 8 项已在 Docker Desktop 的 Ubuntu 24.04 + systemd 容器里实跑通过，已勾，裸机/云主机另测。勾选不改变"有测试 ≠ 已验收"的口径：未勾项必须写明缺什么。

## 总表

| # | 验收项 | 状态 | 主要证据 | 缺口 |
|---|---|---|---|---|
| 1 | Agent 从空项目写出多文件 hello→world，逐文件 Diff、逐块接受/拒绝 | 通过（口径：取消勾选=拒绝该块） | `crates/hbot-rpc/tests/agent_stream_e2e.rs:481`：清空 `src` 后一次模型响应给两个 `write_file`，两个文件各出 Diff、接受后内容各自落盘（2026-11-27 实跑 passed）；`apps/web/src/features/agent/diff-card.test.tsx:165` 两个文件各一块时逐块取消；`accept-edit.ts` 支持多文件快照与一次撤销 | 逐块"拒绝"目前表现为取消勾选后接受其余，没有单独的 per-hunk 拒绝按钮；若产品要求显式拒绝按钮，需另补 UI |
| 2 | 编辑器打开/编辑/保存/搜索/跳转定义；关闭再开恢复标签与布局 | 通过（2026-11-27 浏览器实测） | `apps/web/src/app/botdeck-shell.session.test.tsx` 挂载单壳后把 journal 的标签/正文/光标/活动标签写回编辑器，并断言标签 `aria-selected`；`apps/web/src/lib/layout-prefs.test.ts:74` `writePrefs → readPrefs` 原样带回布局/侧栏面/底部页签；`apps/web/src/app/botdeck-shell.test.tsx:128` 切换模式不丢未保存缓冲区；`apps/web/src/app/use-global-keybindings.test.tsx:97` 覆盖保存快捷键；跳转定义由 `apps/web/src/features/editor/definition-navigation.ts` 的自定义动作 + TS worker 提供，`ts-project.ts` 递归把相对 import 读成 extra lib；`ts-project.test.ts` 5 tests、`workspace-store.navigation.test.ts` 覆盖 `openAt` 可选列号；2026-11-27 23:18 在 `http://localhost:1420/?view=code` 对 `src/main.ts:11:22` 的 `buildReply(ctx.text)` 按 F12 和右键「转到定义」，均跳到 `src/lib/reply.ts:2:17`，tabs `['src/main.ts','src/lib/reply.ts']`、`reveal={path:'src/lib/reply.ts',line:2,column:17}`、编辑器光标 `{lineNumber:2,column:17}`；全量 81 文件 / 955 tests passed，首屏 399,097 B / gzip 127,113 B / CSS 58,374 B | 内置 `editor.action.revealDefinition` 在当前 Vite 预打包里没有注册，改用自研 `hbot.revealDefinition` + TS worker + extra lib，未依赖内置 action；跨文件已按 TS `textSpan` 精确到行/列，`openAt` 的列号可选，旧调用方不传列时仍落在第 1 列 |
| 3 | 编译错误进问题面板；Agent 根据诊断自动修复一轮 | 通过 | `apps/web/src/features/problems/problems-panel.test.tsx`、`problems-actions.test.tsx` 覆盖面板取数与跳转；`apps/web/src/features/agent/accept-edit.ts` 的 `maybeAutoRepair` 在 Diff 落盘后触发编译，只把"本次应用文件内、应用前不存在"的 error 回灌，`agent-store.ts` 的 `sendAutoFix` 最多 2 轮；`edit-undo.test.ts` ⑧/⑨ 分别断言新错误会发 1/2 轮、旧错误不触发；2026-11-27 定向 26 tests + 全量 81 文件 / 955 tests passed，首屏 JS 399,097 B / 预算 400,000 | 自动修复只修本次 Diff 碰过的文件，不处理全项目旧错误；这是按需求"一轮内、最多 2 次"的边界 |
| 4 | OneBot 连发 100 条有序、断网 30s 不丢、重复投递不重复执行 | 部分（真实 NapCat 已登录；真实群 6 条入站冒烟通过；100 条/断网/重投未做） | `crates/hbot-bot/tests/runtime.rs:60` 100 条严格按入队顺序；`:188` 重复投递跨重启只执行一次；`:242/:421` 未处理入站重放且不与实时事件重复；`crates/hbot-adapters/tests/onebot_client.rs:221` 本地 WS 服务端断网 30s 后恢复，两条事件按序到达（2026-11-27 实跑 **30.03s passed**）；2026-11-28 01:40 云主机 NapCat 4.18.41 + Linux QQ 3.2.28 真实登录（账号 3584759893 / 星火），`127.0.0.1:3001` WS 已监听；`get_login_info` 返回账号/昵称，`get_status` 为 `online=true good=true`，`get_version_info` 为 `NapCat.Onebot v11 / 4.18.41`；35s 内收到 lifecycle / heartbeat / notice，断开重连后 `get_status` 仍 ok；2026-11-28 01:51 测试群 `927941994`（QQ机器人人测试，6 人）真实入站 6 条，墨白 `3253932980` 连发 `6→1`，message_id `2076374360`/`403275743`/`725643564`/`499054719`/`659374132`/`274732871`，全部按序收到 | 协议层三项已齐，真实账号与测试群也已通 6 条真实入站；但 100 条连续发送需要一个可控的第二账号或自动化发送方，当前未做，避免在测试群刷屏；100 条有序 / 断网 30s 不丢 / 重复投递不重复执行仍不勾 |
| 5 | 热重载失败时旧版本继续跑 | 通过 | `crates/hbot-rpc/tests/hot_reload_e2e.rs`：`compile_error_keeps_serving_last_good_then_recovers` | 无 |
| 6 | 只读档拒绝写；命令无隔离时拒绝执行 | 通过 | `crates/hbot-agent/src/gateway.rs`：`read_only_rejects_write_before_approval`、`read_only_denies_run_command_before_approval_and_never_reaches_the_runner` | 无 |
| 7 | 桌面空闲 RSS 与启动达标（数字写入 `docs/spikes/`） | 通过（口径已定） | `docs/spikes/S0-memory.md` §7（2026-11-27）：release `hbot-desktop.exe`，30 s 采样整棵进程树 **Private 求和 249.0 MB**（243.4–260.4）、WorkingSet 422.5 MB（仅记录）；`startup-probe.ps1 -Runs 7`：窗口 353.3 / 核心 564.6 / **IPC 首次可用 632.8 ms 中位、862.6 ms p95**；headless `hbot serve` 24–38 ms；`docs/adr/0002-agent-in-rust.md` 已把桌面门槛改为 **Private ≤300 MB + IPC <1500 ms** | WorkingSet 不再作为门槛（8 个 WebView2 进程重复计同一份 DLL）；"总 RSS"旧口径正式作废 |
| 8 | Linux `hbot serve` 由 systemd 启停 | 通过（Docker Ubuntu 24.04 + systemd 容器，2026-11-28） | 用官方 `ubuntu:24.04` 加 `systemd systemd-sysv dbus` 构建 `hbot-systemd-ubuntu:24.04`，`--privileged --cgroupns=host -v /sys/fs/cgroup:/sys/fs/cgroup:rw` 启动，`systemctl is-system-running` = `running`；用 `rust:1.100-bookworm` 容器 `cargo build --release -p hbot-cli`（2m10s）产出 22,025,360 B Linux 二进制；`packaging/install.sh /tmp/hbot` 实跑：创建 `hbot` 用户、`/usr/local/bin/hbot`、`/etc/hbot/hbot.env` 0600、`/etc/systemd/system/hbot.service`、logrotate，`systemctl enable --now hbot` 成功；`systemctl is-active hbot` = `active`，主进程 `hbot serve --bind 127.0.0.1:8787 --data-dir /var/lib/hbot`，日志出现 `{"type":"ready"}`，`curl /healthz` = `{"status":"ok"}`；`systemctl stop` 后 `inactive` 且 8787 拒绝连接，`systemctl start` / `restart` 后均 `active`、healthz 恢复；`systemd-analyze verify` exit 0，`logrotate -d` 配置可读 | 这是 Docker Desktop 的 systemd 容器，不是裸机/云主机；裸机或独立 Linux 主机仍建议按 `packaging/README.md` 从宽松到加固再跑一次；容器内没有真实 QQ/NapCat，只验证 systemd 启停与 healthz |

## 结论

- **可直接勾**：第 1、2、3、5、6、8 项。第 1 项按"取消勾选=拒绝该块"的口径已闭环（多文件 E2E + 逐块 UI）；第 2 项跳转定义已用浏览器 F12/右键实测（自研动作 + TS worker + extra lib），重开恢复有组件级测试；第 3 项自动回灌已实现并有定向/全量测试；第 5、6 是自动化测试；第 8 项已在 Docker Ubuntu 24.04 + systemd 容器跑通 install.sh / systemctl stop/start/restart / healthz。
- **真实账号与测试群已通、还差 100 条/断网/重投**：第 4 项。100 条有序、重复投递去重、断网 30s 后按序恢复都有本地可复跑测试；2026-11-28 真实 NapCat 已在云主机登录并通过 `3001` / `get_login_info` / 心跳 / 重连验证，测试群 `927941994` 已通 6 条真实入站（墨白 `6→1`，全部按序收到），但 100 条连续发送需要可控第二账号或自动化发送方，当前未做，避免在测试群刷屏，所以仍不勾。
- **口径已定并实测达标**：第 7 项。Private 求和 ≤300 MB + 桌面 IPC <1500 ms；实测 249.0 MB / 632.8 ms 中位，headless 24–38 ms。
- **已容器通过、裸机另测**：第 8 项。Docker Desktop 的 Ubuntu 24.04 + systemd 容器里 `install.sh`、`systemctl enable --now`、`stop/start/restart`、`healthz`、`systemd-analyze verify`、`logrotate -d` 全部实跑通过；这不是裸机/云主机，容器内也没有真实 QQ/NapCat。

## 建议的下一步（按成本排序）

1. 第 4 项真实账号与测试群已通：测试群 `927941994` 已完成 6 条真实入站冒烟（墨白 `6→1`，全部按序收到）。下一步用第二账号或单独测试群跑 100 条、断网/杀网关 30s、重复投递；只读 lifecycle/心跳与重连已在 2026-11-28 完成。连续发消息前必须先拿到用户对发送方与目标的明确授权，避免在多人测试群刷屏。
2. 第 2 项已闭环（2026-11-27）：后续若改 Monaco 版本或 `editor-surface.tsx` 的模型生命周期，复跑 `apps/web/src/features/editor/ts-project.test.ts`，并在浏览器 dev 页按一次 F12 / 右键「转到定义」确认没有退回同文件 alias。
3. 第 8 项已在 Docker Ubuntu 24.04 + systemd 容器跑通（2026-11-28）：`install.sh` → `systemctl enable --now` → `healthz` → `stop/start/restart` → `systemd-analyze verify` / `logrotate -d`。若要在裸机或云主机上收口，再按 `packaging/README.md` 从宽松到加固跑一遍；容器证据不能替代裸机 systemd 的最终验收。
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
