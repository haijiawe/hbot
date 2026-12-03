# 19. 自定义 Bot 运行时（项目内外部进程）

这一页讲 `platform = "custom"`：让**项目自己**声明一个 Bot，而不是等宿主新增固定适配器。
典型场景是任意平台 SDK、私有协议或任何需要常驻连接的服务——它们的连接是有状态的，不能塞进一次性的工具调用。

## 为什么不是“再加一个适配器”

`BotAdapter` 是编译期 trait，平台白名单在 `crates/hbot-rpc/src/app/runtime/mod.rs` 里固定。
产品内 Agent 能写项目文件、能跑 30 秒以内的命令，但不能注册新平台、也不能守护常驻进程。
所以自定义 Bot 的做法是：

1. 项目里写一份清单 `.hbot/custom-bots/<id>/bot.json`；
2. 清单指向 Bot 目录内的一个 Node 脚本；
3. 宿主用 `custom` 平台把该脚本当子进程启动，stdin/stdout 走 JSON Lines；
4. supervisor / 去重 / outbox / 沙箱 handler 全部复用，不新增第二套消息链路。

Agent 要做的是**写项目文件**和 `bots.json` 条目；真正起进程仍走 `bot_start`，
不在 Agent 进程里偷偷 spawn。为了让产品内 Agent 自己完成这条链路，宿主在
`Arc::new(AppState)` 之后显式接线工具（见下一节）。

## Agent 工具面

`hbot serve` 在组合根调用 `AppState::wire_agent_custom_bots()`、
`AppState::wire_agent_bot_dev()`、`AppState::wire_agent_bot_admin()` 与
`AppState::wire_agent_project()`，把四个控制端口挂到 `AgentManager`。接线后，
模型在同一张工具表里看到项目创建工具与自定义 Bot 生命周期工具：

| 工具 | 作用 | 风险档 | 审批 |
|---|---|---|---|
| `project_create` | 用 preset/template 生成完整项目（`hbot.json`、`src/main.ts`、功能包、`hbot.d.ts`、`bots.json`）并登记；**不切当前 workspace** | write | 每次 |
| `custom_bot_create` | 写清单 + 脚本 + `bots.json` 条目 | write | 每次 |
| `custom_bot_update` | 按 custom id 或 botId 定位；改 name/env/超时，或替换同一脚本文件 | write | 每次 |
| `custom_bot_validate` | 校验清单并用 `node --check` 检查脚本语法，不启动进程 | command | 每次 |
| `custom_bot_start` | 按 `bots.json` 条目走真实 `bot_start` | command | 每次 |
| `custom_bot_stop` | 走 `bot_stop` 的同一套收尾 | command | 每次 |
| `custom_bot_delete` | 先停，再删登记、key 与清单目录 | command | 每次 |
| `custom_bot_probe` | 临时起一次子进程，等 ready、发 outbound 并等 ack，然后按 stop 收尾 | command | 每次 |

`project_create` 只生成并登记，不调用 `open_project`：当前项目可能还有未保存的编辑器缓冲区，
Agent 看不到前端的 dirty 状态，静默切项目会把“保存到哪个项目”变成不确定；而且
`open_project` 会 `cancel_all` 当前 Agent 回合，工具自己切会把正在执行的这一轮取消。
工具结果的 `opened` 固定为 `false`，并同时推 `project.created` 事件：前端 Agent 栏显示
「项目已创建 / 打开项目」卡片，用户点击后走 `openProject`（先 flush 未保存缓冲区），
打开后再用 `bot_start`，与 UI 新建项目走同一条运行链路。`path` 必须是绝对路径，
`preset` 与 `template` 只能二选一。

以及共享的 Bot 管理工具（任意平台；`platform=custom` 的条目一律指回 `custom_bot_*`）：

| 工具 | 作用 | 风险档 |
|---|---|---|
| `bot_list` | 列当前项目的 Bot（botId / name / platform / status）；已声明未启动的也在列表里 | read |
| `bot_create` | 在 `bots.json` 新建普通平台 Bot；只写清单，不启动 | write |
| `bot_update` | 改名 / 换平台 / 改连接参数；运行中返回 `restartRequired` | write |
| `bot_start` | 走真实 `bot_start`；已在跑返回 `alreadyRunning`，失败附最近日志 | command |
| `bot_stop` | 走 `bot_stop` 的同一套收尾（onStop / webhook / 作业取消） | command |
| `bot_delete` | 先停，再删 `bots.json` 条目、库登记与 key；正在启动时拒绝 | command |

以及共享的 Bot 开发/诊断工具（对 hbot-code 与 custom 都适用）：

| 工具 | 作用 | 风险档 |
|---|---|---|
| `bot_diagnostics` | 编译当前项目，返回文件/行号/错误 | read |
| `bot_conversations` | 列会话，拿 `bot_inject` 需要的 `conversationId` | read |
| `bot_inject` | 走向真实 supervisor 队列注入一条模拟用户消息 | command |
| `bot_runtime` | 状态、启动步骤、队列、内存、失败计数 | read |
| `bot_logs` | 按 `botId` 读最近运行日志 | external |
| `bot_chat` | 用 Bot 自己的模型配置做一次无状态试聊；不启动 Bot、不写库 | network |
| `bot_model_test` | 发固定短探针确认模型路由与 key；返回模型、来源、耗时 | network |
| `bot_roleplay_get` | 读角色扮演状态：来源、角色卡摘要、开场白、设置（扫描深度、递归、作者注、深度条目、`memoryLimit`）与 system 预览 | read |
| `bot_roleplay_set` | 写 `.hbot/roleplay/<bot>.json`（含 `scan_depth`、`recursive_world_info`、`min_activations`、`author_note`、`memory_limit`、`prompt_order`、`story_string`、`context_template`、`tokenizer` 等）；先读卡/世界书校验，失败不落盘 | write |
| `bot_memory_list` | 按 `query` 召回本 Bot 的长期记忆，带 `score`；无查询时按更新时间和重要性列出 | read |
| `bot_memory_write` | `action=add` 写入/更新一条记忆，`action=delete` 按 id 删除；写本 Bot 自己的 `.hbot/roleplay/<botId>/memory.json` | write |

边界：

- **工具只操作当前项目**：没有打开项目直接报错；`custom_bot_create` 不覆盖已存在的
  `.hbot/custom-bots/<id>/`，重复登记同一个 `customBot` 也拒绝。
- **审批不绕过**：工具不自己 spawn。`start` 仍要过 `pluginNode` 校验和 bot 运行时；
  握手失败会把子进程 stderr 尾部带进错误；`stop` 与 UI 停止共用 onStop / outbox /
  订阅清理；`validate` 只做 `node --check`（Windows 下先去掉 canonicalize 的
  `\\?\` 前缀，避免 Node 22 把盘符路径误读成 `C:`）；`probe` 只证明 hello/ready/outbound/ack
  协议通路，不代表脚本已连上真实平台。
- **改不自动生效**：`custom_bot_update` / `bot_update` 只改磁盘；运行中的旧进程不会
  自动重启，返回 `restartRequired`，模型必须显式 `stop` 再 `start`。
- **一个 Bot 只有一条管理路径**：`bot_create` / `bot_update` / `bot_delete` /
  `bot_start` / `bot_stop` 拒绝 `platform=custom` 的条目，并指明对应的 `custom_bot_*`
  工具——自定义 Bot 的清单目录、`pluginNode` 预检与脚本校验只在那一侧发生。
- **未接线就不存在**：没有调用对应 `wire_*` 的宿主（测试/旧装配）不会注册这些工具，
  而不是让模型看见一堆永远失败的工具。

## 目录

```text
<project>/
├── .hbot/
│   ├── agent.json                 # pluginNode 在这里（外部 Node 的显式开关）
│   └── custom-bots/
│       └── demo/
│           ├── bot.json           # 清单
│           └── bot.mjs            # 项目自己的平台脚本
└── bots.json                      # platform: custom + customBot: demo
```

`bots.json` 条目：

```json
{
  "bots": [
    {
      "id": "22222222-2222-4222-8222-222222222222",
      "platform": "custom",
      "customBot": "demo",
      "name": "示例 Bot"
    }
  ]
}
```

`customBot` 必须与目录名、清单 `id` 三者一致；只允许小写字母、数字和 `-`，2–40 字符。

## 清单

```json
{
  "schemaVersion": "hbot.custom-bot/v1",
  "id": "demo",
  "name": "示例 Bot",
  "command": "node",
  "args": ["bot.mjs"],
  "env": {
    "BOT_ENDPOINT": "https://example.invalid/api",
    "BOT_TOKEN": "replace-me"
  },
  "readyTimeoutMs": 5000,
  "sendTimeoutMs": 5000
}
```

字段：

| 字段 | 必填 | 约束 |
|---|---|---|
| `schemaVersion` | 是 | 只能是 `hbot.custom-bot/v1` |
| `id` | 是 | 与目录名、`customBot` 一致；小写字母开头，2–40 字符 |
| `name` | 否 | ≤80 字符；空时用 id |
| `command` | 是 | 必须与 `.hbot/agent.json` 的 `pluginNode` **完全相同** |
| `args` | 是 | 1–32 项；第一项是 Bot 目录内 `.mjs/.js/.cjs` 相对路径；不允许 Node 选项（`-e` 等） |
| `env` | 否 | ≤32 项；键只允许字母/数字/下划线；值 ≤1024 字符 |
| `readyTimeoutMs` | 否 | 1000–30000，缺省 5000 |
| `sendTimeoutMs` | 否 | 1000–30000，缺省 5000 |

清单是严格 schema：拼错字段直接 -32002，不会静默用默认值跑起来。

## 进程与协议

宿主启动：

```text
<pluginNode> <args...>
cwd = .hbot/custom-bots/<id>/
stdin/stdout = 协议管道
stderr = 日志
```

只继承一组安全环境变量（`PATH`、`SystemRoot`、`USERPROFILE`、`APPDATA`、`LOCALAPPDATA`、
`TEMP`、`TMP`、`PATHEXT` 等），再叠加清单 `env`；**不继承**宿主的 `HBOT_*` / 密钥变量。

### 宿主 → 子进程

```json
{"type":"hello","protocol":"hbot.custom-bot/v1","botId":"...","name":"..."}
{"type":"outbound","id":"...","conversationId":"guild-1","kind":"group","text":"收到",
 "replyTo":null,"attachment":null,"attempts":1}
{"type":"stop"}
```

### 子进程 → 宿主

```json
{"type":"ready","name":"demo"}
{"type":"inbound","id":"demo-42","conversationId":"room-1","kind":"group",
 "title":"示例会话","senderId":"user-1","text":"hello","payload":{"x":1},"receivedAt":null}
{"type":"outbound_result","id":"...","ok":true}
{"type":"log","level":"info","message":"spawned"}
```

规则：

- `ready` 必须在 `readyTimeoutMs` 内发出，否则启动失败并 kill 子进程；
- `inbound.id` 是去重键的一半，必须稳定；重复投递只执行一次 handler；
- 每条 `outbound` 必须回一条同 `id` 的 `outbound_result`；超时按出站失败处理，交给 outbox；
- `stdout` 只放协议行，一行一个 JSON；日志走 `stderr`；
- 超过 64 KiB 的行、坏 JSON、未知 `type` 只告警，不打断连接（未知 `type` 忽略）。

## 安全边界

- **命令白名单**：清单不能写 `cmd.exe` / `bash` / 任意程序；`command` 必须等于 `pluginNode`。
  `pluginNode` 是用户对“这台宿主允许运行项目内 Node 代码”的显式授权，
  未配置时 `custom` Bot 启动报 -32002。
- **脚本边界**：脚本必须 canonicalize 后仍在 Bot 目录内；符号链接逃逸拒绝。
- **参数边界**：不允许 `-e` / `--eval` 这类 Node 选项，第一项必须是脚本路径。
- **环境边界**：`env_clear` 后只补安全变量 + 清单 `env`，密钥不会自动传给子进程。
- **生命周期**：`kill_on_drop(true)` + 订阅关闭清理任务；正常 stop 会先写 `{"type":"stop"}`，
  最多等 300ms 让脚本自己收尾，超时才 kill。supervisor 停、任务 panic、进程退出都不会留孤儿。
- **不做的事**：不自动重启崩溃进程、不做多实例负载均衡、不把附件字节塞进 stdio。
  这些都需要更明确的资源预算，当前不假称支持。

## 一个最小脚本

`bot.mjs`（ESM，Node 18+）：

```js
import readline from 'node:readline'

const rl = readline.createInterface({ input: process.stdin })
const send = (value) => console.log(JSON.stringify(value))

send({ type: 'ready', name: 'echo' })

rl.on('line', (line) => {
  const message = JSON.parse(line)
  if (message.type === 'hello') return
  if (message.type === 'outbound') {
    send({ type: 'outbound_result', id: message.id, ok: true })
    return
  }
  if (message.type === 'stop') process.exit(0)
})
```

`bots.json` 加上 `custom` 条目后，`bot_start` 就会启动它；`bot_inject` 或真实平台事件进入同一条 supervisor 链路。

## 排障

| 现象 | 先看 |
|---|---|
| `pluginNode` 未配置 | `.hbot/agent.json` 或 `HBOT_PLUGIN_NODE`；错误会直接说这一条 |
| `自定义 Bot ... 不存在` | `.hbot/custom-bots/<id>/bot.json` 是否存在；目录名与清单 id 是否一致 |
| `在发 ready 前退出` | 子进程 stderr（run log 的 `custom_bot:` 前缀）；脚本语法 / 依赖是否装好 |
| `outbound_result 超时` | 脚本是否对每条 `outbound` 回 ack；是否在长任务里阻塞了事件循环 |
| 出站重复 | 脚本是否按 `outbound.id` 做幂等；宿主超时后会由 outbox 重试同一条 |
