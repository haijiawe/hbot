---
source: https://bot.q.qq.com/wiki/develop/nodesdk/announce/post_guild_announce.html
title: 创建频道全局公告 v2.2.0
last_updated: 2/24/2022, 5:00:59 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建频道全局公告 v2.2.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/announce/post_guild_announce.html
> 官方“上次更新”：2/24/2022, 5:00:59 PM

将某个子频道的某条消息创建为频道全局公告。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | [频道 ID](/wiki/develop/nodesdk/model/guild.html) |
| channelId | 是 | string | [子频道 ID](/wiki/develop/nodesdk/model/channel.html) |
| messageId | 是 | string | [消息 ID](/wiki/develop/nodesdk/model/message.html) |

## 返回说明

返回 [Announce](#announce) 对象。

### Announce

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | [频道 ID](/wiki/develop/nodesdk/model/guild.html) |
| channel\_id | string | [子频道 ID](/wiki/develop/nodesdk/model/channel.html) |
| message\_id | string | [消息 ID](/wiki/develop/nodesdk/model/message.html) |
| announce\_type | number | 推荐类别 0:成员公告; 1:欢迎公告 |
| recommend\_channels | [RecommendChannel\[\]](#recommendchannel) 数组 | 推荐子频道详情列表 |

### RecommendChannel

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channel\_id | string | [子频道 ID](/wiki/develop/nodesdk/model/channel.html) |
| introduce | string | 推荐语 |

## 返回示例

`data`：
