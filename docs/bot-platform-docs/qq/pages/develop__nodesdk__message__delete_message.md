---
source: https://bot.q.qq.com/wiki/develop/nodesdk/message/delete_message.html
title: 撤回消息 v2.1.0
last_updated: 5/12/2022, 2:54:15 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 撤回消息 v2.1.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/message/delete_message.html
> 官方“上次更新”：5/12/2022, 2:54:15 PM

撤回子频道内的消息。

注意

-   管理员可以撤回普通成员的消息。
-   频道主可以撤回所有人的消息。
-   增加hideTip选项，控制是否显示撤回消息的小灰条。

## 使用示例

## 参数说明

| 参数 | 必填 | 类型 | 说明 |
| --- | --- | --- | --- |
| channelID | 是 | string | [子频道 ID](/wiki/develop/nodesdk/model/channel.html) |
| messageID | 是 | string | [消息 ID](/wiki/develop/nodesdk/model/message.html) |
| hideTip | 否 | boolean | 选填，是否隐藏提示小灰条，true 为隐藏，false 为显示。默认为false |

## 返回说明

返回结果为空。

## 返回示例

`data`：
