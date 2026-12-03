---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/message/type/embed.html
title: Embed 消息
last_updated: 5/20/2026, 8:38:10 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# Embed 消息

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/message/type/embed.html
> 官方“上次更新”：5/20/2026, 8:38:10 PM

|  | **单聊** | **群聊** | **文字子频道** | **频道私信** |
| --- | --- | --- | --- | --- |
| 机器人接收 | \- | \- | \- | \- |
| 机器人发送 | 不支持 | 不支持 | 支持 | 支持 |

## 样式

![embed](https://qq-ai.cdn-go.cn/web/bot-docs/-/v1.52.0/assets/img/message-embed.18d8bc6d.jpg)

## 数据结构与协议

### Content-Type

### 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| embed | [MessageEmbed](/wiki/develop/api-v2/server-inter/message/template/model.html#messageembed) | embed 消息详情 |

-   其中 embed.thumbnail 为选填，没有缩略图的可以不填。
-   embed.fields.name 为文本。

### 返回

返回[Message](/wiki/develop/api-v2/server-inter/message/template/model.html#message)对象。

### 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

### 示例

请求数据包

返回包
