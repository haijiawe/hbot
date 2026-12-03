---
source: https://bot.q.qq.com/wiki/develop/nodesdk/announce/post_guild_recommend.html
title: 创建频道公告推荐子频道 v2.9.0
last_updated: 3/3/2022, 9:27:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 创建频道公告推荐子频道 v2.9.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/announce/post_guild_recommend.html
> 官方“上次更新”：3/3/2022, 9:27:18 PM

用于将指定子频道设置为当前频道的推荐子频道，并以全局公告形式展示。

注意

-   同频道内推荐子频道最多只能创建 `3` 条。
-   推荐子频道和全局公告**不能同时存在**，会互相顶替设置。
-   只有子频道权限为全体成员可见才可设置为推荐子频道。
-   **删除频道公告**推荐子频道请使用 [删除频道公告](/wiki/develop/nodesdk/announce/delete_channel_announce.html),并将 `messageId` 设置为 `all`。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | [频道 ID](/wiki/develop/nodesdk/model/guild.html) |
| recommendObj | 是 | [RecommendObj](#recommendobj) | 推荐子频道设置对象 |

### RecommendObj

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| announces\_type | 否 | number | 公告类别 0:成员公告，1:欢迎公告，默认为成员公告 |
| recommend\_channels | 是 | [RecommendChannel\[\]](#recommendchannel) | 推荐子频道列表 |

### RecommendChannel

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channel\_id | string | [子频道 ID](/wiki/develop/nodesdk/announce/channel.html) |
| introduce | string | 推荐语 |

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

## 返回示例

`data`：
