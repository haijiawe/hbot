# 业务插件第一批：订单查询、转人工工单与知识回答

这一批不再做关键词回复、文本统计这类通用工具，而是验证“插件能接业务数据、能产生副作用、能从知识库形成可追溯回答”。

## 1. `order-lookup`

- 只读，风险 `read`。
- 工具：`order.lookup({ orderId })`。
- 钩子：`afterReply` 自动识别 `ORD-XXXXXXXX` 或“订单号：XXX”，命中后覆盖回复。
- 两种模式：
  - `mock`：读插件目录 `orders.json`，用于本地验收。
  - `http`：`GET {endpoint}?orderId={orderId}`，请求头 `Authorization: Bearer {token}`。
- HTTP 返回契约：

```json
{
  "ok": true,
  "order": {
    "orderId": "ORD-20261123-0001",
    "status": "paid",
    "statusText": "已支付，待发货",
    "amount": 299,
    "currency": "CNY",
    "createdAt": "2026-11-23T09:10:00+08:00",
    "afterSaleUntil": "2026-11-30",
    "ownerMasked": "张*",
    "items": ["社群会员年卡"]
  }
}
```

未找到：

```json
{ "ok": false, "code": "order_not_found", "error": "没有找到订单 ORD-XXX" }
```

插件只返回接口结果，不在本地拼造订单状态。HTTP 非 2xx 时优先透传响应 JSON 里的 `code`；例如 `404 + order_not_found` 会保留为 `order_not_found`，`afterReply` 仍按“未找到”处理，而不是退化成 `http_404` 后不覆盖回复。

## 2. `handoff-create`

- 写操作，风险 `write`。调用方必须显式审批，未审批返回 `needs_approval`，不会执行。
- 工具：
  - `handoff.stats()`：只读概览。
  - `handoff.get({ ticketId })`：只读查询。
  - `handoff.create({ reason, userId?, conversationId?, orderId?, priority?, idempotencyKey?, actor? })`：创建工单。
- 两种模式：
  - `local`：写入插件目录 `data/handoffs.json`，带幂等键、审计和 30 分钟默认 SLA，用于本地闭环。
  - `http`：`POST {endpoint}`，请求头 `Authorization: Bearer {token}` 和 `Idempotency-Key`。
- HTTP 返回契约：

```json
{
  "ok": true,
  "duplicate": false,
  "ticket": {
    "ticketId": "HD-...",
    "status": "open",
    "queue": "default",
    "priority": "normal",
    "createdAt": "2026-11-23T...",
    "slaDueAt": "2026-11-23T..."
  }
}
```

同一个 `idempotencyKey` 重复提交必须返回同一张工单，`duplicate: true`；如果调用方不传 key，插件按 `userId + conversationId + reason + orderId` 生成稳定 key。

## 3. `kb-answer`

- 只读工具 `kb.answer({ question, topK? })`，可选 `afterReply` 自动回答普通问题。
- 插件不读取、不复制 Bot 知识库；只调用宿主注入的 `ctx.knowledgeSearch(query, options)`，manifest 必须声明 `knowledge:search` 权限。
- 宿主按当前 Bot 的 `projectId` 读取 `server/data/studio-store.json`：
  - `surface.knowledge`：知识源名称与引用开关；
  - `design.intents`：意图标签、关键词、标准回复、是否建议转人工；
  - `design.boundaries` / `design.fallback` / `design.handoff`：边界与兜底片段。
- 返回：

```json
{
  "ok": true,
  "answer": "根据「售后退税政策库」：...",
  "confidence": 0.86,
  "lowConfidence": false,
  "handoffSuggested": true,
  "source": "售后退税政策库",
  "citations": [{ "source": "...", "chunk": "...", "score": 0.86, "text": "..." }],
  "hits": []
}
```

- 低于 `minScore`（默认 0.6）不硬答：返回“这个问题我暂时没有可靠依据，先帮你转人工确认，不猜测答案”，`citations` 为空，`handoffSuggested: true`。
- `afterReply` 会跳过订单号、普通问候和 `/help`，避免覆盖 `order-lookup` 的订单回复和 Bot 欢迎语；是否自动回答由配置 `autoAnswer` 控制，低置信度是否覆盖由 `handoffOnLowConfidence` 控制。
- 当前检索是关键词/意图打分的本地实现，不是向量检索或生产知识服务；换真实知识检索时只替换 `runtime/knowledge-service.mjs`，插件契约不变。

## 4. 本地验收口径

- 订单：`ORD-20261123-0001` 返回已支付，`ORD-20261123-0002` 返回已发货，未知订单返回未找到。
- 工单：不带 `approved:true` 必须 409；带审批后创建成功；同 key 第二次返回同一 `ticketId`；`handoff.stats` 能看到工单和审计。
- 知识：`退款多久到账` 命中“售后退税政策库”且带引用；`火星今天天气如何` 低置信度兜底；`订单号：ORD-20261123-0001` 与 `/help` 保持原有回复。
- HTTP 契约由 `runtime/plugins/business-plugins-http.test.mjs` 覆盖：测试进程启动本地严格鉴权上游，验证订单 `200` / `404`、`Authorization: Bearer`、错误码透传、工单审批前不发请求、审批后带 `Idempotency-Key` 创建、重复请求返回同一 `ticketId`，以及 `handoff.get` / `handoff.stats`。
- `qq-01` 曾临时切到本地契约上游完成真实消息与工具调用验收，随后恢复 `mock` / `local`；契约测试不依赖外部订单或工单系统，也不需要生产凭据。
- 知识检索由 `runtime/plugins/kb-answer.test.mjs` 覆盖：知识服务命中/低置信度、插件工具与 `afterReply`、未配置服务失败闭合、无 `knowledge:search` 权限时宿主拒绝。
- mock/local 只用于验收契约，不代表生产已接真实订单或工单系统；知识源也来自工坊项目数据。生产接入需要真实 endpoint、凭据托管、调用审计和真实知识服务，见 `OPEN-RUNTIME-EXECUTION.md` 的 P2.7。
