---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/message/message_reference.html
title: 发送引用消息
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 发送引用消息

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/message/message_reference.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

注意

-   只支持引用机器人自己发送到的消息以及用户@机器人产生的消息。
-   发送成功之后，会触发一个创建消息的事件。

## 使用示例

使用方式同发送消息，在`PostMessage`中设置 `MessageReference` 即可发送引用消息。

## 返回示例

`data`:
