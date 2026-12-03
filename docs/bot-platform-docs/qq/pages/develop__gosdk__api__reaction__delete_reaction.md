---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/reaction/delete_reaction.html
title: 删除表情表态
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除表情表态

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/reaction/delete_reaction.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

删除自己对消息 `msgId` 的表情表态。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channelId | 是 | string | 子频道 ID |
| msgId | 是 | string | 消息 ID |
| Emoji | 是 | [Emoji](#Emoji) | emoji表情 |

## Emoji

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| type | 是 | int | 表情类型，参考[EmojiType](/wiki/develop/gosdk/model/emoji.html#EmojiType) |
| emoji\_id | 是 | string | 表情 ID，参考 [Emoji 列表](/wiki/develop/gosdk/model/emoji.html#Emoji-列表) |
