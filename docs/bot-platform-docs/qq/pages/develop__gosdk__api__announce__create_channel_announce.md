---
source: https://bot.q.qq.com/wiki/develop/gosdk/api/announce/create_channel_announce.html
title: 创建子频道公告
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建子频道公告

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/api/announce/create_channel_announce.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

将某条消息创建为子频道的公告。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| channelId | 是 | string | 子频道 ID |
| CreateChannelAnnounces | 是 | [CreateChannelAnnounces](#CreateChannelAnnounces) | 创建子频道公告请求参数 |

### CreateChannelAnnounces

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| msgId | string | 消息 ID |

## 返回说明

返回 [Announces](#Announces) 对象。

### Announces

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| GuildID | string | 频道 ID |
| ChannelID | string | 子频道 ID |
| MessageID | string | 消息 ID |

## 返回示例

`data`：
