# MVP 验收证据矩阵（2026-11-27）

对应 `docs/01-requirements.md:127-136` 的 8 项 MVP 验收。口径只有三档：

- **通过**：有可复跑的自动化或真机实测，证据能定位到文件/行/命令。
- **部分**：主链路有测试，但验收句里的某个限定词（多文件、断网 30s、跳转定义、自动修复）没有证据。
- **缺失**：没有实现或没有实测，不拿"代码里有"充数。

> 本轮只做证据盘点，不改复选框。勾选仍需产品确认，因为部分项的口径本身还要先定（尤其第 7 项的内存/启动预算）。

## 总表

| # | 验收项 | 状态 | 主要证据 | 缺口 |
|---|---|---|---|---|
| 1 | Agent 从空项目写出多文件 hello→world，逐文件 Diff、逐块接受/拒绝 | 通过（口径：取消勾选=拒绝该块） | `crates/hbot-rpc/tests/agent_stream_e2e.rs:481`：清空 `src` 后一次模型响应给两个 `write_file`，两个文件各出 Diff、接受后内容各自落盘（2026-11-27 实跑 passed）；`apps/web/src/features/agent/diff-card.test.tsx:165` 两个文件各一块时逐块取消；`accept-edit.ts` 支持多文件快照与一次撤销 | 逐块"拒绝"目前表现为取消勾选后接受其余，没有单独的 per-hunk 拒绝按钮；若产品要求显式拒绝按钮，需另补 UI |
| 2 | 编辑器打开/编辑/保存/搜索/跳转定义；关闭再开恢复标签与布局 | 部分（仅差跳转定义手工确认） | `apps/web/src/app/botdeck-shell.session.test.tsx` 挂载单壳后把 journal 的标签/正文/光标/活动标签写回编辑器，并断言标签 `aria-selected`；`apps/web/src/lib/layout-prefs.test.ts:74` `writePrefs → readPrefs` 原样带回布局/侧栏面/底部页签；`apps/web/src/app/botdeck-shell.test.tsx:128` 切换模式不丢未保存缓冲区；`apps/web/src/app/use-global-keybindings.test.tsx:97` 覆盖保存快捷键 | 跳转定义依赖 Monaco 内置 TS 服务，没有自研断言；验收时手工确认一次 F12/右键菜单能从引用跳到定义 |
| 3 | 编译错误进问题面板；Agent 根据诊断自动修复一轮 | 部分 | `apps/web/src/features/problems/problems-panel.test.tsx`、`problems-actions.test.tsx` 覆盖面板取数与跳转 | **没找到"自动修复"实现**：全仓搜 `自动修复/auto-fix` 只命中需求与文档（`docs/01-requirements.md:37,131`、`docs/06-ide.md:213`），没有代码 |
| 4 | OneBot 连发 100 条有序、断网 30s 不丢、重复投递不重复执行 | 部分（仅差真实账号） | `crates/hbot-bot/tests/runtime.rs:60` 100 条严格按入队顺序；`:188` 重复投递跨重启只执行一次；`:242/:421` 未处理入站重放且不与实时事件重复；`crates/hbot-adapters/tests/onebot_client.rs:221` 本地 WS 服务端断网 30s 后恢复，两条事件按序到达（2026-11-27 实跑 **30.03s passed**） | 协议层三项已齐；`docs/spikes/S11-napcat-local-fixture.md` 的真实 NapCat 测试账号仍未跑（往外发消息需用户授权），所以还不能勾"OneBot 测试账号"这一句 |
| 5 | 热重载失败时旧版本继续跑 | 通过 | `crates/hbot-rpc/tests/hot_reload_e2e.rs`：`compile_error_keeps_serving_last_good_then_recovers` | 无 |
| 6 | 只读档拒绝写；命令无隔离时拒绝执行 | 通过 | `crates/hbot-agent/src/gateway.rs`：`read_only_rejects_write_before_approval`、`read_only_denies_run_command_before_approval_and_never_reaches_the_runner` | 无 |
| 7 | 桌面空闲 RSS 与启动达标（数字写入 `docs/spikes/`） | 缺失（目标未达） | `docs/spikes/S0-memory.md:86,161`：桌面 10s 工作集 382.5 MB、Private 中位 ≈206 MB（有一次 222.7）；`docs/adr/0002-agent-in-rust.md:127-133`：启动→IPC 首次可用 1049 ms 中位 / 1425 ms p95 | ADR 写的"桌面空闲总 RSS < 220 MB"在 WorkingSet 口径不成立；按 Private 口径也只是勉强，且"总 RSS"口径未定。启动 966–1049 ms 是否达标取决于 ADR 那条 800 ms 预算算不算桌面 |
| 8 | Linux `hbot serve` 由 systemd 启停 | 缺失 | `packaging/systemd/hbot.service`、`packaging/install.sh`、`packaging/logrotate.d/hbot` 存在 | `packaging/README.md` 首段明确：**从未在真实 Linux 主机上跑过**，`systemd-analyze verify` 也没跑过 |

## 结论

- **可直接勾**：第 1、5、6 项。第 1 项按"取消勾选=拒绝该块"的口径已闭环（多文件 E2E + 逐块 UI）；第 5、6 是自动化测试。
- **协议层已齐、只差真实账号**：第 4 项。100 条有序、重复投递去重、断网 30s 后按序恢复都有本地可复跑测试；但验收句写的是"OneBot 测试账号"，`docs/spikes/S11-napcat-local-fixture.md` 的真实 NapCat 账号验证还没做，所以仍不勾。
- **接近可勾、需要补一次手工确认**：第 2（重开恢复 + 跳转定义）。整壳"关闭再打开"的标签恢复已有组件级测试，布局也有 `writePrefs → readPrefs` 往返；只剩跳转定义依赖 Monaco 内置 TS 服务，验收时手工确认一次 F12/右键菜单。
- **不能勾**：第 3（自动修复未实现）、第 7（预算口径未定且 WorkingSet 未达）、第 8（部署物从未上真机）。

## 建议的下一步（按成本排序）

1. 第 7 项先由产品/架构拍板口径：写"整机 Private 求和 ≤ 300 MB"还是把 WorkingSet 线抬到 450 MB；否则这条永远无法判定。启动预算同样要区分 headless（已 24–38 ms）与桌面（966–1049 ms）。
2. 第 4 项协议层已闭环，下一步是真实 NapCat 测试账号跑一遍：100 条、断网/杀网关 30s、重复投递。`docs/spikes/S11-napcat-local-fixture.md` 说明本机有真实 QQ 账号与 NapCat 目录，但**往外发消息需用户授权**；只读验证可先做 lifecycle/心跳与入站重连。
3. 第 2 项只剩跳转定义手工确认：打开两个有引用关系的 TS 文件，按 F12 / 右键「转到定义」，能从 `world.ts` 的 re-export 跳到 `hello.ts`；确认后在验收记录里写明"由 Monaco 内置 TS 服务提供，未自研"。
4. 第 3 项不是补测试，是先决定要不要做"自动修复"；不做就从 MVP 验收里删掉或降级为"手动把诊断发给 Agent"。
5. 第 8 项需要一台真 Linux（或 CI 的 ubuntu job 里起 systemd 容器），跑 `install.sh` → `systemctl start` → `healthz` → `systemctl stop`。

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
