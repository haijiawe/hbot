# local 与 custom

来源：`crates/hbot-adapters/src/platforms/local/mod.rs`、`crates/hbot-rpc/src/app/runtime/local.rs`、`docs/19-custom-bot-runtime.md`。日期：2026-12-01。

## 一、local：只用于本地试跑

`local` 不联网、没有平台侧：

- 入站：适配器订阅永远不发事件；消息只能由 `bot_inject` 注入 supervisor 队列。
- 出站：`send()` 不连任何东西，把文本按 `[reply] <文本>` 逐行写进 run log（日志表 + `Event::RunLog`）。
- 会话：`declared_conversations()` 为空；`bot_start` 幂等建一行 `local:default`。
- **不用于生产**：回复不会出现在 QQ/飞书等真实平台。

`bots.json`：

```json
{ "platform": "local", "name": "本地试跑" }
```

典型用途：

1. 新项目先 `local` 跑通 `onMessage`、命令、模型、kv/history。
2. 用 `bot_inject` 发 `/help`、`/ping`，看 run log 的 `[reply]` 行。
3. 再切真实平台，避免一上来被鉴权/回调/网关问题挡住。

## 二、custom：项目自己声明一个平台进程

适合任意平台 SDK、私有协议、需要常驻连接的服务。宿主把项目内 Node 脚本当子进程启动，stdin/stdout 走 JSON Lines；supervisor / 去重 / outbox / 沙箱 handler 全部复用。

### 目录

```text
<project>/
├── .hbot/
│   ├── agent.json                 # pluginNode 在这里
│   └── custom-bots/
│       └── demo/
│           ├── bot.json           # 清单
│           └── bot.mjs            # 项目自己的平台脚本
└── bots.json                      # platform: custom + customBot: demo
```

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

### 清单

```json
{
  "schemaVersion": "hbot.custom-bot/v1",
  "id": "demo",
  "name": "示例 Bot",
  "command": "node",
  "args": ["bot.mjs"],
  "env": { "BOT_ENDPOINT": "https://example.invalid/api" },
  "readyTimeoutMs": 5000,
  "sendTimeoutMs": 5000
}
```

| 字段 | 必填 | 约束 |
|---|---|---|
| `schemaVersion` | 是 | 只能是 `hbot.custom-bot/v1` |
| `id` | 是 | 与目录名、`customBot` 一致；小写字母开头，2–40 字符 |
| `name` | 否 | ≤80 字符；空时用 id |
| `command` | 是 | 必须与 `.hbot/agent.json` 的 `pluginNode` **完全相同** |
| `args` | 是 | 1–32 项；第一项是 Bot 目录内 `.mjs/.js/.cjs` 相对路径；不允许 Node 选项（`-e` 等） |
| `env` | 否 | ≤32 项；键只允许字母/数字/下划线；值 ≤1024 字符 |
| `readyTimeoutMs` | 否 | 1000–30000，默认 5000 |
| `sendTimeoutMs` | 否 | 1000–30000，默认 5000 |

严格 schema：拼错字段直接 `-32002`，不会静默用默认值跑起来。

### 进程与协议

```text
<pluginNode> <args...>
cwd = .hbot/custom-bots/<id>/
stdin/stdout = 协议管道
stderr = 日志
```

宿主 → 子进程：

```json
{"type":"hello","protocol":"hbot.custom-bot/v1","botId":"...","name":"..."}
{"type":"outbound","id":"...","conversationId":"guild-1","kind":"group","text":"收到","replyTo":null,"attachment":null,"attempts":1}
{"type":"stop"}
```

子进程 → 宿主：

```json
{"type":"ready","name":"demo"}
{"type":"inbound","id":"demo-42","conversationId":"room-1","kind":"group","title":"示例会话","senderId":"user-1","text":"hello","payload":{"x":1},"receivedAt":null}
{"type":"outbound_result","id":"...","ok":true}
{"type":"log","level":"info","message":"spawned"}
```

规则：

- `ready` 必须在 `readyTimeoutMs` 内发出，否则启动失败并 kill 子进程。
- `inbound.id` 是去重键的一半，必须稳定；重复投递只执行一次 handler。
- 每条 `outbound` 必须回一条同 `id` 的 `outbound_result`；超时按出站失败，交给 outbox 重试。
- `stdout` 只放协议行，一行一个 JSON；日志走 `stderr`。
- 超过 64 KiB 的行、坏 JSON、未知 `type` 只告警，不打断连接（未知 `type` 忽略）。
- `attachment` 字节**不走 stdio**；当前只支持文本。

### 安全边界

- `command` 必须等于 `pluginNode`；不能写 `cmd.exe` / `bash` / 任意程序。
- 脚本 canonicalize 后必须在 Bot 目录内；符号链接逃逸拒绝。
- 不允许 `-e` / `--eval` 等 Node 选项；第一项必须是脚本路径。
- `env_clear` 后只补安全变量 + 清单 `env`；宿主的 `HBOT_*` / 密钥不会传给子进程。
- 正常 stop 先写 `{"type":"stop"}`，最多等 300ms，超时才 kill；不自动重启崩溃进程。
- 附件字节不进 stdio；不要假称支持。

### 最小脚本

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

### 排障

| 现象 | 先看 |
|---|---|
| `pluginNode` 未配置 | `.hbot/agent.json` 或 `HBOT_PLUGIN_NODE` |
| `自定义 Bot ... 不存在` | `.hbot/custom-bots/<id>/bot.json` 是否存在；目录名与清单 id 是否一致 |
| `在发 ready 前退出` | 子进程 stderr（run log 的 `custom_bot:` 前缀）；脚本语法/依赖 |
| `outbound_result 超时` | 脚本是否对每条 outbound 回 ack；是否阻塞事件循环 |
| 出站重复 | 脚本是否按 `outbound.id` 幂等；宿主超时后会重试同一条 |

## 三、边界

- `local` 只证明 handler/模型/命令，不证明平台协议。
- `custom` 只证明“项目内 Node 进程 + JSON Lines”通路；脚本自己连真实平台，宿主不代管其鉴权。
- 两者都不要拿来当生产平台的替代；生产验收仍要真实平台入站/出站。
