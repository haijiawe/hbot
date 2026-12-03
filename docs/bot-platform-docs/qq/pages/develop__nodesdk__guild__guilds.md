---
source: https://bot.q.qq.com/wiki/develop/nodesdk/guild/guilds.html
title: 获取频道列表 v1.0.0
last_updated: 1/21/2022, 12:11:17 AM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取频道列表 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/guild/guilds.html
> 官方“上次更新”：1/21/2022, 12:11:17 AM

获取当前用户下的所有频道列表，频道用[Guild](/wiki/develop/nodesdk/model/guild.html)描述。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| options | 否 | [ReqOptions](#reqoptions) | 获取频道列表范围 |

### ReqOptions

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| before | 否 | string | 读取此 `id` 之前的数据 |
| after | 否 | string | 读取此 `id` 之后的数据 |
| limit | 否 | number | 每次拉取多少条数据，最大不超过 `100`，默认 `100` |

注意

before、after 同时存在时，以 before 为准。

## 返回说明

返回 [Guild](#guild) 数组。

### Guild

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 频道 ID |
| name | string | 频道名称 |
| icon | string | 频道头像地址 |
| owner | boolean | 当前人是否是创建人 |

## 返回示例

`data`：
