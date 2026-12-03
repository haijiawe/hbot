---
source: https://bot.q.qq.com/wiki/develop/api-v2/openapi/reaction/model.html
title: 表情表态对象
last_updated: 11/22/2023, 4:19:57 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 表情表态对象

> 来源：https://bot.q.qq.com/wiki/develop/api-v2/openapi/reaction/model.html
> 官方“上次更新”：11/22/2023, 4:19:57 PM

### MessageReaction

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| user\_id | string | 用户ID |
| guild\_id | string | 频道ID |
| channel\_id | string | 子频道ID |
| target | ReactionTarget | 表态对象 |
| emoji | [Emoji](/wiki/develop/api-v2/openapi/emoji/model.html#Emoji) | 表态所用表情 |

### ReactionTarget

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 表态对象ID |
| type | ReactionTargetType | 表态对象类型，参考 ReactionTargetType |

### ReactionTargetType

| 值 | 描述 |
| --- | --- |
| 0 | 消息 |
| 1 | 帖子 |
| 2 | 评论 |
| 3 | 回复 |
