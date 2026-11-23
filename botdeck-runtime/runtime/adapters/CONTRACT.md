# 平台适配器契约（v1）

本文件是运行层、Agent 层、UI 层与各平台适配器之间的唯一接口约定。改动本文件必须同步
`runtime/adapters/base-adapter.mjs`、`runtime/adapters/registry.mjs`、`runtime/adapters/readiness.mjs`。

## 1. 目标与边界

- 适配器负责**入站**：连接官方/协议端、鉴权、心跳、重连、去重、把原生事件归一化为统一入站事件。
- 适配器**不负责出站发送**：发送统一走 `runtime/platform-gateway.mjs`（`invokeCapability`）。
  适配器内部允许为了建立连接而调用官方鉴权接口（如 QQ AccessToken、Telegram getMe、Discord Gateway URL）。
- 凭据只从 `process.env`（由 `.env` 注入）读取；`runtime/bots.json` 里只允许 `secret://` 引用。
- **禁止伪造连接状态**：没有凭据不得发起外呼；网络未通不得标记 `connected`。

## 2. 文件布局

```
runtime/adapters/
  CONTRACT.md            本契约
  base-adapter.mjs       基座：状态机 / 去重 / 退避 / 错误分类 / 事件归一
  ws-server.mjs          零依赖 RFC6455 WebSocket 服务端（NapCat 反向 WS 等入站用）
  registry.mjs           适配器注册表：按 bot 懒加载、start/stop、状态汇总
  readiness.mjs          能力卡 readiness（未实现 / 未配置 / 模式不匹配 / 已连接）
  telegram-adapter.mjs   参考实现（长轮询）
  qq-official-adapter.mjs
  napcat-adapter.mjs
  feishu-adapter.mjs
  discord-adapter.mjs
  wecom-adapter.mjs
  slack-adapter.mjs
  dingtalk-adapter.mjs
  minecraft-adapter.mjs
  *.test.mjs             每个适配器自带 node:test 用例
```

## 3. 适配器模块契约

每个 `xxx-adapter.mjs` 必须导出：

```js
export const ADAPTER_META = {
  id: 'telegram',                    // 注册表键，唯一
  platform: 'telegram',              // qq | feishu | discord | telegram | wechat | slack | dingtalk | minecraft
  modes: ['telegram-polling', 'telegram-webhook'],   // 覆盖的接入模式（与能力目录 modeIds 对齐）
  label: 'Telegram Bot API',
  requiredEnv: [['TELEGRAM_BOT_TOKEN']],  // 任一变量存在即满足该组
  eventMap: {                        // 能力目录 id -> 原生事件标识（覆盖本平台全部 event/intent）
    'telegram.event.message': { native: 'message' },
  },
  implementedModes: ['telegram-polling'],  // 真实实现了协议路径的模式；其余返回明确错误
}

export function createAdapter(ctx) { return new XxxAdapter(ctx) }
```

`ctx` 字段：

| 字段 | 说明 |
| --- | --- |
| `botId` / `botName` / `platform` / `mode` | 来自 `bots.json` 的实例信息 |
| `profile` | 归一化后的 bot profile（`profile.connection` 里有 endpoint/appId/secretRef/tokenRef/eventTypes） |
| `env` | `process.env`（测试可注入） |
| `log(level, text, meta?)` | `level ∈ info/warn/error`，文本会自动脱敏后进 supervisor 日志 |
| `deliver(event)` | 返回 Promise；把归一化事件投递给 Bot worker（失败不得抛到适配器主循环） |
| `timing` | 可选覆盖：`pollTimeoutSec`、`reconnectBaseMs`、`reconnectMaxMs`、`reconnectMaxAttempts`、`heartbeatMs` |
| `fetch` | 可选注入（测试用），默认全局 fetch |

## 4. 状态机（`BaseAdapter.state`）

```
not_configured        连接配置缺失（缺 endpoint 等）
credentials_missing   配置齐全但环境变量里没有凭据
ready                 校验通过、尚未连接
connecting            正在建立连接/首次鉴权
connected             已连接，心跳正常
reconnecting          断线后按退避重连
error                 不可恢复或达到重连上限
stopped               已停止（人工或随 bot 停止）
```

`registry` 额外有 `not_implemented`（模块文件不存在），适配器实例自身不会进入该状态。

规则：
- `start()` 在 `credentials_missing` / `not_configured` 时**直接返回**且不发起任何网络请求。
- `stop()` 必须幂等；停止后清理定时器、socket、轮询。
- 每次状态变化都写日志；`status()` 不含任何明文凭据。

## 5. 统一入站事件

```js
{
  id: 'telegram:message:123456',   // 平台:类型:去重键
  adapterId, botId, platform, mode,
  kind: 'message' | 'notice' | 'request' | 'interaction' | 'lifecycle' | 'unknown',
  type: 'c2c_message' | 'group_message' | 'message' | 'member_added' | 'callback' | ...,
  text: '', userId: '', userName: '', groupId: '', chatId: '', messageId: '',
  at: ISO8601, receivedAt: epoch ms,
  nativeType: 'GROUP_AT_MESSAGE_CREATE' | 'im.message.receive_v1' | ...,
  raw: <截断后的原生事件，最多 2000 字符>,
  meta: {}
}
```

去重：`dedupKey` 优先用平台消息 ID（Telegram `update_id`、Discord `MESSAGE_CREATE.id`、飞书 `event_id`、
企微 `MsgId`、QQ `id`、OneBot `message_id`）；没有 ID 时用原生事件 JSON 的 sha1。LRU 1000 条、TTL 5 分钟。

## 6. 注册表 API（`registry.mjs`）

```js
createRegistry({ env, log, deliver, bots: [ {id, platform, profile, name} ] })
registry.setBots(bots)
registry.list()                 // [{ botId, platform, mode, adapterId, label, implemented, status }]
registry.status(botId)          // 详情 + recentEvents + recentErrors + subscribed
registry.start(botId)           // { ok, state, reason? }  不抛异常
registry.stop(botId)            // 幂等
registry.restart(botId)
registry.stopAll()
registry.adapterStatusFor(platform, mode)  // 给 readiness 用；模块缺失返回 {state:'not_implemented'}
registry.eventMap(platform)     // 能力 id -> {native}
registry.coverage()             // { platforms, covered, missing: [capabilityId] }
```

## 7. HTTP 契约（`runtime/supervisor.mjs`）

- `GET /api/adapters`
  ```json
  { "ok": true, "adapters": [ { "botId": "qq-01", "platform": "qq", "mode": "napcat-ws",
    "adapterId": "napcat", "label": "NapCat OneBot 11", "state": "connected",
    "reason": "", "since": "2026-11-23T03:20:00.000Z", "implemented": true,
    "subscribedEvents": [{"capabilityId":"qq.event.group_at_message_create","native":"GROUP_AT_MESSAGE_CREATE"}],
    "counters": {"received":3,"delivered":3,"deduped":0,"failed":0,"reconnects":0},
    "lastEventAt": "...", "lastError": {"kind":"network","message":"...","at":"..."} | null,
    "endpoint": "ws://127.0.0.1:3001/onebot/v11/ws" } ] }
  ```
- `GET /api/adapters/:botId` → `{ ok, adapter, recentEvents, recentErrors }`，200/404。
- `POST /api/adapters/:botId/:action`，`action ∈ start|stop|restart`；返回 `{ ok, state, reason }`，
  状态冲突用 409；未实现用 501。
- `POST /api/adapters/:botId/action`，body `{ action, args }`：适配器出站动作（当前仅 Minecraft
  实现 `chat / whisper / command`）；`200` 成功、`400` 参数缺失 / 动作被适配器拒绝、`404` 实例不存在、
  `501` 适配器未实现此动作。写动作在 Agent 侧必须人工审批。
- `GET /api/platforms/:platform/capabilities` 每项的 `readiness` 增加
  `adapter: { id, state, label, mode }` 和四态 `status`：
  `adapter_not_implemented | mode_mismatch | not_configured | configured | connected | error | stopped`。
- `GET /api/adapters/:botId/events?limit=20` → 最近入站事件（可选，与详情同源）。

事件投递：adapter `ctx.deliver(event)` → supervisor 找到 bot 的 worker 端口，`POST /event`
（`/event` 已存在于 `bot-worker.mjs`），失败只计数并记录日志，不阻断适配器。

## 8. Agent 工具契约（`server/agent-runtime.mjs`）

- `platform.landscape`：只读候选平台版图（国内 / 国外 / 游戏三组四态统计）；运行层不可达或数据缺失时
  返回 `available:false`，不把任何平台标记为已接入。
- `platform.adapter.list`：全平台适配器状态（含未实现/未配置）。
- `platform.adapter.status`：单 bot 详情 + 订阅事件 + 最近错误。
- `platform.adapter.control`：`{ botId, action: start|stop|restart }`，写操作需人工审批。
- `platform.adapter.action`：`{ botId, action: chat|whisper|command, args }`，写操作需人工审批；
  路由 `POST /api/adapters/:botId/action`，返回码见第 7 节。
- `platform.capability.plan` 必须读取真实适配器状态，输出“可跑 / 缺凭据 / 未实现 / 模式不匹配”。

## 9. UI 契约

- Platforms 页与能力库只能展示 `/api/adapters` 真实状态，禁止本地 seed 假数据、假延迟探测。
- 每个实例卡片：适配器名、模式、状态徽标（七态）、已订阅事件数、最近错误、启动/停止按钮。
- 能力卡 readiness 徽标四态：`适配器未实现` / `未配置凭据` / `模式不匹配` / `已连接`。

## 10. 测试约定

- 一律 `node --test`，全程离线：HTTP 用本地 `127.0.0.1` 假服务，WS 用 `ws-server.mjs` 或假网关。
- 必须覆盖：缺凭据不启动（断言零外呼）、签名/解密、事件归一化、去重、重连退避。
- 不写 `setTimeout` 长等待；重连退避用 `ctx.timing` 调到毫秒级。

## 11. 当前实现状态（2026-11 核对）

本节只记录落地现状，供对照契约使用；使用说明见根目录 [`PLATFORM-ADAPTERS.md`](../../PLATFORM-ADAPTERS.md)。

- 已实现模块与模式：`qq-official` / `qq-official-ws`、`napcat` / `napcat-ws`、
  `feishu` / `feishu-webhook`、`wecom` / `wecom-webhook`、`discord` / `discord-gateway`、
  `telegram` / `telegram-polling`、`slack` / `slack-socket-mode`、
  `dingtalk` / `dingtalk-stream`、`minecraft` / `minecraft-client`。
- 未实现模式：`feishu-long-connection`（pbbp2 protobuf 帧）、`telegram-webhook`（需公网回调）、
  `wecom-long-connection`（企微无官方长连接通道）；NapCat 出站 action 不在适配器范围。
- 事件覆盖：目录内 49 个 event / intent（event 48 + intent 1）已全部映射（`registry.coverage()` 49/49）。
- 适配器只做入站；其余出站发送走 `runtime/platform-gateway.mjs`；例外：Minecraft 的
  `chat / whisper / command` 三个动作由适配器自身实现（见 12.2）。
- 适配器离线测试数：base 9、dingtalk 6、discord 9、feishu 9、minecraft 16、napcat 5、
  qq-official 5、registry 5、slack 6、telegram 4、wecom 7（adapters 目录合计 81 条）。
- 以上协议路径与签名 / 解密 / 去重 / 退避由离线测试覆盖；除 Minecraft 本地原版 1.16.5 真机联调外，
  尚无其他真实平台凭据联调，webhook 仅能在 `127.0.0.1` 本地验证。未验证项与缺口以
  PLATFORM-ADAPTERS.md 第 11 节为准。

## 12. 第二轮扩展（Slack / 钉钉 / Minecraft）

### 12.1 新平台 id 与模式

| platform id | 分组 | 模式 | 协议 |
| --- | --- | --- | --- |
| `slack` | foreign | `slack-socket-mode` | Slack Socket Mode：`apps.connections.open` 换 WSS → 收 envelope → 3 秒内 ack |
| `dingtalk` | domestic | `dingtalk-stream` | 钉钉 Stream：`/v1.0/gateway/connections/open` 换 endpoint+ticket → WSS 收 CALLBACK 帧并回 ack |
| `minecraft` | game | `minecraft-client` | Mineflayer 客户端（聊天/私聊/玩家事件）+ RCON 出站（command） |

- 能力目录里 platform 条目新增 `kind: "social" | "game"`，默认 `social`；Minecraft 为 `game`。
- `ADAPTER_META` 可新增 `kind: "social" | "game"`；注册表 `status()` 透传 `actions`（游戏动作清单）。

### 12.2 游戏适配器动作（可选能力）

除入站事件外，游戏类适配器可以实现 `performAction({ action, args })`，返回：

```js
{ ok: true, action: 'chat', result: { ... }, latencyMs: 12 }
{ ok: false, action: 'command', error: 'RCON 未连接' }
```

- 动作清单通过 `status().actions = [{ id, label, risk, argsHint }]` 暴露；非游戏适配器返回 `[]`。
- 运行层新增 `POST /api/adapters/:botId/action`，body `{ action, args }`；适配器不支持返回 501，
  动作失败返回 400，成功 200。写动作在 Agent 侧必须人工审批。
- Minecraft 必须支持：`chat`（游戏内聊天）、`whisper`（私聊玩家）、`command`（RCON 原样命令）。
  canonical 参数：
  - `chat`：`{ message }`（兼容 `text` 兜底）；
  - `whisper`：`{ username, message }`（`username` 兼容 `player` / `to`，`message` 兼容 `text`）；
  - `command`：`{ command }`（兼容 `text` 兜底）；RCON 未配置时必须明确报错，不回退游戏内聊天。

### 12.3 平台版图数据（landscape）

`runtime/platform-landscape.json`，运行层 `GET /api/platforms/landscape` 原样返回：

```json
{
  "version": "2026-11",
  "updatedAt": "ISO",
  "note": "说明统计口径",
  "groups": [
    { "id": "domestic", "label": "国内", "platforms": [
      { "id": "qq-official", "label": "QQ 官方 Bot", "platform": "qq", "kind": "social",
        "status": "implemented", "modes": ["qq-official-ws"], "requirement": "",
        "note": "入站已实现，待真实 AppID 联调", "docsUrl": "..." }
    ] },
    { "id": "foreign", "label": "国外", "platforms": [...] },
    { "id": "game", "label": "游戏", "platforms": [...] }
  ]
}
```

`status` 只允许四值：`implemented`（已实现，含离线协议测试）、`planned`（仅目录/待实现）、
`gated`（有官方 API 但需要企业资质/审核/公网回调/付费档位）、`no_api`（无官方 Bot API）。
版图是“候选平台事实清单”，不等于能力目录；不要把 `planned` / `gated` 写成已接入。

### 12.4 新平台的事件覆盖

新增平台的 event 能力同样必须进各自 `ADAPTER_META.eventMap`；`registry.coverage()` 覆盖所有
目录内 event / intent，测试总数随之更新。当前实测 `registry.coverage()` 为 49/49
（event 48 + intent 1；Slack 4、钉钉 2、Minecraft 6）。Slack / 钉钉 / Minecraft 的事件 id 由能力目录数据决定。
