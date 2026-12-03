---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/message/recall_message.html
title: 撤回消息
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 撤回消息

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/message/recall_message.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

撤回子频道内的消息。

注意

-   管理员可以撤回普通成员的消息。
-   频道主可以撤回所有人的消息。

## 使用示例

## 参数说明

| 参数 | 必填 | 类型 | 说明 |
| --- | --- | --- | --- |
| channel\_id | 是 | string | 子频道 ID |
| message\_id | 是 | string | 消息 ID |
| hide\_tip | 否 | bool | 是否隐藏提示小灰条，true 为隐藏，false 为显示。默认为false |

## 返回说明

返回是否更新成功

## 返回示例

`data`：
