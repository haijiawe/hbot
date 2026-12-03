---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/model/announce.html
title: 公告对象（Announce）
last_updated: 3/14/2022, 10:00:12 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 公告对象（Announce）

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/model/announce.html
> 官方“上次更新”：3/14/2022, 10:00:12 PM

## Announce

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| guild\_id | string | 频道 ID |
| channel\_id | string | 子频道 ID |
| message\_id | string | 消息 ID |
| announce\_type | number | 推荐类别 0:成员公告; 1:欢迎公告 |
| recommend\_channels | [RecommendChannel](#recommendchannel) 列表 | 推荐子频道详情列表 |

## RecommendChannel

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| channel\_id | string | 子频道 ID |
| introduce | string | 消息 ID |
