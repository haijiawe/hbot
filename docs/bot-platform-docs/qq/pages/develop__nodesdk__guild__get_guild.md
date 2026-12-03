---
source: https://bot.q.qq.com/wiki/develop/nodesdk/guild/get_guild.html
title: 获取频道详情 v1.0.0
last_updated: 1/1/2022, 12:28:26 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取频道详情 v1.0.0

> 来源：https://bot.q.qq.com/wiki/develop/nodesdk/guild/get_guild.html
> 官方“上次更新”：1/1/2022, 12:28:26 PM

获取频道详情。

## 使用示例

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guildId | 是 | string | 频道 ID |

## 返回说明

返回 [Guild](#guild) 对象。

### Guild

| 字段名 | 类型 | 描述 |
| --- | --- | --- |
| id | string | 频道 ID |
| name | string | 频道名称 |
| owner\_id | string | 创建人用户 ID |
| owner | boolean | 当前人是否是创建人 |
| member\_count | number | 成员数 |
| max\_members | number | 最大成员数 |
| description | string | 描述 |

## 返回示例

`data`：
