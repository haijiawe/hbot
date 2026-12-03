---
source: https://bot.q.qq.com/wiki/develop/gosdk/model/announce.html
title: 公告对象（Announces）
last_updated: 4/29/2022, 2:13:18 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 公告对象（Announces）

> 来源：https://bot.q.qq.com/wiki/develop/gosdk/model/announce.html
> 官方“上次更新”：4/29/2022, 2:13:18 PM

## Announces

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| GuildID | string | 频道 ID |
| ChannelID | string | 子频道 ID |
| MessageID | string | 消息 ID |
| AnnouncesType | uint32 | 公告类别 0:成员公告，1:欢迎公告，默认为成员公告 |
| RecommendChannels | \[\]\* [RecommendChannel](#RecommendChannel) | 推荐子频道列表 |

## RecommendChannel

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| ChannelID | string | 子频道 ID |
| Introduce | string | 推荐语 |
