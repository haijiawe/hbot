# ADR-0011 · 可选外部 Node 插件执行（宿主仍不依赖 Node）

- 状态：**Accepted**（2026-11-27）
- 相关：[ADR-0002](0002-agent-in-rust.md)（Agent 在 Rust）、[ADR-0007](0007-no-node-in-the-build.md)（构建期不引入 Node）、`docs/10-plugin-model.md` §5、`docs/16-runtime-plugins-process-and-deploy.md` §1
- 用户口径：Node 可用于 Bot 代码/插件侧；宿主不用 Node；优先性能最强的技术栈

---

## 1. 背景

参考项目 BotDeck 的插件是 `.mjs`，由 Node `worker_threads` 加载，提供
`registerTool` / `fetch` / 知识检索。hbot 此前把“产品运行时不允许 Node”写成硬规则，
所以 `node` 传输被显式拒绝。用户确认：**宿主不需要 Node，但 Bot 代码/插件可以使用 Node**；
同时要求优先选择性能最强的技术栈。

“宿主不依赖 Node”与“插件可以用 Node”并不矛盾：前者约束产品自身是否有 Node
运行时依赖，后者约束被插件显式调用的执行面。

## 2. 决策

### D1 宿主仍不依赖 Node

- 不把 Node 链接进 `hbot` / `hbot serve` / Tauri 壳，不捆绑 `node_modules`，不把 Agent
  放回 V8。
- 没有 Node 的机器仍能跑完整宿主、Bot 运行时、Agent 与 `command` / `http` 插件。
- G12 从“无 Node 运行时”改成“宿主不依赖 Node”；核心测试仍必须在无 Node 镜像通过。

### D2 `node` 是插件的可选传输，不是默认执行面

- 清单必须显式写 `transport.type = "node"`，并声明 `command` 权限；
  项目 `.hbot/agent.json` 的 `pluginNode`（或 `HBOT_PLUGIN_NODE`）必须显式设置。
  `pluginNode` 与 `allowedPrograms` 是两条独立授权：前者只给插件 `node` 传输用，
  不会让 `run_command` 直接跑 `node -e`。
- 宿主通过现有 `CommandRunner` 启动用户环境里的 `node`，不自己实现进程管理；
  Node 缺失、未授权、入口缺失、路径逃逸都 fail-closed，不静默回退 QuickJS。
- 一次调用启动一个 Node 进程，入口导出 `activate(ctx)`（BotDeck 风格）或 `run(args, ctx)`；
  参数从环境变量传入，stdout/stderr 受 64 KiB 上限。
- Node 插件最低沙箱档是 `danger`：它能读写文件、访问网络、起子进程，**不是** QuickJS
  安全沙箱；UI/文档必须明确这一点。

### D3 性能路径不是 Node

- Node 的价值是生态兼容，不是最低延迟/最低内存。高频工具应使用 `command`（Rust/原生）
  或后续的 WASM 传输；`node` 只用于确实需要 Node 包/内置模块的少量工具。
- 本 ADR 不引入 Node 常驻 worker；一次调用一个进程，避免宿主持有 Node 生命周期与
  额外崩溃面。若将来要降冷启动，先做基准，再决定是否加受控 worker 池。
- 本 ADR 不改变 Bot 代码默认的 QuickJS 执行面。Bot 代码若也要 Node，是另一个执行后端
  决策，需单独 ADR（进程模型、沙箱、预算、每 Bot PID 都要重做），不能借插件传输偷偷放开。

## 3. 备选方案

| 方案 | 结论 |
|---|---|
| A 继续拒绝 Node，只保留 command/http | 能守住零依赖，但无法执行参考项目的 `.mjs` 插件；用户已明确不接受这个边界 |
| B 把 Node 嵌进宿主（embed V8 / Node runtime） | 推翻“宿主不依赖 Node”，安装包、CI、崩溃面都变大；不选 |
| C 用 QuickJS 执行所有 JS 插件 | 无 Node 依赖、可沙箱，但 `node:fs` / npm 包不兼容；不能解决参考插件 |
| D 可选外部 `node` + 默认 command/http（本 ADR） | 宿主零依赖；需要生态时显式授权；性能工具仍走 Rust/原生/WASM |
| E 先做 WASM 插件运行时 | 性能与隔离更好，但需要新的 ABI/WASI 能力面；作为后续性能路径，不与本 ADR 冲突 |

## 4. 后果

- **正面**：参考项目的 `.mjs` 工具可以按清单安装并执行；宿主仍可在无 Node 环境运行；
  Node 的使用范围被清单、权限、白名单、超时、输出上限和审批收窄。
- **负面**：Node 插件不是沙箱，不能把它当 QuickJS 用；每次调用有进程冷启动成本；
  插件作者要遵守 `activate(ctx)` / `run(args, ctx)` 协议。
- **文档**：`docs/16` §1、`docs/10` §5、`docs/05` G12 与 `AGENTS.md` §0.1 同步改为
  “宿主不依赖 Node，插件可显式使用外部 Node”。
- **可逆性**：删除 `node` 传输分支即可回到纯 command/http；不影响宿主其他部分。

## 5. 验收

- `cargo test -p hbot-agent --lib plugins`：合法 Node 清单注册、缺入口拒绝、
  未授权 `node` 拒绝、本机有 Node 时真实调用回显。
- 无 Node 机器上核心测试仍通过；Node 用例在检测不到 `node` 时跳过。
- `cargo clippy -p hbot-agent --all-targets -- -D warnings` 通过。
