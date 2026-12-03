---
source: https://bot.q.qq.com/wiki/develop/pythonsdk/api/user/me_guilds.html
title: 获取当前用户频道列表
last_updated: 6/24/2022, 6:27:11 PM
snapshot_date: 2026-12-01
snapshot_note: 官方页面正文快照；交互式代码示例/折叠块可能被展开为静态文本
---

# 获取当前用户频道列表

> 来源：https://bot.q.qq.com/wiki/develop/pythonsdk/api/user/me_guilds.html
> 官方“上次更新”：6/24/2022, 6:27:11 PM

### 使用示例

#### sync

## 参数说明

| 字段名 | 必填 | 类型 | 描述 |
| --- | --- | --- | --- |
| guild\_id | 是 | string | 获取频道列表范围 |
| limit | 否 | int | 获取频道列表范围 |
| desc | 否 | bool | 获取列表返回的顺序是否为反序 |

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
