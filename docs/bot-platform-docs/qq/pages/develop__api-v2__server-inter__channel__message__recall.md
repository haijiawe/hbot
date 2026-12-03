---
source: https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/message/recall.html
title: 撤回子频道消息
last_updated: 7/21/2026, 3:25:45 AM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 撤回子频道消息

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/server-inter/channel/message/recall.html
> 官方“上次更新”：7/21/2026, 3:25:45 AM

### 接口

### 参数

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| hidetip | bool | 选填，是否隐藏提示小灰条，true 为隐藏，false 为显示。默认为false |

### 功能描述

用于撤回子频道 `channel_id` 下的消息 `message_id`

-   管理员可以撤回普通成员的消息。
-   频道主可以撤回所有人的消息。

注意

-   公域机器人暂不支持申请，仅私域机器人可用，选择私域机器人后默认开通。
-   注意: 开通后需要先将机器人从频道移除，然后重新添加，方可生效。

### Content-Type

### 返回

成功返回 HTTP 状态码 `200`。

### 错误码

详见[错误码](/wiki/develop/api-v2/openapi/error/error.html)。

### 示例

请求数据包
