---
source: https://bot.q.qq.com/wiki/develop/nodesdk/model/announce.html
title: 公告对象（Announce） v2.2.0
last_updated: 2/24/2022, 5:00:59 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 公告对象（Announce） v2.2.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/model/announce.html
> 官方“上次更新”：2/24/2022, 5:00:59 PM

## Announce

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | [频道 ID](/wiki/develop/nodesdk/model/guild.html) |
| channel\_id | string | [子频道 ID](/wiki/develop/nodesdk/model/channel.html) |
| message\_id | string | [消息 ID](/wiki/develop/nodesdk/model/message.html) |
| announce\_type | number | 推荐类别 0:成员公告; 1:欢迎公告 |
| recommend\_channels | [RecommendChannel\[\]](#recommendchannel) 数组 | 推荐子频道详情列表 |

## RecommendChannel

子频道对象

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channel\_id | string | [子频道 ID](/wiki/develop/nodesdk/model/channel.html) |
| introduce | string | 推荐语 |
