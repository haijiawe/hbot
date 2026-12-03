---
source: https://bot.q.qq.com/wiki/develop/nodesdk/reaction/delete_reaction.html
title: 删除表情表态 v2.9.0
last_updated: 3/14/2022, 10:00:12 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除表情表态 v2.9.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/reaction/delete_reaction.html
> 官方“上次更新”：3/14/2022, 10:00:12 PM

删除自己对消息 `message_id` 的表情表态。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channelId | 是 | string | [子频道 ID](/wiki/develop/nodesdk/model/channel.html) |
| reactionObj | 是 | [ReactionToDelete](#reactiontodelete) | 表情表态对象 |

### ReactionToDelete v2.9.1

注意

`v2.9.0` 版本的`emojy_type`、`emojy_id`存在拼写错误（emojy -> emoji），该错误已在 v2.9.1 版本修正，如使用 v2.9.0 版本，请留意升级后修正 `emoji_type` 和 `emoji_id`拼写。

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| message\_id | 是 | string | [消息 ID](/wiki/develop/nodesdk/model/message.html) |
| emoji\_type | 是 | number | 表情类型，参考[EmojiType](/wiki/develop/nodesdk/model/emoji.html#EmojiType) |
| emoji\_id | 是 | string | 表情 ID，参考 [Emoji 列表](/wiki/develop/nodesdk/model/emoji.html#Emoji-列表) |

## 返回说明

成功返回空对象。

## 返回示例

`data`：
