---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/message/recall_message.html
title: 撤回消息
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 撤回消息

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/message/recall_message.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

撤回子频道内的消息

注意

-   管理员可以撤回普通成员的消息。
-   频道主可以撤回所有人的消息。

## 使用示例

## 参数说明

| 参数 | 必填 | 类型 | 说明 |
| --- | --- | --- | --- |
| channelId | 是 | string | 子频道 ID |
| msgId | 是 | string | 消息 ID |
| RetractMessageOption | 否 | [RetractMessageOption](#RetractMessageOption) | 是否隐藏提示小灰条 |

### RetractMessageOption

| 选项 | 含义 |
| --- | --- |
| RetractMessageOptionHidetip | 撤回消息隐藏小灰条可选参数 |
