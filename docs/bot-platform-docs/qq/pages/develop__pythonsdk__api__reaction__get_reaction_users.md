---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/reaction/get_reaction_users.html
title: 拉取表情表态用户列表
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 拉取表情表态用户列表

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/reaction/get_reaction_users.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

拉取对消息 `message_id` 指定表情表态的用户列表

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channel\_id | 是 | string | 子频道 ID |
| message\_id | 是 | string | 消息 ID |
| type | 是 | int | 表情类型，参考[EmojiType](/wiki/develop/pythonsdk/model/emoji.html#EmojiType) |
| emoji\_id | 是 | string | 表情 ID，参考 [Emoji 列表](/wiki/develop/pythonsdk/model/emoji.html#Emoji-列表) |
| cookie | 否 | string | cookie 上次请求返回的cookie，第一次请求无需填写 |
| limit | 否 | int | 返回的最大用户数 (1-100), 默认20 |

## 返回说明

返回 [ReactionUsers 对象](/wiki/develop/pythonsdk/model/reaction.html#ReactionUsers)
