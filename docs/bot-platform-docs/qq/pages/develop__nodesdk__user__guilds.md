---
source: https://bot.q.qq.com/wiki/develop/nodesdk/user/guilds.html
title: 获取当前用户频道列表 v1.0.0
last_updated: 1/1/2022, 12:28:26 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取当前用户频道列表 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/user/guilds.html
> 官方“上次更新”：1/1/2022, 12:28:26 PM

## 接口

`GET /users/@me/guilds`

## 返回

当前用户所加入的 [Guild](/wiki/develop/nodesdk/guild/model.html#guild) 对象列表

## 参数

| 字段名 | 类型 | 描述 | 要求 |
| --- | --- | --- | --- |
| before | string | 读此 id 之前的数据 | guild id, before/after 只能带一个 |
| after | string | 读此 id 之后的数据 | guild id, before/after 只能带一个 |
| limit | number | 每次拉取多少条数据 | 最大不超过 100，默认 100 |
