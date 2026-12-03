---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/model/reaction.html
title: 表情表态对象
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 表情表态对象

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/model/reaction.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

在消息、帖子、评论、回复中使用的表情。

表情表态相关事件可参考[表情表态事件](/wiki/develop/api/gateway/guild_message_reactions.html)。

事件监听方式可参考[ws 使用](/wiki/develop/pythonsdk/websocket/listen_events.html)。

具体示例可参考[使用示例](#%E8%A1%A8%E6%83%85%E8%A1%A8%E6%80%81%E4%BA%8B%E4%BB%B6%E7%9B%91%E5%90%AC)。

## MessageReaction

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| user\_id | string | [用户 ID](/wiki/develop/pythonsdk/model/user.html) |
| guild\_id | string | [频道 ID](/wiki/develop/pythonsdk/model/guild.html) |
| channel\_id | string | [子频道 ID](/wiki/develop/pythonsdk/model/channel.html) |
| target | [ReactionTarget](#reactiontarget) | 表态对象 |
| emoji | [Emoji](/wiki/develop/pythonsdk/model/emoji.html) | 表态所用表情 |

## ReactionTarget

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 表态对象 ID |
| type | number | 表态对象类型，参考 [ReactionTargetType](#reactiontargettype) |

## ReactionUsers

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| users | User 对象列表 | 用户对象列表，参考 [User](/wiki/develop/pythonsdk/model/user.html)，会返回 id, username, avatar 等 |
| cookie | string | 分页参数，用于拉取下一页 |
| is\_end | bool | 是否已拉取完成到最后一页，true代表完成 |

## ReactionTargetType

| 值 | 描述 |
| --- | --- |
| 0 | 消息 |
| 1 | 帖子 |
| 2 | 评论 |
| 3 | 回复 |

## 表情表态事件监听

### 代码示例

在频道内，长按某条消息进行表情回复 `👍`，ws 收到消息并打印如下 log 信息：
