---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/reaction/delete_reaction.html
title: 删除表情表态
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 删除表情表态

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/reaction/delete_reaction.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

删除自己对消息 `message_id` 的表情表态。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channel\_id | 是 | string | 子频道 ID |
| message\_id | 是 | string | 消息 ID |
| emoji\_type | 是 | int | 表情类型，参考[EmojiType](/wiki/develop/pythonsdk/model/emoji.html#EmojiType) |
| emoji\_id | 是 | string | 表情 ID，参考 [Emoji 列表](/wiki/develop/pythonsdk/model/emoji.html#Emoji-列表) |

## 返回说明

返回是否更新成功

## 返回示例

`data`：
