---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/message/post_keyboard_message.html
title: 发送带有按钮的消息
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 发送带有按钮的消息

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/message/post_keyboard_message.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

## 功能描述

通过在 `MessageSendRequest` 中指定 `keyboard` 字段发送带按钮的消息，支持 `keyboard 模版` 和 `自定义 keyboard` 两种请求格式。

-   要求操作人在该子频道具有`发送消息`和 对应`消息按钮组件` 的权限。
-   请求参数 `keyboard 模版` 和 `自定义 keyboard` 只能单一传值。
-   `keyboard 模版`
    -   调用前需要先申请消息按钮组件模板，这一步会得到一个模板 id，在请求时填在 `keyboard` 字段上。
    -   申请消息按钮组件模板需要提供响应的 json，具体格式参考 [InlineKeyboard](/wiki/develop/pythonsdk/model/inline_keyboard.html#InlineKeyboard)。
-   仅 markdown 消息支持消息按钮。

## 使用示例

### 1：使用 keyboard 模版

### 2：使用自定义 keyboard

## 返回说明

成功返回 [Message](/wiki/develop/pythonsdk/model/message.html#message) 对象
