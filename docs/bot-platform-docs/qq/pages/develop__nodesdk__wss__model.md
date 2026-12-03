---
source: https://bot.q.qq.com/wiki/develop/nodesdk/wss/model.html
title: WSS 消息体 v2.9.3
last_updated: 5/17/2022, 10:19:49 AM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# WSS 消息体 v2.9.3

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/wss/model.html
> 官方“上次更新”：5/17/2022, 10:19:49 AM

WS 支持监听的事件类型可参考[事件订阅 intents](/wiki/develop/api/gateway/intents.html)。

## 使用示例

### 创建 WS 实例并监听消息

### 接收到的通知示例

以“创建子频道”为例，通过 client API 创建一个子频道，我们将在`GUILDS`事件中拿到如下结果：

其中`eventType`值类型可参考[事件类型](/wiki/develop/api/gateway/intents.html)。
